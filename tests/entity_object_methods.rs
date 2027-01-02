//! What an `EntityObject` tells PHP functions about its methods:
//! `get_class_methods()` and `json_encode()` over a `JsonSerializable`
//! entity.
//!
//! Upstream: none

use std::sync::{Arc, Mutex};

use php2rs_compatibility_tools::value::constants::Registry;
use php2rs_compatibility_tools::value::json::encode;
use php2rs_compatibility_tools::value::serialize::{
    Classes, Unserializer, refusal, serialize, unserialize,
};
use php2rs_compatibility_tools::value::{Object, PhpArray, PhpObject, Thrown, Value};
use php2rs_doctrine_orm::mapping::property_accessors::create_property_accessor;
use php2rs_doctrine_orm::object::{
    Call, EntityObject, PropertyHooks, allow_unserialize, declare_unserialize, invoke, method,
    register_method, register_property_hooks,
};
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

/// PHP 8.4: `class Parent { private $own = 'a'; public $name = 'Ada';
/// protected $kept = 'c'; } class Child extends Parent { private $password =
/// 'e'; public $age = 36; }`.
#[test]
fn json_encode_writes_only_the_public_properties() {
    let property =
        |name: &str, value: &str| PropertyInfo::new(name).default_value(Value::from(value));
    register_class(
        ClassInfo::class("EntityJsonSecretParent")
            .property(property("own", "a").private())
            .property(property("name", "Ada"))
            .property(property("kept", "c").protected()),
    );
    register_class(
        ClassInfo::class("EntityJsonSecretChild")
            .extends("EntityJsonSecretParent")
            .property(property("password", "e").private())
            .property(PropertyInfo::new("age").default_value(Value::Int(36))),
    );

    let entity = Value::Object(new_entity("EntityJsonSecretChild"));

    let encoded = encode(&entity, 0, 512).unwrap();
    assert_eq!(encoded.json.as_deref(), Some(r#"{"name":"Ada","age":36}"#));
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

/// PHP 8.5.14's results of `RawValuePropertyAccessor` with a lazy ghost of
/// `class { public $id; public $name = 'default'; }`: a value of the class
/// is not there before the object is loaded, but the initializer sees it.
#[test]
fn a_lazy_ghost_has_no_default_values_before_it_is_loaded() {
    const CLASS: &str = "EntityLazyDefault";
    register_class(
        ClassInfo::class(CLASS)
            .property(PropertyInfo::new("id"))
            .property(PropertyInfo::new("name").default_value(Value::from("default"))),
    );
    let id = create_property_accessor(CLASS, "id").unwrap();
    let name = create_property_accessor(CLASS, "name").unwrap();
    let values = {
        let (id, name) = (Arc::clone(&id), Arc::clone(&name));
        move |object: &Object| [&id, &name].map(|one| one.get_value(object).unwrap())
    };
    let seen = Arc::new(Mutex::new(None));
    let entity = EntityObject::new_lazy_ghost(CLASS, {
        let (seen, values) = (Arc::clone(&seen), values.clone());
        move |object| {
            *seen.lock().unwrap() = Some(values(object));
            name.set_value(object, Value::from("loaded"))
        }
    })
    .unwrap();
    id.set_value(&entity, Value::Int(7)).unwrap();
    let before = values(&entity);

    entity.initialize_lazy().unwrap();

    let seen = seen.lock().unwrap().take();
    assert_eq!(
        (before, seen, values(&entity)),
        (
            [Value::Int(7), Value::Null],
            Some([Value::Int(7), Value::from("default")]),
            [Value::Int(7), Value::from("loaded")],
        )
    );
}

/// PHP 8.4.27's results of `ReflectionClass::resetAsLazyGhost()`.
#[test]
fn an_object_becomes_a_lazy_ghost_again() {
    register_class(
        ClassInfo::class("EntityReset")
            .property(PropertyInfo::new("id").default_value(Value::Int(5)))
            .property(PropertyInfo::new("name").default_value(Value::from("default"))),
    );
    let entity = new_entity("EntityReset");
    entity.set("id", Value::Int(7));
    entity.set("name", Value::from("changed"));

    entity
        .reset_as_lazy_ghost(|_| Err(Thrown::new("Exception", "no", 0)))
        .unwrap();
    assert!(entity.is_uninitialized_lazy_object());
    assert_eq!(entity.get("id"), None);
    let error = entity.reset_as_lazy_ghost(|_| Ok(())).unwrap_err();
    assert_eq!(error.class, "ReflectionException");
    assert_eq!(error.message.to_string_lossy(), "Object is already lazy");
    assert!(entity.read("id").is_err());
    assert!(entity.is_uninitialized_lazy_object());
    assert_eq!(entity.get("id"), None);

    let entity = new_entity("EntityReset");
    entity.set("name", Value::from("changed"));
    entity
        .reset_as_lazy_ghost(|object| {
            let entity = object.downcast_ref::<EntityObject>().unwrap();
            let error = entity.reset_as_lazy_ghost(|_| Ok(())).unwrap_err();
            assert_eq!(error.class, "Error");
            assert_eq!(
                error.message.to_string_lossy(),
                "Can not reset an object while it is being initialized"
            );
            entity.set("id", Value::Int(1));
            Ok(())
        })
        .unwrap();
    assert_eq!(entity.read("id").unwrap(), Some(Value::Int(1)));
    assert_eq!(entity.get("name"), Some(Value::from("default")));
    assert!(!entity.is_uninitialized_lazy_object());
}

/// PHP 8.4.27: a `final` class keeps its initialized `readonly` properties.
#[test]
fn a_final_class_keeps_its_readonly_properties_when_it_becomes_lazy() {
    for (class, info) in [
        ("EntityResetOpen", ClassInfo::class("EntityResetOpen")),
        (
            "EntityResetFinal",
            ClassInfo::class("EntityResetFinal").final_class(),
        ),
    ] {
        register_class(
            info.property(PropertyInfo::new("id").readonly())
                .property(PropertyInfo::new("name")),
        );
        let entity = new_entity(class);
        entity.set("id", Value::Int(2));

        entity.reset_as_lazy_ghost(|_| Ok(())).unwrap();

        let is_final = class == "EntityResetFinal";
        assert!(entity.is_uninitialized_lazy_object());
        assert_eq!(entity.get("id").is_some(), is_final);
        if is_final {
            assert_eq!(entity.read("id").unwrap(), Some(Value::Int(2)));
            assert!(entity.is_uninitialized_lazy_object());
        }
    }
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

#[test]
fn hooks_registered_after_an_instance_are_in_the_next_one() {
    register_class(ClassInfo::class("EntityLateHook").property(PropertyInfo::new("name")));
    new_entity("EntityLateHook");
    register_property_hooks(
        "EntityLateHook",
        "name",
        PropertyHooks::default().get(|_| Ok(Value::from("hooked"))),
    );

    let entity = new_entity("EntityLateHook");

    assert_eq!(entity.read("name").unwrap(), Some(Value::from("hooked")));
}

#[test]
fn a_parent_declared_after_an_instance_adds_its_properties() {
    register_class(ClassInfo::class("EntityLateChild").extends("EntityLateParent"));
    let before = new_entity("EntityLateChild");
    register_class(ClassInfo::class("EntityLateParent").property(PropertyInfo::new("name")));

    let after = new_entity("EntityLateChild");

    assert_eq!(
        (before.get("name"), after.get("name")),
        (None, Some(Value::Null))
    );
}

/// Declares a class with an `\Iterator` over `a` and `b`.
fn declare_iterator(class: &str) {
    register_class(
        ClassInfo::class(class)
            .implements("Iterator")
            .implements("Countable")
            .property(PropertyInfo::new("position").default_value(Value::Int(0))),
    );
    let position = |this: &Object| this.property(b"position").unwrap();
    let items = || PhpArray::list([Value::from("a"), Value::from("b")]);
    let at = move |this: &Object| {
        let key = php2rs_compatibility_tools::value::Key::from_value(&position(this)).unwrap();
        items().get(&key).cloned()
    };
    let move_to = |this: &Object, to: i64| {
        let entity = this.downcast_ref::<EntityObject>().unwrap();
        entity.set("position", Value::Int(to));
        Ok(Value::Null)
    };
    register_method(class, "count", method(|_, _| Ok(Value::Int(2))));
    register_method(class, "rewind", method(move |this, _| move_to(this, 0)));
    register_method(
        class,
        "valid",
        method(move |this, _| Ok(Value::Bool(at(this).is_some()))),
    );
    register_method(
        class,
        "current",
        method(move |this, _| Ok(at(this).unwrap_or(Value::Null))),
    );
    register_method(class, "key", method(move |this, _| Ok(position(this))));
    register_method(
        class,
        "next",
        method(move |this, _| match position(this) {
            Value::Int(now) => move_to(this, now + 1),
            other => Ok(other),
        }),
    );
}

#[test]
fn foreach_steps_through_an_entity_that_is_an_iterator() {
    declare_iterator("EntityIterates");

    let pairs = new_entity("EntityIterates").traverse().unwrap().unwrap();

    assert_eq!(
        pairs,
        [
            (Value::Int(0), Value::from("a")),
            (Value::Int(1), Value::from("b")),
        ]
    );
}

#[test]
fn foreach_steps_through_the_iterator_of_an_aggregate() {
    declare_iterator("EntityAggregated");
    register_class(ClassInfo::class("EntityAggregate").implements("IteratorAggregate"));
    register_method(
        "EntityAggregate",
        "getIterator",
        method(|_, _| Ok(Value::Object(new_entity("EntityAggregated")))),
    );

    let pairs = new_entity("EntityAggregate").traverse().unwrap().unwrap();

    assert_eq!(pairs.len(), 2);
}

#[test]
fn count_calls_the_method_of_a_countable_entity() {
    declare_iterator("EntityCounts");

    assert_eq!(new_entity("EntityCounts").php_count().unwrap().unwrap(), 2);
}

#[test]
fn an_entity_with_a_count_method_only_is_not_countable() {
    register_class(ClassInfo::class("EntityNotCountable"));
    register_method("EntityNotCountable", "count", returns("unused"));

    assert!(new_entity("EntityNotCountable").php_count().is_none());
}

fn array_like(class: &str) -> Arc<EntityObject> {
    register_class(
        ClassInfo::class(class)
            .implements("ArrayAccess")
            .property(PropertyInfo::new("item").default_value(Value::Null)),
    );
    let store = |this: &Object, value| {
        let entity = this.downcast_ref::<EntityObject>().unwrap();
        entity.set("item", value);
        Ok(Value::Null)
    };
    register_method(
        class,
        "offsetExists",
        method(|this, call| {
            let known = call.argument(0) == Value::from("item");
            Ok(Value::Bool(
                known && this.property(b"item") != Some(Value::Null),
            ))
        }),
    );
    register_method(
        class,
        "offsetGet",
        method(|this, _| Ok(this.property(b"item").unwrap())),
    );
    register_method(
        class,
        "offsetSet",
        method(move |this, call| store(this, call.argument(1))),
    );
    register_method(
        class,
        "offsetUnset",
        method(move |this, _| store(this, Value::Null)),
    );
    new_entity(class)
}

#[test]
fn an_offset_of_an_entity_is_written_and_read() {
    let entity = array_like("EntityOffsetWritten");
    let offset = Value::from("item");

    entity
        .offset_set(Some(&offset), Value::Int(3))
        .unwrap()
        .unwrap();

    assert_eq!(entity.offset_get(&offset).unwrap().unwrap(), Value::Int(3));
}

#[test]
fn an_offset_of_an_entity_is_removed() {
    let entity = array_like("EntityOffsetRemoved");
    let offset = Value::from("item");
    entity
        .offset_set(Some(&offset), Value::Int(3))
        .unwrap()
        .unwrap();

    entity.offset_unset(&offset).unwrap().unwrap();

    assert!(!entity.offset_exists(&offset).unwrap().unwrap());
}

/// `class $class { private $name = 'admin'; protected $password = 'hash'; }`.
fn account(class: &str) -> Arc<EntityObject> {
    register_class(
        ClassInfo::class(class)
            .property(PropertyInfo::new("name").default_value("admin".into()))
            .property(
                PropertyInfo::new("password")
                    .visibility(Visibility::Protected)
                    .default_value("hash".into()),
            ),
    );
    new_entity(class)
}

fn read_back(class: &str, data: &str) -> Value {
    let mut classes = Classes::new();
    allow_unserialize(&mut classes, class);
    unserialize(data.as_bytes(), &classes, &Registry::empty()).unwrap()
}

fn own_property(entity: &Value, name: &str) -> Option<Value> {
    let entity = entity.as_object().unwrap();
    entity.downcast_ref::<EntityObject>().unwrap().get(name)
}

/// `unserialize($data)`: each class of the program is allowed.
#[test]
fn unserialize_finds_a_declared_class_by_itself() {
    let class = "EntityDeclaredUnserialize";
    drop(account(class));
    declare_unserialize(class);
    let (classes, constants) = (Classes::new(), Registry::empty());

    let entity = Unserializer::new(&classes, &constants)
        .allow_all()
        .unserialize(br#"O:25:"EntityDeclaredUnserialize":1:{s:4:"name";s:5:"admin";}"#)
        .unwrap()
        .unwrap();

    assert_eq!(own_property(&entity, "name"), Some("admin".into()));
}

#[test]
fn serialize_writes_the_array_of_the_method() {
    let entity = account("EntityOwnSerialize");
    let data = || Ok(PhpArray::list(["admin".into(), Value::Null]).into());
    register_method(
        "EntityOwnSerialize",
        "__serialize",
        method(move |_, _| data()),
    );

    let written = serialize(&Value::Object(entity));

    assert_eq!(
        written.to_string_lossy(),
        "O:18:\"EntityOwnSerialize\":2:{i:0;s:5:\"admin\";i:1;N;}"
    );
}

#[test]
fn serialize_refuses_a_method_that_gives_no_array() {
    let entity = account("EntityWrongSerialize");
    register_method("EntityWrongSerialize", "__serialize", returns("admin"));

    assert_eq!(
        refusal(&*entity).unwrap().message,
        "EntityWrongSerialize::__serialize() must return an array"
    );
}

#[test]
fn serialize_writes_the_properties_that_sleep_names() {
    let entity = account("EntitySleep");
    let names = || Ok(PhpArray::list(["password".into()]).into());
    register_method("EntitySleep", "__sleep", method(move |_, _| names()));

    let written = serialize(&Value::Object(entity));

    assert_eq!(
        written.to_string_lossy(),
        "O:11:\"EntitySleep\":1:{s:11:\"\0*\0password\";s:4:\"hash\";}"
    );
}

#[test]
fn unserialize_gives_the_array_to_the_method() {
    account("EntityOwnUnserialize");
    register_method(
        "EntityOwnUnserialize",
        "__unserialize",
        method(|this, call| {
            let entity = this.downcast_ref::<EntityObject>().unwrap();
            let Value::Array(data) = call.argument(0) else {
                return Ok(Value::Null);
            };
            entity.set("name", data.values().next().cloned().unwrap_or_default());
            Ok(Value::Null)
        }),
    );

    let entity = read_back(
        "EntityOwnUnserialize",
        "O:20:\"EntityOwnUnserialize\":1:{i:0;s:3:\"eve\";}",
    );

    assert_eq!(own_property(&entity, "name"), Some("eve".into()));
}

#[test]
fn unserialize_runs_wakeup_after_the_properties() {
    account("EntityWakeup");
    register_method(
        "EntityWakeup",
        "__wakeup",
        method(|this, _| {
            let entity = this.downcast_ref::<EntityObject>().unwrap();
            let name = entity.get("name").unwrap_or_default();
            entity.set("password", name);
            Ok(Value::Null)
        }),
    );

    let entity = read_back(
        "EntityWakeup",
        "O:12:\"EntityWakeup\":1:{s:4:\"name\";s:3:\"eve\";}",
    );

    assert_eq!(own_property(&entity, "password"), Some("eve".into()));
}
