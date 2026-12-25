//! Ticket/Ticket2481Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite` (its own models).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/Ticket2481Test.php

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
async fn testEmptyInsert() {
    let em = ticket::set_up(&["Ticket2481Product"]).await;
    let test = new("Ticket2481Product");
    em.persist(&test).unwrap();
    em.flush().await.unwrap();

    assert!(matches!(get(&test, "id"), Value::Int(id) if id > 0));
}
