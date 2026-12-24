//! Port of `ResolveTargetEntityListenerTest`. `addEventSubscriber()` and
//! `addEventListener(Events::loadClassMetadata, ...)` add the listener's
//! hooks to the entity manager's metadata factory. `assertSame()` of two
//! metadata compares the references.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Tools/ResolveTargetEntityListenerTest.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::regex as php_regex;
use php2rs_compatibility_tools::value::PhpArray;
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::tools::ResolveTargetEntityListener;
use php2rs_doctrine_persistence::mapping::AbstractClassMetadataFactory;

use crate::{models, orm};

const RESOLVE_TARGET: &str = "Doctrine\\Tests\\ORM\\Tools\\ResolveTarget";
const TARGET: &str = "Doctrine\\Tests\\ORM\\Tools\\Target";
const RESOLVE_TARGET_ENTITY: &str = "Doctrine\\Tests\\ORM\\Tools\\ResolveTargetEntity";
const TARGET_ENTITY: &str = "Doctrine\\Tests\\ORM\\Tools\\TargetEntity";

/// `setUp()`.
fn set_up() -> (
    Arc<dyn EntityManagerInterface>,
    Arc<ResolveTargetEntityListener>,
) {
    models::register();
    let em = orm::entity_manager(orm::connection(), None);
    (em, Arc::new(ResolveTargetEntityListener::new()))
}

fn target_entity(em: &dyn EntityManagerInterface, class: &str, field: &str) -> String {
    em.get_metadata_factory()
        .get_metadata_for(class)
        .unwrap()
        .read()
        .association_mappings
        .get(field)
        .unwrap()
        .target_entity
        .clone()
}

#[test]
fn testResolveTargetEntityListenerCanResolveTargetEntity() {
    let (em, listener) = set_up();
    listener.add_resolve_target_entity(RESOLVE_TARGET, RESOLVE_TARGET_ENTITY, PhpArray::new());
    listener.add_resolve_target_entity(TARGET, TARGET_ENTITY, PhpArray::new());
    listener.subscribe(&em).unwrap();

    let factory = em.get_metadata_factory();
    let cm = factory.get_metadata_for(RESOLVE_TARGET_ENTITY).unwrap();

    assert_eq!(
        TARGET_ENTITY,
        target_entity(&*em, RESOLVE_TARGET_ENTITY, "manyToMany")
    );
    assert_eq!(
        RESOLVE_TARGET_ENTITY,
        target_entity(&*em, RESOLVE_TARGET_ENTITY, "manyToOne")
    );
    assert_eq!(
        RESOLVE_TARGET_ENTITY,
        target_entity(&*em, RESOLVE_TARGET_ENTITY, "oneToMany")
    );
    assert_eq!(
        TARGET_ENTITY,
        target_entity(&*em, RESOLVE_TARGET_ENTITY, "oneToOne")
    );

    assert!(Arc::ptr_eq(
        &cm,
        &factory.get_metadata_for(RESOLVE_TARGET).unwrap()
    ));
}

#[test]
fn testResolveTargetEntityListenerCanRetrieveTargetEntityByInterfaceName() {
    let (em, listener) = set_up();
    listener.add_resolve_target_entity(RESOLVE_TARGET, RESOLVE_TARGET_ENTITY, PhpArray::new());

    listener.subscribe(&em).unwrap();

    let factory = em.get_metadata_factory();
    let cm = factory.get_metadata_for(RESOLVE_TARGET).unwrap();

    assert!(Arc::ptr_eq(
        &factory.get_metadata_for(RESOLVE_TARGET_ENTITY).unwrap(),
        &cm
    ));
}

#[test]
fn testAssertTableColumnsAreNotAddedInManyToMany() {
    let (em, listener) = set_up();
    listener.add_resolve_target_entity(RESOLVE_TARGET, RESOLVE_TARGET_ENTITY, PhpArray::new());
    listener.add_resolve_target_entity(TARGET, TARGET_ENTITY, PhpArray::new());

    listener.listen_to_load_class_metadata(&em).unwrap();
    let cm = em
        .get_metadata_factory()
        .get_metadata_for(RESOLVE_TARGET_ENTITY)
        .unwrap();
    let cm = cm.read();
    let meta = cm.association_mappings.get("manyToMany").unwrap();

    assert_eq!(TARGET_ENTITY, meta.target_entity);
    assert_eq!(
        vec!["resolvetargetentity_id".to_owned(), "target_id".to_owned()],
        meta.join_table_columns
    );
}

#[test]
fn testDoesResolveTargetEntitiesInDQLAlsoWithInterfaces() {
    use php2rs_doctrine_orm::cache::pool::ArrayAdapter;

    // OrmTestCase shares a metadata cache between tests. Its earlier
    // listener test populates both interface mappings before this one;
    // upstream depends on that order: alone, the SQL walker loads the
    // metadata of the unresolved `Target` interface for the one-to-one
    // meta column and fails, in PHP as here.
    let cache = Arc::new(ArrayAdapter::new());
    let warm = orm::entity_manager_with(orm::connection(), |config| {
        config.set_metadata_cache(cache.clone());
    });
    let warm_listener = Arc::new(ResolveTargetEntityListener::new());
    warm_listener.add_resolve_target_entity(RESOLVE_TARGET, RESOLVE_TARGET_ENTITY, PhpArray::new());
    warm_listener.add_resolve_target_entity(TARGET, TARGET_ENTITY, PhpArray::new());
    warm_listener.subscribe(&warm).unwrap();
    warm.get_metadata_factory()
        .get_metadata_for(RESOLVE_TARGET_ENTITY)
        .unwrap();

    let em = orm::entity_manager_with(orm::connection(), |config| {
        config.set_metadata_cache(cache.clone());
    });
    let listener = Arc::new(ResolveTargetEntityListener::new());
    listener.add_resolve_target_entity(RESOLVE_TARGET, RESOLVE_TARGET_ENTITY, PhpArray::new());
    listener.subscribe(&em).unwrap();

    let sql = em
        .create_query("SELECT f FROM Doctrine\\Tests\\ORM\\Tools\\ResolveTarget f")
        .get_single_sql()
        .unwrap();
    // assertStringMatchesFormat('SELECT%AFROM ResolveTargetEntity%A')
    let format = php_regex::Pcre::new(br"/^SELECT.+FROM ResolveTargetEntity.+$/s").unwrap();
    assert!(format.is_match(sql.as_bytes()).unwrap(), "{sql}");
}

#[test]
fn metadata_cache_reuses_and_clears_resolved_mappings() {
    use php2rs_doctrine_orm::cache::pool::{ArrayAdapter, CacheItemPool};
    models::register();
    let cache = Arc::new(ArrayAdapter::new());
    let first = orm::entity_manager_with(orm::connection(), |config| {
        config.set_metadata_cache(cache.clone());
    });
    let listener = Arc::new(ResolveTargetEntityListener::new());
    listener.add_resolve_target_entity(TARGET, TARGET_ENTITY, PhpArray::new());
    listener.subscribe(&first).unwrap();
    assert_eq!(
        target_entity(&*first, RESOLVE_TARGET_ENTITY, "manyToMany"),
        TARGET_ENTITY
    );
    // Mutating a loaded instance must not change the cached copy.
    first
        .get_metadata_factory()
        .get_metadata_for(RESOLVE_TARGET_ENTITY)
        .unwrap()
        .write()
        .association_mappings
        .get_mut("manyToMany")
        .unwrap()
        .target_entity = "changed".into();
    let second = orm::entity_manager_with(orm::connection(), |config| {
        config.set_metadata_cache(cache.clone());
    });
    assert_eq!(
        target_entity(&*second, RESOLVE_TARGET_ENTITY, "manyToMany"),
        TARGET_ENTITY
    );
    assert!(cache.clear(""));
    let third = orm::entity_manager_with(orm::connection(), |config| {
        config.set_metadata_cache(cache.clone());
    });
    assert_eq!(
        target_entity(&*third, RESOLVE_TARGET_ENTITY, "manyToMany"),
        TARGET
    );
}
