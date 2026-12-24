//! Port of `PropertyHooksTest` and `RawValuePropertyAccessorTest`, on
//! `SQLite`. The hooks of `Models/PropertyHooks` are registered in
//! `model_methods.rs`.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/PropertyHooksTest.php
//! Upstream: doctrine/orm tests/Tests/ORM/Mapping/PropertyAccessors/RawValuePropertyAccessorTest.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use orm::{get, message, new_object, s, set};
use php2rs_compatibility_tools::value::{Object, Value, php_array};
use php2rs_doctrine_orm::mapping::property_accessors::{
    PropertyAccessor as _, RawValuePropertyAccessor,
};
use php2rs_doctrine_persistence::php_reflection::ReflectionProperty;

use crate::{model_methods, orm};

const USER: &str = "Doctrine\\Tests\\Models\\PropertyHooks\\User";
const MAPPING_VIRTUAL_PROPERTY: &str =
    "Doctrine\\Tests\\Models\\PropertyHooks\\MappingVirtualProperty";

fn new_user() -> Object {
    model_methods::register();
    new_object(USER)
}

#[tokio::test]
async fn testMapPropertyHooks() {
    let em = orm::set_up(&[USER]).await;
    let user = new_user();
    set(&user, "fullName", s("John Doe"));
    set(&user, "language", s("EN"));

    em.persist(&user).unwrap();
    em.flush().await.unwrap();
    em.clear().unwrap();

    let user = em.find(USER, get(&user, "id")).await.unwrap().unwrap();

    assert_eq!(s("John"), get(&user, "first"));
    assert_eq!(s("Doe"), get(&user, "last"));
    assert_eq!(s("John Doe"), get(&user, "fullName"));
    assert_eq!(
        s("EN"),
        get(&user, "language"),
        "The property hook uppercases the language."
    );

    let query = em.create_query(&format!("SELECT u.language FROM {USER} u WHERE u.id = :id"));
    query.set_parameter("id", get(&user, "id"), None);
    let language = query.get_single_scalar_result().await.unwrap();

    assert_eq!(
        s("en"),
        language,
        "Selecting a field from DQL does not go through the property hook, accessing raw data."
    );

    em.clear().unwrap();

    let repository = em.get_repository(USER).unwrap();
    let user = repository
        .find_one_by(&php_array!["language" => "EN"], None)
        .await
        .unwrap();
    assert!(user.is_none());

    let user = repository
        .find_one_by(&php_array!["language" => "en"], None)
        .await
        .unwrap();
    assert!(user.is_some());
}

#[tokio::test]
async fn testTriggerLazyLoadingWhenAccessingPropertyHooks() {
    let em = orm::set_up(&[USER]).await;
    let user = new_user();
    set(&user, "fullName", s("Ludwig von Beethoven"));
    set(&user, "language", s("DE"));

    em.persist(&user).unwrap();
    em.flush().await.unwrap();
    em.clear().unwrap();

    let id = get(&user, "id");
    let user = em.get_reference(USER, id.clone()).await.unwrap().unwrap();

    assert!(em.is_uninitialized_object(&Value::Object(user.clone())));

    assert_eq!(s("Ludwig"), get(&user, "first"));
    assert_eq!(s("von Beethoven"), get(&user, "last"));
    assert_eq!(s("Ludwig von Beethoven"), get(&user, "fullName"));
    assert_eq!(
        s("DE"),
        get(&user, "language"),
        "The property hook uppercases the language."
    );

    assert!(!em.is_uninitialized_object(&Value::Object(user)));

    em.clear().unwrap();

    let user = em.get_reference(USER, id).await.unwrap().unwrap();

    assert_eq!(s("Ludwig von Beethoven"), get(&user, "fullName"));
}

#[test]
fn testMappingVirtualPropertyIsNotSupported() {
    let em = orm::entity_manager(orm::connection(), None);
    let error = em.get_class_metadata(MAPPING_VIRTUAL_PROPERTY).unwrap_err();

    assert_eq!("Doctrine\\ORM\\Mapping\\MappingException", error.class);
    assert_eq!(
        "Mapping virtual property \"fullName\" on entity \"Doctrine\\Tests\\Models\\PropertyHooks\\MappingVirtualProperty\" is not allowed.",
        message(&error)
    );
}

fn accessor(property: &str) -> RawValuePropertyAccessor {
    RawValuePropertyAccessor::from_reflection_property(
        ReflectionProperty::new(USER, property).unwrap(),
    )
}

#[test]
fn testSetGetValue() {
    let object = new_user();
    let accessor_first = accessor("first");
    let accessor_last = accessor("last");

    accessor_first.set_value(&object, s("Benjamin")).unwrap();
    accessor_last.set_value(&object, s("Eberlei")).unwrap();

    assert_eq!(s("Benjamin Eberlei"), get(&object, "fullName"));
    assert_eq!(s("Benjamin"), accessor_first.get_value(&object).unwrap());
    assert_eq!(s("Eberlei"), accessor_last.get_value(&object).unwrap());

    accessor_first.set_value(&object, s("")).unwrap();
    accessor_last.set_value(&object, s("")).unwrap();

    // trim($object->fullName)
    assert_eq!(s(" "), get(&object, "fullName"));
}

#[test]
fn testSetGetValueWithLanguage() {
    let object = new_user();
    let accessor = accessor("language");

    accessor.set_value(&object, s("en")).unwrap();

    assert_eq!(s("EN"), get(&object, "language"));
    assert_eq!(s("en"), accessor.get_value(&object).unwrap());

    accessor.set_value(&object, s("EN")).unwrap();

    assert_eq!(s("EN"), get(&object, "language"));
    assert_eq!(s("EN"), accessor.get_value(&object).unwrap());
}
