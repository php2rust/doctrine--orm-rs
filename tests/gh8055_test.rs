//! Ticket/GH8055Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite` (its own models).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH8055Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use orm::*;
use ticket::*;

use crate::{orm, ticket};

#[tokio::test]
async fn testNumericDescriminatorColumn() {
    let em = ticket::set_up(&["GH8055BaseClass", "GH8055SubClass"]).await;
    let entity = new("GH8055SubClass");
    set(&entity, "value", s("test"));
    em.persist(&entity).unwrap();
    em.flush().await.unwrap();
    em.clear().unwrap();

    let repository = em.get_repository(&class("GH8055SubClass")).unwrap();
    let hydrated = repository.find(get(&entity, "id")).await.unwrap().unwrap();

    assert!(s("test").identical(&get(&hydrated, "value")));
}
