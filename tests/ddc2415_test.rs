//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/DDC2415Test.php
#![allow(non_snake_case)]
#![allow(clippy::unwrap_used, clippy::expect_used, reason = "test helpers")]

use std::fmt::Write as _;
use std::sync::Arc;

use md5::{Digest, Md5};
use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_persistence::mapping::driver::{StaticPHPDriver, StaticPHPDriverPaths};

use crate::{models, orm, ticket};

#[allow(
    clippy::unnecessary_wraps,
    reason = "custom generator callback signature"
)]
fn generate_id(_em: &dyn EntityManagerInterface, entity: Option<&Object>) -> Result<Value, Thrown> {
    let name = orm::get(entity.expect("entity"), "name")
        .to_php_string()
        .expect("name");
    Ok(Value::string(Md5::digest(name.as_bytes()).iter().fold(
        String::with_capacity(32),
        |mut hex, byte| {
            write!(hex, "{byte:02x}").unwrap();
            hex
        },
    )))
}

#[tokio::test]
async fn testTicket() {
    models::register();
    php2rs_doctrine_orm::id::register_custom_generator(
        &ticket::class("DDC2415Generator"),
        generate_id,
    );
    let em = orm::entity_manager_with(orm::connection(), |config| {
        config.set_metadata_driver_impl(Arc::new(StaticPHPDriver::new(
            StaticPHPDriverPaths::Paths(vec![]),
        )));
    });
    let parent = em
        .get_class_metadata(&ticket::class("DDC2415ParentEntity"))
        .unwrap();
    let child = em
        .get_class_metadata(&ticket::class("DDC2415ChildEntity"))
        .unwrap();
    assert_eq!(parent.read().generator_type, child.read().generator_type);
    assert_eq!(
        parent.read().custom_generator_definition,
        child.read().custom_generator_definition
    );
    assert_eq!(
        parent
            .read()
            .custom_generator_definition
            .as_ref()
            .unwrap()
            .get(&"class".into()),
        Some(&Value::string(ticket::class("DDC2415Generator")))
    );
    orm::create_schema(
        &em,
        &[
            &ticket::class("DDC2415ParentEntity"),
            &ticket::class("DDC2415ChildEntity"),
        ],
    )
    .await;
    let first = ticket::new("DDC2415ChildEntity");
    let second = ticket::new("DDC2415ChildEntity");
    orm::set(&first, "name", orm::s("ChildEntity 1"));
    orm::set(&second, "name", orm::s("ChildEntity 2"));
    em.persist(&first).unwrap();
    em.persist(&second).unwrap();
    em.flush().await.unwrap();
    em.clear().unwrap();
    assert_eq!(
        orm::get(&first, "id"),
        orm::s("51908698d220616b3bc8ba06673b951b")
    );
    assert_eq!(
        orm::get(&second, "id"),
        orm::s("39944dcb86f86ce15ae8bcf8546bb0de")
    );
}
