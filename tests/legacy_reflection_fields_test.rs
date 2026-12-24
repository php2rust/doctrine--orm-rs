//! The deprecated `ClassMetadata::$reflFields` (`LegacyReflectionFields`),
//! on the recorded test models. No upstream test reads it; the expected
//! values are read from the upstream source.
//!
//! Upstream: none (doctrine/orm src/Mapping/LegacyReflectionFields.php)

#![allow(
    clippy::unwrap_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value as php_value;
use php2rs_compatibility_tools::value::object::EnumCase;
use php2rs_compatibility_tools::value::{Key, Object, Value, php_array};
use php2rs_doctrine_orm::deprecations;
use php2rs_doctrine_orm::mapping::class_metadata::{ClassMetadata, ClassMetadataInfo};
use php2rs_doctrine_orm::mapping::legacy_reflection_fields::DEPRECATION_LINK;
use php2rs_doctrine_orm::object::EntityObject;
use php2rs_doctrine_persistence::mapping::{ReflectionService, RuntimeReflectionService};

use crate::models;

const AUTHOR: &str = "Doctrine\\Tests\\Models\\ReadonlyProperties\\Author";
const ENUM_CLASS: &str = "Doctrine\\Tests\\ORM\\Mapping\\PropertyAccessors\\EnumClass";
const ENUM_TYPE: &str = "Doctrine\\Tests\\ORM\\Mapping\\PropertyAccessors\\EnumType";

fn service() -> Arc<dyn ReflectionService> {
    Arc::new(RuntimeReflectionService::new())
}

fn metadata(class: &str, fields: Vec<php_value::PhpArray>) -> Arc<ClassMetadata> {
    models::register();
    let mut info = ClassMetadataInfo::new(class, None, None);
    info.initialize_reflection(&RuntimeReflectionService::new())
        .unwrap();
    for field in fields {
        info.map_field(field).unwrap();
    }
    info.wakeup_reflection(&RuntimeReflectionService::new())
        .unwrap();
    Arc::new(ClassMetadata::from_info(info))
}

fn author() -> Arc<ClassMetadata> {
    metadata(
        AUTHOR,
        vec![
            php_array!["fieldName" => "id", "type" => "integer", "id" => true],
            php_array!["fieldName" => "name", "type" => "string"],
        ],
    )
}

#[test]
fn gives_a_readonly_property_for_a_readonly_field() {
    let metadata = author();
    let fields = metadata.get_reflection_properties(service());

    deprecations::enable_tracking_deprecations();
    let before = deprecations::count(DEPRECATION_LINK);
    assert!(fields.offset_exists("name"));
    assert!(!fields.offset_exists("unknown"));
    let name = fields.offset_get("name").unwrap();
    assert_eq!(deprecations::count(DEPRECATION_LINK), before + 3);
    // The second read is the stored property, without a deprecation.
    let again = fields.offset_get("name").unwrap();
    assert_eq!(deprecations::count(DEPRECATION_LINK), before + 3);
    deprecations::disable();
    assert!(Arc::ptr_eq(&name, &again));

    assert_eq!(name.reflection().get_name(), "name");
    let object: Object = EntityObject::object(AUTHOR).unwrap();
    name.set_value(object.as_ref(), Value::from("John"))
        .unwrap();
    name.set_value(object.as_ref(), Value::from("John"))
        .unwrap();
    let e = name
        .set_value(object.as_ref(), Value::from("Jane"))
        .unwrap_err();
    assert_eq!(e.class, "LogicException");
    assert_eq!(
        e.message.to_string_lossy(),
        format!("Attempting to change readonly property {AUTHOR}::$name.")
    );
}

#[test]
fn an_unknown_field_is_out_of_bounds() {
    let fields = author().get_reflection_properties(service());
    let e = fields.offset_get("unknown").unwrap_err();
    assert_eq!(e.class, "OutOfBoundsException");
    assert_eq!(
        e.message.to_string_lossy(),
        format!("Unknown field: {AUTHOR} ::$unknown")
    );
}

#[test]
fn set_unset_iterate_and_single_id() {
    let metadata = author();
    let fields = metadata.get_reflection_properties(service());

    let id = metadata
        .get_single_id_reflection_property(service())
        .unwrap();
    assert_eq!(id.reflection().get_name(), "id");

    let keys: Vec<String> = fields
        .get_iterator()
        .unwrap()
        .into_iter()
        .map(|(key, _)| key)
        .collect();
    assert_eq!(keys, ["id", "name"]);

    // offsetSet() replaces the stored property; offsetUnset() forgets it.
    fields.offset_set("name", Some(id.clone()));
    assert!(Arc::ptr_eq(&fields.offset_get("name").unwrap(), &id));
    fields.offset_unset("name");
    assert_eq!(
        fields.offset_get("name").unwrap().reflection().get_name(),
        "name"
    );
}

#[test]
fn gives_an_enum_property_for_an_enum_field() {
    let metadata = metadata(
        ENUM_CLASS,
        vec![php_array!["fieldName" => "enum", "type" => "string", "enumType" => ENUM_TYPE]],
    );
    let enum_property = metadata.get_reflection_property(service(), "enum").unwrap();
    let object: Object = EntityObject::object(ENUM_CLASS).unwrap();
    enum_property
        .set_value(object.as_ref(), Value::from("a"))
        .unwrap();
    let raw = object.properties();
    let case = raw.get(&Key::from("enum")).cloned().unwrap_or_default();
    let Value::Object(case) = case else {
        panic!("not a case: {case:?}");
    };
    assert_eq!(
        case.downcast_ref::<EnumCase>().map(EnumCase::name),
        Some("A")
    );
    assert_eq!(
        enum_property.get_value(object.as_ref()).unwrap(),
        Value::from("a")
    );
}
