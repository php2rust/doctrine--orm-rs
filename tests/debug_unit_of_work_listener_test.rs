//! `DebugUnitOfWorkListener` on `SQLite` (the cms models). No upstream test
//! uses it; the expected text is read from the upstream source.
//!
//! Upstream: none (doctrine/orm src/Tools/DebugUnitOfWorkListener.php)

#![allow(
    clippy::unwrap_used,
    reason = "test helpers; a panic is a test failure"
)]

use orm::*;
use php2rust_doctrine_event_manager::{EventListener, EventManager};
use php2rust_doctrine_orm::event::{self, ManagerEventArgs};
use php2rust_doctrine_orm::events;
use php2rust_doctrine_orm::internal::object_id;
use php2rust_doctrine_orm::tools::debug_unit_of_work_listener::DebugUnitOfWorkListener;

use crate::orm;

/// A path in a new temporary directory; the file does not exist.
fn new_file(name: &str) -> String {
    let dir =
        std::env::temp_dir().join(format!("php2rust-debug-uow-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("dump.txt");
    let _ = std::fs::remove_file(&file);
    file.to_string_lossy().into_owned()
}

#[tokio::test]
async fn dumps_the_identity_map() {
    let em = entity_manager(connection(), Some(EventManager::new()));
    create_schema(&em, &CMS_MODELS).await;

    let empty = new_file("empty");
    DebugUnitOfWorkListener::new(empty.as_str(), "ctx")
        .dump_identity_map(em.as_ref())
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(&empty).unwrap(),
        "Flush Operation [ctx] - Empty identity map.\n"
    );

    // fopen($file, 'xb+') of a file that exists gives false.
    let e = DebugUnitOfWorkListener::new(empty.as_str(), "ctx")
        .dump_identity_map(em.as_ref())
        .unwrap_err();
    assert_eq!(e.class, "TypeError");

    let user = cms_user_with("Roman", "romanb", "dev");
    em.persist(&user).unwrap();
    em.flush().await.unwrap();

    let dump = new_file("user");
    DebugUnitOfWorkListener::new(dump.as_str(), "ctx")
        .dump_identity_map(em.as_ref())
        .unwrap();
    let text = std::fs::read_to_string(&dump).unwrap();
    let id = get(&user, "id");
    let expected_head = format!(
        "Flush Operation [ctx] - Dumping identity map:\nClass: {CMS_USER}\n Entity: id={} [MANAGED] {}\n  Associations:\n",
        php2rust_doctrine_orm::utility::to_text(&id),
        object_id(&user)
    );
    assert!(text.starts_with(&expected_head), "{text}");
    assert!(
        text.contains("   phonenumbers [INITIALIZED] PersistentCollection 0 elements\n"),
        "{text}"
    );
    assert!(text.contains("   address  NULL\n"), "{text}");
}

#[tokio::test]
async fn listens_to_on_flush_only() {
    let em = entity_manager(connection(), Some(EventManager::new()));
    let listener = DebugUnitOfWorkListener::new(new_file("listener"), "");

    let args = ManagerEventArgs::new(event::ON_FLUSH_EVENT_ARGS, em.clone());
    listener.call(events::ON_FLUSH, &args).unwrap();

    let e = event::listener_error(listener.call(events::PRE_FLUSH, &args).unwrap_err());
    assert_eq!(e.class, "Error");
    assert_eq!(
        e.message.to_string_lossy(),
        "Call to undefined method Doctrine\\ORM\\Tools\\DebugUnitOfWorkListener::preFlush()"
    );
}
