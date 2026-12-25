//! Ticket/DDC2996Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite` (its own models).
//! `preFlush()` is the model's method (`common/model_methods.rs`).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/DDC2996Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use orm::*;
use php2rs_compatibility_tools::value::Value;
use ticket::*;

use crate::{orm, ticket};

#[tokio::test]
async fn testIssue() {
    let em = ticket::set_up(&["DDC2996User", "DDC2996UserPreference"]).await;

    let pref = new("DDC2996UserPreference");
    set_obj(&pref, "user", &new("DDC2996User"));
    set(&pref, "value", s("foo"));

    em.persist(&pref).unwrap();
    em.persist(&obj(&get(&pref, "user"))).unwrap();
    em.flush().await.unwrap();

    set(&pref, "value", s("bar"));
    em.flush().await.unwrap();

    assert_loose_eq(&Value::Int(1), &get(&obj(&get(&pref, "user")), "counter"));

    em.clear().unwrap();

    let pref = find(&*em, "DDC2996UserPreference", get(&pref, "id"))
        .await
        .unwrap();
    let user = obj(&get(&pref, "user"));
    assert_loose_eq(&Value::Int(1), &get(&user, "counter"));
}
