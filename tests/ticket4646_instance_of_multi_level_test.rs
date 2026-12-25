//! Ticket/Ticket4646InstanceOfMultiLevelTest.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite` (its own models).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/Ticket4646InstanceOfMultiLevelTest.php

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
    let em = ticket::set_up(&[
        "PersonTicket4646MultiLevel",
        "EmployeeTicket4646MultiLevel",
        "EngineerTicket4646MultiLevel",
    ])
    .await;
    em.persist(&new("PersonTicket4646MultiLevel")).unwrap();
    em.persist(&new("EmployeeTicket4646MultiLevel")).unwrap();
    em.persist(&new("EngineerTicket4646MultiLevel")).unwrap();
    em.flush().await.unwrap();

    let dql = "SELECT p FROM Doctrine\\Tests\\ORM\\Functional\\Ticket\\PersonTicket4646MultiLevel p
                WHERE p INSTANCE OF Doctrine\\Tests\\ORM\\Functional\\Ticket\\PersonTicket4646MultiLevel";
    let query = em.create_query(dql);
    let result = list(&query.get_object_result().await.unwrap());

    assert_eq!(3, result.len());
    for entity in &result {
        assert_instance_of("PersonTicket4646MultiLevel", entity);
    }
}
