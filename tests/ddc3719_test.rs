//! Ticket/DDC3719Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite` (the company models).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/DDC3719Test.php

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

use company::{COMPANY_FLEX_CONTRACT, company_contract, company_manager, mark_completed};
use orm::{append, get};
use php2rs_compatibility_tools::value::Value;
use php2rs_doctrine_collections::Criteria;
use php2rs_doctrine_orm::collection_object as coll;

#[tokio::test]
async fn testCriteriaOnNotOwningSide() {
    let em = set_up().await;
    let manager = company_manager("Gandalf", 666, "Marketing", "Boss");
    em.persist(&manager).unwrap();

    let contract_a = company_contract(COMPANY_FLEX_CONTRACT);
    mark_completed(&contract_a);
    append(&contract_a, "managers", Value::Object(manager.clone()));
    em.persist(&contract_a).unwrap();

    let contract_b = company_contract(COMPANY_FLEX_CONTRACT);
    append(&contract_b, "managers", Value::Object(manager.clone()));
    em.persist(&contract_b).unwrap();

    em.flush().await.unwrap();
    em.refresh(&manager).await.unwrap();

    let contracts = get(&manager, "managedContracts");
    assert_eq!(2, coll::count(&contracts).await.unwrap());

    // `Criteria::ASC` is not defined in collections 3: `Criteria::create()`.
    let mut criteria = Criteria::create();
    criteria.r#where(Criteria::expr().eq("completed", Value::Bool(true)));

    let completed_contracts = coll::matching(&contracts, &criteria).await.unwrap();
    assert_eq!(1, coll::count(&completed_contracts).await.unwrap());
}
