//! What an `EntityObject` tells PHP functions about its methods:
//! `get_class_methods()` and `json_encode()` over a `JsonSerializable`
//! entity.
//!
//! Upstream: none

use std::sync::Arc;

use php2rs_compatibility_tools::value::json::encode;
use php2rs_compatibility_tools::value::{Object, PhpArray, PhpObject, Thrown, Value};
use php2rs_doctrine_orm::object::{Call, EntityObject, invoke, method, register_method};
use php2rs_doctrine_persistence::php_reflection::{
    ClassInfo, MethodInfo, PropertyInfo, Visibility, register_class,
};

fn returns(value: &'static str) -> php2rs_doctrine_orm::object::MethodBody {
    method(move |_, _| Ok(Value::from(value)))
}

fn new_entity(class: &str) -> Arc<EntityObject> {
    EntityObject::instantiate(class).unwrap()
}

#[test]
fn methods_lists_the_public_methods_with_those_of_the_parents() {
    register_class(
        ClassInfo::class("EntityMethodsParent")
            .method(MethodInfo::new("getId"))
            .method(MethodInfo::new("getName")),
    );
    register_class(
        ClassInfo::class("EntityMethodsChild")
            .extends("EntityMethodsParent")
            .method(MethodInfo::new("getName"))
            .method(MethodInfo::new("secret").visibility(Visibility::Private)),
    );
    register_method("EntityMethodsParent", "getId", returns("id"));
    register_method("EntityMethodsParent", "getName", returns("parent"));
    register_method("EntityMethodsChild", "getName", returns("child"));
    register_method("EntityMethodsChild", "secret", returns("secret"));

    let entity = new_entity("EntityMethodsChild");

    assert_eq!(entity.methods(), ["getName", "getId"]);
}

#[test]
fn json_encode_calls_json_serialize() {
    register_class(ClassInfo::class("EntityJsonParent").implements("JsonSerializable"));
    register_class(ClassInfo::class("EntityJsonChild").extends("EntityJsonParent"));
    register_method(
        "EntityJsonParent",
        "jsonSerialize",
        method(|_, _| {
            let mut data = PhpArray::new();
            data.insert("name", Value::from("Ada"));
            Ok(Value::Array(data))
        }),
    );

    let entity = Value::Object(new_entity("EntityJsonChild"));

    let encoded = encode(&entity, 0, 512).unwrap();
    assert_eq!(encoded.json.as_deref(), Some("{\"name\":\"Ada\"}"));
}

#[test]
fn json_serialize_passes_what_the_method_throws() {
    register_class(ClassInfo::class("EntityJsonThrows").implements("JsonSerializable"));
    register_method(
        "EntityJsonThrows",
        "jsonSerialize",
        method(|_, _| Err(Thrown::new("LogicException", "no", 0))),
    );

    let thrown = new_entity("EntityJsonThrows")
        .json_serialize()
        .unwrap()
        .unwrap_err();

    assert_eq!(thrown.class, "LogicException");
}

#[test]
fn a_class_that_is_not_json_serializable_has_no_json_value() {
    register_class(ClassInfo::class("EntityJsonPlain"));
    register_method("EntityJsonPlain", "jsonSerialize", returns("unused"));

    assert!(new_entity("EntityJsonPlain").json_serialize().is_none());
}

#[test]
fn only_public_properties_are_read_from_outside() {
    register_class(
        ClassInfo::class("EntityProperties")
            .property(PropertyInfo::new("name").default_value(Value::from("public")))
            .property(
                PropertyInfo::new("secret")
                    .private()
                    .default_value(Value::from("private")),
            ),
    );

    let entity = new_entity("EntityProperties");

    assert_eq!(
        entity.try_property(b"name").unwrap(),
        Some(Value::from("public"))
    );
    assert_eq!(entity.try_property(b"secret").unwrap(), None);
}

#[test]
fn a_lazy_ghost_loads_as_a_php_object() {
    register_class(ClassInfo::class("EntityLazy").property(PropertyInfo::new("name")));
    let entity = EntityObject::new_lazy_ghost("EntityLazy", |object| {
        let entity = object.downcast_ref::<EntityObject>().unwrap();
        assert!(entity.set("name", Value::from("loaded")));
        Ok(())
    })
    .unwrap();

    entity.initialize_lazy().unwrap();

    let entity = entity.downcast_ref::<EntityObject>().unwrap();
    assert!(!entity.is_uninitialized_lazy_object());
    assert_eq!(entity.get("name"), Some(Value::from("loaded")));
}

#[test]
fn call_gets_the_methods_that_the_class_does_not_have() {
    register_class(ClassInfo::class("EntityMagicParent"));
    register_class(ClassInfo::class("EntityMagicChild").extends("EntityMagicParent"));
    register_method(
        "EntityMagicParent",
        "__call",
        method(|_, call| Ok(Value::Array(PhpArray::list(call.arguments.iter().cloned())))),
    );
    register_method("EntityMagicChild", "getName", returns("name"));

    let entity: Object = new_entity("EntityMagicChild");
    let title = || Call::with(&[Value::Int(1)]);

    let magic = PhpArray::list([
        Value::from("getTitle"),
        Value::Array(PhpArray::list([Value::Int(1)])),
    ]);
    assert_eq!(
        invoke(&entity, "getTitle", title()).unwrap(),
        Value::Array(magic.clone())
    );
    assert_eq!(
        entity.call_method("getTitle", title().arguments),
        Some(Ok(Value::Array(magic)))
    );
    assert_eq!(
        invoke(&entity, "getName", Call::default()).unwrap(),
        Value::from("name")
    );
}
