//! Ticket/GH12674/GH12674Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite`.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH12674/GH12674Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;

use orm::*;
use php2rs_compatibility_tools::php_array;
use php2rs_compatibility_tools::value::{Object, PhpArray, Value};
use php2rs_doctrine_dbal::ParameterTypes;
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use query_log::QueryLog;

use crate::{orm, query_log};

const CATEGORY: &str = "Doctrine\\Tests\\ORM\\Functional\\Ticket\\GH12674\\Category";
const ITEM: &str = "Doctrine\\Tests\\ORM\\Functional\\Ticket\\GH12674\\Item";

/// `$connection->insert($table, $data)`.
async fn insert(em: &Arc<dyn EntityManagerInterface>, table: &str, data: PhpArray) {
    em.get_connection()
        .insert(table, &data, &ParameterTypes::default())
        .await
        .unwrap();
}

fn uninitialized(em: &Arc<dyn EntityManagerInterface>, object: &Object) -> bool {
    em.is_uninitialized_object(&Value::Object(object.clone()))
}

async fn set_up() -> (Arc<dyn EntityManagerInterface>, Arc<QueryLog>) {
    let (em, log) = query_log::set_up_logged(&[CATEGORY, ITEM]).await;

    insert(
        &em,
        "gh12674_category",
        php_array!["id" => "c1", "label" => "Category"],
    )
    .await;
    insert(
        &em,
        "gh12674_item",
        php_array!["id" => 1, "name" => "before", "category_id" => "c1"],
    )
    .await;
    (em, log)
}

async fn find_item(em: &Arc<dyn EntityManagerInterface>) -> Object {
    em.find(ITEM, Value::Int(1))
        .await
        .unwrap()
        .expect("an Item")
}

#[tokio::test]
async fn testToOneProxyOfAnEntityWithAnEmbeddedIdentifierStaysUninitialized() {
    let (em, _log) = set_up().await;
    let item = find_item(&em).await;
    let category = get_object(&item, "category").unwrap();

    assert!(uninitialized(&em, &category));

    // The identifier stays readable, and reading it must not initialize the proxy.
    assert_eq!(
        php_array!["id.value" => "c1"],
        em.get_class_metadata(CATEGORY)
            .unwrap()
            .read()
            .get_identifier_values(&category)
            .unwrap()
    );
    assert!(uninitialized(&em, &category));
}

#[tokio::test]
async fn testFlushDoesNotRewriteAnUnchangedToOneTargetWithAnEmbeddedIdentifier() {
    let (em, log) = set_up().await;
    let item = find_item(&em).await;

    set(&item, "name", s("after"));

    log.reset_and_enable();
    em.flush().await.unwrap();

    let updates: Vec<String> = log
        .queries()
        .into_iter()
        .filter(|sql| sql.starts_with("UPDATE"))
        .collect();

    assert_eq!(["UPDATE gh12674_item SET name = ? WHERE id = ?"], *updates);
}
