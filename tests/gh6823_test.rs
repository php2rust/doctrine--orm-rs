//! Ticket/GH6823Test.php at doctrine/orm 00c2fd70da291cca1ec75f4dae5344fe3df588fa,
//! on `MySQL` (`server.rs`): upstream skips it on other platforms ("This
//! test is useful for all databases, but designed only for mysql.").
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH6823Test.php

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
async fn testCharsetCollationWhenCreatingForeignRelations() {
    server::on_servers(
        "testCharsetCollationWhenCreatingForeignRelations",
        &[],
        async |server_em| {
            let em = &server_em.em;
            if !server::is_mysql_platform(&**em) {
                eprintln!(
                    "testCharsetCollationWhenCreatingForeignRelations: skipped: This test is useful for all databases, but designed only for mysql."
                );
                return;
            }

            orm::create_schema_for_models(
                em,
                &[
                    &format!("{NS}\\GH6823User"),
                    &format!("{NS}\\GH6823Group"),
                    &format!("{NS}\\GH6823Status"),
                ],
            )
            .await
            .unwrap();

            let schema_manager = server_em.connection().create_schema_manager().await.unwrap();
            let options = async |table: &str, column: &str| {
                let table = schema_manager.introspect_table(table).await.unwrap();
                let column = table.get_column(column).unwrap();
                (column.get_charset(), column.get_collation())
            };
            let pair = |charset: &str, collation: &str| {
                (Some(charset.to_owned()), Some(collation.to_owned()))
            };

            // gh6823_user.group_id should use charset ascii and collation
            // ascii_general_ci, because that is what gh6823_group.id falls
            // back to
            assert_eq!(pair("ascii", "ascii_general_ci"), options("gh6823_user", "group_id").await);

            // gh6823_user.status_id should use charset latin1 and collation
            // latin1_bin, because that is what gh6823_status.id uses
            assert_eq!(pair("latin1", "latin1_bin"), options("gh6823_user", "status_id").await);

            // gh6823_user_tags.user_id should use charset utf8mb4 and
            // collation utf8mb4_bin, because that is what gh6823_user.id
            // falls back to
            assert_eq!(
                pair("utf8mb4", "utf8mb4_bin"),
                options("gh6823_user_tags", "user_id").await
            );

            // gh6823_user_tags.tag_id should use charset latin1 and
            // collation latin1_bin, because that is what gh6823_tag.id
            // falls back to
            assert_eq!(
                pair("latin1", "latin1_bin"),
                options("gh6823_user_tags", "tag_id").await
            );
        },
    )
    .await;
}
