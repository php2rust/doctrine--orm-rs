//! Port of `TypedNoDefaultPropertyAccessorTest`, on the recorded test
//! classes (tests/common/models.rs).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Mapping/PropertyAccessors/TypedNoDefaultPropertyAccessorTest.php

#![allow(
    clippy::unwrap_used,
    reason = "test helpers; a panic is a test failure"
)]
#![allow(non_snake_case)]

use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::mapping::property_accessors::create_property_accessor;
use php2rs_doctrine_orm::object::EntityObject;

use crate::models;

const TYPED_CLASS: &str = "Doctrine\\Tests\\ORM\\Mapping\\PropertyAccessors\\TypedClass";

#[test]
fn testSetValueWithoutDefault() {
    models::register();
    let accessor = create_property_accessor(TYPED_CLASS, "property").unwrap();
    assert_eq!(
        "Doctrine\\ORM\\Mapping\\PropertyAccessors\\TypedNoDefaultPropertyAccessor",
        accessor.class_name()
    );
    let object: Object = EntityObject::instantiate(TYPED_CLASS).unwrap();
    accessor.set_value(&object, Value::Int(42)).unwrap();
    assert_eq!(Value::Int(42), accessor.get_value(&object).unwrap());
}

#[test]
fn testSetNullWithoutDefault() {
    models::register();
    let accessor = create_property_accessor(TYPED_CLASS, "property").unwrap();
    let object: Object = EntityObject::instantiate(TYPED_CLASS).unwrap();
    accessor.set_value(&object, Value::Null).unwrap();
    assert_eq!(Value::Null, accessor.get_value(&object).unwrap());
    accessor.set_value(&object, Value::Int(42)).unwrap();
    assert_eq!(Value::Int(42), accessor.get_value(&object).unwrap());
    accessor.set_value(&object, Value::Null).unwrap();
    assert_eq!(Value::Null, accessor.get_value(&object).unwrap());
}

/// Not in the upstream test: PHP 8.4.27 runs the initializer of a lazy
/// ghost in `getValue()` and in `setValue(null)`, and not for a property
/// that has a value.
#[test]
fn lazy_ghost_is_initialized() {
    models::register();
    let accessor = create_property_accessor(TYPED_CLASS, "property").unwrap();
    let ghost = || {
        EntityObject::new_lazy_ghost(TYPED_CLASS, |object| {
            let entity = object.downcast_ref::<EntityObject>().unwrap();
            entity.set("property", Value::Int(7));
            Ok(())
        })
        .unwrap()
    };
    let is_lazy = |object: &Object| {
        let entity = object.downcast_ref::<EntityObject>().unwrap();
        entity.is_uninitialized_lazy_object()
    };

    let object = ghost();
    assert_eq!(Value::Int(7), accessor.get_value(&object).unwrap());
    assert!(!is_lazy(&object));

    let object = ghost();
    accessor.set_value(&object, Value::Null).unwrap();
    assert!(!is_lazy(&object));
    assert_eq!(Value::Null, accessor.get_value(&object).unwrap());

    let object = ghost();
    accessor.set_value(&object, Value::Int(5)).unwrap();
    // The class has no other lazy property, so the object is complete.
    assert!(!is_lazy(&object));
    assert_eq!(Value::Int(5), accessor.get_value(&object).unwrap());

    let failing: Object = EntityObject::new_lazy_ghost(TYPED_CLASS, |_| {
        Err(Thrown::new("RuntimeException", "x", 0))
    })
    .unwrap();
    assert_eq!(
        "RuntimeException",
        accessor.get_value(&failing).unwrap_err().class
    );
    assert!(is_lazy(&failing));
}
