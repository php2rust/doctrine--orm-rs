//! Ticket/DDC2074Test.php at doctrine/orm 00c2fd70da291cca1ec75f4dae5344fe3df588fa,
//! on `SQLite` (the ecommerce models).
//! `clone` is `object::clone_object()`: it copies the properties and runs
//! `ECommerceProduct::__clone()` (`common/model_methods.rs`).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/DDC2074Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;

use orm::*;
use php2rs_compatibility_tools::value::{Object, PhpArray, Value};
use php2rs_doctrine_collections::ArrayCollection;
use php2rs_doctrine_orm::collection_object as coll;
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::object::clone_object;
use php2rs_doctrine_orm::persistent_collection::PersistentCollection;

use crate::orm;

/// `new ECommerceProduct()`.
fn product() -> Object {
    let product = ecommerce_product("");
    set(&product, "name", Value::Null);
    product
}

/// `clone $product`.
fn clone_product(product: &Object) -> Object {
    clone_object(product).unwrap()
}

#[tokio::test]
async fn testShouldNotScheduleDeletionOnClonedInstances() {
    let em: Arc<dyn EntityManagerInterface> = orm::set_up(&ECOMMERCE_MODELS).await;
    let class = em.get_class_metadata(ECOMMERCE_PRODUCT).unwrap();
    let product = product();
    let category = ecommerce_category("");
    set(&category, "name", Value::Null);
    let collection = PersistentCollection::new(
        Some(&em),
        Some(class.clone()),
        ArrayCollection::new(PhpArray::list([Value::Object(category)])),
    );
    let assoc = class
        .read()
        .association_mappings
        .get("categories")
        .unwrap()
        .clone();
    collection.set_owner(&product, &assoc);
    let uow = em.get_unit_of_work();

    let cloned_collection = clone_object(&obj(&collection.value())).unwrap();
    coll::clear(&Value::Object(cloned_collection))
        .await
        .unwrap();

    assert_eq!(0, uow.get_scheduled_collection_deletions().len());
}

#[tokio::test]
async fn testSavingClonedPersistentCollection() {
    let em = orm::set_up(&ECOMMERCE_MODELS).await;

    let product = product();
    let category = ecommerce_category("foo");

    add_category(&product, &category).await;

    em.persist(&product).unwrap();
    em.persist(&category).unwrap();
    em.flush().await.unwrap();

    let new_product = clone_product(&product);

    em.persist(&new_product).unwrap();
    em.flush().await.unwrap();
    em.clear().unwrap();

    let product1 = em
        .find(ECOMMERCE_PRODUCT, get(&product, "id"))
        .await
        .unwrap()
        .unwrap();
    let product2 = em
        .find(ECOMMERCE_PRODUCT, get(&new_product, "id"))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(1, count_of(&product1, "categories").await);
    assert_eq!(1, count_of(&product2, "categories").await);

    let category1 = coll::get(&get(&product1, "categories"), 0).await.unwrap();
    let category2 = coll::get(&get(&product2, "categories"), 0).await.unwrap();
    assert!(same_value(&category1, &obj(&category2)));
}
