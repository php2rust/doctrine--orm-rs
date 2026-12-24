//! Ticket/DDC933Test.php at doctrine/orm 00c2fd70da291cca1ec75f4dae5344fe3df588fa,
//! on `MySQL` and `PostgreSQL` (`server.rs`): upstream skips it on
//! `SQLite` ("It should not run on in-memory databases").
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/DDC933Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use company::{COMPANY_MANAGER, COMPANY_MODELS, company_manager};
use php2rs_compatibility_tools::value::Value;
use php2rs_doctrine_dbal::LockMode;

use crate::orm::{call, s};
use crate::{company, server};

#[tokio::test]
async fn testLockCTIClass() {
    server::on_servers("testLockCTIClass", &COMPANY_MODELS, async |server_em| {
        let em = &server_em.em;
        let manager = company_manager("beberlei", 1234, "Foo", "Vice President of This Test");

        em.persist(&manager).unwrap();
        em.flush().await.unwrap();

        em.begin_transaction().await.unwrap();
        em.lock(&manager, LockMode::PessimisticRead, None)
            .await
            .unwrap();
        em.rollback().await.unwrap();

        // if lock hasn't been released we'd have an exception here
        let id = call(&manager, "getId", &[]);
        assert_manager_can_be_updated_on_another_connection(server_em, id, "Master of This Test")
            .await;
    })
    .await;
}

async fn assert_manager_can_be_updated_on_another_connection(
    server_em: &server::ServerEm,
    id: Value,
    new_name: &str,
) {
    let em = server_em.other_entity_manager();

    let manager = em.find(COMPANY_MANAGER, id.clone()).await.unwrap().unwrap();
    call(&manager, "setName", &[s(new_name)]);

    em.flush().await.unwrap();
    em.clear().unwrap();

    let manager = em.find(COMPANY_MANAGER, id).await.unwrap().unwrap();
    assert_eq!(s(new_name), call(&manager, "getName", &[]));
}
