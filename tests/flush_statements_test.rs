//! What `flush()` gives to the driver: the statements of the inserts, and
//! the changes that a `preUpdate` listener makes. No upstream test has
//! these cases; the behaviour is that of doctrine/orm 3.6 in PHP.
//!
//! Upstream: none

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::any::Any;
use std::sync::Arc;

use orm::{CMS_MODELS, cms_user_with, create_schema, entity_manager, new_object, s, set};
use php2rs_doctrine_event_manager::{
    EventArgs, EventListener, EventListenerRegistry, EventManager, ListenerError,
};
use php2rs_doctrine_orm::event::PreUpdateEventArgs;
use php2rs_doctrine_orm::events;

use crate::orm;
use crate::query_log::{logging_connection, set_up_logged};

const COUNTRY: &str = "Doctrine\\Tests\\Models\\MixedToOneIdentity\\Country";
const FORUM_AVATAR: &str = "Doctrine\\Tests\\Models\\Forum\\ForumAvatar";

/// `BasicEntityPersister::executeInserts()` prepares one statement for all
/// queued entities.
#[tokio::test]
async fn one_statement_inserts_all_entities() {
    let (em, log) = set_up_logged(&[COUNTRY]).await;
    for name in ["Italy", "Germany"] {
        let country = new_object(COUNTRY);
        set(&country, "country", s(name));
        em.persist(&country).unwrap();
    }
    log.reset_and_enable();
    em.flush().await.unwrap();

    assert_eq!(log.prepared().len(), 1, "{:?}", log.prepared());
    assert_eq!(log.queries().len(), 2);
    let countries = em.get_repository(COUNTRY).unwrap();
    assert_eq!(countries.find_all().await.unwrap().len(), 2);
}

/// It also prepares a statement that has no parameters.
#[tokio::test]
async fn an_insert_without_parameters_is_prepared() {
    let (em, log) = set_up_logged(&[FORUM_AVATAR]).await;
    em.persist(&new_object(FORUM_AVATAR)).unwrap();
    log.reset_and_enable();
    em.flush().await.unwrap();

    let insert = "INSERT INTO forum_avatars (id) VALUES (null)";
    assert_eq!(log.prepared(), [insert]);
}

/// Changes the name through the arguments, and the status through the unit
/// of work.
struct ChangingListener;

impl EventListener for ChangingListener {
    fn call(&self, _event_name: &str, event_args: &dyn EventArgs) -> Result<(), ListenerError> {
        let args = (event_args as &dyn Any)
            .downcast_ref::<PreUpdateEventArgs>()
            .expect("PreUpdateEventArgs");
        let user = args.get_object();
        let uow = args.get_object_manager().get_unit_of_work();
        uow.property_changed(user, "status", s("dev"), s("dev"))?;
        assert!(args.has_changed_field("status"));
        args.set_new_value("name", s("Listener"))?;
        Ok(())
    }
}

/// PHP gives the change set to the arguments by reference. So the update
/// has both changes, also that of a value that stays the same.
#[tokio::test]
async fn a_listener_changes_the_change_set_of_the_unit_of_work() {
    let (connection, log) = logging_connection();
    let event_manager = EventManager::new();
    event_manager.add_event_listener(&[events::PRE_UPDATE], Arc::new(ChangingListener));
    let em = entity_manager(connection, Some(event_manager));
    create_schema(&em, &CMS_MODELS).await;
    let user = cms_user_with("Roman", "romanb", "dev");
    em.persist(&user).unwrap();
    em.flush().await.unwrap();

    set(&user, "name", s("Benjamin"));
    log.reset_and_enable();
    em.flush().await.unwrap();

    let entries = log.entries();
    let update = entries.iter().find(|(sql, ..)| sql.starts_with("UPDATE"));
    let (sql, params, _) = update.unwrap();
    assert_eq!(
        sql,
        "UPDATE cms_users SET name = ?, status = ? WHERE id = ?"
    );
    let params: Vec<_> = params.values().cloned().collect();
    assert_eq!(params[..2], [s("Listener"), s("dev")]);
}
