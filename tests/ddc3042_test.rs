//! Ticket/DDC3042Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite` (its own models).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/DDC3042Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use php2rs_doctrine_orm::query::exec::SqlStatements;
use ticket::*;

use crate::ticket;

#[tokio::test]
async fn testSQLGenerationDoesNotProvokeAliasCollisions() {
    let em = ticket::set_up(&["DDC3042Foo", "DDC3042Bar"]).await;

    let SqlStatements::One(sql) = em
        .create_query(&format!(
            "SELECT f, b FROM {NS}DDC3042Foo f JOIN {NS}DDC3042Bar b ON 1 = 1"
        ))
        .get_sql()
        .unwrap()
    else {
        panic!("one statement");
    };

    assert_eq!(
        1,
        sql.matches("field_11").count(),
        "The alias \"field11\" should only appear once in the SQL query."
    );
}
