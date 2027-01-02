//! A pool of the symfony/cache port as the cache of the ORM and DBAL.
//!
//! In PHP both take any PSR-6 pool, and the pool serializes what it gets.
//! The pools here take PHP values, so [`SymfonyPool`] gives them the
//! objects of the ORM as `serialize()` writes them (the bytes PHP
//! writes), and a pool on a server or a disk shares them between
//! processes.
//!
//! The adapter's marshaller builds the objects again:
//! [`SymfonyPool::new`] declares their classes and the enum
//! `SortDirection` to it, and to the exporter of the pools that write PHP
//! files. An application declares the enums and classes
//! of its own column values with
//! `symfony_cache::marshaller::register_enum()` and `register_class()`;
//! without that such an entry is a miss, as in PHP for a class that it
//! cannot load.
//!
//! Upstream: none

use std::fmt;
use std::sync::{Arc, Once};

use php2rs_compatibility_tools::value::object::GenericObject;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown};
use psr_cache::{CacheItemInterface, Throwable, Ttl};
use symfony_cache::AdapterInterface;
use symfony_cache::marshaller::{PhpException, register_class, register_enum};

use super::pool::{CacheItem, CacheItemPool};
use super::{exported_classes, serialization};
use crate::query::SortDirection;

fn register_generic_class(class: &str) {
    let name = class.to_owned();
    register_class(
        class,
        Arc::new(move |properties: PhpArray| -> Object {
            Arc::new(GenericObject::new(name.as_str(), properties))
        }),
    );
}

/// Declares a class of an object that the ORM's cached objects hold, such as
/// an application's id generator.
pub(crate) fn register_object_class(class: &str) {
    register_generic_class(class);
    exported_classes::register_class(class);
}

fn register_classes() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        for class in serialization::classes() {
            register_generic_class(class);
        }
        register_class(
            serialization::ASSOCIATION_ENTRY,
            Arc::new(|properties: PhpArray| -> Object {
                Arc::new(serialization::association_entry(&properties))
            }),
        );
        register_enum(SortDirection::CLASS, SortDirection::enum_cases());
        exported_classes::register();
    });
}

/// What the adapter threw, as a PHP exception.
pub fn thrown(error: &Throwable) -> Thrown {
    if let Some(thrown) = error.downcast_ref::<Thrown>() {
        return thrown.clone();
    }
    let class = symfony_cache::Exception::of(error.as_ref())
        .map(symfony_cache::Exception::class)
        .or_else(|| PhpException::of(error.as_ref()).map(|exception| exception.class))
        .unwrap_or("Exception");
    Thrown::new(class, error.to_string(), 0)
}

/// A `Symfony\Component\Cache\Adapter\AdapterInterface` for
/// `Configuration::set_metadata_cache()`, `set_query_cache()`,
/// `set_result_cache()` and the regions of the second-level cache.
#[derive(Clone)]
pub struct SymfonyPool {
    adapter: Arc<dyn AdapterInterface>,
}

impl fmt::Debug for SymfonyPool {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("SymfonyPool")
            .field(&self.adapter.debug_type())
            .finish()
    }
}

impl SymfonyPool {
    pub fn new(adapter: Arc<dyn AdapterInterface>) -> Self {
        register_classes();
        Self { adapter }
    }

    /// The pool behind it.
    pub fn adapter(&self) -> &Arc<dyn AdapterInterface> {
        &self.adapter
    }

    fn item(item: &symfony_cache::CacheItem) -> CacheItem {
        let key = String::from_utf8_lossy(item.get_key());
        // A value that the class of its object refuses is a miss, as
        // Symfony makes one of any value it cannot unserialize.
        let value = item
            .is_hit()
            .then(|| serialization::from_value(item.get()).ok())
            .flatten();
        CacheItem::new(key, value)
    }
}

impl CacheItemPool for SymfonyPool {
    fn get_item(&self, key: &str) -> Result<CacheItem, Thrown> {
        self.adapter
            .get_item(key.as_bytes())
            .map(|item| Self::item(&item))
            .map_err(|error| thrown(&error))
    }

    fn get_items(&self, keys: &[String]) -> Result<Vec<CacheItem>, Thrown> {
        let keys: Vec<&[u8]> = keys.iter().map(String::as_bytes).collect();
        self.adapter
            .get_items(&keys)
            .map(|items| items.iter().map(Self::item).collect())
            .map_err(|error| thrown(&error))
    }

    fn has_item(&self, key: &str) -> Result<bool, Thrown> {
        self.adapter
            .has_item(key.as_bytes())
            .map_err(|error| thrown(&error))
    }

    fn clear(&self, prefix: &str) -> bool {
        self.adapter.clear_prefix(prefix.as_bytes())
    }

    fn delete_item(&self, key: &str) -> Result<bool, Thrown> {
        self.adapter
            .delete_item(key.as_bytes())
            .map_err(|error| thrown(&error))
    }

    /// `false` for a value without a serialized form, as Symfony's pools
    /// give it.
    fn save(&self, item: CacheItem) -> bool {
        let (key, value, lifetime) = item.into_parts();
        let Some(value) = value else {
            return false;
        };
        let (Ok(value), Ok(mut item)) = (
            serialization::to_value(&value),
            self.adapter.get_item(key.as_bytes()),
        ) else {
            return false;
        };
        item.set(value);
        if let Some(seconds) = lifetime {
            item.expires_after(Some(Ttl::Seconds(seconds)));
        }
        self.adapter.save(&item)
    }
}

#[cfg(test)]
mod tests {
    use php2rs_compatibility_tools::value::value::new_object;
    use php2rs_compatibility_tools::value::{Key, Value, php_array};
    use symfony_cache::{FilesystemAdapter, PhpFilesAdapter};

    use super::*;
    use crate::cache::pool::{MetadataCacheValue, PoolValue};
    use crate::entity_manager_interface::EntityManagerInterface;
    use crate::id::{AbstractIdGenerator, IdGenerator, register_serialized_generator};
    use crate::mapping::ClassMetadata;

    const PREFIX_GENERATOR: &str = "App\\PrefixGenerator";
    const PREFIX: &str = "App\\Prefix";

    /// An application's generator with a private property, an object:
    ///
    /// ```php
    /// final class PrefixGenerator extends AbstractIdGenerator
    /// {
    ///     public function __construct(private Prefix $prefix) {}
    /// }
    /// ```
    struct PrefixGenerator {
        /// `None` for a generator that cannot be serialized.
        prefix: Option<String>,
    }

    impl PrefixGenerator {
        fn restore(properties: &PhpArray) -> Option<Arc<dyn AbstractIdGenerator>> {
            let prefix = properties.get(&Key::from(format!("\0{PREFIX_GENERATOR}\0prefix")))?;
            let text = prefix.as_object()?.property(b"text")?.to_php_string()?;
            let prefix = Some(text.to_string_lossy().into_owned());
            Some(Arc::new(Self { prefix }))
        }
    }

    impl AbstractIdGenerator for PrefixGenerator {
        fn generate_id(
            &self,
            _: &dyn EntityManagerInterface,
            _: Option<&Object>,
        ) -> Result<Value, Thrown> {
            Ok(self.prefix.as_deref().unwrap_or_default().into())
        }

        fn serialized_properties(&self) -> Option<PhpArray> {
            let prefix = self.prefix.as_deref()?;
            let prefix = new_object(GenericObject::new(PREFIX, php_array!["text" => prefix]));
            let mut properties = PhpArray::new();
            properties.insert(
                format!("\0{PREFIX_GENERATOR}\0prefix"),
                Value::Object(prefix),
            );
            Some(properties)
        }
    }

    type Adapter = Arc<dyn AdapterInterface>;

    fn files(directory: &str) -> Adapter {
        let adapter = FilesystemAdapter::create(b"", 0, Some(directory.as_bytes()), None);
        Arc::new(adapter.unwrap())
    }

    fn php_files(directory: &str) -> Adapter {
        let adapter = PhpFilesAdapter::create(b"", 0, Some(directory.as_bytes()), false);
        Arc::new(adapter.unwrap())
    }

    /// Saves the metadata of an entity whose generator a container made, and
    /// gives the prefix of the generator that a second pool over the same
    /// files has; `None` when the first pool did not save the metadata.
    fn cached_prefix(name: &str, pool: fn(&str) -> Adapter, prefix: Option<&str>) -> Option<Value> {
        register_serialized_generator(PREFIX_GENERATOR, &[PREFIX], PrefixGenerator::restore);
        let directory = std::env::temp_dir().join(format!("orm-{name}-{}", std::process::id()));
        let pool = || SymfonyPool::new(pool(&directory.to_string_lossy()));
        let generator = PrefixGenerator {
            prefix: prefix.map(str::to_owned),
        };
        let metadata = ClassMetadata::new("App\\Coupon", None, None);
        metadata
            .write()
            .set_id_generator(IdGenerator::custom(PREFIX_GENERATOR, Arc::new(generator)));

        let first = pool();
        let item = first.get_item("coupon").unwrap();
        let value = PoolValue::object(MetadataCacheValue::new(metadata));
        let is_saved = first.save(item.set(value));
        let item = pool().get_item("coupon").unwrap();
        let _ = std::fs::remove_dir_all(&directory);

        let value = is_saved.then(|| item.get().cloned())??;
        let metadata = value.downcast_ref::<MetadataCacheValue>()?.metadata()?;
        let generator = metadata.read().id_generator.clone()?.custom_instance()?;
        let properties = generator.serialized_properties()?;
        let (_, prefix) = properties.iter().next()?;
        prefix.as_object()?.property(b"text")
    }

    #[test]
    fn files_keep_the_generator_of_an_application() {
        let found = cached_prefix("generator-files", files, Some("files"));

        assert_eq!(found, Some("files".into()));
    }

    #[test]
    fn php_files_keep_the_generator_of_an_application() {
        let found = cached_prefix("generator-php-files", php_files, Some("php"));

        assert_eq!(found, Some("php".into()));
    }

    #[test]
    fn metadata_with_a_generator_that_refuses_it_is_not_saved() {
        assert_eq!(cached_prefix("generator-refused", php_files, None), None);
    }
}
