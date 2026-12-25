//! Ticket/DDC3033Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite` (its own models).
//!
//! `postUpdate()` is the model's method (`common/model_methods.rs`).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/DDC3033Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use orm::*;
use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_doctrine_orm::collection_object::ArrayCollectionObject;
use ticket::*;

use crate::{orm, ticket};

#[tokio::test]
async fn testIssue() {
    let em = ticket::set_up(&["DDC3033User", "DDC3033Product"]).await;

    let user = new("DDC3033User");
    set(&user, "name", s("Test User"));
    em.persist(&user).unwrap();

    let user2 = new("DDC3033User");
    set(&user2, "name", s("Test User 2"));
    em.persist(&user2).unwrap();

    let product = new("DDC3033Product");
    set(&product, "changeSet", Value::Array(PhpArray::new()));
    set(
        &product,
        "buyers",
        ArrayCollectionObject::value(PhpArray::new()),
    );
    set(&product, "title", s("Test product"));
    append(&product, "buyers", Value::Object(user.clone()));

    em.persist(&product).unwrap();
    em.flush().await.unwrap();

    set(&product, "title", s("Test Change title"));
    append(&product, "buyers", Value::Object(user2.clone()));

    em.persist(&product).unwrap();
    em.flush().await.unwrap();

    let expect = array(&[(
        "title",
        Value::Array(PhpArray::list([s("Test product"), s("Test Change title")])),
    )]);

    assert_loose_eq(&expect, &get(&product, "changeSet"));
}
