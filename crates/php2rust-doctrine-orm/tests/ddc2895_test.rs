//! Ticket/DDC2895Test.php at doctrine/orm 00c2fd70da291cca1ec75f4dae5344fe3df588fa,
//! on `SQLite` (its own models).
//! `setLastModifiedPreUpdate()` is the model's method
//! (`common/model_methods.rs`).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/DDC2895Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use orm::*;
use php_value::Value;
use ticket::*;

use crate::{orm, ticket};

#[tokio::test]
async fn testPostLoadOneToManyInheritance() {
    let em = ticket::set_up(&["DDC2895"]).await;
            Ok(())
        }),
    );

    let cm = em.get_class_metadata(&class("DDC2895")).unwrap();
    let callbacks: Vec<(String, Vec<String>)> = cm
        .read()
        .lifecycle_callbacks
        .iter()
        .map(|(event, callbacks)| (event.to_owned(), callbacks.clone()))
        .collect();
    assert_eq!(
        vec![
            (
                "prePersist".to_owned(),
                vec!["setLastModifiedPreUpdate".to_owned()]
            ),
            (
                "preUpdate".to_owned(),
                vec!["setLastModifiedPreUpdate".to_owned()]
            ),
        ],
        callbacks
    );

    let ddc2895 = new("DDC2895");
    em.persist(&ddc2895).unwrap();
    em.flush().await.unwrap();
    em.clear().unwrap();

    let ddc2895 = find(&em, "DDC2895", get(&ddc2895, "id")).await.unwrap();

    assert_ne!(Value::Null, get(&ddc2895, "lastModified"));
}
