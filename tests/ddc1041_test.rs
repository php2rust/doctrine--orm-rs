//! Ticket/DDC1041Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite` (the company models).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/DDC1041Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;

use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;

use crate::{company, orm};

async fn set_up() -> Arc<dyn EntityManagerInterface> {
    company::register_listeners();
    orm::set_up(&company::COMPANY_MODELS).await
}

use company::{COMPANY_FIX_CONTRACT, COMPANY_FLEX_CONTRACT, company_contract};
use orm::{get, set};
use php2rs_compatibility_tools::value::Value;

#[tokio::test]
async fn testGrabWrongSubtypeReturnsNull() {
    let em = set_up().await;
    let fix = company_contract(COMPANY_FIX_CONTRACT);
    set(&fix, "fixPrice", Value::Int(2000));

    em.persist(&fix).unwrap();
    em.flush().await.unwrap();

    let id = get(&fix, "id");

    assert!(
        em.find(COMPANY_FLEX_CONTRACT, id.clone())
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        em.get_reference(COMPANY_FLEX_CONTRACT, id)
            .await
            .unwrap()
            .is_none()
    );
}
