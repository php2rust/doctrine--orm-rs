//! Ticket/GH7869Test.php at doctrine/orm 00c2fd70da291cca1ec75f4dae5344fe3df588fa,
//! on `SQLite` (its own models).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH7869Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value};
use php2rs_doctrine_orm::decorator::{Decorated, EntityManagerDecorator};
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::mapping::ClassMetadata;
use php2rs_doctrine_orm::mapping::class_metadata::FETCH_EAGER;
use php2rs_doctrine_orm::unit_of_work::{Hints, UnitOfWork};
use ticket::*;

use crate::ticket;

/// `new class ($em) extends EntityManagerDecorator`: counts the
/// `getClassMetadata()` calls.
struct CountingDecorator {
    wrapped: Arc<dyn EntityManagerInterface>,
    get_class_metadata_calls: AtomicUsize,
}

impl EntityManagerDecorator for CountingDecorator {
    fn wrapped(&self) -> &Arc<dyn EntityManagerInterface> {
        &self.wrapped
    }

    fn get_class_metadata(&self, class_name: &str) -> Result<Arc<ClassMetadata>, Thrown> {
        self.get_class_metadata_calls.fetch_add(1, Ordering::SeqCst);

        self.wrapped.get_class_metadata(class_name)
    }
}

#[tokio::test]
async fn testDQLDeferredEagerLoad() {
    let wrapped = ticket::set_up(&["GH7869Appointment", "GH7869Patient"]).await;
    let em = Arc::new(Decorated(CountingDecorator {
        wrapped: Arc::clone(&wrapped),
        get_class_metadata_calls: AtomicUsize::new(0),
    }));
    let em_dyn: Arc<dyn EntityManagerInterface> = em.clone();

    let mut hints = Hints {
        defer_eager_load: true,
        fetch_mode: vec![(
            class("GH7869Appointment"),
            "patient".to_owned(),
            Some(FETCH_EAGER),
        )],
        ..Hints::default()
    };

    let uow = UnitOfWork::new(
        Arc::downgrade(&em_dyn),
        wrapped.get_configuration().get_entity_listener_resolver(),
    );
    let mut data = PhpArray::new();
    data.insert("id", Value::Int(1));
    data.insert("patient_id", Value::Int(1));
    uow.create_entity(&class("GH7869Appointment"), data, &mut hints)
        .await
        .unwrap();
    uow.clear().unwrap();
    uow.trigger_eager_loads().await.unwrap();

    assert_eq!(4, em.get_class_metadata_calls.load(Ordering::SeqCst));
}
