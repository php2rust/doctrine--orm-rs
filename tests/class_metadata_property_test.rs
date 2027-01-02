//! `$metadata->$name = $value`, the properties that a listener changes.
//!
//! Upstream: none

use php2rs_compatibility_tools::value::{PhpArray, PhpObject, Value, php_array};
use php2rs_doctrine_orm::mapping::ClassMetadataInfo;

#[derive(Debug)]
struct Changed {
    class: String,
    properties: PhpArray,
}

impl PhpObject for Changed {
    fn class(&self) -> &str {
        &self.class
    }

    fn properties(&self) -> PhpArray {
        self.properties.clone()
    }
}

/// The metadata of a class with a field and two associations.
fn metadata() -> ClassMetadataInfo {
    let mut class = ClassMetadataInfo::new("Tree", None, None);
    class
        .map_field(php_array!["fieldName" => "slug", "type" => "string", "length" => 255])
        .unwrap();
    for name in ["parent", "owner"] {
        class
            .map_many_to_one(php_array!["fieldName" => name, "targetEntity" => "Tree"])
            .unwrap();
    }
    class
}

fn assert_keeps(name: &str, value: Value) {
    let mut class = metadata();
    class.set_property_value(name, &value).unwrap();
    assert_eq!(class.property_value(name), Some(value));
}

#[test]
fn a_superclass_can_become_an_entity() {
    assert_keeps("isMappedSuperclass", true.into());
}

#[test]
fn the_repository_class_can_change() {
    assert_keeps("customRepositoryClassName", "TreeRepository".into());
}

#[test]
fn the_table_can_change() {
    assert_keeps("table", php_array!["name" => "trees"].into());
}

#[test]
fn a_changed_field_mapping_replaces_the_old_one() {
    let mut class = metadata();
    let Some(Value::Array(mut mappings)) = class.property_value("fieldMappings") else {
        panic!("no array");
    };
    let Some(Value::Object(slug)) = mappings.get(&"slug".into()).cloned() else {
        panic!("no mapping");
    };
    let mut properties = slug.properties();
    properties.insert("length", 31.into());
    let class_name = slug.class().to_owned();
    mappings.insert(
        "slug",
        Value::new_object(Changed {
            class: class_name,
            properties,
        }),
    );
    class
        .set_property_value("fieldMappings", &mappings.into())
        .unwrap();
    assert_eq!(class.get_field_mapping("slug").unwrap().length, Some(31));
}

#[test]
fn an_association_that_is_not_in_the_array_is_gone() {
    let mut class = metadata();
    let Some(Value::Array(mut mappings)) = class.property_value("associationMappings") else {
        panic!("no array");
    };
    mappings.remove(&"owner".into());
    class
        .set_property_value("associationMappings", &mappings.into())
        .unwrap();
    assert_eq!(class.get_association_names(), ["parent"]);
}

#[test]
fn a_value_of_another_type_is_refused() {
    let error = metadata()
        .set_property_value("fieldMappings", &"slug".into())
        .unwrap_err();
    assert_eq!(error.class, "TypeError");
}
