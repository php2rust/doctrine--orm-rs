//! Ticket/GH12674/GH12674PartialCollectionTest.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite`.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH12674/GH12674PartialCollectionTest.php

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

use crate::{orm, query_log};

const POST: &str = "Doctrine\\Tests\\ORM\\Functional\\Ticket\\GH12674\\Post";
const TAG: &str = "Doctrine\\Tests\\ORM\\Functional\\Ticket\\GH12674\\Tag";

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

#[tokio::test]
async fn testFetchJoiningACollectionIntoPartialObjectsDoesNotInitializeThem() {
    // setUp()
    let (em, log) = query_log::set_up_logged(&[POST, TAG]).await;
    insert(&em, "gh12674_tag", php_array!["id" => 1, "name" => "tag"]).await;

    for id in 1..=3 {
        insert(
            &em,
            "gh12674_post",
            php_array!["id" => id, "title" => format!("Post {id}"), "body" => "body"],
        )
        .await;
        insert(
            &em,
            "gh12674_post_tag",
            php_array!["post_id" => id, "tag_id" => 1],
        )
        .await;
    }

    log.reset_and_enable();

    let posts = em
        .create_query(&format!(
            "SELECT PARTIAL p.{{id, title}}, t FROM {POST} p LEFT JOIN p.tags t ORDER BY p.id"
        ))
        .get_object_result()
        .await
        .unwrap();

    // Without the fix, the hydrator reads the collection property through the property accessor,
    // which initializes each partial object and runs one extra query per row.
    assert_eq!(1, log.queries().len());
    let posts = list(&posts);
    assert_eq!(3, posts.len());

    for post in &posts {
        let post = obj(post);
        assert!(uninitialized(&em, &post));
        assert_eq!(1, count_of(&post, "tags").await);
    }
}
