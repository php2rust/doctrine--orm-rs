//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH12403Test.php
#![allow(non_snake_case, clippy::unwrap_used, clippy::expect_used)]
use orm::*;
use php2rs_compatibility_tools::value::Value;
use php2rs_doctrine_orm::collection_object::downcast;
use php2rs_doctrine_orm::object::EntityObject;

use crate::orm;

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
    assert!(em.is_uninitialized_object(&Value::Object(reference.clone())));
    // $this->_em->getClassMetadata(...)->reflClass->markLazyObjectAsInitialized($reference)
    downcast::<EntityObject>(&reference)
        .unwrap()
        .set_lazy(false);
    assert!(!em.is_uninitialized_object(&Value::Object(reference.clone())));
    set(&reference, "name", s("new name"));
    em.flush().await.unwrap();
    let name = fetch_one_with(
        &*em,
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
    let target = get(&reloaded, "inverse");
    if em.get_configuration().is_second_level_cache_enabled() {
        // With the Second Level Cache enabled, association hydration goes
        // through UnitOfWork::createEntity() via the cache hydrator, so the
        // target legitimately stays lazy here.
        assert!(em.is_uninitialized_object(&target));
    } else {
        assert!(
            !em.is_uninitialized_object(&target),
            "InverseSide has no scalar fields of its own, so hydrating the owning side leaves it fully assigned and therefore no longer \"uninitialized\" per PHP, despite never being loaded through UnitOfWork::createEntity()."
        );
    }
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
