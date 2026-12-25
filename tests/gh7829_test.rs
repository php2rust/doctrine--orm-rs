//! Ticket/GH7829Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite` (the cms models), with a logging connection (`tests/common/query_log.rs`).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH7829Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;

use orm::*;
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::tools::pagination::{OffsetPaginator, Window};
use query_log::QueryLog;

use crate::{orm, query_log};

async fn set_up() -> (Arc<dyn EntityManagerInterface>, Arc<QueryLog>) {
    let (em, log) = query_log::set_up_logged(&CMS_MODELS).await;

    let article = cms_article(
        "Skip Limit Subquery",
        "Skip Limit Subquery if not required.",
    );
    em.persist(&article).unwrap();
    em.flush().await.unwrap();
    em.clear().unwrap();
    (em, log)
}

#[tokio::test]
async fn testPaginatorWithLimitSubquery() {
    let (em, log) = set_up().await;
    log.reset_and_enable();

    let query = em.create_query("SELECT a FROM Doctrine\\Tests\\Models\\CMS\\CmsArticle a");

    OffsetPaginator::new(true, Some(false))
        .paginate_window((&query).into(), Window::new(0, 1).unwrap())
        .await
        .unwrap()
        .get_total_count()
        .await
        .unwrap();

    assert_eq!(3, log.queries().len());
}

#[tokio::test]
async fn testPaginatorWithLimitSubquerySkipped() {
    let (em, log) = set_up().await;
    log.reset_and_enable();

    let query = em.create_query("SELECT a FROM Doctrine\\Tests\\Models\\CMS\\CmsArticle a");

    OffsetPaginator::new(false, Some(false))
        .paginate_window((&query).into(), Window::new(0, 1).unwrap())
        .await
        .unwrap()
        .get_total_count()
        .await
        .unwrap();

    assert_eq!(2, log.queries().len());
}
