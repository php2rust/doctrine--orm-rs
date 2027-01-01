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

fn register_classes() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        for class in serialization::classes() {
            register_class(
                class,
                Arc::new(move |properties: PhpArray| -> Object {
                    Arc::new(GenericObject::new(class, properties))
                }),
            );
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
