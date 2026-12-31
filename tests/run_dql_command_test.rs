//! Port of `RunDqlCommandTest`, on `SQLite` (the generic models).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Tools/Console/Command/RunDqlCommandTest.php
#![cfg(feature = "console")]
#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;

use orm::*;
use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_doctrine_dbal::ParameterTypes;
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::tools::console::command::RunDqlCommand;
use symfony_console::application::{Application, SharedCommand};
use symfony_console::tester::command_tester::{CommandTester, ExecuteOptions};

use crate::{console, orm};

const DATE_TIME_MODEL: &str = "Doctrine\\Tests\\Models\\Generic\\DateTimeModel";

struct Test {
    application: Application,
    command: SharedCommand,
    tester: CommandTester,
    em: Arc<dyn EntityManagerInterface>,
}

/// `setUp()`: `useModelSet('generic')`.
async fn set_up() -> Test {
    let em = orm::set_up(&[DATE_TIME_MODEL]).await;
    let mut application = Application::default();
    let command = console::add_command_to_application(
        &mut application,
        RunDqlCommand::command(console::provider(&em)).unwrap(),
    );
    let tester = CommandTester::new(command.clone());
    Test {
        application,
        command,
        tester,
        em,
    }
}

impl Test {
    fn execute(&mut self, items: &[(&str, Value)]) -> (i64, String) {
        let input = console::command_input(&self.command, items);
        console::execute(&mut self.tester, input, ExecuteOptions::default())
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn testCommandName() {
    let mut test = set_up().await;
    let found = test.application.find("orm:run-dql").unwrap();
    let name = |command: &SharedCommand| command.lock().get_name().unwrap().to_owned();
    assert_eq!(name(&found), name(&test.command));
    assert_eq!(name(&found), "orm:run-dql");
}

#[tokio::test(flavor = "multi_thread")]
async fn testWillRunQuery() {
    let mut test = set_up().await;
    test.em.persist(&new_object(DATE_TIME_MODEL)).unwrap();
    test.em.flush().await.unwrap();

    let (code, display) = test.execute(&[(
        "dql",
        Value::from(format!("SELECT e FROM {DATE_TIME_MODEL} e")),
    )]);
    assert_eq!(code, 0);
    console::assert_unwrapped_display_contains_string(DATE_TIME_MODEL, &display);
}

#[tokio::test(flavor = "multi_thread")]
async fn testWillShowQuery() {
    let mut test = set_up().await;
    test.em.persist(&new_object(DATE_TIME_MODEL)).unwrap();
    test.em.flush().await.unwrap();

    let (code, display) = test.execute(&[
        (
            "dql",
            Value::from(format!("SELECT e FROM {DATE_TIME_MODEL} e")),
        ),
        ("--show-sql", Value::from("true")),
    ]);
    assert_eq!(code, 0);
    // assertStringMatchesFormat('SELECT %a', trim($display))
    assert!(display.trim().starts_with("SELECT "), "{display}");
}

/// Not in the upstream test: an error in the DQL leaves the command with the
/// exception that has the whole DQL as the previous one.
#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_query_keeps_its_previous_exception() {
    let mut test = set_up().await;
    let input = console::command_input(&test.command, &[("dql", Value::from("SELECT x"))]);

    let error = test
        .tester
        .execute(input, ExecuteOptions::default())
        .unwrap_err();

    let previous = error.previous().unwrap();
    assert_eq!(previous.message(), "SELECT x");
}

/// Not in the upstream test: an error of the database keeps its code, which is
/// the exit code of the command, and the exception of the driver.
#[tokio::test(flavor = "multi_thread")]
async fn an_error_of_the_database_keeps_its_code() {
    let mut test = set_up().await;
    let (none, types) = (PhpArray::new(), ParameterTypes::new());
    let connection = test.em.get_connection();
    let drop = connection.execute_statement("DROP TABLE date_time_model", &none, &types);
    drop.await.unwrap();
    let dql = format!("SELECT d.id FROM {DATE_TIME_MODEL} d");
    let input = console::command_input(&test.command, &[("dql", Value::from(dql))]);

    let error = test
        .tester
        .execute(input, ExecuteOptions::default())
        .unwrap_err();

    // SQLITE_ERROR
    assert_eq!((error.code(), error.previous().is_some()), (1, true));
}
