//! Ticket/DDC2825Test.php at doctrine/orm 00c2fd70da291cca1ec75f4dae5344fe3df588fa,
//! on the servers whose platform supports schemas (`PostgreSQL`;
//! `server.rs`): upstream skips it on the others. The data provider's rows
//! run in one test, each on a new database.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/DDC2825Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use crate::orm::new_object;
use crate::{orm, server};

/// `getTestedClasses()`.
const TESTED_CLASSES: [&str; 4] = [
    "Doctrine\\Tests\\Models\\DDC2825\\ExplicitSchemaAndTable",
    "Doctrine\\Tests\\Models\\DDC2825\\SchemaAndTableInTableName",
    "Doctrine\\Tests\\ORM\\Functional\\Ticket\\DDC2825ClassWithImplicitlyDefinedSchemaAndQuotedTableName",
    "Doctrine\\Tests\\ORM\\Functional\\Ticket\\File",
];

#[tokio::test]
async fn testPersistenceOfEntityWithSchemaMapping() {
    for class_name in TESTED_CLASSES {
        server::on_servers("testPersistenceOfEntityWithSchemaMapping", &[], async |server_em| {
            let em = &server_em.em;
            if !em.get_platform().supports_schemas() {
                eprintln!(
                    "testPersistenceOfEntityWithSchemaMapping: skipped: This test is only useful for databases that support schemas or can emulate them."
                );
                return;
            }
            orm::create_schema_for_models(em, &[class_name]).await.unwrap();

            em.persist(&new_object(class_name)).unwrap();
            em.flush().await.unwrap();
            em.clear().unwrap();

            let all = em
                .get_repository(class_name)
                .unwrap()
                .find_all()
                .await
                .unwrap();
            assert_eq!(1, all.len(), "{class_name}");
        })
        .await;
    }
}
