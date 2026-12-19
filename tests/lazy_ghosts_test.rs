//! Lazy ghosts, against what PHP 8.4.27 does
//! (`oracle/recorders/lazy_ghosts.php`): the object alone, and an entity
//! the entity manager knows, reset as zenstruck/foundry's
//! `PersistedObjectsTracker` resets it.
//!
//! Upstream: none

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::any::Any;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, Once};

use php_value::{Object, PhpArray, PhpObject, Thrown, Value, json, php_array};
use php2rust_doctrine_dbal::ParameterTypes;
use php2rust_doctrine_event_manager::{EventArgs, EventListener, ListenerError};
use php2rust_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rust_doctrine_orm::event::{LifecycleEventArgs, PreUpdateEventArgs};
use php2rust_doctrine_orm::mapping::attributes::{
    ClassAttributes, Column, Entity, Id, ManyToOne, Table, register_attributes,
};
use php2rust_doctrine_orm::object::{EntityObject, clone_object};
use php2rust_doctrine_orm::run_now::run_now;
use php2rust_doctrine_persistence::php_reflection::{
    ClassInfo, PropertyInfo, ReflectionProperty, register_class,
};

use crate::orm::{new_object, set_up};

const ITEM: &str = "Lazy\\Item";
const READONLY_ITEM: &str = "Lazy\\ReadonlyItem";
const FINAL_READONLY_ITEM: &str = "Lazy\\FinalReadonlyItem";
const ITEM_PROPERTIES: [&str; 5] = ["id", "name", "count", "ref", "unmapped"];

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
        json::decode_assoc(include_bytes!("data/lazy_ghosts.json"), 512, false).expect("JSON")
    });
    at(&RECORDED, key)
}

#[track_caller]
fn assert_recorded(key: &str, actual: PhpArray) {
    assert_eq!(recorded(key), Value::Array(actual), "{key}");
}

fn column(r#type: &str, nullable: bool) -> Column {
    Column {
        r#type: Some(r#type.to_owned()),
        nullable,
        ..Column::default()
    }
}

fn table(name: &str) -> Table {
    Table {
        name: Some(name.to_owned()),
        ..Table::default()
    }
}

/// Declares a class whose instances are [`EntityObject`]s.
fn declare_class(info: ClassInfo) {
    let class = info.name().to_owned();
    register_class(info.new_instance(Arc::new(move || Ok(EntityObject::object(&class).unwrap()))));
}

fn declare_entities() {
    let null =
        |name: &str, ty: &str| PropertyInfo::typed(name, ty, true).default_value(Value::Null);
    declare_class(
        ClassInfo::class(ITEM)
            .property(null("id", "int"))
            .property(null("name", "string"))
            .property(PropertyInfo::typed("count", "int", false).default_value(Value::Int(5)))
            .property(null("ref", ITEM))
            .property(
                PropertyInfo::typed("unmapped", "string", false)
                    .default_value(Value::from("default")),
            ),
    );
    let reference = ManyToOne {
        target_entity: Some(ITEM.to_owned()),
        cascade: Some(vec!["persist".to_owned()]),
        ..ManyToOne::default()
    };
    register_attributes(
        ClassAttributes::new(ITEM)
            .class(Entity::default())
            .class(table("item"))
            .property(
                "id",
                [Id::default().into(), column("integer", false).into()],
            )
            .property("name", [column("string", true).into()])
            .property("count", [column("integer", false).into()])
            .property("ref", [reference.into()]),
    );
    for (class, table_name) in [
        (ClassInfo::class(READONLY_ITEM), "readonly_item"),
        (
            ClassInfo::class(FINAL_READONLY_ITEM).final_class(),
            "final_readonly_item",
        ),
    ] {
        register_attributes(
            ClassAttributes::new(class.name())
                .class(Entity::default())
                .class(table(table_name))
                .property(
                    "id",
                    [Id::default().into(), column("integer", false).into()],
                )
                .property("prop", [column("integer", false).into()]),
        );
        declare_class(
            class.property(null("id", "int")).property(
                PropertyInfo::typed("prop", "int", false)
                    .readonly()
                    .no_default(),
            ),
        );
    }
}

fn declare() {
    static ONCE: Once = Once::new();
    ONCE.call_once(declare_entities);
}

fn ghost(object: &Object) -> &EntityObject {
    object.downcast_ref().expect("an entity")
}

fn lazy(object: &Object) -> bool {
    ghost(object).is_uninitialized_lazy_object()
}

/// `(array) $object`, an object as its class name.
fn raw(object: &Object) -> PhpArray {
    let mut values = PhpArray::new();
    for (key, value) in object.properties().iter() {
        let value = match value {
            Value::Object(object) => Value::from(object.class()),
            other => other.clone(),
        };
        values.insert(key.clone(), value);
    }
    values
}

/// `$object->$name`.
#[track_caller]
fn read(object: &Object, name: &str) -> Value {
    ghost(object)
        .read(name)
        .expect("a loaded entity")
        .unwrap_or_default()
}

/// `$object->$name` as an object.
#[track_caller]
fn read_object(object: &Object, name: &str) -> Object {
    match read(object, name) {
        Value::Object(object) => object,
        other => panic!("{name} is {other:?}"),
    }
}

/// `$object->$name = $value`.
#[track_caller]
fn assign(object: &Object, name: &str, value: impl Into<Value>) {
    assert!(ghost(object).assign(name, value.into()).expect("a write"));
}

fn item(id: i64, name: &str) -> Object {
    declare();
    let item = new_object(ITEM);
    assign(&item, "id", id);
    assign(&item, "name", name);
    assign(&item, "unmapped", "changed");
    item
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

/// `$object->$name`, or its error.
fn attempt_read(object: &Object, name: &str) -> Value {
    attempt(ghost(object).read(name).map(Option::unwrap_or_default))
}

#[derive(Clone, Default)]
struct Calls(Arc<AtomicI64>);

impl Calls {
    fn add(&self) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }

    fn get(&self) -> i64 {
        self.0.load(Ordering::Relaxed)
    }

    /// The recorder's `$initializer`.
    fn initializer(&self) -> impl Fn(&Object) -> Result<(), Thrown> + Send + Sync + use<> {
        let calls = self.clone();
        move |item| {
            calls.add();
            assign(item, "id", 9_i64);
            assign(item, "name", "loaded");
            Ok(())
        }
    }
}

/// An item that became a ghost, and the calls of its initializer.
fn reset() -> (Object, Calls) {
    let calls = Calls::default();
    let item = item(1, "one");
    ghost(&item)
        .reset_as_lazy_ghost(calls.initializer())
        .unwrap();
    (item, calls)
}

fn property(name: &str) -> ReflectionProperty {
    ReflectionProperty::new(ITEM, name).expect("a property")
}

#[test]
fn a_new_ghost_is_loaded_by_its_first_read() {
    declare();
    let calls = Calls::default();
    let item = EntityObject::new_lazy_ghost(ITEM, calls.initializer()).expect("a ghost");
    assert_recorded(
        "new",
        php_array! { "lazy" => lazy(&item), "raw" => raw(&item), "calls" => calls.get() },
    );
    let name = read(&item, "name");
    assert_recorded(
        "new_read",
        php_array! {
            "name" => name, "lazy" => lazy(&item), "calls" => calls.get(), "raw" => raw(&item),
        },
    );
    assert!(EntityObject::new_lazy_ghost("Lazy\\Missing", |_| Ok(())).is_none());
}

#[test]
fn an_object_becomes_a_ghost() {
    let (item, calls) = reset();
    assert_recorded(
        "reset",
        php_array! { "lazy" => lazy(&item), "raw" => raw(&item), "calls" => calls.get() },
    );
    let again = ghost(&item).reset_as_lazy_ghost(calls.initializer());
    assert_eq!(recorded("reset_again"), attempt(again.map(|()| "done")));
    assign(&item, "count", 7_i64);
    assert_recorded(
        "reset_write",
        php_array! {
            "count" => 7_i64, "lazy" => lazy(&item), "calls" => calls.get(), "raw" => raw(&item),
        },
    );
    ghost(&item)
        .reset_as_lazy_ghost(calls.initializer())
        .unwrap();
    assert_recorded(
        "reset_loaded",
        php_array! { "lazy" => lazy(&item), "raw" => raw(&item), "calls" => calls.get() },
    );
}

#[test]
fn every_access_to_a_lazy_property_loads_the_object() {
    let (item, calls) = reset();
    let isset = item.property(b"ref").is_some_and(|value| !value.is_null());
    assert_recorded(
        "isset",
        php_array! { "isset" => isset, "lazy" => lazy(&item), "calls" => calls.get() },
    );

    let (item, calls) = reset();
    let initialized = property("count").is_initialized(&*item);
    assert_recorded(
        "is_initialized",
        php_array! {
            "initialized" => initialized, "lazy" => lazy(&item), "calls" => calls.get(),
        },
    );

    let (item, calls) = reset();
    let value = property("count").get_value(&*item).unwrap();
    assert_recorded(
        "get_value",
        php_array! { "value" => value, "lazy" => lazy(&item), "calls" => calls.get() },
    );

    let (item, calls) = reset();
    property("name").set_value(&*item, "set".into()).unwrap();
    assert_recorded(
        "set_value",
        php_array! {
            "name" => read(&item, "name"), "lazy" => lazy(&item), "calls" => calls.get(),
        },
    );

    let (item, calls) = reset();
    property("count").unset_value(&*item).unwrap();
    assert_recorded(
        "unset",
        php_array! { "lazy" => lazy(&item), "calls" => calls.get(), "raw" => raw(&item) },
    );
}

#[test]
fn skipped_properties_do_not_load_the_object() {
    let (item, calls) = reset();
    assert!(ghost(&item).set("id", Value::Int(3)));
    ghost(&item).skip_lazy_property("unmapped");
    assert_recorded(
        "skipped",
        php_array! {
            "id" => read(&item, "id"), "unmapped" => read(&item, "unmapped"),
            "lazy" => lazy(&item), "calls" => calls.get(), "raw" => raw(&item),
        },
    );
    assign(&item, "id", 4_i64);
    assert_recorded(
        "skipped_write",
        php_array! { "lazy" => lazy(&item), "calls" => calls.get(), "id" => read(&item, "id") },
    );
    read(&item, "name");
    assert_recorded(
        "skipped_loaded",
        php_array! { "lazy" => lazy(&item), "calls" => calls.get(), "raw" => raw(&item) },
    );

    let (item, calls) = reset();
    for name in ITEM_PROPERTIES {
        ghost(&item).skip_lazy_property(name);
    }
    assert_recorded(
        "all_skipped",
        php_array! { "lazy" => lazy(&item), "calls" => calls.get(), "raw" => raw(&item) },
    );

    let (item, calls) = reset();
    ghost(&item).mark_lazy_object_as_initialized();
    assert_recorded(
        "marked",
        php_array! { "lazy" => lazy(&item), "calls" => calls.get(), "raw" => raw(&item) },
    );
}

#[test]
fn the_initializer_runs_once() {
    let (item, calls) = reset();
    ghost(&item).initialize().unwrap();
    ghost(&item).initialize().unwrap();
    assert_recorded(
        "initialized",
        php_array! { "lazy" => lazy(&item), "calls" => calls.get(), "raw" => raw(&item) },
    );
}

#[test]
fn a_clone_loads_the_ghost() {
    let (item, calls) = reset();
    let clone = clone_object(&item).unwrap();
    assert_recorded(
        "cloned",
        php_array! {
            "lazy" => lazy(&item), "clone_lazy" => lazy(&clone), "calls" => calls.get(),
            "raw" => raw(&clone),
        },
    );
}

/// An initializer that throws, after it wrote some properties when
/// `partial`.
fn failing(
    calls: &Calls,
    partial: bool,
) -> impl Fn(&Object) -> Result<(), Thrown> + Send + Sync + use<> {
    let calls = calls.clone();
    move |item| {
        calls.add();
        if partial {
            assign(item, "count", 6_i64);
            assign(item, "name", "partial");
        }
        Err(Thrown::new("RuntimeException", "failed", 0))
    }
}

#[test]
fn a_failed_initializer_leaves_the_ghost_as_it_was() {
    let calls = Calls::default();
    let partial = item(1, "one");
    ghost(&partial)
        .reset_as_lazy_ghost(failing(&calls, true))
        .unwrap();
    let mut actual = php_array! {
        "error" => attempt_read(&partial, "name"), "lazy" => lazy(&partial),
        "calls" => calls.get(), "raw" => raw(&partial),
    };
    actual.insert("again", attempt_read(&partial, "name"));
    actual.insert("calls_again", Value::from(calls.get()));
    assert_recorded("failed", actual);
    let error = partial.try_property(b"name").unwrap_err();
    assert_eq!("RuntimeException", error.class);
    // `PhpObject::property()` has no way to throw.
    assert!(partial.property(b"name").is_none());

    let calls = Calls::default();
    let skipped = item(1, "one");
    ghost(&skipped)
        .reset_as_lazy_ghost(failing(&calls, false))
        .unwrap();
    ghost(&skipped).set("id", Value::Int(3));
    attempt_read(&skipped, "name");
    assert_recorded(
        "failed_skipped",
        php_array! {
            "lazy" => lazy(&skipped), "raw" => raw(&skipped), "id" => read(&skipped, "id"),
            "calls" => calls.get(),
        },
    );
}

#[test]
fn the_object_is_not_lazy_inside_its_initializer() {
    let inside = Arc::new(Mutex::new(PhpArray::new()));
    let item = item(1, "one");
    let seen = Arc::clone(&inside);
    ghost(&item)
        .reset_as_lazy_ghost(move |item| {
            let reset = ghost(item).reset_as_lazy_ghost(|_| Ok(()));
            *seen.lock().unwrap() = php_array! {
                "lazy" => lazy(item), "name" => read(item, "name"),
                "count" => read(item, "count"), "raw" => raw(item),
                "reset" => attempt(reset.map(|()| "done")),
            };
            Ok(())
        })
        .unwrap();
    read(&item, "name");
    let inside = inside.lock().unwrap().clone();
    assert_recorded("inside", inside);
}

fn readonly_item(class: &str) -> Object {
    let item = new_object(class);
    assign(&item, "prop", 1_i64);
    assign(&item, "id", 1_i64);
    item
}

fn short_name(class: &str) -> &str {
    class.trim_start_matches("Lazy\\")
}

/// A final class keeps its readonly properties, which then cannot be
/// written again.
#[test]
fn readonly_properties_are_reset_unless_the_class_is_final() {
    declare();
    for class in [READONLY_ITEM, FINAL_READONLY_ITEM] {
        let item = readonly_item(class);
        let calls = Calls::default();
        let counted = calls.clone();
        ghost(&item)
            .reset_as_lazy_ghost(move |item| {
                counted.add();
                ghost(item).assign("prop", Value::Int(2)).map(drop)
            })
            .unwrap();
        let mut actual = php_array! { "lazy" => lazy(&item), "raw" => raw(&item) };
        actual.insert("prop", attempt_read(&item, "prop"));
        actual.insert("calls", Value::from(calls.get()));
        actual.insert("id", attempt_read(&item, "id"));
        actual.insert("calls_after_id", Value::from(calls.get()));
        actual.insert("lazy_after", Value::from(lazy(&item)));
        actual.insert("raw_after", Value::from(raw(&item)));
        assert_eq!(
            at(&recorded("readonly"), short_name(class)),
            Value::Array(actual),
            "{class}"
        );
    }
}

/// The recorder's listener: each event, and whether its entity is lazy.
#[derive(Default)]
struct Listener(Mutex<Vec<String>>);

impl Listener {
    fn take(&self) -> PhpArray {
        PhpArray::list(self.0.lock().unwrap().drain(..).map(Value::from))
    }
}

impl EventListener for Listener {
    fn call(&self, event_name: &str, event_args: &dyn EventArgs) -> Result<(), ListenerError> {
        let args = event_args as &dyn Any;
        let entity = args
            .downcast_ref()
            .map(LifecycleEventArgs::get_object)
            .or_else(|| args.downcast_ref().map(PreUpdateEventArgs::get_object))
            .expect("lifecycle event arguments");
        let state = if lazy(entity) { "lazy" } else { "initialized" };
        self.0.lock().unwrap().push(format!("{event_name} {state}"));
        Ok(())
    }
}

/// What the initializer of [`track`] saw.
type Inside = Arc<Mutex<Option<PhpArray>>>;

/// What Foundry's `PersistedObjectsTracker` does, with its
/// `PersistenceManager::autorefresh()`.
fn track(em: &Arc<dyn EntityManagerInterface>, object: &Object) -> Inside {
    let id = read(object, "id");
    let snapshot = object.properties();
    let em = Arc::clone(em);
    let inside = Inside::default();
    let seen = Arc::clone(&inside);
    ghost(object)
        .reset_as_lazy_ghost(move |object| {
            *seen.lock().unwrap() = Some(php_array! {
                "lazy" => lazy(object),
                "uninitialized" => em.is_uninitialized_object(&Value::Object(Arc::clone(object))),
            });
            autorefresh(&em, object, &id, &snapshot)
        })
        .unwrap();
    inside
}

fn autorefresh(
    em: &Arc<dyn EntityManagerInterface>,
    object: &Object,
    id: &Value,
    snapshot: &PhpArray,
) -> Result<(), Thrown> {
    if run_now(em.refresh(object)).is_ok() {
        let class = em.get_class_metadata(object.class())?;
        if !class.read().get_identifier_values(object)?.is_empty() {
            return Ok(());
        }
    }
    em.detach(object)?;
    let values = run_now(em.find(object.class(), id.clone()))?
        .map_or_else(|| snapshot.clone(), |found| found.properties());
    for (name, value) in values.iter() {
        let name = String::from_utf8_lossy(&name.bytes()).into_owned();
        let property = ReflectionProperty::new(object.class(), &name)?;
        if !property.is_readonly() || !property.is_initialized(&**object) {
            property.set_value(&**object, value.clone())?;
        }
    }
    Ok(())
}

struct Database {
    em: Arc<dyn EntityManagerInterface>,
    listener: Arc<Listener>,
}

impl Database {
    async fn new() -> Self {
        declare();
        let em = set_up(&[ITEM, READONLY_ITEM, FINAL_READONLY_ITEM]).await;
        let listener = Arc::new(Listener::default());
        em.get_event_manager().add_event_listener(
            &[
                "postLoad",
                "preUpdate",
                "postUpdate",
                "preRemove",
                "postRemove",
            ],
            Arc::clone(&listener) as Arc<dyn EventListener>,
        );
        Self { em, listener }
    }

    async fn execute(&self, sql: &str) {
        self.em
            .get_connection()
            .execute_statement(sql, &PhpArray::new(), &ParameterTypes::new())
            .await
            .unwrap();
    }

    async fn rename(&self, name: &str) {
        self.execute(&format!("UPDATE item SET name = '{name}' WHERE id = 1"))
            .await;
    }

    async fn stored(&self) -> PhpArray {
        let rows = self
            .em
            .get_connection()
            .fetch_all_associative(
                "SELECT id, name, count FROM item ORDER BY id",
                &PhpArray::new(),
                &ParameterTypes::new(),
            )
            .await
            .unwrap();
        PhpArray::list(rows.into_iter().map(Value::Array))
    }

    /// Two saved items; the first one refers to the second when asked.
    async fn fresh(&self, reference: bool) -> (Object, Object) {
        self.em.clear().unwrap();
        self.execute("DELETE FROM item").await;
        let one = item(1, "one");
        let two = item(2, "two");
        if reference {
            assign(&one, "ref", Value::Object(Arc::clone(&two)));
        }
        self.em.persist(&two).unwrap();
        self.em.persist(&one).unwrap();
        self.em.flush().await.unwrap();
        self.listener.take();
        (one, two)
    }

    /// A saved item that became a ghost.
    async fn tracked(&self) -> Object {
        let (one, _) = self.fresh(false).await;
        track(&self.em, &one);
        one
    }

    async fn find(&self, id: i64) -> Object {
        self.em
            .find(ITEM, Value::Int(id))
            .await
            .unwrap()
            .expect("an item")
    }

    async fn reference(&self, id: i64) -> Object {
        self.em
            .get_reference(ITEM, Value::Int(id))
            .await
            .unwrap()
            .expect("an item")
    }

    fn contains(&self, object: &Object) -> bool {
        self.em.contains(object).unwrap()
    }
}

#[tokio::test]
async fn the_unit_of_work_does_not_load_a_managed_ghost() {
    let db = Database::new().await;
    let (one, _) = db.fresh(false).await;
    let inside = track(&db.em, &one);
    let uow = db.em.get_unit_of_work();
    let class = db.em.get_class_metadata(ITEM).unwrap();
    let mut actual = php_array! {
        "lazy" => lazy(&one),
        "uninitialized" => db.em.is_uninitialized_object(&Value::Object(Arc::clone(&one))),
        "contains" => db.contains(&one),
        "in_identity_map" => uow.is_in_identity_map(&one).unwrap(),
        "state" => i64::from(uow.get_entity_state_or(&one, 0)),
        "identifier" => uow.get_entity_identifier(&one).unwrap(),
        "identifier_values" => class.read().get_identifier_values(&one).unwrap(),
        "name_value" => class.read().get_field_value(&one, "name").unwrap(),
    };
    actual.insert("lazy_after", Value::from(lazy(&one)));
    assert_recorded("managed", actual);

    db.em.persist(&one).unwrap();
    db.em.flush().await.unwrap();
    let stored = db.stored().await;
    assert_recorded(
        "managed_flush",
        php_array! { "lazy" => lazy(&one), "log" => db.listener.take(), "stored" => stored },
    );

    db.rename("foo").await;
    let name = read(&one, "name");
    let inside = inside.lock().unwrap().take().expect("a run");
    assert_recorded(
        "managed_read",
        php_array! {
            "name" => name, "inside" => inside, "lazy" => lazy(&one),
            "contains" => db.contains(&one), "raw" => raw(&one), "log" => db.listener.take(),
        },
    );

    assign(&one, "name", "bar");
    db.em.flush().await.unwrap();
    let stored = db.stored().await;
    assert_recorded(
        "managed_write",
        php_array! { "log" => db.listener.take(), "stored" => stored },
    );
}

#[tokio::test]
async fn a_write_loads_the_ghost_and_is_saved() {
    let db = Database::new().await;
    let one = db.tracked().await;
    db.execute("UPDATE item SET count = 8 WHERE id = 1").await;
    assign(&one, "name", "written");
    db.em.flush().await.unwrap();
    let stored = db.stored().await;
    assert_recorded(
        "written",
        php_array! { "raw" => raw(&one), "log" => db.listener.take(), "stored" => stored },
    );
}

#[tokio::test]
async fn queries_load_the_managed_ghost_and_find_does_not() {
    let db = Database::new().await;
    let one = db.tracked().await;
    db.rename("foo").await;
    let found = db.find(1).await;
    assert_recorded(
        "find",
        php_array! {
            "same" => Arc::ptr_eq(&found, &one), "lazy" => lazy(&one), "log" => db.listener.take(),
        },
    );
    let repository = db.em.get_repository(ITEM).unwrap();
    let found = repository
        .find_one_by(&php_array! { "name" => "foo" }, None)
        .await
        .unwrap()
        .expect("an item");
    assert_recorded(
        "find_one_by",
        php_array! {
            "same" => Arc::ptr_eq(&found, &one), "lazy" => lazy(&one), "raw" => raw(&one),
            "log" => db.listener.take(),
        },
    );
}

/// `refresh()` loads the ghost without its initializer,
/// `initializeObject()` with it.
#[tokio::test]
async fn refresh_and_initialize_object() {
    let db = Database::new().await;
    for key in ["refresh", "initialize_object"] {
        let (one, _) = db.fresh(false).await;
        let inside = track(&db.em, &one);
        db.rename("foo").await;
        if key == "refresh" {
            db.em.refresh(&one).await.unwrap();
        } else {
            db.em.initialize_object(&one).await.unwrap();
        }
        let seen = inside.lock().unwrap().take();
        assert_recorded(
            key,
            php_array! {
                "inside" => seen.map_or(Value::Null, Value::Array), "lazy" => lazy(&one),
                "raw" => raw(&one), "log" => db.listener.take(),
            },
        );
    }
}

#[tokio::test]
async fn a_detached_ghost_takes_the_stored_values() {
    let db = Database::new().await;
    let one = db.tracked().await;
    db.rename("foo").await;
    db.em.clear().unwrap();
    let mut actual = php_array! { "lazy" => lazy(&one), "name" => read(&one, "name") };
    actual.insert("raw", Value::from(raw(&one)));
    actual.insert("contains", Value::from(db.contains(&one)));
    actual.insert("found", Value::from(raw(&db.find(1).await)));
    actual.insert("log", Value::from(db.listener.take()));
    assert_recorded("detached", actual);
}

#[tokio::test]
async fn a_ghost_of_a_deleted_entity_gets_its_values_back() {
    let db = Database::new().await;
    for case in ["managed", "cleared"] {
        let one = db.tracked().await;
        db.execute("DELETE FROM item WHERE id = 1").await;
        if case == "cleared" {
            db.em.clear().unwrap();
        }
        let actual = php_array! {
            "name" => read(&one, "name"), "raw" => raw(&one), "lazy" => lazy(&one),
            "contains" => db.contains(&one),
        };
        assert_eq!(
            at(&recorded("deleted"), case),
            Value::Array(actual),
            "{case}"
        );
    }
}

#[tokio::test]
async fn a_ghost_is_removed_without_loading_it() {
    let db = Database::new().await;
    let one = db.tracked().await;
    db.em.remove(&one).await.unwrap();
    assert_recorded(
        "removed",
        php_array! { "lazy" => lazy(&one), "contains" => db.contains(&one) },
    );
    db.em.flush().await.unwrap();
    let stored = db.stored().await;
    assert_recorded(
        "removed_flush",
        php_array! { "lazy" => lazy(&one), "log" => db.listener.take(), "stored" => stored },
    );
}

#[tokio::test]
async fn flush_runs_the_initializer_of_a_new_ghost() {
    let db = Database::new().await;
    db.fresh(false).await;
    let new = EntityObject::new_lazy_ghost(ITEM, |item| {
        assign(item, "name", "three");
        Ok(())
    })
    .unwrap();
    ghost(&new).set("id", Value::Int(3));
    db.em.persist(&new).unwrap();
    let stored = db.stored().await;
    assert_recorded(
        "persisted",
        php_array! { "lazy" => lazy(&new), "stored" => stored },
    );
    db.em.flush().await.unwrap();
    let stored = db.stored().await;
    assert_recorded(
        "persisted_flush",
        php_array! { "lazy" => lazy(&new), "stored" => stored },
    );
}

#[tokio::test]
async fn a_ghost_another_entity_refers_to_is_not_loaded() {
    let db = Database::new().await;
    let (one, two) = db.fresh(true).await;
    track(&db.em, &two);
    assign(&one, "name", "changed");
    db.em.flush().await.unwrap();
    let stored = db.stored().await;
    assert_recorded(
        "referenced",
        php_array! { "lazy" => lazy(&two), "log" => db.listener.take(), "stored" => stored },
    );
}

#[tokio::test]
async fn readonly_entities_are_loaded_again() {
    let db = Database::new().await;
    for class in [READONLY_ITEM, FINAL_READONLY_ITEM] {
        let item = readonly_item(class);
        db.em.persist(&item).unwrap();
        db.em.flush().await.unwrap();
        track(&db.em, &item);
        let mut actual = php_array! { "lazy" => lazy(&item) };
        actual.insert("prop", attempt_read(&item, "prop"));
        actual.insert("id", read(&item, "id"));
        actual.insert("lazy_after", Value::from(lazy(&item)));
        actual.insert("contains", Value::from(db.contains(&item)));
        assert_eq!(
            at(&recorded("readonly_entity"), short_name(class)),
            Value::Array(actual),
            "{class}"
        );
    }
}

#[tokio::test]
async fn a_reference_is_a_ghost() {
    let db = Database::new().await;
    db.fresh(true).await;
    db.em.clear().unwrap();
    let reference = db.reference(1).await;
    let mut actual = php_array! {
        "lazy" => lazy(&reference), "raw" => raw(&reference), "id" => read(&reference, "id"),
    };
    actual.insert("lazy_after", Value::from(lazy(&reference)));
    let again = db.reference(1).await;
    actual.insert("same", Value::from(Arc::ptr_eq(&again, &reference)));
    assert_recorded("reference", actual);

    let name = read(&reference, "name");
    let referenced = read_object(&reference, "ref");
    assert_recorded(
        "reference_read",
        php_array! {
            "name" => name, "lazy" => lazy(&reference), "raw" => raw(&reference),
            "log" => db.listener.take(), "ref" => raw(&referenced),
            "ref_lazy" => lazy(&referenced),
        },
    );

    track(&db.em, &reference);
    db.rename("again").await;
    let mut actual = php_array! { "lazy" => lazy(&reference) };
    actual.insert("name", read(&reference, "name"));
    actual.insert("log", Value::from(db.listener.take()));
    assert_recorded("reference_reset", actual);

    let reset = ghost(&read_object(&reference, "ref")).reset_as_lazy_ghost(|_| Ok(()));
    assert_eq!(
        recorded("reference_lazy_reset"),
        attempt(reset.map(|()| "done"))
    );
}

#[tokio::test]
async fn a_reference_to_a_missing_entity_stays_a_ghost() {
    let db = Database::new().await;
    let missing = db.reference(42).await;
    let mut actual = php_array! { "error" => attempt_read(&missing, "name") };
    let initialized = db.em.initialize_object(&missing).await;
    actual.insert("initialize", attempt(initialized.map(|()| Value::Null)));
    actual.insert("lazy", Value::from(lazy(&missing)));
    actual.insert("raw", Value::from(raw(&missing)));
    actual.insert("contains", Value::from(db.contains(&missing)));
    assert_recorded("missing", actual);
}
