//! SchemaTool/PostgreSqlSchemaToolTest.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `PostgreSQL` (`server.rs`): upstream skips it on other platforms.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/SchemaTool/PostgreSqlSchemaToolTest.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::Value;
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::mapping::ClassMetadata;
use php2rs_doctrine_orm::tools::schema_tool::SchemaTool;

use crate::server;

const NS: &str = "Doctrine\\Tests\\ORM\\Functional\\SchemaTool";

/// `setUp()`: the `PostgreSQL` entity manager, or `None` (skipped).
async fn set_up(test: &str) -> Option<server::ServerEm> {
    let server_em = server::set_up(test, server::Server::PgSql, &[]).await?;
    if !server::is_postgresql_platform(&*server_em.em) {
        eprintln!("{test}: skipped: The PostgreSqlSchemaToolTest requires the use of postgresql.");
        return None;
    }
    Some(server_em)
}

fn metadata(em: &Arc<dyn EntityManagerInterface>, classes: &[&str]) -> Vec<Arc<ClassMetadata>> {
    classes
        .iter()
        .map(|class| em.get_class_metadata(&format!("{NS}\\{class}")).unwrap())
        .collect()
}

#[tokio::test]
async fn testUpdateSchemaWithPostgreSQLSchema() {
    let Some(server_em) = set_up("testUpdateSchemaWithPostgreSQLSchema").await else {
        return;
    };
    let em = &server_em.em;
    let sql = SchemaTool::new(em)
        .get_update_schema_sql(&metadata(em, &["DDC1657Screen", "DDC1657Avatar"]))
        .await
        .unwrap();
    let sql: Vec<String> = sql
        .into_iter()
        .filter(|sql| sql.starts_with("DROP SEQUENCE stonewood."))
        .collect();

    assert_eq!(0, sql.len(), "{}", sql.join("\n"));
}

#[tokio::test]
async fn testSetDeferrableForeignKey() {
    let Some(server_em) = set_up("testSetDeferrableForeignKey").await else {
        return;
    };
    let em = &server_em.em;
    let schema = SchemaTool::new(em)
        .get_schema_from_metadata(&metadata(em, &["EntityWithSelfReferencingAssociation"]))
        .unwrap();

    let table = schema
        .get_table("entitywithselfreferencingassociation")
        .unwrap();
    let fks: Vec<_> = table.get_foreign_keys().values().collect();

    assert_eq!(1, fks.len());

    assert_eq!(Value::Bool(true), fks[0].get_option("deferrable"));
}
