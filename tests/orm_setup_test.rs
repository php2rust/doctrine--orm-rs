//! Port of `ORMSetupTest`. The tests run on PHP 8.4, where the
//! `create*Configuration()` methods are deprecated. `NullAdapter` is a
//! pool that keeps nothing (its misses come from an empty
//! `ArrayAdapter`). `assertSame()` of two caches compares the references.
//!
//! `testCacheNamespaceShouldBeGeneratedForApcu*` need the `apcu` cargo
//! feature, as upstream's need the extension. `CacheItemPool` has no
//! `instanceof`: the `Debug` form names the adapter and its namespace.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/ORMSetupTest.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::Thrown;
use php2rs_doctrine_orm::cache::apcu_adapter::ApcuAdapter;
use php2rs_doctrine_orm::cache::pool::{ArrayAdapter, CacheItem, CacheItemPool, PoolValue};
use php2rs_doctrine_orm::configuration::Configuration;
use php2rs_doctrine_orm::deprecations;
use php2rs_doctrine_orm::mapping::driver::AttributeDriver;
use php2rs_doctrine_orm::mapping::driver::xml_driver::XmlDriver;
use php2rs_doctrine_orm::orm_setup::{CONFIGURATION_DEPRECATION, ORMSetup};
use php2rs_doctrine_persistence::mapping::driver::FileDriver;

/// `Symfony\Component\Cache\Adapter\NullAdapter`.
#[derive(Debug, Default)]
struct NullAdapter {
    misses: ArrayAdapter,
}

impl CacheItemPool for NullAdapter {
    fn get_item(&self, key: &str) -> Result<CacheItem, Thrown> {
        self.misses.get_item(key)
    }

    fn get_items(&self, keys: &[String]) -> Result<Vec<CacheItem>, Thrown> {
        self.misses.get_items(keys)
    }

    fn has_item(&self, _key: &str) -> Result<bool, Thrown> {
        Ok(false)
    }

    fn clear(&self, _prefix: &str) -> bool {
        true
    }

    fn delete_item(&self, _key: &str) -> Result<bool, Thrown> {
        Ok(true)
    }

    fn save(&self, _item: CacheItem) -> bool {
        true
    }
}

/// `sys_get_temp_dir()`.
fn sys_get_temp_dir() -> String {
    std::env::temp_dir()
        .to_string_lossy()
        .trim_end_matches(['/', '\\'])
        .to_owned()
}

/// `expectDeprecationWithIdentifier()`: the deprecation triggers while
/// `run` runs.
fn expect_deprecation<T>(link: &str, run: impl FnOnce() -> T) -> T {
    deprecations::enable_tracking_deprecations();
    let before = deprecations::count(link);
    let result = run();
    assert!(
        deprecations::count(link) > before,
        "expected the deprecation {link}"
    );
    result
}

fn is_attribute_driver(config: &Configuration) -> bool {
    config
        .get_metadata_driver_impl()
        .unwrap()
        .downcast_ref::<AttributeDriver>()
        .is_some()
}

/// `assertInstanceOf(ApcuAdapter::class, $cache)` and its namespace.
#[cfg(feature = "apcu")]
fn assert_apcu_namespace(config: &Configuration) {
    let cache = format!("{:?}", config.get_metadata_cache().unwrap());
    assert!(
        cache.starts_with("ApcuAdapter { namespace: \"dc2_1effb2475fcfba4f9e8b8a1dbc8f3caf:\""),
        "{cache}"
    );
}

#[cfg(feature = "apcu")]
#[test]
fn testCacheNamespaceShouldBeGeneratedForApcuWhenUsingLegacyConstructor() {
    let config = expect_deprecation(CONFIGURATION_DEPRECATION, || {
        ORMSetup::create_configuration(false, Some("/foo"), None).unwrap()
    });

    assert_apcu_namespace(&config);
}

#[cfg(feature = "apcu")]
#[test]
fn testCacheNamespaceShouldBeGeneratedForApcu() {
    let config = ORMSetup::create_config(false, Some("/foo"), None).unwrap();

    assert_apcu_namespace(&config);
}

/// The adapters of one namespace share their items, as `APCu` does between
/// requests.
#[test]
fn apcu_adapters_share_a_namespace() {
    let pool = |namespace: &str| ApcuAdapter::new(namespace).unwrap();
    let item = pool("orm_setup_a").get_item("key").unwrap();
    assert!(!item.is_hit());
    pool("orm_setup_a").save(item.set(PoolValue::Value(1.into())));

    assert!(pool("orm_setup_a").has_item("key").unwrap());
    assert!(!pool("orm_setup_b").has_item("key").unwrap());
    assert!(ApcuAdapter::new("a:b").is_err());
}

fn same(cache: &Arc<dyn CacheItemPool>, other: Option<Arc<dyn CacheItemPool>>) -> bool {
    Arc::ptr_eq(cache, &other.unwrap())
}

#[test]
fn testAttributeConfiguration() {
    let config = expect_deprecation(CONFIGURATION_DEPRECATION, || {
        ORMSetup::create_attribute_metadata_configuration(Vec::<String>::new(), true, None, None)
            .unwrap()
    });

    assert_eq!(
        Some(sys_get_temp_dir().as_str()),
        config.get_proxy_dir().as_deref()
    );
    assert_eq!(
        Some("DoctrineProxies"),
        config.get_proxy_namespace().as_deref()
    );
    assert!(is_attribute_driver(&config));
}

#[test]
fn testAttributeConfig() {
    let config =
        ORMSetup::create_attribute_metadata_config(Vec::<String>::new(), true, None, None).unwrap();

    assert!(is_attribute_driver(&config));
}

#[test]
fn testXMLConfiguration() {
    let config = expect_deprecation(CONFIGURATION_DEPRECATION, || {
        ORMSetup::create_xml_metadata_configuration(Vec::new(), true, None, None, true).unwrap()
    });

    assert!(
        config
            .get_metadata_driver_impl()
            .unwrap()
            .downcast_ref::<FileDriver<XmlDriver>>()
            .is_some()
    );
}

#[test]
fn testDisablingXmlValidationIsPossible() {
    // expectNotToPerformAssertions()
    ORMSetup::create_xml_metadata_config(
        Vec::new(),
        false,
        None,
        Some(Arc::new(NullAdapter::default())),
        false,
    )
    .unwrap();
}

#[test]
fn testConfigureProxyDir() {
    let config = ORMSetup::create_attribute_metadata_configuration(
        Vec::<String>::new(),
        true,
        Some("/foo"),
        None,
    )
    .unwrap();
    assert_eq!(Some("/foo"), config.get_proxy_dir().as_deref());
}

#[test]
fn testConfigureCache() {
    let cache: Arc<dyn CacheItemPool> = Arc::new(ArrayAdapter::new());
    let config = ORMSetup::create_attribute_metadata_config(
        Vec::<String>::new(),
        true,
        None,
        Some(Arc::clone(&cache)),
    )
    .unwrap();

    assert!(same(&cache, config.get_result_cache()));
    assert!(same(&cache, config.get_query_cache()));
    assert!(same(&cache, config.get_metadata_cache()));
}

#[test]
fn testConfigureCacheCustomInstance() {
    let cache: Arc<dyn CacheItemPool> = Arc::new(ArrayAdapter::new());
    let config = ORMSetup::create_config(true, None, Some(Arc::clone(&cache))).unwrap();

    assert!(same(&cache, config.get_result_cache()));
    assert!(same(&cache, config.get_query_cache()));
    assert!(same(&cache, config.get_metadata_cache()));
}

/// Runs when `ORM_CACHE_SERVER` is set: a server of the feature that is
/// on (`memcached`, else `redis`) must run on this computer.
#[cfg(all(any(feature = "memcached", feature = "redis"), not(feature = "apcu")))]
#[test]
fn the_cache_server_of_this_computer_shares_the_items() {
    if std::env::var_os("ORM_CACHE_SERVER").is_none() {
        return;
    }
    let pool = || {
        ORMSetup::create_config(false, Some("shared"), None)
            .unwrap()
            .get_query_cache()
            .unwrap()
    };
    let item = pool().get_item("key").unwrap();
    assert!(pool().save(item.set(PoolValue::Value("value".into()))));
    let read = pool().get_item("key").unwrap();
    assert_eq!(Some(&PoolValue::Value("value".into())), read.get());
    assert!(pool().delete_item("key").unwrap());
}

/// phpredis throws when it cannot connect.
#[cfg(all(feature = "redis", not(any(feature = "memcached", feature = "apcu"))))]
#[test]
fn a_redis_server_that_does_not_answer_is_an_error() {
    if std::net::TcpStream::connect("127.0.0.1:6379").is_ok() {
        return;
    }
    let thrown = ORMSetup::create_config(false, None, None).unwrap_err();
    assert_eq!("RedisException", thrown.class);
}
