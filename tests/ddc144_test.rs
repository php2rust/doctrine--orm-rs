//! Ticket/DDC144Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite` (its own models).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/DDC144Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use orm::*;
use ticket::*;

use crate::{orm, ticket};

#[tokio::test]
async fn testIssue() {
    let em = ticket::set_up(&["DDC144FlowElement", "DDC144Operand"]).await;

    let operand = new("DDC144Operand");
    set(&operand, "property", s("flowValue"));
    set(&operand, "operandProperty", s("operandValue"));

    em.persist(&operand).unwrap();
    em.flush().await.unwrap();

    let found = find(&*em, "DDC144Operand", get(&operand, "id"))
        .await
        .unwrap();
    assert!(same(&operand, &found));
}
