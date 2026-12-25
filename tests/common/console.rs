//! The console test helpers: `ApplicationCompatibility::addCommandToApplication()`
//! and a `CommandTester` run with its display. The tests run with
//! upstream's phpunit.xml.dist environment (`COLUMNS=120`).
//!
//! Upstream: doctrine/orm src/Tools/Console/ApplicationCompatibility.php
//! Upstream: doctrine/orm tests/Tests/ORM/Tools/Console/CommandTesterAssertions.php

#![allow(dead_code, reason = "each test binary uses a part of the helpers")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::tools::console::{EntityManagerProvider, SingleManagerProvider};
use symfony_console::application::{Application, SharedCommand};
use symfony_console::command::command::Command;
use symfony_console::tester::command_tester::{CommandTester, ExecuteOptions};

/// `new SingleManagerProvider($em)`.
pub fn provider(em: &Arc<dyn EntityManagerInterface>) -> Arc<dyn EntityManagerProvider> {
    Arc::new(SingleManagerProvider::new(Arc::clone(em)))
}

/// `self::addCommandToApplication($application, $command)`.
pub fn add_command_to_application(
    application: &mut Application,
    command: Command,
) -> SharedCommand {
    application.add_command(command).unwrap().unwrap()
}

/// The input array of `$tester->execute()`.
pub fn input(items: &[(&str, Value)]) -> PhpArray {
    let mut input = PhpArray::new();
    for (key, value) in items {
        input.insert(*key, value.clone());
    }
    input
}

/// `['command' => $command->getName(), ...]`.
pub fn command_input(command: &SharedCommand, items: &[(&str, Value)]) -> PhpArray {
    let name = command.lock().get_name().unwrap().to_owned();
    let mut all = vec![("command", Value::from(name))];
    all.extend(items.iter().cloned());
    input(&all)
}

/// `['decorated' => false]`.
pub fn undecorated() -> ExecuteOptions {
    ExecuteOptions {
        decorated: Some(false),
        ..ExecuteOptions::default()
    }
}

/// `$tester->execute($input, $options)` and `$tester->getDisplay()`, with
/// phpunit.xml.dist's `COLUMNS=120`.
pub fn execute(
    tester: &mut CommandTester,
    input: PhpArray,
    options: ExecuteOptions,
) -> (i64, String) {
    symfony_console::env::putenv("COLUMNS", Some("120"));
    let code = tester.execute(input, options).unwrap();
    (code, tester.get_display(false).unwrap())
}

/// Finds `name`, runs it with `items` after `command`, and returns the display.
pub fn run(application: &mut Application, name: &str, items: &[(&str, Value)]) -> String {
    let command = application.find(name).unwrap();
    let mut tester = CommandTester::new(command.clone());
    execute(&mut tester, command_input(&command, items), undecorated()).1
}

/// Finds `name` and runs it with `items` after `command` and no
/// execute options, returning the display.
pub fn run_default(application: &mut Application, name: &str, items: &[(&str, Value)]) -> String {
    let command = application.find(name).unwrap();
    let mut tester = CommandTester::new(command.clone());
    execute(
        &mut tester,
        command_input(&command, items),
        ExecuteOptions::default(),
    )
    .1
}

/// `CommandTesterAssertions::assertUnwrappedDisplayContainsString()`.
///
/// We don't care how the output is formatted, but we do care that our
/// `sprintf()`-style placeholders are replaced with the correct values.
/// Symfony may also wrap the output depending on the terminal width.
#[track_caller]
pub fn assert_unwrapped_display_contains_string(expected: &str, display: &str) {
    assert!(
        unwrap_display(display).contains(&unwrap_display(expected)),
        "{expected:?} is not in {display}"
    );
}

/// `CommandTesterAssertions::unwrapDisplay()`: without the `//` or `!`
/// decoration of the lines, and without white space.
fn unwrap_display(display: &str) -> String {
    display
        .lines()
        .flat_map(|line| {
            let line = line.trim_start();
            ["//", "!"]
                .iter()
                .find_map(|decoration| {
                    line.strip_prefix(decoration)
                        .filter(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
                })
                .unwrap_or(line)
                .split_whitespace()
        })
        .collect()
}
