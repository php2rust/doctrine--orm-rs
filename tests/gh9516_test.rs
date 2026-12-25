//! Ticket/GH9516Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite` (its own models).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH9516Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use ticket::*;

use crate::{orm, ticket};

#[tokio::test]
async fn testEntityCanHaveInverseOneToManyAssociationWithChildMappedSuperclass() {
    let em = orm::entity_manager(orm::connection(), None);
    let sports_car_metadata = em.get_class_metadata(&class("GH9516SportsCar")).unwrap();
    assert!(sports_car_metadata.read().has_association("passengers"));
}
