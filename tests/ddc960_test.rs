//! Ticket/DDC960Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite` (its own models).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/DDC960Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use orm::*;
use php2rs_compatibility_tools::value::Value;
use ticket::*;

use crate::{orm, ticket};

#[tokio::test]
async fn testUpdateRootVersion() {
    let em = ticket::set_up(&["DDC960Root", "DDC960Child"]).await;

    let child = new("DDC960Child");
    set(&child, "name", s("Test"));
    em.persist(&child).unwrap();
    em.flush().await.unwrap();

    set(&child, "name", s("Test2"));

    em.flush().await.unwrap();

    assert_loose_eq(&Value::Int(2), &get(&child, "version"));
}
