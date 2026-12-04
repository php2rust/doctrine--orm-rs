//! SchemaTool/MySqlSchemaToolTest.php at doctrine/orm 00c2fd70da291cca1ec75f4dae5344fe3df588fa,
//! on `MySQL` (`server.rs`): upstream skips it on other platforms.
//! `testGetCreateSchemaSql4` is valid for doctrine/dbal 3 only (upstream
//! skips it on DBAL 4).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/SchemaTool/MySqlSchemaToolTest.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;

use orm::{CMS_ADDRESS, CMS_EMAIL, CMS_GROUP, CMS_PHONENUMBER, CMS_TAG, CMS_USER};
use php2rust_doctrine_dbal::schema::{AbstractSchemaManager as _, Index, IndexType, Table};
use php2rust_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rust_doctrine_orm::mapping::ClassMetadata;
use php2rust_doctrine_orm::tools::schema_tool::SchemaTool;
use server::assert_one_of;

use crate::{orm, server};

const NS: &str = "Doctrine\\Tests\\ORM\\Functional\\SchemaTool";
const DECIMAL_MODEL: &str = "Doctrine\\Tests\\Models\\Generic\\DecimalModel";
const BOOLEAN_MODEL: &str = "Doctrine\\Tests\\Models\\Generic\\BooleanModel";

/// `setUp()`, then `body` on `MySQL` (skipped on other platforms).
async fn on_mysql(test: &str, body: impl AsyncFn(&server::ServerEm)) {
    let Some(server_em) = server::set_up(test, server::Server::MySql, &[]).await else {
        return;
    };
    if !server::is_mysql_platform(&*server_em.em) {
        eprintln!("{test}: skipped: The MySqlSchemaToolTest requires the use of mysql.");
        return;
    }
    server_em.log.reset_and_enable();
    body(&server_em).await;
}

fn metadata(em: &Arc<dyn EntityManagerInterface>, classes: &[&str]) -> Vec<Arc<ClassMetadata>> {
    classes
        .iter()
        .map(|class| em.get_class_metadata(class).unwrap())
        .collect()
}

#[tokio::test]
async fn testGetCreateSchemaSql() {
    on_mysql("testGetCreateSchemaSql", async |server_em| {
        let em = &server_em.em;
        let classes = metadata(
            em,
            &[CMS_GROUP, CMS_USER, CMS_TAG, CMS_ADDRESS, CMS_EMAIL, CMS_PHONENUMBER],
        );

        let tool = SchemaTool::new(em);
        let sql = tool.get_create_schema_sql(&classes).unwrap();

            assert_one_of(&sql[0], &[
                // DBAL < 4.3
                "CREATE TABLE cms_groups (id INT AUTO_INCREMENT NOT NULL, name VARCHAR(50) NOT NULL, PRIMARY KEY(id)) DEFAULT CHARACTER SET utf8mb4 COLLATE `utf8mb4_unicode_ci` ENGINE = InnoDB",
                // DBAL 4.3 (see https://github.com/doctrine/dbal/pull/6864)
                "CREATE TABLE cms_groups (id INT AUTO_INCREMENT NOT NULL, name VARCHAR(50) NOT NULL, PRIMARY KEY (id)) DEFAULT CHARACTER SET utf8mb4 COLLATE `utf8mb4_unicode_ci` ENGINE = InnoDB",
            ]);
            assert_one_of(&sql[1], &[
                // DBAL 3
                "CREATE TABLE cms_users (id INT AUTO_INCREMENT NOT NULL, email_id INT DEFAULT NULL, status VARCHAR(50) DEFAULT NULL, username VARCHAR(255) NOT NULL, name VARCHAR(255) NOT NULL, UNIQUE INDEX UNIQ_3AF03EC5F85E0677 (username), UNIQUE INDEX UNIQ_3AF03EC5A832C1C9 (email_id), PRIMARY KEY(id)) DEFAULT CHARACTER SET utf8mb4 COLLATE `utf8mb4_unicode_ci` ENGINE = InnoDB",
                // DBAL 4 (see https://github.com/doctrine/dbal/pull/4777)
                "CREATE TABLE cms_users (id INT AUTO_INCREMENT NOT NULL, status VARCHAR(50) DEFAULT NULL, username VARCHAR(255) NOT NULL, name VARCHAR(255) NOT NULL, email_id INT DEFAULT NULL, UNIQUE INDEX UNIQ_3AF03EC5F85E0677 (username), UNIQUE INDEX UNIQ_3AF03EC5A832C1C9 (email_id), PRIMARY KEY(id)) DEFAULT CHARACTER SET utf8mb4 COLLATE `utf8mb4_unicode_ci` ENGINE = InnoDB",
                // DBAL 4.3 (see https://github.com/doctrine/dbal/pull/6864)
                "CREATE TABLE cms_users (id INT AUTO_INCREMENT NOT NULL, status VARCHAR(50) DEFAULT NULL, username VARCHAR(255) NOT NULL, name VARCHAR(255) NOT NULL, email_id INT DEFAULT NULL, UNIQUE INDEX UNIQ_3AF03EC5F85E0677 (username), UNIQUE INDEX UNIQ_3AF03EC5A832C1C9 (email_id), PRIMARY KEY (id)) DEFAULT CHARACTER SET utf8mb4 COLLATE `utf8mb4_unicode_ci` ENGINE = InnoDB",
            ]);
            assert_one_of(&sql[2], &[
                // DBAL < 4.3
                "CREATE TABLE cms_users_groups (user_id INT NOT NULL, group_id INT NOT NULL, INDEX IDX_7EA9409AA76ED395 (user_id), INDEX IDX_7EA9409AFE54D947 (group_id), PRIMARY KEY(user_id, group_id)) DEFAULT CHARACTER SET utf8mb4 COLLATE `utf8mb4_unicode_ci` ENGINE = InnoDB",
                // DBAL 4.3 (see https://github.com/doctrine/dbal/pull/6864)
                "CREATE TABLE cms_users_groups (user_id INT NOT NULL, group_id INT NOT NULL, INDEX IDX_7EA9409AA76ED395 (user_id), INDEX IDX_7EA9409AFE54D947 (group_id), PRIMARY KEY (user_id, group_id)) DEFAULT CHARACTER SET utf8mb4 COLLATE `utf8mb4_unicode_ci` ENGINE = InnoDB",
            ]);
            assert_one_of(&sql[3], &[
                // DBAL < 4.3
                "CREATE TABLE cms_users_tags (user_id INT NOT NULL, tag_id INT NOT NULL, INDEX IDX_93F5A1ADA76ED395 (user_id), INDEX IDX_93F5A1ADBAD26311 (tag_id), PRIMARY KEY(user_id, tag_id)) DEFAULT CHARACTER SET utf8mb4 COLLATE `utf8mb4_unicode_ci` ENGINE = InnoDB",
                // DBAL 4.3 (see https://github.com/doctrine/dbal/pull/6864)
                "CREATE TABLE cms_users_tags (user_id INT NOT NULL, tag_id INT NOT NULL, INDEX IDX_93F5A1ADA76ED395 (user_id), INDEX IDX_93F5A1ADBAD26311 (tag_id), PRIMARY KEY (user_id, tag_id)) DEFAULT CHARACTER SET utf8mb4 COLLATE `utf8mb4_unicode_ci` ENGINE = InnoDB",
            ]);
            assert_one_of(&sql[4], &[
                // DBAL < 4.3
                "CREATE TABLE cms_tags (id INT AUTO_INCREMENT NOT NULL, tag_name VARCHAR(50) DEFAULT NULL, PRIMARY KEY(id)) DEFAULT CHARACTER SET utf8mb4 COLLATE `utf8mb4_unicode_ci` ENGINE = InnoDB",
                // DBAL 4.3 (see https://github.com/doctrine/dbal/pull/6864)
                "CREATE TABLE cms_tags (id INT AUTO_INCREMENT NOT NULL, tag_name VARCHAR(50) DEFAULT NULL, PRIMARY KEY (id)) DEFAULT CHARACTER SET utf8mb4 COLLATE `utf8mb4_unicode_ci` ENGINE = InnoDB",
            ]);
            assert_one_of(&sql[5], &[
                // DBAL 3
                "CREATE TABLE cms_addresses (id INT AUTO_INCREMENT NOT NULL, user_id INT DEFAULT NULL, country VARCHAR(50) NOT NULL, zip VARCHAR(50) NOT NULL, city VARCHAR(50) NOT NULL, UNIQUE INDEX UNIQ_ACAC157BA76ED395 (user_id), PRIMARY KEY(id)) DEFAULT CHARACTER SET utf8mb4 COLLATE `utf8mb4_unicode_ci` ENGINE = InnoDB",
                // DBAL 4 (see https://github.com/doctrine/dbal/pull/4777)
                "CREATE TABLE cms_addresses (id INT AUTO_INCREMENT NOT NULL, country VARCHAR(50) NOT NULL, zip VARCHAR(50) NOT NULL, city VARCHAR(50) NOT NULL, user_id INT DEFAULT NULL, UNIQUE INDEX UNIQ_ACAC157BA76ED395 (user_id), PRIMARY KEY(id)) DEFAULT CHARACTER SET utf8mb4 COLLATE `utf8mb4_unicode_ci` ENGINE = InnoDB",
                // DBAL 4.3 (see https://github.com/doctrine/dbal/pull/6864)
                "CREATE TABLE cms_addresses (id INT AUTO_INCREMENT NOT NULL, country VARCHAR(50) NOT NULL, zip VARCHAR(50) NOT NULL, city VARCHAR(50) NOT NULL, user_id INT DEFAULT NULL, UNIQUE INDEX UNIQ_ACAC157BA76ED395 (user_id), PRIMARY KEY (id)) DEFAULT CHARACTER SET utf8mb4 COLLATE `utf8mb4_unicode_ci` ENGINE = InnoDB",
            ]);
            assert_one_of(&sql[6], &[
                // DBAL < 4.3
                "CREATE TABLE cms_emails (id INT AUTO_INCREMENT NOT NULL, email VARCHAR(250) NOT NULL, PRIMARY KEY(id)) DEFAULT CHARACTER SET utf8mb4 COLLATE `utf8mb4_unicode_ci` ENGINE = InnoDB",
                // DBAL 4.3 (see https://github.com/doctrine/dbal/pull/6864)
                "CREATE TABLE cms_emails (id INT AUTO_INCREMENT NOT NULL, email VARCHAR(250) NOT NULL, PRIMARY KEY (id)) DEFAULT CHARACTER SET utf8mb4 COLLATE `utf8mb4_unicode_ci` ENGINE = InnoDB",
            ]);
            assert_one_of(&sql[7], &[
                // DBAL < 4.3
                "CREATE TABLE cms_phonenumbers (phonenumber VARCHAR(50) NOT NULL, user_id INT DEFAULT NULL, INDEX IDX_F21F790FA76ED395 (user_id), PRIMARY KEY(phonenumber)) DEFAULT CHARACTER SET utf8mb4 COLLATE `utf8mb4_unicode_ci` ENGINE = InnoDB",
                // DBAL 4.3 (see https://github.com/doctrine/dbal/pull/6864)
                "CREATE TABLE cms_phonenumbers (phonenumber VARCHAR(50) NOT NULL, user_id INT DEFAULT NULL, INDEX IDX_F21F790FA76ED395 (user_id), PRIMARY KEY (phonenumber)) DEFAULT CHARACTER SET utf8mb4 COLLATE `utf8mb4_unicode_ci` ENGINE = InnoDB",
            ]);
            assert_one_of(&sql[8], &[
                // DBAL < 4.5
                "ALTER TABLE cms_users ADD CONSTRAINT FK_3AF03EC5A832C1C9 FOREIGN KEY (email_id) REFERENCES cms_emails (id)",
                // DBAL 4.5
                "ALTER TABLE cms_users ADD FOREIGN KEY (email_id) REFERENCES cms_emails (id)",
            ]);
            assert_one_of(&sql[9], &[
                // DBAL < 4.5
                "ALTER TABLE cms_users_groups ADD CONSTRAINT FK_7EA9409AA76ED395 FOREIGN KEY (user_id) REFERENCES cms_users (id)",
                // DBAL 4.5
                "ALTER TABLE cms_users_groups ADD FOREIGN KEY (user_id) REFERENCES cms_users (id)",
            ]);
            assert_one_of(&sql[10], &[
                // DBAL < 4.5
                "ALTER TABLE cms_users_groups ADD CONSTRAINT FK_7EA9409AFE54D947 FOREIGN KEY (group_id) REFERENCES cms_groups (id)",
                // DBAL 4.5
                "ALTER TABLE cms_users_groups ADD FOREIGN KEY (group_id) REFERENCES cms_groups (id)",
            ]);
            assert_one_of(&sql[11], &[
                // DBAL < 4.5
                "ALTER TABLE cms_users_tags ADD CONSTRAINT FK_93F5A1ADA76ED395 FOREIGN KEY (user_id) REFERENCES cms_users (id)",
                // DBAL 4.5
                "ALTER TABLE cms_users_tags ADD FOREIGN KEY (user_id) REFERENCES cms_users (id)",
            ]);
            assert_one_of(&sql[12], &[
                // DBAL < 4.5
                "ALTER TABLE cms_users_tags ADD CONSTRAINT FK_93F5A1ADBAD26311 FOREIGN KEY (tag_id) REFERENCES cms_tags (id)",
                // DBAL 4.5
                "ALTER TABLE cms_users_tags ADD FOREIGN KEY (tag_id) REFERENCES cms_tags (id)",
            ]);
            assert_one_of(&sql[13], &[
                // DBAL < 4.5
                "ALTER TABLE cms_addresses ADD CONSTRAINT FK_ACAC157BA76ED395 FOREIGN KEY (user_id) REFERENCES cms_users (id)",
                // DBAL 4.5
                "ALTER TABLE cms_addresses ADD FOREIGN KEY (user_id) REFERENCES cms_users (id)",
            ]);
            assert_one_of(&sql[14], &[
                // DBAL < 4.5
                "ALTER TABLE cms_phonenumbers ADD CONSTRAINT FK_F21F790FA76ED395 FOREIGN KEY (user_id) REFERENCES cms_users (id)",
                // DBAL 4.5
                "ALTER TABLE cms_phonenumbers ADD FOREIGN KEY (user_id) REFERENCES cms_users (id)",
            ]);

            assert_eq!(15, sql.len());
    })
    .await;
}

#[tokio::test]
async fn testGetCreateSchemaSql2() {
    on_mysql("testGetCreateSchemaSql2", async |server_em| {
        let em = &server_em.em;
        let classes = metadata(em, &[DECIMAL_MODEL]);

        let tool = SchemaTool::new(em);
        let sql = tool.get_create_schema_sql(&classes).unwrap();

        assert_eq!(1, sql.len());
            assert_one_of(&sql[0], &[
                // DBAL < 4.3
                "CREATE TABLE decimal_model (id INT AUTO_INCREMENT NOT NULL, `decimal` NUMERIC(5, 2) NOT NULL, `high_scale` NUMERIC(14, 4) NOT NULL, PRIMARY KEY(id)) DEFAULT CHARACTER SET utf8mb4 COLLATE `utf8mb4_unicode_ci` ENGINE = InnoDB",
                // DBAL 4.3 (see https://github.com/doctrine/dbal/pull/6864)
                "CREATE TABLE decimal_model (id INT AUTO_INCREMENT NOT NULL, `decimal` NUMERIC(5, 2) NOT NULL, `high_scale` NUMERIC(14, 4) NOT NULL, PRIMARY KEY (id)) DEFAULT CHARACTER SET utf8mb4 COLLATE `utf8mb4_unicode_ci` ENGINE = InnoDB",
            ]);
    })
    .await;
}

#[tokio::test]
async fn testGetCreateSchemaSql3() {
    on_mysql("testGetCreateSchemaSql3", async |server_em| {
        let em = &server_em.em;
        let classes = metadata(em, &[BOOLEAN_MODEL]);

        let tool = SchemaTool::new(em);
        let sql = tool.get_create_schema_sql(&classes).unwrap();

        assert_eq!(1, sql.len());
            assert_one_of(&sql[0], &[
                // DBAL < 4.3
                "CREATE TABLE boolean_model (id INT AUTO_INCREMENT NOT NULL, booleanField TINYINT(1) NOT NULL, PRIMARY KEY(id)) DEFAULT CHARACTER SET utf8mb4 COLLATE `utf8mb4_unicode_ci` ENGINE = InnoDB",
                // DBAL 4.3 (see https://github.com/doctrine/dbal/pull/6864)
                "CREATE TABLE boolean_model (id INT AUTO_INCREMENT NOT NULL, booleanField TINYINT(1) NOT NULL, PRIMARY KEY (id)) DEFAULT CHARACTER SET utf8mb4 COLLATE `utf8mb4_unicode_ci` ENGINE = InnoDB",
                // DBAL 4.4 (see https://github.com/doctrine/dbal/pull/7221)
                "CREATE TABLE boolean_model (id INT AUTO_INCREMENT NOT NULL, booleanField TINYINT NOT NULL, PRIMARY KEY (id)) DEFAULT CHARACTER SET utf8mb4 COLLATE `utf8mb4_unicode_ci` ENGINE = InnoDB",
            ]);
    })
    .await;
}

#[tokio::test]
async fn testFulltextIndexSurvivesCreateIntrospectAndUpdateWithUniqueConstraint() {
    on_mysql(
        "testFulltextIndexSurvivesCreateIntrospectAndUpdateWithUniqueConstraint",
        async |server_em| {
            assert_fulltext_and_unique_survive_round_trip(
                server_em,
                &format!("{NS}\\GH5593MySqlFulltextUnique"),
                "gh5593_mysql_fulltext_unique",
                "search_idx",
                "uniq_title",
            )
            .await;
        },
    )
    .await;
}

#[tokio::test]
async fn testFulltextIndexSurvivesCreateIntrospectAndUpdateWithColumnUnique() {
    on_mysql(
        "testFulltextIndexSurvivesCreateIntrospectAndUpdateWithColumnUnique",
        async |server_em| {
            let em = &server_em.em;
            let class_name = format!("{NS}\\GH5593MySqlFulltextColumnUnique");
            let table_name = "gh5593_mysql_fulltext_column_unique";
            orm::create_schema_for_models(em, &[&class_name])
                .await
                .unwrap();

            let create_sql = SchemaTool::new(em)
                .get_create_schema_sql(&metadata(em, &[&class_name]))
                .unwrap()
                .join("\n");

            assert!(
                create_sql.contains("FULLTEXT INDEX search_idx"),
                "{create_sql}"
            );
            assert_does_not_contain_always_true_predicate(&create_sql);

            let table = introspect_table(server_em, table_name).await;
            assert!(table.has_index("search_idx"));
            assert!(index_is_fulltext(table.get_index("search_idx").unwrap()));
            assert!(
                find_unique_non_primary_index(&table).is_some(),
                "Uniqueness should survive alongside the fulltext index."
            );

            assert_empty_schema_update(server_em, &class_name, table_name).await;
        },
    )
    .await;
}

async fn introspect_table(server_em: &server::ServerEm, table_name: &str) -> Table {
    server_em
        .connection()
        .create_schema_manager()
        .await
        .unwrap()
        .introspect_table(table_name)
        .await
        .unwrap()
}

async fn assert_fulltext_and_unique_survive_round_trip(
    server_em: &server::ServerEm,
    class_name: &str,
    table_name: &str,
    fulltext_index_name: &str,
    unique_index_name: &str,
) {
    let em = &server_em.em;
    orm::create_schema_for_models(em, &[class_name])
        .await
        .unwrap();

    let create_sql = SchemaTool::new(em)
        .get_create_schema_sql(&metadata(em, &[class_name]))
        .unwrap()
        .join("\n");

    assert!(
        create_sql.contains(&format!("FULLTEXT INDEX {fulltext_index_name}")),
        "{create_sql}"
    );
    assert!(
        create_sql.contains(&format!("UNIQUE INDEX {unique_index_name}")),
        "{create_sql}"
    );
    assert_does_not_contain_always_true_predicate(&create_sql);

    let table = introspect_table(server_em, table_name).await;
    assert!(table.has_index(fulltext_index_name));
    assert!(table.has_index(unique_index_name));
    assert!(index_is_fulltext(
        table.get_index(fulltext_index_name).unwrap()
    ));
    assert!(index_is_unique(table.get_index(unique_index_name).unwrap()));

    assert_empty_schema_update(server_em, class_name, table_name).await;
}

async fn assert_empty_schema_update(
    server_em: &server::ServerEm,
    class_name: &str,
    table_name: &str,
) {
    let em = &server_em.em;
    let update_sql: Vec<String> = SchemaTool::new(em)
        .get_update_schema_sql(&metadata(em, &[class_name]))
        .await
        .unwrap()
        .into_iter()
        .filter(|sql| sql.contains(table_name))
        .collect();

    assert!(update_sql.is_empty(), "{}", update_sql.join("\n"));
    assert_does_not_contain_always_true_predicate(&update_sql.join("\n"));
}

fn assert_does_not_contain_always_true_predicate(sql: &str) {
    assert!(!sql.contains("1 = 1"), "{sql}");
    assert!(!sql.contains("1=1"), "{sql}");
}

fn index_is_unique(index: &Index) -> bool {
    matches!(index.get_type(), Ok(IndexType::Unique))
}

fn index_is_fulltext(index: &Index) -> bool {
    matches!(index.get_type(), Ok(IndexType::Fulltext))
}

fn find_unique_non_primary_index(table: &Table) -> Option<&Index> {
    for (index_name, index) in table.get_indexes().iter() {
        if index_name.eq_ignore_ascii_case("primary") {
            continue;
        }

        if index_is_unique(index) {
            return Some(index);
        }
    }

    None
}
