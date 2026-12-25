//! Ticket/DDC3223Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite` (its own models).
//!
//! `clone $participant->profileStatus` is `object::clone_object()`: PHP
//! 8.4 initializes a lazy object before cloning it.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/DDC3223Test.php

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
async fn testIssueGetId() {
    let em = ticket::set_up(&["Journalist", "Participant", "Status", "ProfileStatus"]).await;

    let profile_status = new("ProfileStatus");

    let participant = new("Journalist");
    set_obj(&participant, "profileStatus", &profile_status);

    em.persist(&profile_status).unwrap();
    em.persist(&participant).unwrap();
    em.flush().await.unwrap();
    em.clear().unwrap();

    let participant = find(&*em, "Participant", get(&participant, "id"))
        .await
        .unwrap();

    let profile_status =
        php2rs_doctrine_orm::object::clone_object(&obj(&get(&participant, "profileStatus")))
            .unwrap();

    assert!(
        matches!(get(&profile_status, "id"), Value::Int(1)),
        "The identifier on the cloned instance is an integer"
    );
}
