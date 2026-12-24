//! `orm:clear-cache:query` on the caches it clears and the one it refuses.
//!
//! Upstream: none
#![cfg(feature = "console")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;

use php2rust_doctrine_orm::cache::apcu_adapter::ApcuAdapter;
use php2rust_doctrine_orm::cache::pool::{ArrayAdapter, CacheItemPool};
use php2rust_doctrine_orm::tools::console::command::clear_cache::QueryCommand;
use symfony_console::application::Application;
use symfony_console::tester::command_tester::CommandTester;

use crate::{console, orm};

const NAME: &str = "orm:clear-cache:query";

/// An application with the command, on an entity manager with this query cache.
async fn application(cache: Arc<dyn CacheItemPool>) -> Application {
    let em = orm::set_up(&[]).await;
    em.get_configuration().set_query_cache(cache);
    let command = QueryCommand::command(console::provider(&em)).unwrap();
    let mut application = Application::default();
    console::add_command_to_application(&mut application, command);
    application
}

#[tokio::test(flavor = "multi_thread")]
async fn clears_an_array_cache() {
    let mut application = application(Arc::new(ArrayAdapter::new())).await;
    let display = console::run(&mut application, NAME, &[]);

    assert!(
        display.contains("Successfully deleted cache entries."),
        "{display}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn refuses_an_apcu_cache() {
    let cache = ApcuAdapter::new("clear_cache_query_command").unwrap();
    let mut application = application(Arc::new(cache)).await;
    let command = application.find(NAME).unwrap();
    let mut tester = CommandTester::new(command.clone());

    let error = tester
        .execute(
            console::command_input(&command, &[]),
            console::undecorated(),
        )
        .unwrap_err();

    assert!(
        error.to_string().contains(
            "Cannot clear APCu Cache from Console, it's shared in the Webserver memory and not \
             accessible from the CLI."
        ),
        "{error}"
    );
}
