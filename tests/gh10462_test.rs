//! Ticket/GH10462Test.php at doctrine/orm 00c2fd70da291cca1ec75f4dae5344fe3df588fa,
//! on `MySQL` (`server.rs`): upstream skips it on other platforms ("This
//! test is useful for all databases, but designed only for mysql.").
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH10462Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use php2rust_doctrine_dbal::schema::AbstractSchemaManager as _;

use crate::{orm, server};

const NS: &str = "Doctrine\\Tests\\ORM\\Functional\\Ticket";

#[tokio::test]
async fn testCharsetAndCollationOptionsOnDiscriminatedColumn() {
    server::on_servers(
        "testCharsetAndCollationOptionsOnDiscriminatedColumn",
        &[],
        async |server_em| {
            let em = &server_em.em;
            if !server::is_mysql_platform(&**em) {
                eprintln!(
                    "testCharsetAndCollationOptionsOnDiscriminatedColumn: skipped: This test is useful for all databases, but designed only for mysql."
                );
                return;
            }

            orm::create_schema_for_models(
                em,
                &[&format!("{NS}\\GH10462Person"), &format!("{NS}\\GH10462Employee")],
            )
            .await
            .unwrap();
            let schema_manager = server_em.connection().create_schema_manager().await.unwrap();
            let table = schema_manager.introspect_table("gh10462_person").await.unwrap();
            let person_options = table.get_column("discr").unwrap();
            assert_eq!(Some("ascii".to_owned()), person_options.get_charset());
            assert_eq!(Some("ascii_general_ci".to_owned()), person_options.get_collation());
        },
    )
    .await;
}
