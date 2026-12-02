//! Port of `ClassMetadataLoadEventTest`: the test case is the
//! `loadClassMetadata` listener of the entity manager's event manager.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Mapping/ClassMetadataLoadEventTest.php

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]
#![allow(non_snake_case)]

use std::any::Any;
use std::sync::Arc;

use php_value::php_array;
use php2rust_doctrine_event_manager::{
    EventArgs, EventListener, EventListenerRegistry as _, ListenerError,
};
use php2rust_doctrine_orm::event::LoadClassMetadataEventArgs;
use php2rust_doctrine_orm::events;
use php2rust_doctrine_persistence::mapping::AbstractClassMetadataFactory;

use crate::orm;

/// `$this` as the listener: `loadClassMetadata()`.
struct ClassMetadataLoadEventTest;

impl EventListener for ClassMetadataLoadEventTest {
    fn call(&self, event_name: &str, event_args: &dyn EventArgs) -> Result<(), ListenerError> {
        if event_name != events::LOAD_CLASS_METADATA {
            return Err(php2rust_doctrine_event_manager::undefined_method(
                r"Doctrine\Tests\ORM\Mapping\ClassMetadataLoadEventTest",
                event_name,
            ));
        }
        let event_args = (event_args as &dyn Any)
            .downcast_ref::<LoadClassMetadataEventArgs>()
            .expect("LoadClassMetadataEventArgs");
        let class_metadata = event_args.get_class_metadata();
        let field = php_array! {
            "fieldName" => "about",
            "type" => "string",
            "length" => 255,
        };
        class_metadata
            .write()
            .map_field(field)
            .map_err(|e| Box::new(e) as ListenerError)
    }
}

#[test]
fn testEvent() {
    let entity_manager = orm::entity_manager(orm::connection(), None);
    let metadata_factory = entity_manager.get_metadata_factory();
    entity_manager.with_event_manager(|evm| {
        evm.add_event_listener(
            &[events::LOAD_CLASS_METADATA],
            Arc::new(ClassMetadataLoadEventTest),
        );
    });
    let class_metadata = metadata_factory
        .get_metadata_for(r"Doctrine\Tests\ORM\Mapping\LoadEventTestEntity")
        .unwrap();
    let class_metadata = class_metadata.read();
    assert!(class_metadata.has_field("about"));
    // A PropertyAccessor, by the map's type.
    assert!(class_metadata.property_accessors.get("about").is_some());
}
