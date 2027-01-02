//! Entities that refer to each other are freed after their entity manager,
//! as PHP's cycle collector frees them, and entities in use stay complete.
//!
//! Upstream: none

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::{Arc, Weak};

use orm::{CMS_MODELS, CMS_USER, add_phonenumber, cms_phonenumber, cms_user_with, get, same_value};
use php2rs_compatibility_tools::value::{Object, PhpArray, PhpObject, Value, request_objects};
use php2rs_doctrine_orm::collection_object as coll;
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;

use crate::orm;

type Manager = Arc<dyn EntityManagerInterface>;
type WeakObject = Weak<dyn PhpObject>;

/// An entity manager that loaded a user with two phone numbers.
async fn loaded_user() -> (Manager, Object) {
    let em = orm::set_up(&CMS_MODELS).await;
    let user = cms_user_with("Roman", "romanb", "developer");
    add_phonenumber(&user, &cms_phonenumber("12345"));
    add_phonenumber(&user, &cms_phonenumber("6789"));
    em.persist(&user).unwrap();
    em.flush().await.unwrap();
    let id = get(&user, "id");
    drop(user);
    em.clear().unwrap();
    let user = em.find(CMS_USER, id).await.unwrap().unwrap();
    assert_eq!(phone_numbers(&user).await.len(), 2);
    (em, user)
}

async fn phone_numbers(user: &Object) -> PhpArray {
    coll::to_array(&get(user, "phonenumbers")).await.unwrap()
}

/// The user and its phone numbers.
async fn observed(user: &Object) -> Vec<WeakObject> {
    let numbers = phone_numbers(user).await;
    let numbers = numbers.values().filter_map(|number| match number {
        Value::Object(number) => Some(Arc::downgrade(number)),
        _ => None,
    });
    numbers.chain([Arc::downgrade(user)]).collect()
}

/// Whether the objects are freed. Another test can hold them for a moment,
/// because all collections examine the objects that stayed in use.
async fn are_freed(objects: &[WeakObject]) -> bool {
    for _ in 0..200 {
        if objects.iter().all(|object| object.strong_count() == 0) {
            return true;
        }
        orm::set_up(&[]).await.clear().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    false
}

#[tokio::test]
async fn new_entities_are_freed_on_clear() {
    let em = orm::set_up(&CMS_MODELS).await;
    let user = cms_user_with("Roman", "romanb", "developer");
    add_phonenumber(&user, &cms_phonenumber("12345"));
    em.persist(&user).unwrap();
    let objects = observed(&user).await;
    drop(user);
    em.clear().unwrap();
    assert!(are_freed(&objects).await);
}

#[tokio::test]
async fn loaded_entities_are_freed_on_clear() {
    let (em, user) = loaded_user().await;
    let objects = observed(&user).await;
    drop(user);
    em.clear().unwrap();
    assert!(are_freed(&objects).await);
}

#[tokio::test]
async fn loaded_entities_are_freed_with_the_entity_manager() {
    let (em, user) = loaded_user().await;
    let objects = observed(&user).await;
    drop(user);
    drop(em);
    assert!(are_freed(&objects).await);
}

#[tokio::test]
async fn an_entity_in_use_keeps_its_associations() {
    let (em, user) = loaded_user().await;
    drop(em);
    assert_eq!(phone_numbers(&user).await.len(), 2);
}

#[tokio::test]
async fn a_target_in_use_keeps_its_owner() {
    let (em, user) = loaded_user().await;
    let number = phone_numbers(&user).await.values().next().cloned();
    drop(user);
    drop(em);
    let Some(Value::Object(number)) = number else {
        panic!("no phone number");
    };
    let Value::Object(user) = get(&number, "user") else {
        panic!("no user");
    };
    assert_eq!(phone_numbers(&user).await.len(), 2);
}

/// The array shares its storage with the collection, so it adds no
/// reference to the phone numbers.
#[tokio::test]
async fn an_array_in_use_keeps_its_entities() {
    let (em, user) = loaded_user().await;
    let numbers = phone_numbers(&user).await;
    let address = Arc::downgrade(&user);
    drop(user);
    drop(em);
    let user = address.upgrade().unwrap();
    assert!(numbers.values().all(|number| match number {
        Value::Object(number) => same_value(&get(number, "user"), &user),
        _ => false,
    }));
}

#[tokio::test]
async fn a_collection_in_use_keeps_its_owner() {
    let (em, user) = loaded_user().await;
    let collection = get(&user, "phonenumbers");
    let owner = Arc::downgrade(&user);
    drop(user);
    drop(em);
    assert_eq!(
        phone_numbers(&owner.upgrade().unwrap()).await.len(),
        coll::to_array(&collection).await.unwrap().len()
    );
}

#[tokio::test]
async fn an_entity_is_freed_after_its_last_use() {
    let (em, user) = loaded_user().await;
    let objects = observed(&user).await;
    drop(em);
    drop(user);
    assert!(are_freed(&objects).await);
}

/// Objects that no entity manager knows, such as the services of an
/// application that are written as PHP classes.
#[test]
fn objects_without_an_entity_manager_are_freed_at_the_end_of_the_request() {
    request_objects::start();
    let user = cms_user_with("Roman", "romanb", "developer");
    add_phonenumber(&user, &cms_phonenumber("12345"));
    let object = Arc::downgrade(&user);
    drop(user);
    let during = object.strong_count();
    request_objects::free();
    assert_eq!((during, object.strong_count()), (1, 0));
}
