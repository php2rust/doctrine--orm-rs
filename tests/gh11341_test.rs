//! Ticket/GH11341Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite` (its own models).
//!
//! The data providers' rows run in one test each, every row on a new
//! database. The regular expression `/WHERE [a-z]0_.type IN (...)$/` is
//! checked as the end of the SQL.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH11341Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::regex as php_regex;
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::query::exec::SqlStatements;
use ticket::*;

use crate::{orm, ticket};

/// `setUp()`.
async fn set_up_schema() -> Arc<dyn EntityManagerInterface> {
    set_up(&[
        "IntegerBaseClass",
        "IntegerFooEntity",
        "IntegerBarEntity",
        "StringAsIntBaseClass",
        "StringAsIntFooEntity",
        "StringAsIntBarEntity",
        "StringBaseClass",
        "StringFooEntity",
        "StringBarEntity",
    ])
    .await
}

/// `dqlStatements()`: the class and the values of `IN (...)`.
const DQL_STATEMENTS: [(&str, &str); 9] = [
    ("IntegerBaseClass", "1, 2"),
    ("IntegerFooEntity", "1"),
    ("IntegerBarEntity", "2"),
    ("StringAsIntBaseClass", "'1', '2'"),
    ("StringAsIntFooEntity", "'1'"),
    ("StringAsIntBarEntity", "'2'"),
    ("StringBaseClass", "'1', '2'"),
    ("StringFooEntity", "'1'"),
    ("StringBarEntity", "'2'"),
];

/// `assertMatchesRegularExpression('/WHERE [a-z]0_.type IN \(...\)$/', $sql)`,
/// with the provider's values quoted into the pattern.
fn matches_discriminator_values(sql: &str, values: &str) -> bool {
    let pattern = format!(
        r"/WHERE [a-z]0_.type IN \({}\)$/",
        php_regex::preg_quote(values.as_bytes(), Some(b'/'))
            .iter()
            .map(|&b| char::from(b))
            .collect::<String>()
    );
    php_regex::Pcre::new(pattern.as_bytes())
        .unwrap()
        .is_match(sql.as_bytes())
        .unwrap()
}

#[tokio::test]
async fn testDiscriminatorValue() {
    for (short, values) in DQL_STATEMENTS {
        let em = set_up_schema().await;
        let dql = format!("SELECT e FROM {} e", class(short));
        let query = em.create_query(&dql);
        let SqlStatements::One(sql) = query.get_sql().unwrap() else {
            panic!("one statement");
        };

        assert!(matches_discriminator_values(&sql, values), "{sql}");
    }
}

/// `dqlStatementsForInstanceOf()`.
const DQL_STATEMENTS_FOR_INSTANCE_OF: [(&str, &str); 3] = [
    ("IntegerBaseClass", "IntegerFooEntity"),
    ("StringBaseClass", "StringFooEntity"),
    ("StringAsIntBaseClass", "StringAsIntFooEntity"),
];

#[tokio::test]
async fn testInstanceOf() {
    for (base_class, inherited_class) in DQL_STATEMENTS_FOR_INSTANCE_OF {
        let em = set_up_schema().await;
        em.persist(&new(inherited_class)).unwrap();
        em.flush().await.unwrap();

        let base_class_name = class(base_class);
        let dql =
            format!("SELECT p FROM {base_class_name} p WHERE p INSTANCE OF {base_class_name}");

        let query = em.create_query(&dql);
        let result = orm::list(&query.get_object_result().await.unwrap());

        assert_eq!(1, result.len());
        for entity in &result {
            assert_instance_of(base_class, entity);
        }
    }
}
