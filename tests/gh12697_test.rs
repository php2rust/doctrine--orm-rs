//! Ticket/GH12697Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite`.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH12697Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use orm::*;
use php2rs_doctrine_orm::tools::pagination::{OffsetPaginator, Window};

use crate::orm;

const PARENT: &str = "Doctrine\\Tests\\ORM\\Functional\\Ticket\\GH12697Parent";
const CHILD: &str = "Doctrine\\Tests\\ORM\\Functional\\Ticket\\GH12697Child";

#[tokio::test]
async fn testPaginatorWithNestedSubSelect() {
    // setUp()
    let em = orm::set_up(&[PARENT, CHILD]).await;

    for _ in 0..2 {
        let parent = new_object(PARENT);
        em.persist(&parent).unwrap();

        for (name, score) in [("b", 0), ("a", 1)] {
            let child = new_object(CHILD);
            set_obj(&child, "parent", &parent);
            set(&child, "name", s(name));
            set(&child, "score", score);
            em.persist(&child).unwrap();
        }
    }

    em.flush().await.unwrap();
    em.clear().unwrap();

    let dql = format!(
        "SELECT p FROM {PARENT} p \
         LEFT JOIN p.children c \
         WHERE p IN ( \
           SELECT p2 FROM {PARENT} p2 \
           LEFT JOIN p2.children c2 \
           WHERE NOT EXISTS ( \
             SELECT 1 FROM {CHILD} x \
             WHERE x.parent = p2 AND x.score > c2.score \
           ) \
           AND c2.name = :name \
         ) \
         ORDER BY c.name ASC"
    );

    let query = em.create_query(&dql);
    query.set_parameter("name", s("a"), None);

    let page = OffsetPaginator::new(true, None)
        .paginate_window((&query).into(), Window::new(0, 15).unwrap())
        .await
        .unwrap();

    assert_eq!(2, page.count());
}
