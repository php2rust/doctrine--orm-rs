//! Port of `ClearCacheQueryRegionCommandTest`. `OrmFunctionalTestCase` with the second-level cache is
//! `SecondLevelCacheFunctionalTestCase`'s fixture without its data.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Tools/Console/Command/ClearCacheQueryRegionCommandTest.php
#![cfg(feature = "console")]
#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use php2rs_compatibility_tools::value::Value;
use php2rs_doctrine_orm::tools::console::command::clear_cache::QueryRegionCommand;
use symfony_console::application::Application;

use crate::{console, slc_functional};

const NAME: &str = "orm:clear-cache:region:query";

/// `setUp()`.
async fn set_up() -> Application {
    let fixture = slc_functional::set_up().await;
    let command = QueryRegionCommand::command(console::provider(&fixture.em)).unwrap();
    let mut application = Application::default();
    console::add_command_to_application(&mut application, command);
    application
}

#[tokio::test(flavor = "multi_thread")]
async fn testClearAllRegion() {
    let mut application = set_up().await;
    let display = console::run(&mut application, NAME, &[("--all", Value::from(true))]);

    console::assert_unwrapped_display_contains_string(
        "Clearing all second-level cache query regions",
        &display,
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn testClearDefaultRegionName() {
    let mut application = set_up().await;
    let display = console::run(&mut application, NAME, &[("region-name", Value::Null)]);

    console::assert_unwrapped_display_contains_string(
        "Clearing second-level cache query region named \"query_cache_region\"",
        &display,
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn testClearByRegionName() {
    let mut application = set_up().await;
    let display = console::run(
        &mut application,
        NAME,
        &[("region-name", Value::from("my_region"))],
    );

    console::assert_unwrapped_display_contains_string(
        "Clearing second-level cache query region named \"my_region\"",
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
            ("region-name", Value::from("my_region")),
            ("--flush", Value::from(true)),
        ],
    );

    console::assert_unwrapped_display_contains_string(
        "Flushing cache provider configured for second-level cache query region named \"my_region\"",
        &display,
    );
}
