//! Functional/SequenceGeneratorTest.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on the servers whose platform supports sequences (`PostgreSQL`;
//! `server.rs`): upstream skips it on the others ("Only working for
//! Databases that support sequences.").
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/SequenceGeneratorTest.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use crate::orm::new_object;
use crate::{orm, server};

const SEQUENCE_ENTITY: &str = "Doctrine\\Tests\\ORM\\Functional\\SequenceEntity";

#[tokio::test]
async fn testHighAllocationSizeSequence() {
    server::on_servers("testHighAllocationSizeSequence", &[], async |server_em| {
        let em = &server_em.em;
        if !em.get_platform().supports_sequences() {
            eprintln!(
                "testHighAllocationSizeSequence: skipped: Only working for Databases that support sequences."
            );
            return;
        }
        orm::create_schema_for_models(em, &[SEQUENCE_ENTITY]).await.unwrap();

        for _ in 0..11 {
            em.persist(&new_object(SEQUENCE_ENTITY)).unwrap();
        }

        em.flush().await.unwrap();

        let all = em
            .get_repository(SEQUENCE_ENTITY)
            .unwrap()
            .find_all()
            .await
            .unwrap();
        assert_eq!(11, all.len());
    })
    .await;
}
