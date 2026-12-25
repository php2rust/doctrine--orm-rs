//! PartialObjectsTest.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite`. A `PARTIAL` object is a lazy ghost of its selected fields;
//! reading another field loads the rest (`run_now`, PLAN.md, D1).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/PartialObjectsTest.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use orm::*;
use php2rs_compatibility_tools::value::{Object, PhpArray, Value};

use crate::orm;

const DQL: &str = "SELECT PARTIAL u.{id, name} FROM Doctrine\\Tests\\Models\\CMS\\CmsUser u WHERE u.username = ?1";

fn keys(data: &PhpArray) -> Vec<String> {
    data.iter()
        .map(|(key, _)| php2rs_doctrine_orm::utility::key_text(key))
        .collect()
}

#[tokio::test]
async fn testPartialObjectProxyLoadedChangeset() {
    let em = set_up(&CMS_MODELS).await;
    let user = cms_user_with("Alice", "alice", "developer");

    let address = cms_address("Germany", "12345", "Berlin");

    set(&user, "address", Value::Object(address.clone())); // inverse side
    set(&address, "user", Value::Object(user.clone())); // owning side!

    em.persist(&user).unwrap();
    em.flush().await.unwrap();
    em.clear().unwrap();

    let query = em.create_query(DQL);
    query.set_parameter(1, s("alice"), None);
    let user: Object = obj(&query.get_single_result(None).await.unwrap());

    let partial_keys = keys(&em.get_unit_of_work().get_original_entity_data(&user));
    assert!(partial_keys.contains(&"id".to_owned()));
    assert!(partial_keys.contains(&"name".to_owned()));
    assert!(!partial_keys.contains(&"username".to_owned()));
    assert!(!partial_keys.contains(&"status".to_owned()));

    // Modify the partially-loaded field before triggering full
    // initialization.
    set(&user, "name", s("Bob"));
    // Accessing an uninitialized field triggers the lazy ghost
    // initializer. The previously set 'name' must NOT be overwritten by the
    // full DB load.
    set(&user, "username", s("bob"));

    assert_eq!(s("Bob"), get(&user, "name"));

    // After full initialization originalEntityData must include all fields.
    let full_keys = keys(&em.get_unit_of_work().get_original_entity_data(&user));
    assert!(full_keys.contains(&"username".to_owned()));
    assert!(full_keys.contains(&"status".to_owned()));
    // The snapshot for 'name' must still reflect the original DB value
    // ('Alice'), not the user-modified value, so the changeset is computed
    // correctly.
    let original_data = em.get_unit_of_work().get_original_entity_data(&user);
    assert!(original_data.contains_key(&"name".into()));
    assert_loose_eq(&s("Alice"), original_data.get(&"name".into()).unwrap());
}

#[tokio::test]
async fn testPartialObjectLazyInitDoesNotOverwriteChangedProperty() {
    let em = set_up(&CMS_MODELS).await;
    let user = cms_user_with("Alice", "alice", "developer");

    em.persist(&user).unwrap();
    em.flush().await.unwrap();
    em.clear().unwrap();

    let query = em.create_query(DQL);
    query.set_parameter(1, s("alice"), None);
    let user: Object = obj(&query.get_single_result(None).await.unwrap());

    // Change the partially-loaded property before lazy init fires.
    set(&user, "name", s("Bob"));

    // Writing to a loaded property must NOT trigger lazy init: 'name' was
    // already loaded by the partial query, so the ghost should remain
    // uninitialized at this point.
    assert!(
        em.get_unit_of_work()
            .is_uninitialized_object(&Value::Object(user.clone()))
    );

    // Reading a non-loaded property triggers the lazy ghost initializer.
    // The full DB load must NOT overwrite the in-memory change to 'name'.
    let username = get(&user, "username");

    assert_eq!(s("Bob"), get(&user, "name"));
    assert_eq!(s("alice"), username);
}
