//! The mocks of the ORM's concrete classes, as PHPUnit's
//! `createMock(ClassMetadataFactory::class)` and
//! `createStub(UnitOfWork::class)` make them: a factory built with
//! `ClassMetadataFactory::new_subclass()` whose `getLoadedMetadata()` and
//! `getMetadataFor()` are replaced, and a unit of work whose
//! `getIdentityMap()` is replaced (`UnitOfWorkOverrides`). No upstream
//! test of its own.
//!
//! Upstream: none

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::{Arc, Weak};

use php2rs_compatibility_tools::value::object::GenericObject;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::mapping::ClassMetadata;
use php2rs_doctrine_orm::mapping::class_metadata_factory::{
    ClassMetadataFactory, ClassMetadataFactorySubclass,
};
use php2rs_doctrine_orm::mapping::entity_listener_resolver::DefaultEntityListenerResolver;
use php2rs_doctrine_orm::unit_of_work::{UnitOfWork, UnitOfWorkOverrides};
use php2rs_doctrine_persistence::mapping::AbstractClassMetadataFactory as _;

/// `$factory = $this->createMock(ClassMetadataFactory::class)`.
struct FactoryMock(Vec<Arc<ClassMetadata>>);

impl ClassMetadataFactorySubclass for FactoryMock {
    fn get_loaded_metadata(&self, _: &ClassMetadataFactory) -> Vec<(String, Arc<ClassMetadata>)> {
        self.0
            .iter()
            .map(|metadata| (metadata.read().name.clone(), Arc::clone(metadata)))
            .collect()
    }

    fn get_metadata_for(
        &self,
        _: &ClassMetadataFactory,
        _: &str,
    ) -> Result<Arc<ClassMetadata>, Thrown> {
        Err(Thrown::new(
            "Doctrine\\Persistence\\Mapping\\MappingException",
            "Broken mapping.",
            0,
        ))
    }
}

#[test]
fn mocked_class_metadata_factory() {
    let first = Arc::new(ClassMetadata::new("App\\First", None, None));
    let factory = ClassMetadataFactory::new_subclass(
        "\\MockObject_ClassMetadataFactory_1",
        Arc::new(FactoryMock(vec![Arc::clone(&first), first])),
    );

    assert_eq!(
        factory.get_class_name(),
        "MockObject_ClassMetadataFactory_1"
    );
    let loaded = factory.get_loaded_metadata();
    assert_eq!(loaded.len(), 2);
    assert_eq!(loaded[0].0, "App\\First");
    let error = factory.get_metadata_for("App\\First").unwrap_err();
    assert_eq!(error.message.to_string_lossy(), "Broken mapping.");
}

#[test]
fn unmocked_class_metadata_factory_has_no_loaded_metadata() {
    assert!(ClassMetadataFactory::new().get_loaded_metadata().is_empty());
}

/// `$unitOfWork = $this->createStub(UnitOfWork::class)` with
/// `getIdentityMap()`.
struct IdentityMapStub;

impl UnitOfWorkOverrides for IdentityMapStub {
    fn get_identity_map(&self, _: &UnitOfWork) -> Option<Vec<(String, Vec<(String, Object)>)>> {
        let object = || -> Object { Arc::new(GenericObject::new("stdClass", PhpArray::new())) };
        Some(vec![
            ("App\\First".to_owned(), vec![("1".to_owned(), object())]),
            (
                "App\\Second".to_owned(),
                vec![("1".to_owned(), object()), ("2".to_owned(), object())],
            ),
        ])
    }
}

#[test]
fn stubbed_unit_of_work_identity_map() {
    let unit_of_work = UnitOfWork::new(
        Weak::<EntityManager>::new(),
        Arc::new(DefaultEntityListenerResolver::new()),
    );
    assert!(unit_of_work.get_identity_map().is_empty());

    unit_of_work.set_overrides(Some(Arc::new(IdentityMapStub)));
    let identity_map = unit_of_work.get_identity_map();
    assert_eq!(identity_map.len(), 2);
    assert_eq!(identity_map[1].1.len(), 2);
}
