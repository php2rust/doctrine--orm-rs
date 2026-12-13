//! `EntityObject` as a PHP object: `$entity->$name = $value` through
//! php-value's reflection engine, which falls back to
//! `PhpObject::set_property` for an object without a class description
//! (symfony/property-access writes a public property so).
//!
//! Upstream: none

#![allow(
    clippy::unwrap_used,
    reason = "test helpers; a panic is a test failure"
)]

use php_value::reflection::engine;
use php_value::{Object, Value};
use php2rust_doctrine_orm::object::EntityObject;

use crate::models;

const OBJECT_CLASS: &str = "Doctrine\\Tests\\ORM\\Mapping\\PropertyAccessors\\ObjectClass";

fn write(property: &str) {
    models::register();
    let object = EntityObject::instantiate(OBJECT_CLASS).unwrap();
    let handle: Object = object.clone();
    engine::write_property(&handle, property, Value::from("value")).unwrap();
    assert_eq!(Some(Value::from("value")), object.get(property));
}

#[test]
fn public_property_is_written() {
    write("property");
}

#[test]
fn private_property_is_written() {
    // the engine leaves visibility to the caller here (no class description)
    write("property2");
}

#[test]
fn undeclared_property_is_a_dynamic_property() {
    models::register();
    let handle: Object = EntityObject::instantiate(OBJECT_CLASS).unwrap();
    let error = engine::write_property(&handle, "undeclared", Value::from("value")).unwrap_err();
    assert_eq!(
        "Cannot create dynamic property Doctrine\\Tests\\ORM\\Mapping\\PropertyAccessors\\ObjectClass::$undeclared",
        error.message.to_string()
    );
}
