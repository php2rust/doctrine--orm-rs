//! `ArrayAccess` on an `ArrayCollection` object (`$collection[$key]`),
//! which symfony/form uses to merge submitted choices into the original
//! collection. The expected values were recorded from doctrine/collections
//! under PHP 8.4.27.
//!
//! Upstream: none (doctrine/collections src/ArrayCollection.php
//! offsetGet/offsetExists/offsetSet/offsetUnset)

use std::sync::Arc;

use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{Key, PhpArray, PhpObject, Thrown, Value};
use php2rs_doctrine_orm::collection_object::ArrayCollectionObject;

/// `new ArrayCollection(['a' => 1, 5 => 2])`.
fn collection() -> Arc<ArrayCollectionObject> {
    let mut elements = PhpArray::new();
    elements.insert(Key::from("a"), Value::Int(1));
    elements.insert(Key::Int(5), Value::Int(2));
    ArrayCollectionObject::new(elements)
}

/// The values of the `TypeError` cases: an object, `true`, `null` and a
/// float, with the type PHP's message names.
fn bad_keys() -> [(Value, &'static str); 4] {
    [
        (StdClass::object(PhpArray::new()), "stdClass"),
        (Value::Bool(true), "true"),
        (Value::Null, "null"),
        (Value::Float(1.5), "float"),
    ]
}

/// The `TypeError` of the `string|int $key` argument, without its
/// `, called in <file> on line <n>` part.
#[track_caller]
fn assert_type_error(method: &str, given: &str, error: &Thrown) {
    assert_eq!("TypeError", error.class);
    assert_eq!(
        format!(
            "Doctrine\\Common\\Collections\\ArrayCollection::{method}(): Argument #1 ($key) must be of type string|int, {given} given"
        ),
        String::from_utf8_lossy(error.message.as_bytes())
    );
}

#[test]
fn writes_appends_and_unsets() {
    let collection = collection();
    collection.offset_set(None, Value::Int(3)).unwrap().unwrap();
    collection
        .offset_set(Some(&Value::from("b")), Value::Int(4))
        .unwrap()
        .unwrap();
    collection
        .offset_set(Some(&Value::from("7")), Value::Int(8))
        .unwrap()
        .unwrap();
    collection.offset_unset(&Value::from("a")).unwrap().unwrap();
    // `$c[null] = 1` appends, as `add()`.
    collection
        .offset_set(Some(&Value::Null), Value::Int(1))
        .unwrap()
        .unwrap();

    let mut expected = PhpArray::new();
    expected.insert(Key::Int(5), Value::Int(2));
    expected.insert(Key::Int(6), Value::Int(3));
    expected.insert(Key::from("b"), Value::Int(4));
    expected.insert(Key::Int(7), Value::Int(8));
    expected.insert(Key::Int(8), Value::Int(1));
    let actual = collection.lock().to_array();
    assert!(
        Value::from(actual.clone()).identical(&Value::from(expected)),
        "{actual:?}"
    );
}

#[test]
fn offset_exists() {
    let collection = collection();
    assert_eq!(
        [true, false],
        ["a", "zz"].map(|key| collection
            .offset_exists(&Value::from(key))
            .unwrap()
            .unwrap())
    );
}

#[test]
fn offset_get() {
    let collection = collection();
    let actual = [Value::Int(5), Value::from("5"), Value::from("zz")]
        .map(|key| collection.offset_get(&key).unwrap().unwrap());
    let expected = [Value::Int(2), Value::Int(2), Value::Null];
    assert!(
        expected.iter().zip(&actual).all(|(e, a)| e.identical(a)),
        "{actual:?}"
    );
}

#[test]
fn offset_get_refuses_keys_that_are_not_string_or_int() {
    let collection = collection();
    for (key, given) in bad_keys() {
        assert_type_error(
            "get",
            given,
            &collection.offset_get(&key).unwrap().unwrap_err(),
        );
    }
}

#[test]
fn offset_exists_refuses_keys_that_are_not_string_or_int() {
    let collection = collection();
    for (key, given) in bad_keys() {
        assert_type_error(
            "containsKey",
            given,
            &collection.offset_exists(&key).unwrap().unwrap_err(),
        );
    }
}

#[test]
fn offset_set_refuses_keys_that_are_not_string_int_or_null() {
    let collection = collection();
    for (key, given) in bad_keys().into_iter().filter(|(key, _)| !key.is_null()) {
        assert_type_error(
            "set",
            given,
            &collection
                .offset_set(Some(&key), Value::Int(1))
                .unwrap()
                .unwrap_err(),
        );
    }
}

#[test]
fn offset_unset_refuses_keys_that_are_not_string_or_int() {
    let collection = collection();
    for (key, given) in bad_keys() {
        assert_type_error(
            "remove",
            given,
            &collection.offset_unset(&key).unwrap().unwrap_err(),
        );
    }
}
