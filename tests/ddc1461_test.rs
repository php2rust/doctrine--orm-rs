//! Ticket/DDC1461Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite` (its own models).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/DDC1461Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use orm::*;
use php2rs_compatibility_tools::value::Value;
use php2rs_doctrine_orm::unit_of_work::{STATE_MANAGED, STATE_NEW};
use ticket::*;

use crate::{orm, ticket};

#[tokio::test]
async fn testChangeDetectionDeferredExplicit() {
    let em = ticket::set_up(&["DDC1461TwitterAccount", "DDC1461User"]).await;

    let user = new("DDC1461User");
    em.persist(&user).unwrap();
    em.flush().await.unwrap();

    let uow = em.get_unit_of_work();
    assert_eq!(
        STATE_MANAGED,
        uow.get_entity_state_or(&user, STATE_NEW),
        "Entity should be managed."
    );
    assert_eq!(
        STATE_MANAGED,
        uow.get_entity_state(&user).await.unwrap(),
        "Entity should be managed."
    );

    let acc = new("DDC1461TwitterAccount");
    set_obj(&user, "twitterAccount", &acc);

    em.persist(&user).unwrap();
    em.flush().await.unwrap();

    let user = find(&*em, "DDC1461User", get(&user, "id")).await.unwrap();
    assert_ne!(Value::Null, get(&user, "twitterAccount"));
}
