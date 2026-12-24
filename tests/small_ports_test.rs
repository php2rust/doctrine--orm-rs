//! Small upstream classes no upstream test calls directly:
//! `DefaultProxyClassNameResolver`, the post-insert generators'
//! `generateId()` casts and the deprecated `#[JoinColumns]` attribute.
//! The expected values are read from the upstream source.
//!
//! Upstream: none (doctrine/orm src/Proxy/DefaultProxyClassNameResolver.php,
//! src/Id/IdentityGenerator.php, src/Id/BigIntegerIdentityGenerator.php,
//! src/Mapping/JoinColumns.php)

use php2rs_compatibility_tools::value::Value;
use php2rs_doctrine_orm::default_proxy_class_name_resolver::{
    DEPRECATION_LINK, DefaultProxyClassNameResolver, resolve,
};
use php2rs_doctrine_orm::deprecations;
use php2rs_doctrine_orm::id::IdGenerator;
use php2rs_doctrine_orm::mapping::attributes::{self, JoinColumn, JoinColumns, MappingAttribute};
use php2rs_doctrine_persistence::mapping::ProxyClassNameResolver;

#[test]
fn resolves_the_class_after_the_last_marker() {
    assert_eq!(resolve("App\\Entity\\User"), "App\\Entity\\User");
    assert_eq!(
        resolve("Proxies\\__CG__\\App\\Entity\\User"),
        "App\\Entity\\User"
    );
    assert_eq!(
        resolve("Proxies\\__CG__\\A\\__CG__\\App\\User"),
        "App\\User"
    );
    // No leading separator: not a proxy name.
    assert_eq!(resolve("__CG__\\App\\User"), "__CG__\\App\\User");
}

#[test]
fn a_call_from_outside_triggers_the_deprecation() {
    deprecations::enable_tracking_deprecations();
    let before = deprecations::count(DEPRECATION_LINK);
    let name = DefaultProxyClassNameResolver.resolve_class_name("Proxies\\__CG__\\App\\User");
    assert_eq!(name, "App\\User");
    assert_eq!(deprecations::count(DEPRECATION_LINK), before + 1);
    resolve("App\\User");
    assert_eq!(deprecations::count(DEPRECATION_LINK), before + 1);
    deprecations::disable();
}

#[test]
fn post_insert_generators_cast_last_insert_id() {
    let id = Value::from("9223372036854775808");
    assert_eq!(
        IdGenerator::BigIntegerIdentity.post_insert_id(&Value::Int(7)),
        Value::from("7")
    );
    assert_eq!(IdGenerator::BigIntegerIdentity.post_insert_id(&id), id);
    assert_eq!(
        IdGenerator::Identity.post_insert_id(&Value::from("42")),
        Value::Int(42)
    );
    assert_eq!(
        IdGenerator::Identity.post_insert_id(&Value::Int(42)),
        Value::Int(42)
    );
}

#[test]
fn join_columns_is_a_mapping_attribute_that_is_not_repeatable() {
    let attribute = MappingAttribute::from(JoinColumns {
        value: vec![JoinColumn::default()],
    });
    assert_eq!(
        attribute.class_name(),
        "Doctrine\\ORM\\Mapping\\JoinColumns"
    );
    assert!(!attribute.is_repeatable());
    assert_eq!(
        attributes::is_repeatable_class("Doctrine\\ORM\\Mapping\\JoinColumns"),
        Some(false)
    );
}
