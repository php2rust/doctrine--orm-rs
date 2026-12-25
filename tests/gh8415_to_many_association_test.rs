//! Ticket/GH8415ToManyAssociationTest.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite` (its own models; upstream's `OrmTestCase` with `getTestEntityManager()`).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH8415ToManyAssociationTest.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use ticket::*;

use crate::{orm, ticket};

#[tokio::test]
async fn testToManyAssociationOnBaseClassAllowedWhenThereAreMappedSuperclassesAsChildren() {
    let em = orm::entity_manager(orm::connection(), None);
    em.get_class_metadata(&class("GH8415ToManyLeafClass"))
        .unwrap();
}
