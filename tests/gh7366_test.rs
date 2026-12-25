//! Ticket/GH7366Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite` (its own models).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH7366Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use orm::*;
use php2rs_compatibility_tools::value::Value;
use php2rs_doctrine_dbal::LockMode;
use ticket::*;

use crate::{orm, ticket};

#[tokio::test]
async fn testOptimisticLockNoExceptionOnFind() {
    let em = ticket::set_up(&["GH7366Entity"]).await;
    // new GH7366Entity('baz')
    let entity = new("GH7366Entity");
    set(&entity, "name", s("baz"));
    em.persist(&entity).unwrap();
    em.flush().await.unwrap();
    em.clear().unwrap();

    let entity = match em
        .find_with_lock(
            &class("GH7366Entity"),
            Value::Int(1),
            Some(LockMode::Optimistic),
            None,
        )
        .await
    {
        Err(e) if e.class == "Doctrine\\ORM\\TransactionRequiredException" => panic!(
            "EntityManager::find() threw TransactionRequiredException with LockMode::OPTIMISTIC"
        ),
        result => result.unwrap().unwrap(),
    };

    // getName()
    assert_loose_eq(&s("baz"), &get(&entity, "name"));
}
