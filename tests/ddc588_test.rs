//! Ticket/DDC588Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite` (its own models).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/DDC588Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use ticket::*;

use crate::{orm, ticket};

#[tokio::test]
async fn testIssue() {
    let em = ticket::set_up(&["DDC588Site"]).await;

    let site = new("DDC588Site");
    orm::set(&site, "name", orm::s("Foo"));
    em.persist(&site).unwrap();
    em.flush().await.unwrap();
    // Following should not result in exception
    em.refresh(&site).await.unwrap();
}
