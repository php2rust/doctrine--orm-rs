//! On `SQLite` (its own model; `CustomIdObject` is a Rust type).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/DatabaseValueComparisonTest.php

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]
#![allow(non_snake_case)]

use std::sync::Arc;

use custom_types::custom_id_object;
use orm::{get, set};
use php2rs_compatibility_tools::value::datetime::{DateTime, DateTimeImmutable, Fields, TimeZone};
use php2rs_compatibility_tools::value::{Object, Value};
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;

use crate::{custom_types, orm};

const ENTITY: &str = "Doctrine\\Tests\\ORM\\Functional\\DatabaseValueComparisonEntity";

async fn set_up() -> Arc<dyn EntityManagerInterface> {
    custom_types::register_custom_id_object_type();
    orm::set_up(&[ENTITY]).await
}

/// `new DateTime("$year-01-$day $hour:00:00")`.
fn date_time(year: i64, day: i64, hour: i64) -> Value {
    DateTime::object(DateTimeImmutable::from_fields(
        Fields {
            year,
            month: 1,
            day,
            hour,
            minute: 0,
            second: 0,
            microsecond: 0,
        },
        TimeZone::Utc,
    ))
}

/// `new CustomIdObject($id)`.
fn value(id: &str) -> Value {
    Value::Object(custom_id_object(id))
}

fn create_entity() -> Object {
    let entity = orm::new_object(ENTITY);
    set(&entity, "date", date_time(2000, 1, 0));
    set(&entity, "dateTime", date_time(2000, 1, 0));
    set(&entity, "value", value("default"));

    entity
}

/// Persists a new entity with `$field = $value`, and loads it again.
async fn stored_entity(em: &Arc<dyn EntityManagerInterface>, field: &str, value: Value) -> Object {
    let entity = create_entity();
    set(&entity, field, value);

    em.persist(&entity).unwrap();
    em.flush().await.unwrap();
    let id = get(&entity, "id");
    em.clear().unwrap();

    em.find(ENTITY, id).await.unwrap().unwrap()
}

/// Whether `$field` is in the change set after it was changed.
async fn is_changed(field: &str, stored: Value, assigned: Value) -> bool {
    let em = set_up().await;
    let entity = stored_entity(&em, field, stored).await;

    set(&entity, field, assigned);

    let uow = em.get_unit_of_work();
    uow.compute_change_sets().await.unwrap();

    has_change(&em, &entity, field)
}

fn has_change(em: &Arc<dyn EntityManagerInterface>, entity: &Object, field: &str) -> bool {
    em.get_unit_of_work()
        .get_entity_change_set(entity)
        .get(&field.into())
        .is_some()
}

#[tokio::test]
async fn testSameDateDifferentTimeDoesNotProduceChangeSet() {
    // The date type stores only the day, so a different time of day on the
    // same day is not a change.
    assert!(!is_changed("date", date_time(2020, 1, 10), date_time(2020, 1, 23)).await);
}

#[tokio::test]
async fn testDifferentDateProducesChangeSet() {
    assert!(is_changed("date", date_time(2020, 1, 10), date_time(2020, 2, 10)).await);
}

#[tokio::test]
async fn testEqualDateTimeDoesNotProduceChangeSet() {
    // Replacing the date with an equal instance is not a change.
    assert!(!is_changed("dateTime", date_time(2020, 1, 10), date_time(2020, 1, 10)).await);
}

#[tokio::test]
async fn testDifferentDateTimeProducesChangeSet() {
    assert!(is_changed("dateTime", date_time(2020, 1, 10), date_time(2020, 1, 11)).await);
}

#[tokio::test]
async fn testEqualValueObjectDoesNotProduceChangeSet() {
    // Replacing the value object with an equal one is not a change.
    assert!(!is_changed("value", value("10"), value("10")).await);
}

#[tokio::test]
async fn testDifferentValueObjectProducesChangeSet() {
    // Replacing the value object with a different one is a change.
    assert!(is_changed("value", value("10"), value("12")).await);
}

#[tokio::test]
async fn testRecomputeSingleEntityChangeSetComparesDatabaseValues() {
    let em = set_up().await;
    let entity = stored_entity(&em, "value", value("10")).await;

    let uow = em.get_unit_of_work();
    let class = em.get_class_metadata(ENTITY).unwrap();
    uow.compute_change_set(&class, &entity).await.unwrap();

    set(&entity, "value", value("10"));

    uow.recompute_single_entity_change_set(&class, &entity)
        .unwrap();

    assert!(!has_change(&em, &entity, "value"));
}
