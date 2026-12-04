//! Ticket/DDC2182Test.php at doctrine/orm 00c2fd70da291cca1ec75f4dae5344fe3df588fa,
//! on `MySQL` (`server.rs`): upstream skips it on other platforms. The
//! DBAL port gives DBAL 4.3's SQL (`PRIMARY KEY (id)`); the upstream test
//! also accepts the older form.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/DDC2182Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use php2rust_doctrine_orm::tools::schema_tool::SchemaTool;
use server::assert_one_of;

use crate::server;

const NS: &str = "Doctrine\\Tests\\ORM\\Functional\\Ticket";

#[tokio::test]
async fn testPassColumnOptionsToJoinColumns() {
    server::on_servers("testPassColumnOptionsToJoinColumns", &[], async |server_em| {
        let em = &server_em.em;
        if !server::is_mysql_platform(&**em) {
            eprintln!(
                "testPassColumnOptionsToJoinColumns: skipped: This test is useful for all databases, but designed only for mysql."
            );
            return;
        }

        let sql = SchemaTool::new(em)
            .get_create_schema_sql(&[
                em.get_class_metadata(&format!("{NS}\\DDC2182OptionParent")).unwrap(),
                em.get_class_metadata(&format!("{NS}\\DDC2182OptionChild")).unwrap(),
            ])
            .unwrap();
        assert_one_of(&sql[0], &[
            // DBAL < 4.3
            "CREATE TABLE DDC2182OptionParent (id INT UNSIGNED NOT NULL, PRIMARY KEY(id)) DEFAULT CHARACTER SET utf8mb4 COLLATE `utf8mb4_unicode_ci` ENGINE = InnoDB",
            // DBAL 4.3 (see https://github.com/doctrine/dbal/pull/6864)
            "CREATE TABLE DDC2182OptionParent (id INT UNSIGNED NOT NULL, PRIMARY KEY (id)) DEFAULT CHARACTER SET utf8mb4 COLLATE `utf8mb4_unicode_ci` ENGINE = InnoDB",
        ]);
        assert_one_of(&sql[1], &[
            // DBAL < 4.3
            "CREATE TABLE DDC2182OptionChild (id VARCHAR(255) NOT NULL, parent_id INT UNSIGNED DEFAULT NULL, INDEX IDX_B314D4AD727ACA70 (parent_id), PRIMARY KEY(id)) DEFAULT CHARACTER SET utf8mb4 COLLATE `utf8mb4_unicode_ci` ENGINE = InnoDB",
            // DBAL 4.3 (see https://github.com/doctrine/dbal/pull/6864)
            "CREATE TABLE DDC2182OptionChild (id VARCHAR(255) NOT NULL, parent_id INT UNSIGNED DEFAULT NULL, INDEX IDX_B314D4AD727ACA70 (parent_id), PRIMARY KEY (id)) DEFAULT CHARACTER SET utf8mb4 COLLATE `utf8mb4_unicode_ci` ENGINE = InnoDB",
        ]);
        assert_one_of(&sql[2], &[
            // DBAL < 4.3
            "ALTER TABLE DDC2182OptionChild ADD CONSTRAINT FK_B314D4AD727ACA70 FOREIGN KEY (parent_id) REFERENCES DDC2182OptionParent (id)",
            // DBAL 4.5
            "ALTER TABLE DDC2182OptionChild ADD FOREIGN KEY (parent_id) REFERENCES DDC2182OptionParent (id)",
        ]);
    })
    .await;
}
