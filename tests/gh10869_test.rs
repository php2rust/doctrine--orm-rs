//! Ticket/GH10869Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite`. The `postPersist` listener's `flush()` runs inside the
//! handler: on `SQLite` it finishes at once (`run_now`, PLAN.md, D1).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH10869Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value as php_value;
use php2rs_doctrine_event_manager::{EventArgs, EventListener, ListenerError};
use php2rs_doctrine_orm::event::LifecycleEventArgs;
use php2rs_doctrine_orm::events;
use php2rs_doctrine_orm::run_now::run_now;
use php2rs_doctrine_orm::utility::to_text;

use crate::orm::{get, s, set};
use crate::ticket;

/// The anonymous `postPersist` listener.
struct PostPersistListener;

impl EventListener for PostPersistListener {
    fn call(&self, event_name: &str, event_args: &dyn EventArgs) -> Result<(), ListenerError> {
        assert_eq!(events::POST_PERSIST, event_name);
        let any: &dyn Any = event_args;
        let args = any.downcast_ref::<LifecycleEventArgs>().unwrap();
        let object = args.get_object();
        let object_manager = args.get_object_manager();

        set(
            object,
            "field",
            s(&format!("test {}", to_text(&get(object, "id")))),
        );
        run_now(object_manager.flush())?;
        Ok(())
    }
}

#[tokio::test]
async fn testPostPersistListenerUpdatingObjectFieldWhileOtherInsertPending() {
    let em = ticket::set_up(&["GH10869Entity"]).await;

    let entity1 = ticket::new("GH10869Entity");
    em.persist(&entity1).unwrap();

    let entity2 = ticket::new("GH10869Entity");
    em.persist(&entity2).unwrap();

    let listener: Arc<dyn EventListener> = Arc::new(PostPersistListener);
    em.get_event_manager()
        .add_event_listener(&[events::POST_PERSIST], listener);

    em.flush().await.unwrap();
    em.clear().unwrap();

    let expected = |entity: &php_value::Object| s(&format!("test {}", to_text(&get(entity, "id"))));
    assert_eq!(expected(&entity1), get(&entity1, "field"));
    assert_eq!(expected(&entity2), get(&entity2, "field"));

    let entity1_reloaded = ticket::find(&*em, "GH10869Entity", get(&entity1, "id"))
        .await
        .unwrap();
    assert!(get(&entity1, "field").identical(&get(&entity1_reloaded, "field")));
    let entity2_reloaded = ticket::find(&*em, "GH10869Entity", get(&entity2, "id"))
        .await
        .unwrap();
    assert!(get(&entity2, "field").identical(&get(&entity2_reloaded, "field")));
}
