//! Upstream: doctrine/orm tests/Tests/ORM/Functional/SecondLevelCacheConcurrentTest.php
//!
//! `CacheFactorySecondLevelCacheConcurrentTest` builds its persisters as
//! the PHP subclass inherits them (`factory::build_*`) and keeps each
//! `ConcurrentRegionMock` it returns by region name:
//! `assert($region instanceof ConcurrentRegionMock)` is that lookup. The
//! Country metadata is changed in place (each test has its own entity
//! manager, so `tearDown()` restores nothing).

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use cache_region_mock::TimestampRegionMock;
use concurrent_region_mock::ConcurrentRegionMock;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::cache::pool::CacheItemPool;
use php2rs_doctrine_orm::cache::{
    CacheKey, CollectionCacheKey, DefaultCacheFactory, DefaultRegion, EntityCacheKey, Lock, Region,
    TimestampRegion,
};
use php2rs_doctrine_orm::mapping::class_metadata::CACHE_USAGE_NONSTRICT_READ_WRITE;
use slc_functional::{COUNTRY, Fixture, STATE, assert_instance_of, count, get_one, id, name};

use crate::{cache_region_mock, concurrent_region_mock, slc_functional};

/// `CacheFactorySecondLevelCacheConcurrentTest`.
#[derive(Debug)]
struct CacheFactorySecondLevelCacheConcurrentTest {
    inner: Arc<DefaultCacheFactory>,
    cache: Arc<dyn CacheItemPool>,
    /// The regions returned by `getRegion()`, by name.
    regions: Mutex<HashMap<String, Arc<ConcurrentRegionMock>>>,
}

impl CacheFactorySecondLevelCacheConcurrentTest {
    /// The `ConcurrentRegionMock` named `$name`.
    fn region(&self, name: &str) -> Arc<ConcurrentRegionMock> {
        self.regions.lock().unwrap().get(name).cloned().unwrap()
    }
}

impl php2rs_doctrine_orm::cache::DefaultCacheFactoryClass
    for CacheFactorySecondLevelCacheConcurrentTest
{
    fn parent(&self) -> &DefaultCacheFactory {
        &self.inner
    }

    fn get_region(&self, cache: &PhpArray) -> Result<Arc<dyn Region>, Thrown> {
        let name = match cache.get(&Key::from("region")) {
            Some(Value::String(name)) => name.to_string(),
            _ => String::new(),
        };
        let mut regions = self.regions.lock().unwrap();
        let region = regions
            .entry(name.clone())
            .or_insert_with(|| {
                Arc::new(ConcurrentRegionMock::new(Arc::new(DefaultRegion::new(
                    name,
                    self.cache.clone(),
                    0,
                ))))
            })
            .clone();
        Ok(region)
    }

    fn get_timestamp_region(&self) -> Arc<dyn TimestampRegion> {
        Arc::new(TimestampRegionMock::new())
    }
}

/// `setUp()`.
async fn set_up() -> (Fixture, Arc<CacheFactorySecondLevelCacheConcurrentTest>) {
    let f = slc_functional::set_up().await;
    let cache_factory = Arc::new(CacheFactorySecondLevelCacheConcurrentTest {
        inner: f.factory.clone(),
        cache: f.pool.clone(),
        regions: Mutex::default(),
    });
    f.em.get_configuration()
        .get_second_level_cache_configuration()
        .unwrap()
        .set_cache_factory(cache_factory.clone());

    let country_metadata = f.em.get_class_metadata(COUNTRY).unwrap();
    let mut cache = country_metadata.read().cache.clone().unwrap_or_default();
    cache.insert("usage", Value::Int(CACHE_USAGE_NONSTRICT_READ_WRITE));
    country_metadata.write().cache = Some(cache);
    (f, cache_factory)
}

fn id_array(id: Value) -> PhpArray {
    let mut identifier = PhpArray::new();
    identifier.insert("id", id);
    identifier
}

#[tokio::test]
async fn testBasicConcurrentEntityReadLock() {
    let (mut f, cache_factory) = set_up().await;
    f.load_fixtures_countries().await;
    f.em.clear().unwrap();

    let country_id = id(&f.countries[0]);
    let cache_id = CacheKey::from(EntityCacheKey::new(COUNTRY, &id_array(country_id.clone())));
    let region = f.cache.get_entity_cache_region(COUNTRY).unwrap().unwrap();
    let region = cache_factory.region(&region.get_name());

    assert!(f.contains_entity(COUNTRY, &f.countries[0]));

    region.set_lock(&cache_id, Lock::create_lock_read()); // another proc lock the entity cache

    assert!(!f.contains_entity(COUNTRY, &f.countries[0]));

    f.reset_query_log();
    let country = f.find(COUNTRY, country_id).await.unwrap();

    assert_instance_of(COUNTRY, &country);
    f.assert_query_count(1);
    assert!(!f.contains_entity(COUNTRY, &f.countries[0]));
}

#[tokio::test]
async fn testBasicConcurrentCollectionReadLock() {
    let (mut f, cache_factory) = set_up().await;
    f.load_fixtures_countries().await;
    f.load_fixtures_states().await;
    f.load_fixtures_cities().await;

    f.em.clear().unwrap();
    f.evict_regions();

    let state_id = id(&f.states[0]);
    let state = f.find(STATE, state_id.clone()).await.unwrap();

    assert_instance_of(STATE, &state);
    let country = get_one(&state, "country");
    assert_instance_of(COUNTRY, &country);
    assert!(!name(&country).is_null());
    assert_eq!(2, count(&state, "cities").await);

    f.em.clear().unwrap();
    f.logger.clear_stats();

    let cache_id = CacheKey::from(CollectionCacheKey::new(
        STATE,
        "cities",
        &id_array(state_id.clone()),
    ));
    let region = f
        .cache
        .get_collection_cache_region(STATE, "cities")
        .unwrap()
        .unwrap();
    let region = cache_factory.region(&region.get_name());

    assert!(f.contains_collection(STATE, "cities", &f.states[0]));

    region.set_lock(&cache_id, Lock::create_lock_read()); // another proc lock the entity cache

    assert!(!f.contains_collection(STATE, "cities", &f.states[0]));

    f.reset_query_log();
    let state = f.find(STATE, state_id).await.unwrap();

    assert_eq!(0, f.logger.get_miss_count());
    assert_eq!(1, f.logger.get_hit_count());

    assert_eq!(
        0,
        f.logger.get_region_miss_count(&f.get_entity_region(STATE))
    );
    assert_eq!(
        1,
        f.logger.get_region_hit_count(&f.get_entity_region(STATE))
    );

    assert_instance_of(STATE, &state);
    assert_eq!(2, count(&state, "cities").await);

    assert_eq!(1, f.logger.get_miss_count());
    assert_eq!(1, f.logger.get_hit_count());
    assert_eq!(
        1,
        f.logger
            .get_region_miss_count(&f.get_collection_region(STATE, "cities"))
    );

    f.assert_query_count(1);
    assert!(!f.contains_collection(STATE, "cities", &f.states[0]));
}
