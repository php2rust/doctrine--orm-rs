//! Port of tests/Tests/ORM/Functional/Ticket/DDC1209Test.php at
//! doctrine/orm 00c2fd70da291cca1ec75f4dae5344fe3df588fa, with the recorded
//! `DDC1209One`, `DDC1209Two` and `DDC1209Three` models. `DateTime2`, the
//! `DateTime` subclass whose `__toString()` gives the year, is declared
//! here. Names and assertions are PHPUnit's.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/DDC1209Test.php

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
#[path = "common/ticket.rs"]
mod ticket;

use std::sync::Arc;

use php_value::datetime::{DateTime, DateTimeImmutable, TimeZone};
use php_value::{Object, PhpArray, PhpObject, PhpString, Thrown, Value};
use php2rust_doctrine_orm::entity_manager::EntityManager;

use orm::{get, set};
use ticket::{class, new};

/// `class DateTime2 extends DateTime implements Stringable`.
#[derive(Debug)]
struct DateTime2(DateTime);

impl PhpObject for DateTime2 {
    fn class(&self) -> &'static str {
        "Doctrine\\Tests\\ORM\\Functional\\Ticket\\DateTime2"
    }

    fn properties(&self) -> PhpArray {
        self.0.properties()
    }

    /// `__toString()`: `$this->format('Y')`.
    fn to_php_string(&self) -> Option<PhpString> {
        Some(PhpString::from(self.0.get().format("Y")))
    }

    fn instance_of(&self, class: &str) -> bool {
        class.eq_ignore_ascii_case(DateTime::CLASS)
            || class.eq_ignore_ascii_case("Stringable")
            || self.0.instance_of(class)
    }

    /// The inherited `format()`.
    fn call_method(&self, name: &str, arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        let format = arguments.first().and_then(Value::as_string)?;
        name.eq_ignore_ascii_case("format")
            .then(|| Ok(Value::from(self.0.get().format(&format.to_string_lossy()))))
    }

    fn compare_to(&self, other: &dyn PhpObject) -> Option<std::cmp::Ordering> {
        self.0.compare_to(other)
    }
}

/// `new DateTime2()`.
fn date_time2() -> Value {
    let now = DateTimeImmutable::now(TimeZone::Utc);
    Value::Object(Arc::new(DateTime2(DateTime::new(now))))
}

async fn set_up() -> Arc<EntityManager> {
    ticket::set_up(&["DDC1209One", "DDC1209Two", "DDC1209Three"]).await
}

fn assert_same(expected: &Object, actual: Option<Object>) {
    let actual = actual.expect("an entity");
    assert!(Arc::ptr_eq(expected, &actual), "{actual:?}");
}

/// DDC-1209
#[tokio::test]
async fn testIdentifierCanHaveCustomType() {
    let em = set_up().await;
    // new DDC1209Three()
    let entity = new("DDC1209Three");
    set(&entity, "date", date_time2());

    em.persist(&entity).unwrap();
    em.flush().await.unwrap();

    assert_same(
        &entity,
        em.find(&class("DDC1209Three"), get(&entity, "date"))
            .await
            .unwrap(),
    );
}

/// DDC-1209
#[tokio::test]
async fn testCompositeIdentifierCanHaveCustomType() {
    let em = set_up().await;
    let future1 = new("DDC1209One");

    em.persist(&future1).unwrap();
    em.flush().await.unwrap();

    // new DDC1209Two($future1)
    let future2 = new("DDC1209Two");
    set(&future2, "future1", Value::Object(future1.clone()));
    set(&future2, "startingDatetime", date_time2());
    set(&future2, "duringDatetime", date_time2());
    set(&future2, "endingDatetime", date_time2());

    em.persist(&future2).unwrap();
    em.flush().await.unwrap();

    let id = PhpArray::from_iter([
        ("future1", Value::Object(future1)),
        ("startingDatetime", get(&future2, "startingDatetime")),
        ("duringDatetime", get(&future2, "duringDatetime")),
        ("endingDatetime", get(&future2, "endingDatetime")),
    ]);
    assert_same(
        &future2,
        em.find(&class("DDC1209Two"), Value::Array(id))
            .await
            .unwrap(),
    );
}
