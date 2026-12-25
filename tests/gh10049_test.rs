//! Ticket/GH10049/GH10049Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite` (its own models).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH10049/GH10049Test.php
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH10049/ReadOnlyPropertyInheritor.php
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH10049/ReadOnlyPropertyOwner.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use orm::*;
use php2rs_compatibility_tools::value::Value;

use crate::orm;

const READ_ONLY_PROPERTY_OWNER: &str =
    "Doctrine\\Tests\\ORM\\Functional\\Ticket\\GH10049\\ReadOnlyPropertyOwner";
const READ_ONLY_PROPERTY_INHERITOR: &str =
    "Doctrine\\Tests\\ORM\\Functional\\Ticket\\GH10049\\ReadOnlyPropertyInheritor";

#[tokio::test]
async fn testInheritedReadOnlyPropertyValueCanBeSet() {
    let em = orm::set_up(&[READ_ONLY_PROPERTY_OWNER, READ_ONLY_PROPERTY_INHERITOR]).await;
    let child = construct(READ_ONLY_PROPERTY_INHERITOR, &[Value::Int(10049)]);
    em.persist(&child).unwrap();
    em.flush().await.unwrap();
    em.clear().unwrap();

    em.find(READ_ONLY_PROPERTY_INHERITOR, Value::Int(10049))
        .await
        .unwrap();
}
