//! `Configuration::setClassMetadataFactoryName()`: the entity manager
//! instantiates the configured class (`new $metadataFactoryClassName()`),
//! a class that extends `ClassMetadataFactory`, registered with
//! `register_class_metadata_factory_class()`; its overrides run where
//! PHP's would. No upstream test of its own; PHP's `Error` for a class
//! that does not exist was recorded with PHP 8.4 (`new $class` finds a
//! class case-insensitively, without its leading `\`, and names it as
//! given).
//!
//! Upstream: none

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use php2rs_compatibility_tools::value::Thrown;
use php2rs_doctrine_orm::configuration::CLASS_METADATA_FACTORY_CLASS;
use php2rs_doctrine_orm::mapping::ClassMetadata;
use php2rs_doctrine_orm::mapping::class_metadata_factory::{
    ClassMetadataFactory, ClassMetadataFactorySubclass, register_class_metadata_factory_class,
};
use php2rs_doctrine_persistence::mapping::AbstractClassMetadataFactory as _;
use php2rs_doctrine_persistence::php_reflection;

use crate::orm::{self, CMS_USER};

/// `CustomClassMetadataFactory`.
const CUSTOM_CLASS_METADATA_FACTORY: &str = "Doctrine\\Tests\\ORM\\CustomClassMetadataFactory";

/// The `doLoadMetadata()` calls of the custom factories.
static LOADS: AtomicUsize = AtomicUsize::new(0);

/// `class CustomClassMetadataFactory extends ClassMetadataFactory`:
/// `stdClass` is the metadata of `CmsUser`, and is not transient.
struct CustomClassMetadataFactory;

impl ClassMetadataFactorySubclass for CustomClassMetadataFactory {
    fn get_metadata_for(
        &self,
        this: &ClassMetadataFactory,
        class_name: &str,
    ) -> Result<Arc<ClassMetadata>, Thrown> {
        this.parent_get_metadata_for(if class_name == "stdClass" {
            CMS_USER
        } else {
            class_name
        })
    }

    fn is_transient(&self, this: &ClassMetadataFactory, class_name: &str) -> Result<bool, Thrown> {
        Ok(class_name != "stdClass" && this.parent_is_transient(class_name)?)
    }

    fn do_load_metadata(
        &self,
        this: &ClassMetadataFactory,
        class: &Arc<ClassMetadata>,
        parent: Option<&Arc<ClassMetadata>>,
        root_entity_found: bool,
        non_superclass_parents: &[String],
    ) -> Result<(), Thrown> {
        LOADS.fetch_add(1, Ordering::SeqCst);
        this.parent_do_load_metadata(class, parent, root_entity_found, non_superclass_parents)
    }
}

fn register() {
    register_class_metadata_factory_class(
        CUSTOM_CLASS_METADATA_FACTORY,
        Arc::new(|| Arc::new(CustomClassMetadataFactory)),
    );
}

#[test]
fn default_class_metadata_factory() {
    let em = orm::entity_manager(orm::connection(), None);

    assert_eq!(
        em.get_metadata_factory().get_class_name(),
        CLASS_METADATA_FACTORY_CLASS
    );
    assert!(em.is_transient("stdClass").unwrap());
}

#[test]
fn custom_class_metadata_factory_is_instantiated() {
    register();
    let em = orm::entity_manager_with(orm::connection(), |config| {
        config
            .set_class_metadata_factory_name("\\doctrine\\tests\\orm\\CUSTOMCLASSMETADATAFACTORY");
    });
    let factory = em.get_metadata_factory();

    assert_eq!(factory.get_class_name(), CUSTOM_CLASS_METADATA_FACTORY);
    assert!(php_reflection::is_a(
        factory.get_class_name(),
        CLASS_METADATA_FACTORY_CLASS
    ));
    assert!(!em.is_transient("stdClass").unwrap());
    assert!(!em.get_metadata_factory().is_transient("stdClass").unwrap());

    let loads = LOADS.load(Ordering::SeqCst);
    assert_eq!(
        em.get_class_metadata("stdClass").unwrap().read().name,
        CMS_USER
    );
    assert!(LOADS.load(Ordering::SeqCst) > loads);
}

#[test]
fn unknown_class_metadata_factory_class() {
    let error = orm::entity_manager_try_with(orm::connection(), |config| {
        config.set_class_metadata_factory_name("\\Nope\\Factory");
    })
    .unwrap_err();

    assert_eq!(error.class, "Error");
    assert_eq!(
        error.message.to_string_lossy(),
        "Class \"\\Nope\\Factory\" not found"
    );
}
