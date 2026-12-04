//! Port of `Entity\ConstructorTest`: `new ConstructorTestEntity1()` runs
//! the model's constructor (`common/model_methods.rs`).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Entity/ConstructorTest.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use orm::{construct, get, s};

use crate::orm;

#[test]
fn testFieldInitializationInConstructor() {
    let entity = construct(
        "Doctrine\\Tests\\ORM\\Entity\\ConstructorTestEntity1",
        &[s("romanb")],
    );
    orm::assert_loose_eq(&s("romanb"), &get(&entity, "username"));
}
