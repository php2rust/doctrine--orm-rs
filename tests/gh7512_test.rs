//! Ticket/GH7512Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite` (its own models).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH7512Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use php2rs_compatibility_tools::value::{PhpArray, Value};
use ticket::*;

use crate::{orm, ticket};

#[tokio::test]
async fn testFindEntityByAssociationPropertyJoinedChildWithClearMetadata() {
    let em = ticket::set_up(&["GH7512EntityA", "GH7512EntityB", "GH7512EntityC"]).await;
    em.persist(&new("GH7512EntityA")).unwrap();
    em.persist(&new("GH7512EntityC")).unwrap();
    em.flush().await.unwrap();
    em.clear().unwrap();

    // pretend we are starting afresh
    let em = orm::entity_manager(em.get_connection().clone(), None);
    let mut criteria = PhpArray::new();
    criteria.insert("entityA", Value::Object(new("GH7512EntityB")));
    let result = em
        .get_repository(&class("GH7512EntityC"))
        .unwrap()
        .find_by(&criteria, None, None, None)
        .await
        .unwrap();
    assert!(result.is_empty());
}
