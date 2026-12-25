//! Ticket/GH12254Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite` (its own models).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH12254Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use ticket::*;

use crate::{orm, ticket};

/// `setUp()`, then `$this->_em = $this->getEntityManager()` on the same
/// connection.
async fn set_up_fresh() -> Arc<dyn EntityManagerInterface> {
    let em = set_up(&["GH12254EntityA"]).await;

    em.persist(&new("GH12254EntityA")).unwrap();
    em.flush().await.unwrap();
    em.clear().unwrap();

    // pretend we are starting afresh
    orm::entity_manager(em.get_connection().clone(), None)
}

/// `findBy([$field => []])`.
async fn find_by_empty(em: &Arc<dyn EntityManagerInterface>, field: &str) -> usize {
    let mut criteria = PhpArray::new();
    criteria.insert(field, Value::Array(PhpArray::new()));
    em.get_repository(&class("GH12254EntityA"))
        .unwrap()
        .find_by(&criteria, None, None, None)
        .await
        .unwrap()
        .len()
}

#[tokio::test]
async fn testFindByEmptyArrayShouldReturnEmptyArray() {
    let em = set_up_fresh().await;
    assert_eq!(0, find_by_empty(&em, "id").await);
}

#[tokio::test]
async fn testFindByInNullableField() {
    let em = set_up_fresh().await;
    assert_eq!(0, find_by_empty(&em, "name").await);
}
