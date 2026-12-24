//! Upstream: doctrine/orm tests/Tests/ORM/Cache/CacheConfigTest.php
//!
//! The stubs (`createStub()`) are small implementations of the
//! interfaces (the methods the tests do not call are unreachable);
//! `assertEquals()` of a stub compares the `Arc`s, and
//! `assertInstanceOf()` downcasts.

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Thrown};
use php2rs_doctrine_orm::cache::logging::CacheLogger;
use php2rs_doctrine_orm::cache::region::MultipleEntries;
use php2rs_doctrine_orm::cache::{
    Cache, CacheConfiguration, CacheEntry, CacheFactory, CacheKey, CachedCollectionPersister,
    CachedEntityPersister, CollectionCacheEntry, CollectionCacheKey, CollectionHydrator,
    EntityCacheKey, EntityHydrator, Lock, QueryCache, QueryCacheEntry, QueryCacheKey,
    QueryCacheValidator, Region, TimestampQueryCacheValidator, TimestampRegion,
};
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::mapping::{AssociationMapping, ClassMetadata};
use php2rs_doctrine_orm::persisters::EntityPersisterInterface;
use php2rs_doctrine_orm::persisters::collection::CollectionPersister;

/// `assertSame()` of two `Arc`s of a trait object.
fn same<T: ?Sized, U: ?Sized>(a: &Arc<T>, b: &Arc<U>) -> bool {
    std::ptr::addr_eq(Arc::as_ptr(a), Arc::as_ptr(b))
}

#[derive(Debug)]
struct LoggerStub;

impl CacheLogger for LoggerStub {
    fn entity_cache_put(&self, _: &str, _: &EntityCacheKey) {}
    fn entity_cache_hit(&self, _: &str, _: &EntityCacheKey) {}
    fn entity_cache_miss(&self, _: &str, _: &EntityCacheKey) {}
    fn collection_cache_put(&self, _: &str, _: &CollectionCacheKey) {}
    fn collection_cache_hit(&self, _: &str, _: &CollectionCacheKey) {}
    fn collection_cache_miss(&self, _: &str, _: &CollectionCacheKey) {}
    fn query_cache_put(&self, _: &str, _: &QueryCacheKey) {}
    fn query_cache_hit(&self, _: &str, _: &QueryCacheKey) {}
    fn query_cache_miss(&self, _: &str, _: &QueryCacheKey) {}
}

/// `createStub(TimestampRegion::class)`: every method returns its type's
/// default.
#[derive(Debug)]
struct TimestampRegionStub;

impl Region for TimestampRegionStub {
    fn get_name(&self) -> String {
        String::new()
    }
    fn contains(&self, _: &CacheKey) -> Result<bool, Thrown> {
        Ok(false)
    }
    fn get(&self, _: &CacheKey) -> Result<Option<CacheEntry>, Thrown> {
        Ok(None)
    }
    fn get_multiple(&self, _: &CollectionCacheEntry) -> Result<Option<MultipleEntries>, Thrown> {
        Ok(None)
    }
    fn put(&self, _: &CacheKey, _: CacheEntry, _: Option<&Lock>) -> Result<bool, Thrown> {
        Ok(false)
    }
    fn evict(&self, _: &CacheKey) -> Result<bool, Thrown> {
        Ok(false)
    }
    fn evict_all(&self) -> Result<bool, Thrown> {
        Ok(false)
    }
    fn as_timestamp(&self) -> Option<&dyn TimestampRegion> {
        Some(self)
    }
}

impl TimestampRegion for TimestampRegionStub {
    fn update(&self, _: &CacheKey) -> Result<(), Thrown> {
        Ok(())
    }
}

/// `createStub(CacheFactory::class)`, with `getTimestampRegion()`
/// returning a timestamp region stub.
#[derive(Debug)]
struct FactoryStub;

impl CacheFactory for FactoryStub {
    fn build_cached_collection_persister(
        &self,
        _: &Arc<dyn EntityManagerInterface>,
        _: Arc<dyn CollectionPersister>,
        _: &AssociationMapping,
    ) -> Result<Arc<dyn CachedCollectionPersister>, Thrown> {
        unreachable!("not called by the tests")
    }
    fn build_collection_hydrator(
        &self,
        _: &Arc<dyn EntityManagerInterface>,
        _: &AssociationMapping,
    ) -> Arc<dyn CollectionHydrator> {
        unreachable!("not called by the tests")
    }
    fn build_cached_entity_persister(
        &self,
        _: &Arc<dyn EntityManagerInterface>,
        _: Arc<dyn EntityPersisterInterface>,
        _: Arc<ClassMetadata>,
    ) -> Result<Arc<dyn CachedEntityPersister>, Thrown> {
        unreachable!("not called by the tests")
    }
    fn build_query_cache(
        &self,
        _: &Arc<dyn EntityManagerInterface>,
        _: Option<&str>,
    ) -> Result<Arc<dyn QueryCache>, Thrown> {
        unreachable!("not called by the tests")
    }
    fn build_entity_hydrator(
        &self,
        _: &Arc<dyn EntityManagerInterface>,
        _: &Arc<ClassMetadata>,
    ) -> Arc<dyn EntityHydrator> {
        unreachable!("not called by the tests")
    }
    fn create_cache(&self, _: &Arc<dyn EntityManagerInterface>) -> Result<Arc<dyn Cache>, Thrown> {
        unreachable!("not called by the tests")
    }
    fn get_region(&self, _: &PhpArray) -> Result<Arc<dyn Region>, Thrown> {
        Ok(Arc::new(TimestampRegionStub))
    }
    fn get_timestamp_region(&self) -> Arc<dyn TimestampRegion> {
        Arc::new(TimestampRegionStub)
    }
}

#[derive(Debug)]
struct ValidatorStub;

impl QueryCacheValidator for ValidatorStub {
    fn is_valid(&self, _: &QueryCacheKey, _: &QueryCacheEntry) -> Result<bool, Thrown> {
        Ok(false)
    }
}

fn set_up() -> CacheConfiguration {
    CacheConfiguration::new()
}

#[test]
fn testSetGetRegionLifetime() {
    let config = set_up().get_regions_configuration();
    config.set_default_lifetime(111);
    assert_eq!(
        config.get_default_lifetime(),
        config.get_lifetime("foo_region")
    );
    config.set_lifetime("foo_region", 222);
    assert_eq!(222, config.get_lifetime("foo_region"));
}

#[test]
fn testSetGetCacheLogger() {
    let config = set_up();
    let logger: Arc<dyn CacheLogger> = Arc::new(LoggerStub);
    assert!(config.get_cache_logger().is_none());
    config.set_cache_logger(Arc::clone(&logger));
    assert!(same(&logger, &config.get_cache_logger().unwrap()));
}

#[test]
fn testSetGetCacheFactory() {
    let config = set_up();
    let factory: Arc<dyn CacheFactory> = Arc::new(FactoryStub);
    assert!(config.get_cache_factory().is_none());
    config.set_cache_factory(Arc::clone(&factory));
    assert!(same(&factory, &config.get_cache_factory().unwrap()));
}

#[test]
fn testSetGetQueryValidator() {
    let config = set_up();
    config.set_cache_factory(Arc::new(FactoryStub));
    let validator: Arc<dyn QueryCacheValidator> = Arc::new(ValidatorStub);
    let default = config.get_query_validator().unwrap();
    assert!(
        (default.as_ref() as &dyn Any)
            .downcast_ref::<TimestampQueryCacheValidator>()
            .is_some()
    );
    config.set_query_validator(Arc::clone(&validator));
    assert!(same(&validator, &config.get_query_validator().unwrap()));
}
