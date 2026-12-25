//! Ticket/Ticket4646InstanceOfTest.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite` (its own models).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/Ticket4646InstanceOfTest.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use orm::*;
use ticket::*;

use crate::{orm, ticket};

#[tokio::test]
async fn testInstanceOf() {
    let em = ticket::set_up(&["PersonTicket4646", "EmployeeTicket4646"]).await;
    em.persist(&new("PersonTicket4646")).unwrap();
    em.persist(&new("EmployeeTicket4646")).unwrap();
    em.flush().await.unwrap();

    let dql = "SELECT p FROM Doctrine\\Tests\\ORM\\Functional\\Ticket\\PersonTicket4646 p
                WHERE p INSTANCE OF Doctrine\\Tests\\ORM\\Functional\\Ticket\\PersonTicket4646";
    let query = em.create_query(dql);
    let result = list(&query.get_object_result().await.unwrap());

    assert_eq!(2, result.len());
    for entity in &result {
        assert_instance_of("PersonTicket4646", entity);
    }
}
