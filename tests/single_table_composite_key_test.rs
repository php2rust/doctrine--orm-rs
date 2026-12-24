//! SingleTableCompositeKeyTest.php at doctrine/orm 00c2fd70da291cca1ec75f4dae5344fe3df588fa.
//! The `compositekeyinheritance` model set. `assertEquals($a, $b)` on
//! two entities compares their class and every property.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/SingleTableCompositeKeyTest.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;

use orm::*;
use php2rs_compatibility_tools::value::{Object, PhpArray, Value};
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;

use crate::orm;

const NS: &str = "Doctrine\\Tests\\Models\\CompositeKeyInheritance\\";
const MODELS: [&str; 4] = [
    "Doctrine\\Tests\\Models\\CompositeKeyInheritance\\JoinedRootClass",
    "Doctrine\\Tests\\Models\\CompositeKeyInheritance\\JoinedChildClass",
    "Doctrine\\Tests\\Models\\CompositeKeyInheritance\\SingleRootClass",
    "Doctrine\\Tests\\Models\\CompositeKeyInheritance\\SingleChildClass",
];

async fn set_up() -> Arc<dyn EntityManagerInterface> {
    orm::set_up(&MODELS).await
}

/// `assertEquals($expected, $actual)` of two entities: same class and every
/// property loosely equal.
fn assert_entity_equals(expected: &Object, actual: &Object) {
    assert_loose_eq(
        &Value::Object(expected.clone()),
        &Value::Object(actual.clone()),
    );
}

async fn find_entity(em: &dyn EntityManagerInterface) -> Object {
    let mut id = PhpArray::new();
    id.insert("keyPart1", s("part-1"));
    id.insert("keyPart2", s("part-2"));
    em.find(&format!("{NS}SingleRootClass"), Value::Array(id))
        .await
        .unwrap()
        .unwrap()
}

#[tokio::test]
async fn testInsertWithCompositeKey() {
    let em = set_up().await;
    let child_entity = new_object(&format!("{NS}SingleChildClass"));
    em.persist(&child_entity).unwrap();
    em.flush().await.unwrap();

    em.clear().unwrap();

    let entity = find_entity(&*em).await;
    assert_entity_equals(&child_entity, &entity);
}

#[tokio::test]
async fn testUpdateWithCompositeKey() {
    let em = set_up().await;
    let child_entity = new_object(&format!("{NS}SingleChildClass"));
    em.persist(&child_entity).unwrap();
    em.flush().await.unwrap();

    em.clear().unwrap();

    let entity = find_entity(&*em).await;
    set(&entity, "extension", s("ext-new"));
    em.persist(&entity).unwrap();
    em.flush().await.unwrap();

    em.clear().unwrap();

    let persisted_entity = find_entity(&*em).await;
    assert_entity_equals(&entity, &persisted_entity);
}
