//! `$this->createMock(UnitOfWork::class)` set on the test's entity
//! manager: the unit of work asks these mocked methods first
//! (`UnitOfWork::set_overrides()`), and each counts its calls.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Query/QueryTest.php

#![allow(dead_code, reason = "each test binary uses a part of the helpers")]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::persistent_collection::PersistentCollection;
use php2rs_doctrine_orm::unit_of_work::{UnitOfWork, UnitOfWorkOverrides};

/// The mocked methods' call counts. A mocked method does nothing and
/// gives its type's default, as a PHPUnit mock's method does.
#[derive(Default)]
pub struct UnitOfWorkMock {
    pub get_single_identifier_value: AtomicUsize,
    pub schedule_collection_deletion: AtomicUsize,
}

impl UnitOfWorkMock {
    /// `$em->setUnitOfWork($unitOfWork)`.
    pub fn set(em: &Arc<dyn EntityManagerInterface>) -> Arc<Self> {
        let mock = Arc::new(Self::default());
        em.get_unit_of_work().set_overrides(Some(mock.clone()));
        mock
    }

    pub fn calls(counter: &AtomicUsize) -> usize {
        counter.load(Ordering::SeqCst)
    }
}

impl UnitOfWorkOverrides for UnitOfWorkMock {
    fn get_single_identifier_value(
        &self,
        _unit_of_work: &UnitOfWork,
        _entity: &Object,
    ) -> Option<Result<Value, Thrown>> {
        self.get_single_identifier_value
            .fetch_add(1, Ordering::SeqCst);
        Some(Ok(Value::Null))
    }

    fn schedule_collection_deletion(
        &self,
        _unit_of_work: &UnitOfWork,
        _coll: &Arc<PersistentCollection>,
    ) -> Option<()> {
        self.schedule_collection_deletion
            .fetch_add(1, Ordering::SeqCst);
        Some(())
    }
}
