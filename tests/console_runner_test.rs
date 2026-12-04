//! Port of `ConsoleRunnerTest`. The entity manager provider stub is a
//! `SingleManagerProvider` of an entity manager on `SQLite`: the port's
//! runner reads the default manager's connection for DBAL's commands.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Tools/Console/ConsoleRunnerTest.php
#![cfg(feature = "console")]
#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;

use php2rust_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rust_doctrine_orm::tools::console::EntityManagerProvider;
use php2rust_doctrine_orm::tools::console::console_runner::{VERSION, create_application};
use symfony_console::command::command::Command;

use crate::{console, orm};

/// `$this->createStub(EntityManagerProvider::class)`.
fn provider() -> Arc<dyn EntityManagerProvider> {
    let em: Arc<dyn EntityManagerInterface> = orm::entity_manager(orm::connection(), None);
    console::provider(&em)
}

#[test]
fn testCreateApplicationShouldReturnAnApplicationWithTheCorrectCommands() {
    let mut app = create_application(&provider(), Vec::new()).unwrap();

    assert_eq!(VERSION, app.get_version());

    // DBAL 4 has no ReservedWordsCommand: class_exists() is false.
    for name in [
        "dbal:run-sql",
        "orm:clear-cache:region:collection",
        "orm:clear-cache:region:entity",
        "orm:clear-cache:region:query",
        "orm:clear-cache:metadata",
        "orm:clear-cache:query",
        "orm:clear-cache:result",
        "orm:generate-proxies",
        "orm:generate:proxies",
        "orm:info",
        "orm:mapping:describe",
        "orm:run-dql",
        "orm:schema-tool:create",
        "orm:schema-tool:drop",
        "orm:schema-tool:update",
        "orm:validate-schema",
    ] {
        assert!(app.has(name).unwrap(), "{name}");
    }
}

#[test]
fn testCreateApplicationShouldAppendGivenCommands() {
    let command = "my:lovely-command";
    let mut app = create_application(
        &provider(),
        vec![Command::new(Some(command), None).unwrap()],
    )
    .unwrap();
    assert!(app.has(command).unwrap());
}
