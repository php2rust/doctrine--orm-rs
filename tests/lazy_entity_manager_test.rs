//! The entity manager as a lazy ghost (`newLazyGhost()`,
//! `resetAsLazyGhost()`), seen through `EntityManagerInterface`:
//! `ReflectionClass::isUninitializedLazyObject()` is
//! `is_uninitialized_lazy_object()`, the first use of the manager runs
//! its initializer (as the first access to a ghost's state does in PHP),
//! and `as_entity_manager()` is `$em instanceof EntityManager`. No
//! upstream test of its own (`EntityManagerTest::testLazyGhostEntityManager`
//! covers the reset).
//!
//! Upstream: none

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use php2rs_compatibility_tools::value::{Thrown, php_array};
use php2rs_doctrine_orm::configuration::Configuration;
use php2rs_doctrine_orm::decorator::entity_manager_decorator::{Decorated, EntityManagerDecorator};
use php2rs_doctrine_orm::entity_manager::{EntityManager, EntityManagerInitializer};
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::mapping::driver::AttributeDriver;
use php2rs_doctrine_orm::object::construct;

use crate::orm::{self, CMS_MODELS, CMS_USER, cms_user_with};

fn configuration() -> Configuration {
    let config = Configuration::new();
    config.set_metadata_driver_impl(Arc::new(
        AttributeDriver::new(Vec::<String>::new(), true).unwrap(),
    ));
    config.enable_native_lazy_objects(true).unwrap();
    config
}

/// A lazy ghost whose initializer counts its runs.
fn ghost(runs: &Arc<AtomicUsize>) -> (Arc<dyn EntityManagerInterface>, EntityManagerInitializer) {
    let counted = Arc::clone(runs);
    let initializer: EntityManagerInitializer = Arc::new(move |_: &EntityManager| {
        counted.fetch_add(1, Ordering::SeqCst);
        Ok(())
    });
    let em = EntityManager::new_lazy_ghost(
        orm::connection(),
        configuration(),
        None,
        Arc::clone(&initializer),
    )
    .unwrap();
    (em, initializer)
}

#[test]
fn lazy_ghost_is_uninitialized_until_used() {
    let runs = Arc::new(AtomicUsize::new(0));
    let (em, initializer) = ghost(&runs);

    assert!(em.is_uninitialized_lazy_object());
    assert_eq!(runs.load(Ordering::SeqCst), 0);

    let _ = em.get_metadata_factory();
    assert!(!em.is_uninitialized_lazy_object());
    assert_eq!(runs.load(Ordering::SeqCst), 1);
    let _ = em.get_connection();
    assert_eq!(runs.load(Ordering::SeqCst), 1);

    em.as_entity_manager()
        .expect("an EntityManager")
        .reset_as_lazy_ghost(initializer);
    assert!(em.is_uninitialized_lazy_object());
    em.as_entity_manager()
        .unwrap()
        .initialize_lazy_object()
        .unwrap();
    assert!(!em.is_uninitialized_lazy_object());
    assert_eq!(runs.load(Ordering::SeqCst), 2);
}

#[test]
fn failed_initializer_is_thrown_and_leaves_the_ghost_lazy() {
    let initializer: EntityManagerInitializer =
        Arc::new(|_: &EntityManager| Err(Thrown::new("LogicException", "not now", 0)));
    let em = EntityManager::new_lazy_ghost(orm::connection(), configuration(), None, initializer)
        .unwrap();
    let em: Arc<dyn EntityManagerInterface> = em;
    crate::models::register();
    let user = construct(CMS_USER, &[]).unwrap();

    let error = em.persist(&user).unwrap_err();
    assert_eq!(error.class, "LogicException");
    assert_eq!(error.message.to_string_lossy(), "not now");
    assert!(em.is_uninitialized_lazy_object());
}

/// A decorator that overrides nothing.
struct PlainDecorator(Arc<dyn EntityManagerInterface>);

impl EntityManagerDecorator for PlainDecorator {
    fn wrapped(&self) -> &Arc<dyn EntityManagerInterface> {
        &self.0
    }
}

#[test]
fn a_decorator_is_not_the_lazy_object() {
    let runs = Arc::new(AtomicUsize::new(0));
    let (em, _) = ghost(&runs);
    let decorator: Arc<dyn EntityManagerInterface> =
        Arc::new(Decorated(PlainDecorator(Arc::clone(&em))));

    assert!(!decorator.is_uninitialized_lazy_object());
    assert!(decorator.as_entity_manager().is_none());
    assert!(em.is_uninitialized_lazy_object());
    let _ = decorator.is_open();
    assert!(!em.is_uninitialized_lazy_object());
}

/// A worker that resets a closed entity manager gets a new one from PHP:
/// the next flush must not insert what the failed one left.
#[tokio::test]
async fn a_reset_manager_does_not_insert_the_entity_of_a_failed_flush() {
    let em = orm::entity_manager(orm::connection(), None);
    orm::create_schema(&em, &CMS_MODELS).await;
    for name in ["first", "second"] {
        em.persist(&cms_user_with(name, "the same", "developer"))
            .unwrap();
    }
    assert!(em.flush().await.is_err());

    let manager = em.as_ref().as_entity_manager().unwrap();
    manager.reset_as_lazy_ghost(Arc::new(|_| Ok(())));
    em.persist(&cms_user_with("third", "another", "developer"))
        .unwrap();
    em.flush().await.unwrap();

    let query = em.create_query("SELECT u.name FROM Doctrine\\Tests\\Models\\CMS\\CmsUser u");
    let names = query.get_single_column_result().await.unwrap();
    assert_eq!(names, php_array!["third"].into());
}
