//! Ticket/DDC345Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite` (its own models).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/DDC345Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use orm::*;
use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_doctrine_orm::collection_object::{self as coll, ArrayCollectionObject};
use ticket::*;

use crate::{orm, ticket};

#[tokio::test]
async fn testTwoIterateHydrations() {
    let em = ticket::set_up(&["DDC345User", "DDC345Group", "DDC345Membership"]).await;

    // Create User
    let user = new("DDC345User");
    set(
        &user,
        "memberships",
        ArrayCollectionObject::value(PhpArray::new()),
    );
    set(&user, "name", s("Test User"));
    em.persist(&user).unwrap(); // $em->flush() does not change much here

    // Create Group
    let group = new("DDC345Group");
    set(
        &group,
        "memberships",
        ArrayCollectionObject::value(PhpArray::new()),
    );
    set(&group, "name", s("Test Group"));
    em.persist(&group).unwrap(); // $em->flush() does not change much here

    let membership = new("DDC345Membership");
    set_obj(&membership, "group", &group);
    set_obj(&membership, "user", &user);
    set(&membership, "state", s("active"));

    coll::add(
        &get(&user, "memberships"),
        Value::Object(membership.clone()),
    )
    .unwrap();
    coll::add(
        &get(&group, "memberships"),
        Value::Object(membership.clone()),
    )
    .unwrap();

    em.flush().await.unwrap();

    assert_loose_eq(&Value::Int(1), &get(&membership, "prePersistCallCount"));
    assert_loose_eq(&Value::Int(0), &get(&membership, "preUpdateCallCount"));
    assert!(
        matches!(get(&membership, "updated"), Value::Object(o) if o.class() == "DateTime" || o.instance_of("DateTime"))
    );
}
