//! Ticket/DDC1787Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite` (its own models).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/DDC1787Test.php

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
async fn testIssue() {
    let em = ticket::set_up(&["DDC1787Foo", "DDC1787Bar"]).await;

    let bar = new("DDC1787Bar");
    let bar2 = new("DDC1787Bar");

    em.persist(&bar).unwrap();
    em.persist(&bar2).unwrap();
    em.flush().await.unwrap();

    assert_eq!(Value::Int(1), get(&bar, "version"));
}
