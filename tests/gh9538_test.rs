//! Ticket/GH9538Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite` (its own models).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH9538Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use ticket::*;

use crate::ticket;

#[tokio::test]
async fn testCanRemoveEntityWithReadonlyId() {
    let em = ticket::set_up(&["GH9538EntityA"]).await;
    let entity = new("GH9538EntityA");
    em.persist(&entity).unwrap();
    em.flush().await.unwrap();

    em.remove(&entity).await.unwrap();
    em.flush().await.unwrap();
}
