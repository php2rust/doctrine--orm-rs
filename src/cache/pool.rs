//! The PSR-6 cache item pool.
//!
//! Upstream's tests and `DefaultCacheFactory` take a
//! `Psr\Cache\CacheItemPoolInterface` (the tests use
//! `Symfony\Component\Cache\Adapter\ArrayAdapter`). The pool is DBAL's
//! (`php2rs_doctrine_dbal::cache::pool`), which its result cache uses too;
//! this module re-exports it.
//!
//! The ORM keeps its own objects in a pool as [`PoolValue::Object`]: a
//! second-level cache entry ([`CacheEntry`](super::CacheEntry)) or a
//! parsed DQL query ([`CachedParserResult`]), read back with
//! [`PoolValue::downcast_ref`]. `SymfonyPool` (feature `symfony-cache`)
//! is a pool of the symfony/cache port, which keeps them as PHP's
//! `serialize()` writes them, for all processes.
//!
//! Upstream: none

use std::sync::Arc;

use php2rs_compatibility_tools::value as php_value;
pub use php2rs_doctrine_dbal::cache::pool::{
    ArrayAdapter, CacheItem, CacheItemObserver, CacheItemPool, CachedResult,
    PSR_INVALID_ARGUMENT_EXCEPTION, PoolObject, PoolValue, RESERVED_CHARACTERS, validate_key,
};

use crate::poison::IgnorePoison;
use crate::query::ParserResult;

/// A `ParserResult` in a pool. PHP stores a serialized copy; the parser
/// result is not changed once parsed, so the pool shares it. Two are equal
/// when they are the same result.
#[derive(Debug, Clone)]
pub struct CachedParserResult(pub Arc<ParserResult>);

impl PartialEq for CachedParserResult {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

// Adapt the persistence factory's PSR-6 interface to the configured DBAL pool.
#[derive(Clone)]
pub(super) struct MetadataCacheValue(php2rs_doctrine_persistence::cache::CacheValue);

#[cfg(feature = "symfony-cache")]
impl MetadataCacheValue {
    pub(super) fn new(metadata: crate::mapping::ClassMetadata) -> Self {
        Self(Arc::new(Arc::new(metadata)))
    }

    /// The metadata, if the ORM's factory put them there.
    pub(super) fn metadata(&self) -> Option<&Arc<crate::mapping::ClassMetadata>> {
        self.0.downcast_ref()
    }
}

impl std::fmt::Debug for MetadataCacheValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MetadataCacheValue")
    }
}

impl PartialEq for MetadataCacheValue {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

fn copy_metadata(
    value: php2rs_doctrine_persistence::cache::CacheValue,
) -> php2rs_doctrine_persistence::cache::CacheValue {
    if let Some(metadata) = value.downcast_ref::<Arc<crate::mapping::ClassMetadata>>() {
        let copy = crate::mapping::ClassMetadata::from_info(metadata.read().clone());
        Arc::new(Arc::new(copy))
    } else {
        value
    }
}

struct PersistenceItem {
    item: std::sync::Mutex<CacheItem>,
}

impl php2rs_doctrine_persistence::cache::CacheItem for PersistenceItem {
    fn get_key(&self) -> String {
        self.item.lock().ignore_poison().get_key().to_owned()
    }
    fn get(&self) -> Option<php2rs_doctrine_persistence::cache::CacheValue> {
        self.item
            .lock()
            .ignore_poison()
            .get()
            .and_then(|value| value.downcast_ref::<MetadataCacheValue>())
            .map(|value| copy_metadata(value.0.clone()))
    }
    fn is_hit(&self) -> bool {
        self.item.lock().ignore_poison().is_hit()
    }
    fn set(&self, value: Option<php2rs_doctrine_persistence::cache::CacheValue>) {
        let mut item = self.item.lock().ignore_poison();
        let replacement = CacheItem::new(item.get_key(), None);
        *item = match value {
            Some(value) => replacement.set(PoolValue::object(MetadataCacheValue(value))),
            None => replacement,
        };
    }
}

pub(crate) struct PersistencePool(pub Arc<dyn CacheItemPool>);

impl php2rs_doctrine_persistence::cache::CacheItemPool for PersistencePool {
    fn get_item(
        &self,
        key: &str,
    ) -> Result<Arc<dyn php2rs_doctrine_persistence::cache::CacheItem>, php_value::Thrown> {
        Ok(Arc::new(PersistenceItem {
            item: std::sync::Mutex::new(self.0.get_item(key)?),
        }))
    }
    fn get_items(
        &self,
        keys: &[String],
    ) -> Result<Vec<Arc<dyn php2rs_doctrine_persistence::cache::CacheItem>>, php_value::Thrown>
    {
        keys.iter().map(|key| self.get_item(key)).collect()
    }
    fn has_item(&self, key: &str) -> Result<bool, php_value::Thrown> {
        self.0.has_item(key)
    }
    fn clear(&self) -> bool {
        self.0.clear("")
    }
    fn delete_item(&self, key: &str) -> Result<bool, php_value::Thrown> {
        self.0.delete_item(key)
    }
    fn delete_items(&self, keys: &[String]) -> Result<bool, php_value::Thrown> {
        for key in keys {
            if !self.0.delete_item(key)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
    fn save(&self, item: Arc<dyn php2rs_doctrine_persistence::cache::CacheItem>) -> bool {
        let Some(value) = item.get() else {
            return false;
        };
        self.0.save(
            CacheItem::new(item.get_key(), None)
                .set(PoolValue::object(MetadataCacheValue(copy_metadata(value)))),
        )
    }
    fn save_deferred(&self, item: Arc<dyn php2rs_doctrine_persistence::cache::CacheItem>) -> bool {
        self.save(item)
    }
    fn commit(&self) -> bool {
        true
    }
}
