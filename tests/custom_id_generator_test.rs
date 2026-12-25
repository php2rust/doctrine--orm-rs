//! On `SQLite` (its own models; the generator class is a Rust fn).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/CustomIdGeneratorTest.php

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]
#![allow(non_snake_case)]

use php2rs_compatibility_tools::php_array;
use php2rs_compatibility_tools::value::Value;
use php2rs_doctrine_orm::id::{self, IdGenerator};

use crate::orm;

const NS: &str = "Doctrine\\Tests\\ORM\\Functional\\";

#[tokio::test]
async fn testCustomGeneratorWithoutStrategy() {
    let generator = format!("{NS}FixedIdGenerator");
    id::register_custom_generator(&generator, |_, _| Ok(Value::Int(42)));

    for (entity_class, root) in [
        ("CustomGeneratedEntity", "CustomGeneratedEntity"),
        ("CustomGeneratedChild", "CustomGeneratedChild"),
        (
            "CustomGeneratedInheritanceChild",
            "CustomGeneratedInheritanceParent",
        ),
    ] {
        let entity_class = format!("{NS}{entity_class}");
        let em = orm::set_up(&[&format!("{NS}{root}")]).await;
        let metadata = em.get_class_metadata(&entity_class).unwrap();
        assert_eq!(format!("{NS}{root}"), metadata.read().root_entity_name);

        let entity = orm::new_object(&entity_class);
        em.persist(&entity).unwrap();
        em.flush().await.unwrap();
        em.clear().unwrap();

        assert_eq!(
            Some(generator.as_str()),
            metadata
                .read()
                .id_generator
                .as_ref()
                .map(IdGenerator::class_name)
        );
        assert_eq!(
            php_array! { "id" => 42 },
            metadata.read().get_identifier_values(&entity).unwrap()
        );
        let found = em.find(&entity_class, Value::Int(42)).await.unwrap();
        assert!(found.unwrap().instance_of(&entity_class));
    }
}
