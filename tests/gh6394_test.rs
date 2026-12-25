//! Ticket/GH6394Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite` (its own models).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH6394Test.php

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

/// Test the version of an entity can be fetched, when the id field and
/// the id column are different.
#[tokio::test]
async fn testFetchVersionValueForDifferentIdFieldAndColumn() {
    let em = ticket::set_up(&["A", "B"]).await;

    // new A(1)
    let a = new("A");
    set(&a, "id", Value::Int(1));
    em.persist(&a).unwrap();

    // new B($a, 'foo')
    let b = new("B");
    set_obj(&b, "a", &a);
    set(&b, "something", s("foo"));
    em.persist(&b).unwrap();
    em.flush().await.unwrap();

    assert!(Value::Int(1).identical(&get(&b, "version")));

    set(&b, "something", s("bar"));
    em.flush().await.unwrap();

    assert!(Value::Int(2).identical(&get(&b, "version")));
}
