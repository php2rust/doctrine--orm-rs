//! Ticket/GH7068Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite` (its own models).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH7068Test.php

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
async fn testLockModeIsRespected() {
    let em = ticket::set_up(&["SomeEntity"]).await;
    let entity = new("SomeEntity");
    em.persist(&entity).unwrap();
    em.flush().await.unwrap();
    em.clear().unwrap();

    em.find(&class("SomeEntity"), Value::Int(1)).await.unwrap();

    let e = em
        .find_with_lock(
            &class("SomeEntity"),
            Value::Int(1),
            Some(LockMode::PessimisticWrite),
            None,
        )
        .await
        .unwrap_err();
    assert_eq!(
        "Doctrine\\ORM\\TransactionRequiredException", e.class,
        "{e:?}"
    );
}
