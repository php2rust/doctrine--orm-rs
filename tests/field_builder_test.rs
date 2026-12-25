//! Port of `FieldBuilderTest`.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Mapping/FieldBuilderTest.php

#![allow(
    clippy::unwrap_used,
    reason = "test helpers; a panic is a test failure"
)]
#![allow(non_snake_case)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::vectors::phpunit_equals;
use php2rs_compatibility_tools::value::{Value, php_array};
use php2rs_doctrine_orm::mapping::builder::ClassMetadataBuilder;
use php2rs_doctrine_orm::mapping::class_metadata::{self as cm, ClassMetadata};

use crate::models;

#[test]
fn testCustomIdGeneratorCanBeSet() {
    models::register();
    let cm_builder = ClassMetadataBuilder::new(Arc::new(ClassMetadata::new(
        "Doctrine\\Tests\\Models\\CMS\\CmsUser",
        None,
        None,
    )));

    let field_builder = cm_builder.create_field("aField", "string");

    let field_builder = field_builder.generated_value("CUSTOM");
    let field_builder = field_builder.set_custom_id_generator("stdClass");

    field_builder.build().unwrap();

    let metadata = cm_builder.get_class_metadata().read();
    assert_eq!(cm::GENERATOR_TYPE_CUSTOM, metadata.generator_type);
    assert!(phpunit_equals(
        &Value::Array(php_array! { "class" => "stdClass" }),
        &Value::Array(metadata.custom_generator_definition.clone().unwrap()),
    ));
}

#[test]
fn testCustomIdGeneratorStrategy() {
    models::register();
    for (strategy, expected_strategy) in [
        (None, cm::GENERATOR_TYPE_CUSTOM),
        (Some("NONE"), cm::GENERATOR_TYPE_NONE),
        (Some("AUTO"), cm::GENERATOR_TYPE_AUTO),
        (Some("SEQUENCE"), cm::GENERATOR_TYPE_SEQUENCE),
        (Some("IDENTITY"), cm::GENERATOR_TYPE_IDENTITY),
        (Some("CUSTOM"), cm::GENERATOR_TYPE_CUSTOM),
    ] {
        let builder = ClassMetadataBuilder::new(Arc::new(ClassMetadata::new(
            "Doctrine\\Tests\\Models\\CMS\\CmsUser",
            None,
            None,
        )));
        let mut field = builder.create_field("id", "integer").make_primary_key();

        if let Some(strategy) = strategy {
            field = field.generated_value(strategy);
        }

        field.set_custom_id_generator("stdClass").build().unwrap();

        let metadata = builder.get_class_metadata().read();
        assert_eq!(expected_strategy, metadata.generator_type);
        assert_eq!(
            Some(php_array! { "class" => "stdClass" }),
            metadata.custom_generator_definition
        );
    }
}
