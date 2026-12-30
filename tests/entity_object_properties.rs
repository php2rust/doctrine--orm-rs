//! `EntityObject` answers for one property as it does with the array of all
//! of its properties.
//!
//! Upstream: none

#![allow(
    clippy::unwrap_used,
    reason = "test helpers; a panic is a test failure"
)]

use php2rs_compatibility_tools::value::{Key, Object, Value};
use php2rs_doctrine_orm::object::{EntityObject, clone_object};
use php2rs_doctrine_persistence::php_reflection::{
    ClassInfo, PropertyInfo, Visibility, register_class,
};

const CLASS: &str = "App\\Entity\\OnePropertyAtATime";

fn check(object: &Object) {
    let all = object.properties();
    for name in ["title", "secret", "typed", "Title", "none", ""] {
        let key = Key::from(name);
        let name = name.as_bytes();
        assert_eq!(object.property(name), all.get(&key).cloned());
        assert_eq!(object.has_property(name), all.contains_key(&key));
    }
    assert!(!object.has_property(b"\xff"));
}

#[test]
fn one_property_is_the_same_as_in_all_properties() {
    let properties = [
        PropertyInfo::typed("title", "string", true).default_value(Value::Null),
        PropertyInfo::typed("secret", "int", false)
            .visibility(Visibility::Private)
            .default_value(Value::Int(1)),
        PropertyInfo::typed("typed", "int", false),
    ];
    register_class(
        properties
            .into_iter()
            .fold(ClassInfo::class(CLASS), ClassInfo::property),
    );
    let object: Object = EntityObject::object(CLASS).unwrap();
    check(&object);
    assert!(object.has_property(b"title") && !object.has_property(b"typed"));
    // From outside the class, only the public properties.
    assert_eq!(object.try_property(b"secret").unwrap(), None);
    assert_eq!(object.try_property(b"title").unwrap(), Some(Value::Null));

    // A copy and a second object have values of their own.
    let entity = object.downcast_ref::<EntityObject>().unwrap();
    assert!(entity.assign("title", Value::from("a")).unwrap());
    let copy = clone_object(&object).unwrap();
    assert!(entity.assign("title", Value::from("b")).unwrap());
    assert!(entity.assign("typed", Value::Int(2)).unwrap());
    check(&object);
    check(&copy);
    assert_eq!(copy.property(b"title"), Some(Value::from("a")));
    assert_eq!(copy.property(b"typed"), None);
    let second: Object = EntityObject::object(CLASS).unwrap();
    assert_eq!(second.property(b"title"), Some(Value::Null));
}
