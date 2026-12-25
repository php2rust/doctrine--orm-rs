//! Ticket/GH6464Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite` (its own models).
//!
//! The regular expression `/INNER JOIN \w+ \w+ INNER JOIN/` is matched by
//! hand.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH6464Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use orm::*;
use php2rs_compatibility_tools::regex as php_regex;
use php2rs_doctrine_orm::query::exec::SqlStatements;
use ticket::*;

use crate::{orm, ticket};

/// `preg_match('/INNER JOIN \w+ \w+ INNER JOIN/', $sql)`.
fn has_inner_join_without_on(sql: &str) -> bool {
    php_regex::Pcre::new(br"/INNER JOIN \w+ \w+ INNER JOIN/")
        .unwrap()
        .is_match(sql.as_bytes())
        .unwrap()
}

/// Verifies that `SqlWalker` generates valid SQL for an INNER JOIN to CTI table
///
/// `SqlWalker` needs to generate nested INNER JOIN statements, otherwise there would be INNER JOIN
/// statements without an ON clause, which are valid on e.g. `MySQL` but rejected by `PostgreSQL`.
#[tokio::test]
async fn testIssue() {
    let em = ticket::set_up(&["GH6464Post", "GH6464User", "GH6464Author"]).await;

    let mut qb = em.create_query_builder();
    qb.select(vec![s("p")])
        .unwrap()
        .from(&class("GH6464Post"), "p", None)
        .unwrap()
        .inner_join(
            &class("GH6464Author"),
            "a",
            Some("ON"),
            Some(s("p.authorId = a.id")),
            None,
        )
        .unwrap();
    let query = qb.get_query().unwrap();

    let SqlStatements::One(sql) = query.get_sql().unwrap() else {
        panic!("one statement");
    };
    assert!(
        !has_inner_join_without_on(&sql),
        "As of GH-6464, every INNER JOIN should have an ON clause, which is missing here: {sql}"
    );

    // Query shouldn't yield a result, yet it shouldn't crash (anymore)
    assert_eq!(list(&query.get_object_result().await.unwrap()).len(), 0);
}
