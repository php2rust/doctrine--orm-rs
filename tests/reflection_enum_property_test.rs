//! The deprecated `ReflectionEnumProperty`, on the recorded test classes of
//! `EnumPropertyAccessorTest` (tests/common/models.rs). No upstream test
//! calls it; the expected values are read from the upstream source.
//!
//! Upstream: none (doctrine/orm src/Mapping/ReflectionEnumProperty.php)

#![allow(
    clippy::unwrap_used,
    reason = "test helpers; a panic is a test failure"
)]

use php2rs_compatibility_tools::value::object::EnumCase;
use php2rs_compatibility_tools::value::vectors::phpunit_equals;
use php2rs_compatibility_tools::value::{Object, Value, php_array};
use php2rs_doctrine_orm::mapping::ReflectionEnumProperty;
use php2rs_doctrine_orm::object::EntityObject;
use php2rs_doctrine_persistence::php_reflection::ReflectionProperty;

use crate::models;

const ENUM_CLASS: &str = "Doctrine\\Tests\\ORM\\Mapping\\PropertyAccessors\\EnumClass";
const ENUM_TYPE: &str = "Doctrine\\Tests\\ORM\\Mapping\\PropertyAccessors\\EnumType";

fn case(name: &str) -> Value {
    Value::Object(EnumCase::new(ENUM_TYPE, name, Some(Value::from(name.to_lowercase()))).object())
}

fn assert_equals(expected: &Value, actual: &Value) {
    assert!(
        phpunit_equals(expected, actual),
        "{expected:?} != {actual:?}"
    );
}

fn set_up(property: &str) -> (std::sync::Arc<EntityObject>, Object, ReflectionEnumProperty) {
    models::register();
    let object = EntityObject::instantiate(ENUM_CLASS).unwrap();
    let handle: Object = object.clone();
    let original = ReflectionProperty::new(ENUM_CLASS, property).unwrap();
    (
        object,
        handle,
        ReflectionEnumProperty::new(original, ENUM_TYPE),
    )
}

#[test]
fn reads_and_writes_backing_values() {
    let (object, handle, reflection) = set_up("enum");
    assert_eq!(reflection.class(), ENUM_CLASS);
    assert_eq!(reflection.get_name(), "enum");
    assert!(matches!(reflection.get_value(None).unwrap(), Value::Null));

    reflection
        .set_value(handle.as_ref(), Value::from("b"))
        .unwrap();
    assert_equals(&object.get("enum").unwrap(), &case("B"));
    assert_equals(
        &Value::from("b"),
        &reflection.get_value(Some(handle.as_ref())).unwrap(),
    );

    reflection.set_value(handle.as_ref(), case("C")).unwrap();
    assert_equals(&object.get("enum").unwrap(), &case("C"));

    reflection.set_value(handle.as_ref(), Value::Null).unwrap();
    assert!(matches!(
        reflection.get_value(Some(handle.as_ref())).unwrap(),
        Value::Null
    ));
}

#[test]
fn reads_and_writes_lists_of_backing_values() {
    let (object, handle, reflection) = set_up("enumList");
    reflection
        .set_value(
            handle.as_ref(),
            Value::Array(php_array!["a", case("B"), "c"]),
        )
        .unwrap();
    assert_equals(
        &object.get("enumList").unwrap(),
        &Value::Array(php_array![case("A"), case("B"), case("C")]),
    );
    assert_equals(
        &Value::Array(php_array!["a", "b", "c"]),
        &reflection.get_value(Some(handle.as_ref())).unwrap(),
    );
}

#[test]
fn an_unknown_case_is_a_mapping_exception() {
    let (_, handle, reflection) = set_up("enum");
    let e = reflection
        .set_value(handle.as_ref(), Value::from("x"))
        .unwrap_err();
    assert_eq!(e.class, "Doctrine\\ORM\\Mapping\\MappingException");
    assert_eq!(
        e.message.to_string_lossy(),
        format!(
            "Context: Trying to hydrate enum property \"{ENUM_CLASS}::$enum\"\nProblem: Case \"x\" is not listed in enum \"{ENUM_TYPE}\"\nSolution: Either add the case to the enum type or migrate the database column to use another case of the enum"
        )
    );
    assert_eq!(e.previous.unwrap().class, "ValueError");
}

#[test]
fn a_value_of_another_type_is_a_type_error() {
    let (_, handle, reflection) = set_up("enum");
    let e = reflection
        .set_value(handle.as_ref(), Value::Float(1.5))
        .unwrap_err();
    assert_eq!(e.class, "TypeError");
    assert_eq!(
        e.message.to_string_lossy(),
        "Doctrine\\ORM\\Mapping\\ReflectionEnumProperty::initializeEnumValue(): Argument #2 ($value) must be of type BackedEnum|string|int, float given"
    );
    // array_map() calls the closure in coercive mode: true is 1, which
    // from() of a string-backed enum refuses under strict_types.
    let e = reflection
        .set_value(handle.as_ref(), Value::Array(php_array![true]))
        .unwrap_err();
    assert_eq!(
        e.message.to_string_lossy(),
        format!("{ENUM_TYPE}::from(): Argument #1 ($value) must be of type string, int given")
    );
    let e = reflection
        .set_value(handle.as_ref(), Value::Array(php_array![php_array![]]))
        .unwrap_err();
    assert_eq!(
        e.message.to_string_lossy(),
        "Doctrine\\ORM\\Mapping\\ReflectionEnumProperty::{closure:Doctrine\\ORM\\Mapping\\ReflectionEnumProperty::setValue():58}(): Argument #1 ($item) must be of type BackedEnum|string|int, array given"
    );
}
