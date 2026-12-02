//! The method bodies of the test models (decision D2): what the converter
//! emits next to each class. The ORM calls them through
//! `PhpObject::call_method()` and its lifecycle callbacks; tests call
//! them as `$entity->method()`.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Entity/ConstructorTest.php tests/Tests/ORM/Functional/Ticket/DDC1707Test.php tests/Tests/ORM/Functional/Ticket/DDC1655Test.php tests/Tests/ORM/Functional/Ticket/DDC2895Test.php tests/Tests/ORM/Functional/Ticket/DDC2996Test.php tests/Tests/ORM/Functional/Ticket/DDC3033Test.php tests/Tests/ORM/Functional/Ticket/DDC345Test.php tests/Tests/Models/DDC3597/DDC3597Root.php

#![allow(dead_code, reason = "each test binary uses a part of the models")]

use std::any::Any;
use std::sync::Once;
use std::task::{Context, Poll, Waker};

use php_value::datetime::{DateTime, DateTimeImmutable, TimeZone};
use php_value::{Object, Thrown, Value};
use php2rust_doctrine_orm::event::{LifecycleEventArgs, ManagerEventArgs};
use php2rust_doctrine_orm::object::{Call, register_method, void_method};

use super::orm::{get, obj, set};

const TICKET: &str = "Doctrine\\Tests\\ORM\\Functional\\Ticket\\";

fn ticket(short: &str) -> String {
    format!("{TICKET}{short}")
}

/// `new DateTime()`.
fn now() -> Value {
    DateTime::object(DateTimeImmutable::now(TimeZone::Utc))
}

/// `$this->$property++` (`null++` is 1).
fn increment(this: &Object, property: &str) {
    let next = match get(this, property) {
        Value::Int(n) => n + 1,
        _ => 1,
    };
    set(this, property, Value::Int(next));
}

/// The event arguments of a lifecycle callback, as the class it declares.
fn event<'a, T: Any>(call: Call<'a>, class: &str) -> Result<&'a T, Thrown> {
    call.event
        .and_then(|event| (event as &dyn Any).downcast_ref::<T>())
        .ok_or_else(|| Thrown::new("TypeError", format!("Argument #1 must be of type {class}"), 0))
}

/// Declares the bodies, once per process.
pub fn register() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        constructor_test();
        ddc1655();
        ddc1707();
        ddc2895();
        ddc2996();
        ddc3033();
        ddc345();
        ddc3597();
    });
}

fn constructor_test() {
    // ConstructorTestEntity1::__construct(string|null $username = null)
    register_method(
        "Doctrine\\Tests\\ORM\\Entity\\ConstructorTestEntity1",
        "__construct",
        void_method(|this, call| {
            let username = call.argument(0);
            if !username.is_null() {
                set(this, "username", username);
            }
            Ok(())
        }),
    );
}

fn ddc1655() {
    // DDC1655Foo::postLoad(): $this->loaded++;
    register_method(
        &ticket("DDC1655Foo"),
        "postLoad",
        void_method(|this, _| {
            increment(this, "loaded");
            Ok(())
        }),
    );
    // DDC1655Bar::postSubLoaded(): $this->subLoaded++;
    register_method(
        &ticket("DDC1655Bar"),
        "postSubLoaded",
        void_method(|this, _| {
            increment(this, "subLoaded");
            Ok(())
        }),
    );
}

fn ddc1707() {
    // DDC1707Base::onPostLoad(): $this->postLoad = true;
    register_method(
        &ticket("DDC1707Base"),
        "onPostLoad",
        void_method(|this, _| {
            set(this, "postLoad", Value::Bool(true));
            Ok(())
        }),
    );
}

fn ddc2895() {
    // AbstractDDC2895::setLastModified($lastModified)
    register_method(
        &ticket("AbstractDDC2895"),
        "setLastModified",
        void_method(|this, call| {
            set(this, "lastModified", call.argument(0));
            Ok(())
        }),
    );
    // AbstractDDC2895::getLastModified()
    register_method(
        &ticket("AbstractDDC2895"),
        "getLastModified",
        std::sync::Arc::new(|this, _| Ok(get(this, "lastModified"))),
    );
    // AbstractDDC2895::setLastModifiedPreUpdate():
    // $this->setLastModified(new DateTime());
    register_method(
        &ticket("AbstractDDC2895"),
        "setLastModifiedPreUpdate",
        void_method(|this, _| {
            php2rust_doctrine_orm::object::invoke(
                this,
                "setLastModified",
                Call::with(&[now()]),
            )
            .map(drop)
        }),
    );
}

fn ddc2996() {
    // DDC2996UserPreference::preFlush(PreFlushEventArgs $event)
    register_method(
        &ticket("DDC2996UserPreference"),
        "preFlush",
        void_method(|this, call| {
            let event = event::<ManagerEventArgs>(call, "PreFlushEventArgs")?;
            let em = event.get_object_manager();
            let uow = em.get_unit_of_work();
            let user = obj(&get(this, "user"));
            if !uow.get_original_entity_data(&user).is_empty() {
                // $this->user->counter++;
                increment(&user, "counter");
                uow.recompute_single_entity_change_set(
                    &em.get_class_metadata(user.class())?,
                    &user,
                )?;
            }
            Ok(())
        }),
    );
}

fn ddc3033() {
    // DDC3033Product::preUpdate(PreUpdateEventArgs $eventArgs): void {}
    register_method(
        &ticket("DDC3033Product"),
        "preUpdate",
        void_method(|_, _| Ok(())),
    );
    // DDC3033Product::postUpdate(PostUpdateEventArgs $eventArgs)
    // (`computeChangeSet()` is async; the callback is synchronous, so it
    // polls it once: it does not wait on the database here.)
    register_method(
        &ticket("DDC3033Product"),
        "postUpdate",
        void_method(|this, call| {
            let event_args = event::<LifecycleEventArgs>(call, "PostUpdateEventArgs")?;
            let em = event_args.get_object_manager();
            let uow = em.get_unit_of_work();
            let entity = event_args.get_object();
            let class_metadata = em.get_class_metadata(entity.class())?;
            let mut compute = uow.compute_change_set(&class_metadata, entity);
            match compute
                .as_mut()
                .poll(&mut Context::from_waker(Waker::noop()))
            {
                Poll::Ready(result) => result?,
                Poll::Pending => {
                    return Err(Thrown::new("LogicException", "computeChangeSet() waits", 0));
                }
            }
            set(
                this,
                "changeSet",
                Value::Array(uow.get_entity_change_set(entity)),
            );
            Ok(())
        }),
    );
}

fn ddc345() {
    let membership = ticket("DDC345Membership");
    // ++$this->prePersistCallCount; $this->updated = new DateTime();
    register_method(
        &membership,
        "doStuffOnPrePersist",
        void_method(|this, _| {
            increment(this, "prePersistCallCount");
            set(this, "updated", now());
            Ok(())
        }),
    );
    // ++$this->preUpdateCallCount; $this->updated = new DateTime();
    register_method(
        &membership,
        "doStuffOnPreUpdate",
        void_method(|this, _| {
            increment(this, "preUpdateCallCount");
            set(this, "updated", now());
            Ok(())
        }),
    );
}

fn ddc3597() {
    let root = "Doctrine\\Tests\\Models\\DDC3597\\DDC3597Root";
    // DDC3597Root::prePersist(): $this->updatedAt = $this->createdAt = new DateTime();
    register_method(
        root,
        "prePersist",
        void_method(|this, _| {
            let now = now();
            set(this, "createdAt", now.clone());
            set(this, "updatedAt", now);
            Ok(())
        }),
    );
    // DDC3597Root::preUpdate(): $this->updatedAt = new DateTime();
    register_method(
        root,
        "preUpdate",
        void_method(|this, _| {
            set(this, "updatedAt", now());
            Ok(())
        }),
    );
}
