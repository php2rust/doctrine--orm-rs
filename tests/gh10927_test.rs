//! Ticket/GH10927Test.php at doctrine/orm 00c2fd70da291cca1ec75f4dae5344fe3df588fa,
//! on `PostgreSQL` (`server.rs`): upstream skips it on other platforms
//! ("requires the use of postgresql").
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH10927Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use php2rs_compatibility_tools::value::{Key, Value};

use crate::{orm, server};

const NS: &str = "Doctrine\\Tests\\ORM\\Functional\\Ticket";

/// `setUp()`, then `body` with the entity manager.
async fn with_set_up(
    test: &str,
    body: impl AsyncFn(
        &std::sync::Arc<dyn php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface>,
    ),
) {
    let Some(server_em) = server::set_up(test, server::Server::PgSql, &[]).await else {
        return;
    };
    let em = &server_em.em;
    if !server::is_postgresql_platform(&**em) {
        eprintln!("{test}: skipped: The GH10927Test requires the use of postgresql.");
        return;
    }
    let classes: Vec<String> = [
        "GH10927RootMappedSuperclass",
        "GH10927InheritedMappedSuperclass",
        "GH10927EntityA",
        "GH10927EntityB",
        "GH10927EntityC",
    ]
    .iter()
    .map(|class| format!("{NS}\\{class}"))
    .collect();
    let classes: Vec<&str> = classes.iter().map(String::as_str).collect();
    orm::create_schema_for_models(em, &classes).await.unwrap();
    body(em).await;
}

/// `$metadata->sequenceGeneratorDefinition['sequenceName']`, or null.
fn sequence_name(
    em: &dyn php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface,
    class: &str,
) -> Value {
    let metadata = em.get_class_metadata(&format!("{NS}\\{class}")).unwrap();
    metadata
        .read()
        .sequence_generator_definition
        .as_ref()
        .map_or(Value::Null, |definition| {
            definition
                .get(&Key::from("sequenceName"))
                .cloned()
                .unwrap_or(Value::Null)
        })
}

#[tokio::test]
async fn testSequenceGeneratorDefinitionForRootMappedSuperclass() {
    with_set_up(
        "testSequenceGeneratorDefinitionForRootMappedSuperclass",
        async |em| {
            let metadata = em
                .get_class_metadata(&format!("{NS}\\GH10927RootMappedSuperclass"))
                .unwrap();

            assert!(metadata.read().sequence_generator_definition.is_none());
        },
    )
    .await;
}

#[tokio::test]
async fn testSequenceGeneratorDefinitionForEntityA() {
    with_set_up("testSequenceGeneratorDefinitionForEntityA", async |em| {
        assert_eq!(
            orm::s("GH10927EntityA_id_seq"),
            sequence_name(&**em, "GH10927EntityA")
        );
    })
    .await;
}

#[tokio::test]
async fn testSequenceGeneratorDefinitionForInheritedMappedSuperclass() {
    with_set_up(
        "testSequenceGeneratorDefinitionForInheritedMappedSuperclass",
        async |em| {
            assert_eq!(
                orm::s("GH10927InheritedMappedSuperclass_id_seq"),
                sequence_name(&**em, "GH10927InheritedMappedSuperclass")
            );
        },
    )
    .await;
}

#[tokio::test]
async fn testSequenceGeneratorDefinitionForEntityB() {
    with_set_up("testSequenceGeneratorDefinitionForEntityB", async |em| {
        assert_eq!(
            orm::s("GH10927EntityB_id_seq"),
            sequence_name(&**em, "GH10927EntityB")
        );
    })
    .await;
}

#[tokio::test]
async fn testSequenceGeneratorDefinitionForEntityC() {
    with_set_up("testSequenceGeneratorDefinitionForEntityC", async |em| {
        assert_eq!(
            orm::s("GH10927EntityB_id_seq"),
            sequence_name(&**em, "GH10927EntityC")
        );
    })
    .await;
}
