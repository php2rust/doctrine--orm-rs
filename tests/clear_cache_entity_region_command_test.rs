//! Port of `ClearCacheEntityRegionCommandTest`. `OrmFunctionalTestCase` with the second-level cache is
//! `SecondLevelCacheFunctionalTestCase`'s fixture without its data.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Tools/Console/Command/ClearCacheEntityRegionCommandTest.php
#![cfg(feature = "console")]
#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use php2rs_compatibility_tools::value::Value;
use php2rs_doctrine_orm::tools::console::command::clear_cache::EntityRegionCommand;
use symfony_console::application::Application;

use crate::{console, slc, slc_functional};

const NAME: &str = "orm:clear-cache:region:entity";

/// `setUp()`.
async fn set_up() -> Application {
    let fixture = slc_functional::set_up().await;
    let command = EntityRegionCommand::command(console::provider(&fixture.em)).unwrap();
    let mut application = Application::default();
    console::add_command_to_application(&mut application, command);
    application
}

#[tokio::test(flavor = "multi_thread")]
async fn testClearAllRegion() {
    let mut application = set_up().await;
    let display = console::run(&mut application, NAME, &[("--all", Value::from(true))]);

    console::assert_unwrapped_display_contains_string(
        "Clearing all second-level cache entity regions",
        &display,
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn testClearByEntityClassName() {
    let mut application = set_up().await;
    let display = console::run(
        &mut application,
        NAME,
        &[("entity-class", Value::from(slc::COUNTRY))],
    );

    console::assert_unwrapped_display_contains_string(
        "Clearing second-level cache for entity \"Doctrine\\Tests\\Models\\Cache\\Country\"",
        &display,
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn testClearCacheEntryName() {
    let mut application = set_up().await;
    let display = console::run(
        &mut application,
        NAME,
        &[
            ("entity-class", Value::from(slc::COUNTRY)),
            ("entity-id", Value::Int(1)),
        ],
    );

    console::assert_unwrapped_display_contains_string(
        "Clearing second-level cache entry for entity \"Doctrine\\Tests\\Models\\Cache\\Country\" identified by \"1\"",
        &display,
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn testFlushRegionName() {
    let mut application = set_up().await;
    let display = console::run(
        &mut application,
        NAME,
        &[
            ("entity-class", Value::from(slc::COUNTRY)),
            ("--flush", Value::from(true)),
        ],
    );

    console::assert_unwrapped_display_contains_string(
        "Flushing cache provider configured for entity named \"Doctrine\\Tests\\Models\\Cache\\Country\"",
        &display,
    );
}
