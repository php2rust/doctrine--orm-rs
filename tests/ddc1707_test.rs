//! Ticket/DDC1707Test.php at doctrine/orm 00c2fd70da291cca1ec75f4dae5344fe3df588fa,
//! on `SQLite` (its own models).
//! `onPostLoad()` is the model's method (`common/model_methods.rs`).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/DDC1707Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use orm::*;
use php2rs_compatibility_tools::value::Value;
use php2rs_doctrine_orm::events;
use ticket::*;

use crate::{orm, ticket};

#[tokio::test]
async fn testPostLoadOnChild() {
    let em = ticket::set_up(&["DDC1707Base", "DDC1707Child"]).await;

    let class = em.get_class_metadata(&class("DDC1707Child")).unwrap();
    let entity = new("DDC1707Child");
    class
        .read()
        .invoke_lifecycle_callbacks(events::POST_LOAD, &entity)
        .unwrap();

    assert_eq!(Value::Bool(true), get(&entity, "postLoad"));
}
