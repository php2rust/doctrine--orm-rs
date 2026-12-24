//! Ticket/DDC381Test.php at doctrine/orm 00c2fd70da291cca1ec75f4dae5344fe3df588fa,
//! on `SQLite` (its own models).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/DDC381Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use orm::get;
use php2rs_compatibility_tools::value::Value;
use php2rs_compatibility_tools::value::constants::Registry;
use php2rs_compatibility_tools::value::serialize::{self, Classes};
use php2rs_doctrine_orm::object::{allow_unserialize, register_method, void_method};
use ticket::*;

use crate::{orm, ticket};

#[tokio::test]
async fn testCallUnserializedProxyMethods() {
    // getOtherMethod(): void {}
    register_method(
        &class("DDC381Entity"),
        "getOtherMethod",
        void_method(|_, _| Ok(())),
    );
    let em = ticket::set_up(&["DDC381Entity"]).await;
    let entity = new("DDC381Entity");

    em.persist(&entity).unwrap();
    em.flush().await.unwrap();
    em.clear().unwrap();
    let persisted_id = get(&entity, "id");

    let entity = em
        .get_reference(&class("DDC381Entity"), persisted_id.clone())
        .await
        .unwrap()
        .unwrap();

    // explicitly load proxy (getId() does not trigger reload of proxy)
    orm::call(&entity, "getOtherMethod", &[]);

    let data = serialize::serialize(&Value::Object(entity));
    // The property is protected.
    assert_eq!(
        "O:49:\"Doctrine\\Tests\\ORM\\Functional\\Ticket\\DDC381Entity\":1:{s:5:\"\0*\0id\";i:1;}",
        data.to_string_lossy()
    );
    let mut classes = Classes::new();
    allow_unserialize(&mut classes, &class("DDC381Entity"));
    let entity = serialize::unserialize(data.as_bytes(), &classes, &Registry::empty()).unwrap();

    assert_eq!(persisted_id, get(&orm::obj(&entity), "id"));
}
