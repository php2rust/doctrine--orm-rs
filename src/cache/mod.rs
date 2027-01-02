//! `Doctrine\ORM\Cache`: the second-level cache.
//!
//! Upstream's `symfony/cache` pool is [`pool::ArrayAdapter`], a PSR-6
//! pool in memory.
//!
//! Upstream: none

pub mod apcu_adapter;
mod cache_entry;
mod cache_key;
pub mod collection_persister;
pub mod configuration;
mod default_cache;
pub mod exception;
#[cfg(feature = "symfony-cache")]
mod exported_classes;
pub mod factory;
pub mod hydrator;
mod lock;
pub mod logging;
pub mod persister;
pub mod pool;
pub mod query_cache;
pub mod region;
#[cfg(feature = "symfony-cache")]
mod serialization;
#[cfg(feature = "symfony-cache")]
mod symfony_pool;

pub use cache_entry::{
    ASSOCIATION_CACHE_ENTRY, AssociationCacheEntry, CacheEntry, CollectionCacheEntry,
    EntityCacheEntry, QueryCacheEntry, TimestampCacheEntry,
};
pub use cache_key::{
    CacheKey, CollectionCacheKey, EntityCacheKey, QueryCacheKey, TimestampCacheKey,
};
pub use collection_persister::{AbstractCollectionPersister, CachedCollectionPersister};
pub use configuration::{
    CacheConfiguration, QueryCacheValidator, RegionsConfiguration, TimestampQueryCacheValidator,
};
pub use default_cache::{Cache, DefaultCache};
pub use factory::{CacheFactory, DefaultCacheFactory, DefaultCacheFactoryClass};
pub use hydrator::{
    CollectionHydrator, DefaultCollectionHydrator, DefaultEntityHydrator, EntityHydrator,
};
pub use lock::{Lock, uniqid};
pub(crate) use persister::sha1_hex;
pub use persister::{AbstractEntityPersister, CacheUsage, CachedEntityPersister, CachedPersister};
pub use query_cache::{DefaultQueryCache, QueryCache};
pub use region::{
    ConcurrentRegion, DefaultRegion, FileLockRegion, Region, TimestampRegion, UpdateTimestampCache,
};
#[cfg(feature = "symfony-cache")]
pub use symfony_pool::SymfonyPool;
#[cfg(feature = "symfony-cache")]
pub(crate) use symfony_pool::register_object_class;
#[cfg(any(feature = "memcached", feature = "redis"))]
pub(crate) use symfony_pool::thrown as symfony_pool_thrown;

pub const DEFAULT_QUERY_REGION_NAME: &str = "query_cache_region";
pub const DEFAULT_TIMESTAMP_REGION_NAME: &str = "timestamp_cache_region";

/// May read items from the cache, but will not add items.
pub const MODE_GET: i64 = 1;
/// Will never read items from the cache, but will add items to the cache
/// as it reads them from the database.
pub const MODE_PUT: i64 = 2;
/// May read items from the cache, and add items to the cache.
pub const MODE_NORMAL: i64 = 3;
/// The query will never read items from the cache, but will refresh
/// items to the cache as it reads them from the database.
pub const MODE_REFRESH: i64 = 4;
