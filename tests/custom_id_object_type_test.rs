//! Port of tests/Tests/ORM/Functional/CustomIdObjectTypeTest.php, on
//! `SQLite` with the recorded models of the `custom_id_object_type` model
//! set. `Doctrine\Tests\DbalTypes\CustomIdObject` (a `Stringable` with a
//! public `$id`) and `CustomIdObjectType` are Rust types of this file.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/CustomIdObjectTypeTest.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;

use orm::{get, list, new_object, same_value, set, set_obj};
use php2rs_compatibility_tools::value::{Object, PhpArray, Value};
use php2rs_doctrine_orm::collection_object::{self, ArrayCollectionObject};
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;

use crate::custom_types::{self, custom_id_object};
use crate::orm;

const PARENT: &str = "Doctrine\\Tests\\Models\\CustomType\\CustomIdObjectTypeParent";
const CHILD: &str = "Doctrine\\Tests\\Models\\CustomType\\CustomIdObjectTypeChild";

async fn set_up() -> Arc<dyn EntityManagerInterface> {
    custom_types::register_custom_id_object_type();

    orm::set_up(&[PARENT, CHILD]).await
}

/// `new CustomIdObjectTypeParent($id)`.
fn parent(id: &str) -> Object {
    let parent = new_object(PARENT);
    set(&parent, "id", Value::Object(custom_id_object(id)));
    set(
        &parent,
        "children",
        ArrayCollectionObject::value(PhpArray::new()),
    );
    parent
}

/// `new CustomIdObjectTypeChild($id, $parent)`.
fn child(id: &str, parent: &Object) -> Object {
    let child = new_object(CHILD);
    set(&child, "id", Value::Object(custom_id_object(id)));
    set_obj(&child, "parent", parent);
    child
}

#[tokio::test]
async fn testFindByCustomIdObject() {
    let em = set_up().await;
    let parent = parent("foo");

    em.persist(&parent).unwrap();
    em.flush().await.unwrap();

    let result = em.find(PARENT, get(&parent, "id")).await.unwrap();

    assert!(result.is_some_and(|result| Arc::ptr_eq(&result, &parent)));
}

/// DDC-3622, 1336
#[tokio::test]
async fn testFetchJoinCustomIdObject() {
    let em = set_up().await;
    let parent = parent("foo");

    collection_object::add(
        &get(&parent, "children"),
        Value::Object(child("bar", &parent)),
    )
    .unwrap();

    em.persist(&parent).unwrap();
    em.flush().await.unwrap();

    let result = em
        .create_query(&format!(
            "SELECT parent, children FROM {PARENT} parent LEFT JOIN parent.children children"
        ))
        .get_object_result()
        .await
        .unwrap();

    let result = list(&result);
    assert_eq!(result.len(), 1);
    assert!(same_value(&result[0], &parent));
}

/// DDC-3622, 1336
#[tokio::test]
async fn testFetchJoinWhereCustomIdObject() {
    let em = set_up().await;
    let parent = parent("foo");

    let child = child("bar", &parent);
    collection_object::add(&get(&parent, "children"), Value::Object(child.clone())).unwrap();

    em.persist(&parent).unwrap();
    em.flush().await.unwrap();

    // note: hydration is willingly broken in this example:
    let query = em.create_query(&format!(
        "SELECT parent, children FROM {PARENT} parent LEFT JOIN parent.children children WHERE children.id = ?1"
    ));
    // `$parent->children->first()->id`.
    query.set_parameter(1, get(&child, "id"), None);
    let result = query.get_object_result().await.unwrap();

    let result = list(&result);
    assert_eq!(result.len(), 1);
    assert!(same_value(&result[0], &parent));
}
