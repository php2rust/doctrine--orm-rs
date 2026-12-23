//! A class and its parent that both declare a private property of the same
//! name have a value each, against what PHP 8.4.27 does
//! (`oracle/recorders/shadowed_properties.php`): the `(array)` cast,
//! reflection, lazy ghosts, hydration and change detection.
//!
//! Upstream: none

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock, Once};

use php_value::{Object, PhpArray, Thrown, Value, json, php_array};
use php2rust_doctrine_dbal::ParameterTypes;
use php2rust_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rust_doctrine_orm::mapping::attributes::{
    ClassAttributes, Column, Entity, Id, MappedSuperclass, Table, register_attributes,
};
use php2rust_doctrine_orm::object::{EntityObject, clone_object};
use php2rust_doctrine_persistence::php_reflection::{
    self, ClassInfo, PropertyInfo, ReflectionProperty, register_class,
};

use crate::orm::{new_object, set_up};

const BASE: &str = "Shadow\\Base";
const CHILD: &str = "Shadow\\Child";
const PLAIN_BASE: &str = "Shadow\\PlainBase";
const MAPPED_CHILD: &str = "Shadow\\MappedChild";
const BOTH: &str = "Shadow\\Both";
const READONLY_BASE: &str = "Shadow\\ReadonlyBase";
const READONLY_CHILD: &str = "Shadow\\ReadonlyChild";

/// `$value[$key]` of a recorded array.
#[track_caller]
fn at(value: &Value, key: &str) -> Value {
    match value {
        Value::Array(array) => array.get(&key.into()).cloned().expect(key),
        other => panic!("{key} of {other:?}"),
    }
}

/// What PHP gives under `key`.
#[track_caller]
fn recorded(key: &str) -> Value {
    static RECORDED: LazyLock<Value> = LazyLock::new(|| {
        json::decode_assoc(include_bytes!("data/shadowed_properties.json"), 512, false)
            .expect("JSON")
    });
    at(&RECORDED, key)
}

fn column(r#type: &str, name: Option<&str>, nullable: bool) -> Column {
    Column {
        r#type: Some(r#type.to_owned()),
        name: name.map(str::to_owned),
        nullable,
        ..Column::default()
    }
}

fn entity(class: &str, table: &str) -> ClassAttributes {
    ClassAttributes::new(class)
        .class(Entity::default())
        .class(Table {
            name: Some(table.to_owned()),
            ..Table::default()
        })
}

fn id(attributes: ClassAttributes) -> ClassAttributes {
    let column = column("integer", None, false);
    attributes.property("id", [Id::default().into(), column.into()])
}

/// Declares a class whose instances are [`EntityObject`]s.
fn declare_class(info: ClassInfo) {
    let class = info.name().to_owned();
    register_class(info.new_instance(Arc::new(move || Ok(EntityObject::object(&class).unwrap()))));
}

/// `?string $secret = '$default'`.
fn secret(default: &str) -> PropertyInfo {
    PropertyInfo::typed("secret", "string", true).default_value(default.into())
}

fn null(name: &str, r#type: &str) -> PropertyInfo {
    PropertyInfo::typed(name, r#type, true).default_value(Value::Null)
}

/// `private int $code;`
fn code() -> PropertyInfo {
    PropertyInfo::typed("code", "int", false)
        .no_default()
        .private()
}

fn declare_classes() {
    declare_class(
        ClassInfo::class(BASE)
            .property(null("id", "int").private())
            .property(secret("base default").private())
            .property(code()),
    );
    register_attributes(
        id(ClassAttributes::new(BASE).class(MappedSuperclass::default()))
            .property(
                "secret",
                [column("string", Some("base_secret"), true).into()],
            )
            .property("code", [column("integer", None, false).into()]),
    );
    declare_class(
        ClassInfo::class(CHILD)
            .extends(BASE)
            .property(secret("child default").private())
            .property(code())
            .property(null("name", "string")),
    );
    register_attributes(
        entity(CHILD, "child").property("name", [column("string", None, true).into()]),
    );

    declare_class(ClassInfo::class(PLAIN_BASE).property(secret("base default").private()));
    declare_class(
        ClassInfo::class(MAPPED_CHILD)
            .extends(PLAIN_BASE)
            .property(null("id", "int"))
            .property(secret("child default").private()),
    );
    register_attributes(
        id(entity(MAPPED_CHILD, "mapped_child"))
            .property("secret", [column("string", None, true).into()]),
    );

    declare_class(
        ClassInfo::class(BOTH)
            .extends(BASE)
            .property(secret("child default").private()),
    );
    register_attributes(entity(BOTH, "both").property(
        "secret",
        [column("string", Some("child_secret"), true).into()],
    ));

    declare_class(
        ClassInfo::class("Shadow\\Middle")
            .extends(PLAIN_BASE)
            .property(secret("middle default").private()),
    );
    declare_class(ClassInfo::class("Shadow\\Leaf").extends("Shadow\\Middle"));
    declare_class(
        ClassInfo::class("Shadow\\PublicChild")
            .extends(PLAIN_BASE)
            .property(secret("child default")),
    );
    let prop = || {
        PropertyInfo::typed("prop", "int", false)
            .readonly()
            .no_default()
            .private()
    };
    declare_class(ClassInfo::class(READONLY_BASE).property(prop()));
    declare_class(
        ClassInfo::class(READONLY_CHILD)
            .extends(READONLY_BASE)
            .property(prop()),
    );
}

fn declare() {
    static ONCE: Once = Once::new();
    ONCE.call_once(declare_classes);
}

fn ghost(object: &Object) -> &EntityObject {
    object.downcast_ref().expect("an entity")
}

fn lazy(object: &Object) -> bool {
    ghost(object).is_uninitialized_lazy_object()
}

fn property(class: &str, name: &str) -> ReflectionProperty {
    ReflectionProperty::new(class, name).expect("a property")
}

#[track_caller]
fn get(object: &Object, class: &str, name: &str) -> Value {
    property(class, name).get_value(&**object).expect("a value")
}

#[track_caller]
fn set(object: &Object, class: &str, name: &str, value: impl Into<Value>) {
    property(class, name)
        .set_value(&**object, value.into())
        .expect("a write");
}

/// The key of `(array) $object` for the port's property name: the port
/// gives a private property its plain name unless a child class declares
/// it again.
fn cast_key(class: &str, name: &str) -> String {
    let mut current = php_reflection::class_info(class);
    while let Some(info) = current {
        if info.properties().iter().any(|known| known.name() == name) {
            return if property(info.name(), name).is_private() {
                format!("\0{}\0{name}", info.name())
            } else {
                name.to_owned()
            };
        }
        current = info.parent().and_then(php_reflection::class_info);
    }
    // PHP's key already.
    name.to_owned()
}

/// `(array) $object`, whatever the order.
fn raw(object: &Object) -> BTreeMap<String, Value> {
    object
        .properties()
        .iter()
        .map(|(key, value)| {
            let name = String::from_utf8(key.bytes().to_vec()).unwrap();
            (cast_key(object.class(), &name), value.clone())
        })
        .collect()
}

/// A recorded `(array)` cast, whatever the order.
#[track_caller]
fn cast(recorded: &Value) -> BTreeMap<String, Value> {
    let Value::Array(array) = recorded else {
        panic!("{recorded:?} is no cast")
    };
    array
        .iter()
        .map(|(key, value)| {
            (
                String::from_utf8(key.bytes().to_vec()).unwrap(),
                value.clone(),
            )
        })
        .collect()
}

/// `['class' => $e::class, 'message' => $e->getMessage()]` of an error,
/// else the value.
fn attempt(result: Result<impl Into<Value>, Thrown>) -> Value {
    match result {
        Ok(value) => value.into(),
        Err(error) => Value::Array(php_array! {
            "class" => error.class,
            "message" => Value::String(error.message),
        }),
    }
}

#[test]
fn a_new_object_has_both_values() {
    declare();
    for class in [
        "Child",
        "MappedChild",
        "Middle",
        "Leaf",
        "PublicChild",
        "ReadonlyChild",
    ] {
        let object = new_object(&format!("Shadow\\{class}"));
        assert_eq!(cast(&at(&recorded("new"), class)), raw(&object), "{class}");
    }
    for class in ["Child", "Leaf", "PublicChild"] {
        let declaring = ReflectionProperty::new(&format!("Shadow\\{class}"), "secret")
            .map(|property| property.class().to_owned());
        assert_eq!(
            at(&recorded("declaring"), class),
            attempt(declaring),
            "{class}"
        );
    }
}

#[test]
fn reflection_uses_the_declaring_class() {
    declare();
    let child = new_object(CHILD);
    set(&child, BASE, "secret", "base");
    assert_eq!(cast(&recorded("set_base")), raw(&child));
    set(&child, CHILD, "secret", "child");
    assert_eq!(cast(&recorded("set_child")), raw(&child));
    let values = php_array! {
        "base" => get(&child, BASE, "secret"), "child" => get(&child, CHILD, "secret"),
    };
    assert_eq!(recorded("get"), Value::Array(values));

    set(&child, BASE, "code", 1_i64);
    let typed = recorded("typed");
    for (class, key) in [(BASE, "base"), (CHILD, "child")] {
        let code = property(class, "code");
        assert_eq!(
            at(&typed, key),
            Value::from(code.is_initialized(&*child)),
            "{key}"
        );
        assert_eq!(
            at(&typed, &format!("{key}_value")),
            attempt(code.get_value(&*child)),
            "{key}"
        );
    }
    assert_eq!(cast(&at(&typed, "raw")), raw(&child));

    property(BASE, "secret").unset_value(&*child).unwrap();
    assert_eq!(cast(&recorded("unset_base")), raw(&child));
    assert_eq!(
        cast(&recorded("clone")),
        raw(&clone_object(&child).unwrap())
    );
}

#[test]
fn each_readonly_property_is_written_once() {
    declare();
    let object = new_object(READONLY_CHILD);
    let write = |class: &str, value: i64| {
        let written = property(class, "prop").set_value(&*object, value.into());
        attempt(written.map(|()| Value::Null))
    };
    assert_eq!(Value::Null, write(READONLY_BASE, 1));
    let expected = recorded("readonly");
    assert_eq!(cast(&at(&expected, "raw")), raw(&object));
    assert_eq!(at(&expected, "child"), write(READONLY_CHILD, 2));
    assert_eq!(at(&expected, "base_again"), write(READONLY_BASE, 3));
    assert_eq!(at(&expected, "child_again"), write(READONLY_CHILD, 4));
    assert_eq!(cast(&at(&expected, "raw_after")), raw(&object));
}

fn reset() -> Object {
    declare();
    let object = new_object(CHILD);
    ghost(&object)
        .reset_as_lazy_ghost(|child| {
            property(BASE, "secret").set_value(&**child, "loaded base".into())
        })
        .unwrap();
    object
}

#[test]
fn each_property_of_a_ghost_is_lazy() {
    let object = reset();
    let check = |key: &str| {
        let expected = recorded(key);
        assert_eq!(at(&expected, "lazy"), Value::from(lazy(&object)), "{key}");
        assert_eq!(cast(&at(&expected, "raw")), raw(&object), "{key}");
    };
    check("ghost");
    assert!(ghost(&object).set("secret", "raw child".into()));
    check("ghost_raw_child");
    let child = php_array! {
        "value" => get(&object, CHILD, "secret"), "lazy" => lazy(&object),
    };
    assert_eq!(recorded("ghost_read_child"), Value::Array(child));
    let base = get(&object, BASE, "secret");
    assert_eq!(at(&recorded("ghost_read_base"), "value"), base);
    check("ghost_read_base");

    let object = reset();
    ghost(&object).mark_lazy_object_as_initialized();
    assert_eq!(cast(&recorded("ghost_marked")), raw(&object));
}

async fn rows(em: &Arc<dyn EntityManagerInterface>, table: &str) -> Value {
    let rows = em
        .get_connection()
        .fetch_all_associative(
            &format!("SELECT * FROM {table}"),
            &PhpArray::new(),
            &ParameterTypes::new(),
        )
        .await
        .unwrap();
    Value::Array(PhpArray::list(rows.into_iter().map(Value::Array)))
}

async fn changes(em: &Arc<dyn EntityManagerInterface>, entity: &Object) -> Value {
    let uow = em.get_unit_of_work();
    uow.compute_change_sets().await.unwrap();
    Value::Array(uow.get_entity_change_set(entity))
}

async fn find(em: &Arc<dyn EntityManagerInterface>, class: &str) -> Object {
    em.find(class, Value::Int(1))
        .await
        .unwrap()
        .expect("an entity")
}

#[tokio::test]
async fn both_properties_cannot_be_mapped() {
    declare();
    let em = set_up(&[CHILD, MAPPED_CHILD]).await;
    let Err(error) = em.get_class_metadata(BOTH) else {
        panic!("an error");
    };
    assert_eq!(
        at(&recorded("fields"), "Both"),
        attempt(Err::<Value, _>(error))
    );
}

#[tokio::test]
async fn the_mapped_property_of_the_parent_is_hydrated_and_saved() {
    declare();
    let em = set_up(&[CHILD, MAPPED_CHILD]).await;
    let child = new_object(CHILD);
    set(&child, BASE, "id", 1_i64);
    set(&child, BASE, "code", 10_i64);
    set(&child, CHILD, "code", 20_i64);
    set(&child, BASE, "secret", "base");
    set(&child, CHILD, "secret", "child");
    em.persist(&child).unwrap();
    em.flush().await.unwrap();
    assert_eq!(recorded("child_stored"), rows(&em, "child").await);

    set(&child, CHILD, "secret", "child changed");
    assert_eq!(recorded("child_change"), changes(&em, &child).await);
    set(&child, BASE, "secret", "base changed");
    assert_eq!(recorded("base_change"), changes(&em, &child).await);
    em.flush().await.unwrap();
    assert_eq!(recorded("base_stored"), rows(&em, "child").await);

    em.clear().unwrap();
    let found = find(&em, CHILD).await;
    assert_eq!(cast(&recorded("child_found")), raw(&found));
    let class = em.get_class_metadata(CHILD).unwrap();
    let field = recorded("child_field");
    let value = class.read().get_field_value(&found, "secret").unwrap();
    assert_eq!(at(&field, "get"), value);
    class
        .read()
        .set_field_value(&found, "secret", "field".into())
        .unwrap();
    assert_eq!(cast(&at(&field, "set")), raw(&found));
    em.refresh(&found).await.unwrap();
    assert_eq!(cast(&recorded("child_refreshed")), raw(&found));
}

#[tokio::test]
async fn a_reference_loads_the_property_of_the_parent() {
    declare();
    let em = set_up(&[CHILD, MAPPED_CHILD]).await;
    let child = new_object(CHILD);
    set(&child, BASE, "id", 1_i64);
    set(&child, BASE, "code", 10_i64);
    set(&child, BASE, "secret", "base changed");
    em.persist(&child).unwrap();
    em.flush().await.unwrap();
    em.clear().unwrap();

    let reference = em
        .get_reference(CHILD, Value::Int(1))
        .await
        .unwrap()
        .expect("a reference");
    let expected = recorded("reference");
    assert_eq!(at(&expected, "lazy"), Value::from(lazy(&reference)));
    assert_eq!(cast(&at(&expected, "raw")), raw(&reference));
    let expected = recorded("reference_read");
    assert_eq!(at(&expected, "child"), get(&reference, CHILD, "secret"));
    assert_eq!(at(&expected, "base"), get(&reference, BASE, "secret"));
    assert_eq!(at(&expected, "lazy"), Value::from(lazy(&reference)));
    assert_eq!(cast(&at(&expected, "raw")), raw(&reference));
}

#[tokio::test]
async fn the_mapped_property_of_the_child_is_hydrated_and_saved() {
    declare();
    let em = set_up(&[CHILD, MAPPED_CHILD]).await;
    let mapped = new_object(MAPPED_CHILD);
    set(&mapped, MAPPED_CHILD, "id", 1_i64);
    set(&mapped, PLAIN_BASE, "secret", "base");
    set(&mapped, MAPPED_CHILD, "secret", "child");
    em.persist(&mapped).unwrap();
    em.flush().await.unwrap();
    assert_eq!(recorded("mapped_stored"), rows(&em, "mapped_child").await);

    set(&mapped, PLAIN_BASE, "secret", "base changed");
    assert_eq!(recorded("mapped_base_change"), changes(&em, &mapped).await);
    set(&mapped, MAPPED_CHILD, "secret", "child changed");
    assert_eq!(recorded("mapped_child_change"), changes(&em, &mapped).await);
    em.flush().await.unwrap();
    em.clear().unwrap();
    let found = find(&em, MAPPED_CHILD).await;
    assert_eq!(cast(&recorded("mapped_found")), raw(&found));
}
