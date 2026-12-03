//! SchemaTool/DDC214Test.php at doctrine/orm 00c2fd70da291cca1ec75f4dae5344fe3df588fa,
//! on `MySQL` and `PostgreSQL` (`server.rs`): upstream skips it on
//! `SQLite` ("SQLite does not support ALTER TABLE statements.").
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/SchemaTool/DDC214Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;

use company::{
    COMPANY_AUCTION, COMPANY_CAR, COMPANY_EMPLOYEE, COMPANY_EVENT, COMPANY_MANAGER,
    COMPANY_ORGANIZATION, COMPANY_PERSON, COMPANY_RAFFLE,
};
use orm::{CMS_ADDRESS, CMS_ARTICLE, CMS_EMAIL, CMS_GROUP, CMS_PHONENUMBER, CMS_TAG, CMS_USER};
use php2rust_doctrine_dbal::schema::{AbstractSchemaManager as _, ComparatorConfig};
use php2rust_doctrine_orm::mapping::ClassMetadata;
use php2rust_doctrine_orm::tools::schema_tool::SchemaTool;

use crate::{company, orm, server};

#[tokio::test]
async fn testCmsAddressModel() {
    assert_created_schema_needs_no_updates(
        "testCmsAddressModel",
        // `cms_users_tags` references `cms_tags`: upstream's suite has
        // created the `cms` model set before this test (the class's
        // warning), and here each test has a new database.
        &[CMS_TAG],
        &[
            CMS_USER,
            CMS_PHONENUMBER,
            CMS_ADDRESS,
            CMS_GROUP,
            CMS_ARTICLE,
            CMS_EMAIL,
        ],
    )
    .await;
}

#[tokio::test]
async fn testCompanyModel() {
    assert_created_schema_needs_no_updates(
        "testCompanyModel",
        &[],
        &[
            COMPANY_PERSON,
            COMPANY_EMPLOYEE,
            COMPANY_MANAGER,
            COMPANY_ORGANIZATION,
            COMPANY_EVENT,
            COMPANY_AUCTION,
            COMPANY_RAFFLE,
            COMPANY_CAR,
        ],
    )
    .await;
}

async fn assert_created_schema_needs_no_updates(test: &str, existing: &[&str], classes: &[&str]) {
    server::on_servers(test, existing, async |server_em| {
        let em = &server_em.em;
        orm::create_schema_for_models(em, classes).await.unwrap();

        let sm = server_em
            .connection()
            .create_schema_manager()
            .await
            .unwrap();

        let from_schema = sm.introspect_schema().await.unwrap();
        let metadata: Vec<Arc<ClassMetadata>> = classes
            .iter()
            .map(|class| em.get_class_metadata(class).unwrap())
            .collect();
        let to_schema = SchemaTool::new(em)
            .get_schema_from_metadata(&metadata)
            .unwrap();

        let comparator = sm
            .create_comparator_with(ComparatorConfig::default().with_report_modified_indexes(false))
            .await
            .unwrap();

        let schema_diff = comparator
            .compare_schemas(&from_schema, &to_schema)
            .unwrap();

        let sql = server_em
            .connection()
            .get_database_platform()
            .await
            .unwrap()
            .get_alter_schema_sql(&schema_diff)
            .unwrap();

        let sql: Vec<String> = sql
            .into_iter()
            .filter(|sql| !sql.contains("DROP"))
            .collect();

        assert_eq!(0, sql.len(), "SQL: {}", sql.join("\n"));
    })
    .await;
}
