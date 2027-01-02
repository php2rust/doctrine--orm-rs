//! `$metadata->$name = $value`, the properties that a listener changes.
//!
//! Upstream: none

use php2rs_compatibility_tools::value::{PhpArray, PhpObject, Value, php_array};
use php2rs_doctrine_orm::id::IdGenerator;
use php2rs_doctrine_orm::mapping::ClassMetadataInfo;
use php2rs_doctrine_orm::object::{self, Call};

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

/// Code such as a listener asks `$metadata->idGenerator` whether the
/// database makes the identifier.
fn is_post_insert_generator(generator: IdGenerator) -> Value {
    let mut class = metadata();
    class.set_id_generator(generator);
    let generator = class.property_value("idGenerator").unwrap();
    let generator = generator.as_object().unwrap();
    object::invoke(generator, "isPostInsertGenerator", Call::with(&[])).unwrap()
}

#[test]
fn the_identity_generator_says_that_the_database_makes_the_identifier() {
    let is_post_insert = is_post_insert_generator(IdGenerator::Identity);
    assert_eq!(is_post_insert, Value::Bool(true));
}

#[test]
fn the_assigned_generator_says_that_the_database_makes_no_identifier() {
    let is_post_insert = is_post_insert_generator(IdGenerator::Assigned);
    assert_eq!(is_post_insert, Value::Bool(false));
}
