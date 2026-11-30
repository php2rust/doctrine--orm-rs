//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH12403Test.php
#![allow(non_snake_case, clippy::unwrap_used, clippy::expect_used)]
#[path = "common/models.rs"]
mod models;
#[path = "common/orm.rs"]
mod orm;
use orm::*;
use php_value::Value;
use php2rust_doctrine_orm::collection_object::downcast;
use php2rust_doctrine_orm::object::EntityObject;

const ENTITY: &str = "Doctrine\\Tests\\Models\\GH12403\\GH12403ScalarEntity";

#[tokio::test]
async fn testChangeIsPersistedAfterEntityIsInitializedWithoutGoingThroughCreateEntity() {
    let em = set_up(&[ENTITY]).await;
    let entity = new_object(ENTITY);
    set(&entity, "name", s("old name"));
    em.persist(&entity).unwrap();
    em.flush().await.unwrap();
    em.clear().unwrap();
    let id = get(&entity, "id");
    let reference = em.get_reference(ENTITY, id.clone()).await.unwrap().unwrap();
    let ghost = downcast::<EntityObject>(&reference).unwrap();
    assert!(ghost.is_uninitialized_lazy_object());
    ghost.set_lazy(false);
    assert!(!ghost.is_uninitialized_lazy_object());
    set(&reference, "name", s("new name"));
    em.flush().await.unwrap();
    let name = fetch_one_with(
        &em,
        "SELECT name FROM gh12403_scalar_entity WHERE id = ?",
        vec![id],
    )
    .await;
    assert_eq!(name, Value::string("new name"));
}

#[tokio::test]
async fn fully_hydrated_proxy_is_not_scheduled_without_changes() {
    let em = set_up(&[ENTITY]).await;
    let entity = new_object(ENTITY);
    set(&entity, "name", s("old name"));
    em.persist(&entity).unwrap();
    em.flush().await.unwrap();
    let id = get(&entity, "id");
    em.clear().unwrap();
    let reference = em.get_reference(ENTITY, id).await.unwrap().unwrap();
    em.initialize_object(&reference).await.unwrap();
    em.get_unit_of_work().compute_change_sets().await.unwrap();
    assert!(
        em.get_unit_of_work()
            .get_scheduled_entity_updates()
            .is_empty()
    );
}

#[tokio::test]
async fn testAssociationTargetCanSilentlyCompleteNativeLazyInitialization() {
    const OWNER: &str = "Doctrine\\Tests\\Models\\OneToOneInverseSideLoad\\OwningSide";
    const INVERSE: &str = "Doctrine\\Tests\\Models\\OneToOneInverseSideLoad\\InverseSide";
    let em = set_up(&[ENTITY, OWNER, INVERSE]).await;
    let owner = new_object(OWNER);
    let inverse = new_object(INVERSE);
    set(&owner, "id", s("gh12403-owner"));
    set(&inverse, "id", s("gh12403-inverse"));
    set(&owner, "inverse", Value::Object(inverse.clone()));
    set(&inverse, "owning", Value::Object(owner.clone()));
    em.persist(&owner).unwrap();
    em.persist(&inverse).unwrap();
    em.flush().await.unwrap();
    em.clear().unwrap();
    let reloaded = em.find(OWNER, s("gh12403-owner")).await.unwrap().unwrap();
    let target = obj(&get(&reloaded, "inverse"));
    assert!(
        !downcast::<EntityObject>(&target)
            .unwrap()
            .is_uninitialized_lazy_object()
    );
    em.flush().await.unwrap();
    em.clear().unwrap();
    let checked = em
        .find(INVERSE, s("gh12403-inverse"))
        .await
        .unwrap()
        .unwrap();
    let owning = obj(&get(&checked, "owning"));
    assert_eq!(owning.class(), OWNER);
    assert_eq!(get(&owning, "id"), s("gh12403-owner"));
}
