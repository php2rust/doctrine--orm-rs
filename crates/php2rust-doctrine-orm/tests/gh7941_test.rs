//! Port of tests/Tests/ORM/Functional/Ticket/GH7941Test.php at doctrine/orm
//! 00c2fd70da291cca1ec75f4dae5344fe3df588fa, with the recorded
//! `GH7941Product` model. Names and assertions are PHPUnit's.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH7941Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]
#![allow(
    clippy::cast_precision_loss,
    reason = "PHPUnit's assertEqualsWithDelta() compares as floats"
)]

#[path = "common/models.rs"]
mod models;
#[path = "common/orm.rs"]
mod orm;
#[path = "common/ticket.rs"]
mod ticket;

use std::sync::Arc;

use php_value::datetime::{DateTimeImmutable, TimeZone};
use php_value::{Object, Value};
use php2rust_doctrine_orm::entity_manager::EntityManager;

use orm::{assert_loose_eq, at, list, s, set};
use ticket::{class, new};

/// `self::PRODUCTS`: name, price and square root.
const PRODUCTS: [(&str, &str, i64); 6] = [
    ("Test 1", "100", 10),
    ("Test 2", "100", 10),
    ("Test 3", "100", 10),
    ("Test 4", "25", 5),
    ("Test 5", "25", 5),
    ("Test 6", "-25", 5),
];

/// `new GH7941Product($name, $price)`.
fn product(name: &str, price: &str) -> Object {
    let product = new("GH7941Product");
    set(&product, "name", s(name));
    set(&product, "price", s(price));
    set(
        &product,
        "createdAt",
        DateTimeImmutable::now(TimeZone::Utc).object(),
    );
    product
}

async fn set_up() -> Arc<EntityManager> {
    let em = ticket::set_up(&["GH7941Product"]).await;
    for (name, price, _) in PRODUCTS {
        em.persist(&product(name, price)).unwrap();
    }
    em.flush().await.unwrap();
    em.clear().unwrap();
    em
}

/// `(float) $value`, as `assertEqualsWithDelta()` compares numbers.
fn float(value: &Value) -> f64 {
    match value {
        Value::Int(i) => *i as f64,
        Value::Float(f) => *f,
        Value::String(text) => text.to_string_lossy().trim().parse().unwrap(),
        other => panic!("not a number: {other:?}"),
    }
}

fn assert_equals_with_delta(expected: f64, actual: &Value, delta: f64) {
    let actual = float(actual);
    assert!((expected - actual).abs() <= delta, "{expected} != {actual}");
}

#[tokio::test]
async fn typesShouldBeConvertedForDQLFunctions() {
    let em = set_up().await;
    let product_class = class("GH7941Product");

    let query = em.create_query(&format!(
        "SELECT
                 COUNT(product.id) as count,
                 SUM(product.price) as sales,
                 AVG(product.price) as average
             FROM {product_class} product"
    ));

    let result = query.get_single_result(None).await.unwrap();

    assert_eq!(Value::Int(6), at(&result, "count"));

    // While other drivers will return a string, pdo_sqlite returns an integer as of PHP 8.1
    assert_loose_eq(&Value::Int(325), &at(&result, "sales"));

    // Driver return type and precision is determined by the underlying php extension, most seem to return a string.
    // pdo_mysql and mysqli both currently return '54.1667' so this is the maximum precision we can assert.
    // See https://github.com/doctrine/orm/pull/8532#pullrequestreview-610037209
    assert_equals_with_delta(54.1667, &at(&result, "average"), 0.0001);

    let query = em.create_query(&format!(
        "SELECT
                 ABS(product.price) as absolute,
                 SQRT(ABS(product.price)) as square_root,
                 LENGTH(product.name) as length
             FROM {product_class} product"
    ));

    let items = list(&query.get_object_result().await.unwrap());
    assert_eq!(items.len(), PRODUCTS.len());
    for (item, (name, price, square_root)) in items.iter().zip(PRODUCTS) {
        assert_loose_eq(&s(price.trim_start_matches('-')), &at(item, "absolute"));
        assert_eq!(
            Value::Int(i64::try_from(name.len()).unwrap()),
            at(item, "length")
        );

        // Driver return types for the `square_root` column are inconsistent depending on the underlying
        // database driver. Most return string (though some '10' and some '10.000000000000000') but at least mysqli
        // returns a float.
        assert_equals_with_delta(square_root as f64, &at(item, "square_root"), 0.000_000_01);
    }
}
