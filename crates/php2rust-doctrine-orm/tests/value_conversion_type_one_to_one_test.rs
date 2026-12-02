//! OneToOneTest.php at doctrine/orm 00c2fd70da291cca1ec75f4dae5344fe3df588fa.
//! The entities all use a custom type that converts the value as
//! identifier(s) (`common/rot13.rs`). Each test has its own database, so
//! `tearDownAfterClass()` has nothing to drop.
//! A property read loads a lazy proxy, as in PHP.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/ValueConversionType/OneToOneTest.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

#[path = "common/models.rs"]
mod models;
#[path = "common/orm.rs"]
mod orm;
#[path = "common/rot13.rs"]
mod rot13;
#[path = "common/vct.rs"]
mod vct;

use std::sync::Arc;

use php_value::Value;
use php2rust_doctrine_orm::entity_manager::EntityManager;

use orm::s;
use vct::*;

fn inversed() -> String {
    class("InversedOneToOneEntity")
}
fn owning() -> String {
    class("OwningOneToOneEntity")
}

async fn set_up() -> Arc<EntityManager> {
    let em = vct::set_up(&[inversed(), owning()]).await;

    let inv = entity(
        &inversed(),
        &[("id1", "abc"), ("someProperty", "some value to be loaded")],
    );
    let own = entity(&owning(), &[("id2", "def")]);

    orm::set_obj(&inv, "associatedEntity", &own);
    orm::set_obj(&own, "associatedEntity", &inv);

    persist_flush_clear(&em, &[&inv, &own]).await;
    em
}

fn inversed_id() -> Value {
    s("abc")
}

fn owning_id() -> Value {
    s("def")
}

#[tokio::test]
async fn testThatTheValueOfIdentifiersAreConvertedInTheDatabase() {
    let em = set_up().await;

    assert_fetch_one(
        &em,
        s("nop"),
        "SELECT id1 FROM vct_inversed_onetoone LIMIT 1",
    )
    .await;

    assert_fetch_one(&em, s("qrs"), "SELECT id2 FROM vct_owning_onetoone LIMIT 1").await;
    assert_fetch_one(
        &em,
        s("nop"),
        "SELECT associated_id FROM vct_owning_onetoone LIMIT 1",
    )
    .await;
}

#[tokio::test]
async fn testThatEntitiesAreFetchedFromTheDatabase() {
    let em = set_up().await;

    let inv = find(&em, &inversed(), inversed_id()).await;
    let own = find(&em, &owning(), owning_id()).await;

    assert_instance_of(&inversed(), &inv);
    assert_instance_of(&owning(), &own);
}

#[tokio::test]
async fn testThatTheValueOfIdentifiersAreConvertedBackAfterBeingFetchedFromTheDatabase() {
    let em = set_up().await;

    let inv = find(&em, &inversed(), inversed_id()).await;
    let own = find(&em, &owning(), owning_id()).await;

    assert_field("abc", &inv, "id1");
    assert_field("def", &own, "id2");
}

#[tokio::test]
async fn testThatTheProxyFromOwningToInversedIsLoaded() {
    let em = set_up().await;
    let own = find(&em, &owning(), owning_id()).await;

    let inversed_proxy = orm::get_object(&own, "associatedEntity").unwrap();

    assert_field("some value to be loaded", &inversed_proxy, "someProperty");
}

#[tokio::test]
async fn testThatTheEntityFromInversedToOwningIsEagerLoaded() {
    let em = set_up().await;
    let inv = find(&em, &inversed(), inversed_id()).await;

    assert_instance_of(
        &owning(),
        &orm::get_object(&inv, "associatedEntity").unwrap(),
    );
}
