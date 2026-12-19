//! Entity managers that share an event manager, as `DoctrineBundle` gives
//! the entity managers of one connection the connection's.
//!
//! Upstream: none (doctrine/orm src/EntityManager.php)

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use php2rust_doctrine_event_manager::{
    EventArgs, EventListener, EventManager, EventManagerInterface, ListenerError,
};
use php2rust_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rust_doctrine_orm::entity_manager::EntityManager;
use php2rust_doctrine_orm::events;

use crate::orm;

#[derive(Default)]
struct Cleared(AtomicUsize);

impl EventListener for Cleared {
    fn call(&self, _event_name: &str, _args: &dyn EventArgs) -> Result<(), ListenerError> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

/// Two entity managers on `event_manager`.
fn entity_managers(
    event_manager: &Arc<dyn EventManagerInterface>,
) -> [Arc<dyn EntityManagerInterface>; 2] {
    [(); 2].map(|()| -> Arc<dyn EntityManagerInterface> {
        let first = orm::entity_manager(orm::connection(), None);
        let config = first.get_configuration().clone();
        EntityManager::create(
            first.get_connection().clone(),
            config,
            Some(Arc::clone(event_manager)),
        )
        .unwrap()
    })
}

#[test]
fn a_listener_of_one_entity_manager_is_the_others_too() {
    let event_manager: Arc<dyn EventManagerInterface> = Arc::new(EventManager::new());
    let [first, second] = entity_managers(&event_manager);
    assert!(Arc::ptr_eq(&event_manager, &first.get_event_manager()));
    let cleared = Arc::new(Cleared::default());
    let listener: Arc<dyn EventListener> = cleared.clone();

    first
        .get_event_manager()
        .add_event_listener(&[events::ON_CLEAR], listener.clone());
    second.clear().unwrap();
    assert_eq!(1, cleared.0.load(Ordering::SeqCst));

    second
        .get_event_manager()
        .remove_event_listener(&[events::ON_CLEAR], &listener);
    first.clear().unwrap();
    assert_eq!(1, cleared.0.load(Ordering::SeqCst));
    assert!(!event_manager.has_listeners(events::ON_CLEAR));
}

/// `$eventManager ?? new EventManager()`.
#[test]
fn entity_managers_without_one_have_their_own() {
    let first = orm::entity_manager(orm::connection(), None);
    let second = orm::entity_manager(orm::connection(), None);
    first
        .get_event_manager()
        .add_event_listener(&[events::ON_CLEAR], Arc::new(Cleared::default()));
    assert!(!second.get_event_manager().has_listeners(events::ON_CLEAR));
}
