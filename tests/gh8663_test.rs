//! Ticket/GH8663Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite` (its own models).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH8663Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use php2rs_compatibility_tools::value::Value;
use php2rs_doctrine_dbal::LockMode;
use ticket::*;

use crate::ticket;

#[tokio::test]
async fn testDeletedEntity() {
    let em = ticket::set_up(&["GH8663VersionedEntity"]).await;
    let result = em
        .find_with_lock(
            &class("GH8663VersionedEntity"),
            Value::Int(1),
            Some(LockMode::Optimistic),
            None,
        )
        .await
        .unwrap();

    assert!(result.is_none());
}
