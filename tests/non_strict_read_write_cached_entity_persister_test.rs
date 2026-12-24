//! Upstream: doctrine/orm tests/Tests/ORM/Cache/Persister/Entity/NonStrictReadWriteCachedEntityPersisterTest.php
//!
//! `EntityPersisterTestCase`'s tests come from
//! `common/entity_persister_test_case.rs`. `count($queuedCache)` (read by
//! reflection upstream) is `queued_cache_len()`.

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::Value;
use php2rs_doctrine_orm::cache::{
    AbstractEntityPersister, CacheEntry, CacheKey, CacheUsage, CachedPersister, EntityCacheEntry,
    EntityCacheKey, Region,
};
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::mapping::ClassMetadata;
use php2rs_doctrine_orm::persisters::{CommitPersister, EntityPersisterInterface};
use slc::{Arg, RegionMock, Ret};

use crate::{entity_persister_test_case, slc};

fn create_persister(
    em: &Arc<dyn EntityManagerInterface>,
    persister: Arc<dyn EntityPersisterInterface>,
    region: Arc<dyn Region>,
    metadata: Arc<ClassMetadata>,
) -> AbstractEntityPersister {
    AbstractEntityPersister::new(
        CacheUsage::NonStrictReadWrite,
        persister,
        region,
        em,
        metadata,
    )
    .unwrap()
}

fn create_region() -> Arc<RegionMock> {
    RegionMock::new()
}

#[test]
fn testImplementsEntityPersister() {
    let f = entity_persister_test_case::Fixture::new(create_persister, create_region());
    entity_persister_test_case::testImplementsEntityPersister(&f);
}

#[test]
fn testInvokeAddInsert() {
    let f = entity_persister_test_case::Fixture::new(create_persister, create_region());
    entity_persister_test_case::testInvokeAddInsert(&f);
}

#[test]
fn testInvokeGetInserts() {
    let f = entity_persister_test_case::Fixture::new(create_persister, create_region());
    entity_persister_test_case::testInvokeGetInserts(&f);
}

#[test]
fn testInvokeGetSelectSQL() {
    let f = entity_persister_test_case::Fixture::new(create_persister, create_region());
    entity_persister_test_case::testInvokeGetSelectSQL(&f);
}

#[test]
fn testInvokeGetInsertSQL() {
    let f = entity_persister_test_case::Fixture::new(create_persister, create_region());
    entity_persister_test_case::testInvokeGetInsertSQL(&f);
}

#[test]
fn testInvokeExpandParameters() {
    let f = entity_persister_test_case::Fixture::new(create_persister, create_region());
    entity_persister_test_case::testInvokeExpandParameters(&f);
}

#[test]
fn testInvokeExpandCriteriaParameters() {
    let f = entity_persister_test_case::Fixture::new(create_persister, create_region());
    entity_persister_test_case::testInvokeExpandCriteriaParameters(&f);
}

#[test]
fn testInvokeSelectConditionStatementSQL() {
    let f = entity_persister_test_case::Fixture::new(create_persister, create_region());
    entity_persister_test_case::testInvokeSelectConditionStatementSQL(&f);
}

#[test]
fn testInvokeGetOwningTable() {
    let f = entity_persister_test_case::Fixture::new(create_persister, create_region());
    entity_persister_test_case::testInvokeGetOwningTable(&f);
}

#[tokio::test]
async fn testInvokeExecuteInserts() {
    let f = entity_persister_test_case::Fixture::new(create_persister, create_region());
    entity_persister_test_case::testInvokeExecuteInserts(&f).await;
}

#[tokio::test]
async fn testInvokeUpdate() {
    let f = entity_persister_test_case::Fixture::new(create_persister, create_region());
    entity_persister_test_case::testInvokeUpdate(&f).await;
}

#[tokio::test]
async fn testInvokeDelete() {
    let f = entity_persister_test_case::Fixture::new(create_persister, create_region());
    entity_persister_test_case::testInvokeDelete(&f).await;
}

#[tokio::test]
async fn testInvokeLoad() {
    let f = entity_persister_test_case::Fixture::new(create_persister, create_region());
    entity_persister_test_case::testInvokeLoad(&f).await;
}

#[tokio::test]
async fn testInvokeLoadAll() {
    let f = entity_persister_test_case::Fixture::new(create_persister, create_region());
    entity_persister_test_case::testInvokeLoadAll(&f).await;
}

#[tokio::test]
async fn testInvokeLoadById() {
    let f = entity_persister_test_case::Fixture::new(create_persister, create_region());
    entity_persister_test_case::testInvokeLoadById(&f).await;
}

#[tokio::test]
async fn testInvokeLoadOneToOneEntity() {
    let f = entity_persister_test_case::Fixture::new(create_persister, create_region());
    entity_persister_test_case::testInvokeLoadOneToOneEntity(&f).await;
}

#[tokio::test]
async fn testInvokeRefresh() {
    let f = entity_persister_test_case::Fixture::new(create_persister, create_region());
    entity_persister_test_case::testInvokeRefresh(&f).await;
}

#[tokio::test]
async fn testInvokeLoadCriteria() {
    let f = entity_persister_test_case::Fixture::new(create_persister, create_region());
    entity_persister_test_case::testInvokeLoadCriteria(&f).await;
}

#[tokio::test]
async fn testInvokeGetManyToManyCollection() {
    let f = entity_persister_test_case::Fixture::new(create_persister, create_region());
    entity_persister_test_case::testInvokeGetManyToManyCollection(&f).await;
}

#[tokio::test]
async fn testInvokeGetOneToManyCollection() {
    let f = entity_persister_test_case::Fixture::new(create_persister, create_region());
    entity_persister_test_case::testInvokeGetOneToManyCollection(&f).await;
}

#[tokio::test]
async fn testInvokeLoadManyToManyCollection() {
    let f = entity_persister_test_case::Fixture::new(create_persister, create_region());
    entity_persister_test_case::testInvokeLoadManyToManyCollection(&f).await;
}

#[tokio::test]
async fn testInvokeLoadOneToManyCollection() {
    let f = entity_persister_test_case::Fixture::new(create_persister, create_region());
    entity_persister_test_case::testInvokeLoadOneToManyCollection(&f).await;
}

#[tokio::test]
async fn testInvokeLock() {
    let f = entity_persister_test_case::Fixture::new(create_persister, create_region());
    entity_persister_test_case::testInvokeLock(&f).await;
}

#[tokio::test]
async fn testInvokeExists() {
    let f = entity_persister_test_case::Fixture::new(create_persister, create_region());
    entity_persister_test_case::testInvokeExists(&f).await;
}

fn key() -> CacheKey {
    CacheKey::Entity(EntityCacheKey::new(slc::COUNTRY, &slc::id(1)))
}

fn entry() -> CacheEntry {
    CacheEntry::Entity(EntityCacheEntry::new(
        slc::COUNTRY,
        slc::array(&[("id", Value::Int(1)), ("name", Value::string("Foo"))]),
    ))
}

#[tokio::test]
async fn testTransactionRollBackShouldClearQueue() {
    let f = entity_persister_test_case::Fixture::new(create_persister, create_region());
    let entity = slc::country("Foo");
    let persister = f.create_persister_default();

    f.register_managed(&entity);

    CommitPersister::update(&persister, &entity).await.unwrap();
    CommitPersister::delete(&persister, &entity).await.unwrap();

    assert_eq!(2, persister.queued_cache_len());

    persister.after_transaction_rolled_back().unwrap();

    assert_eq!(0, persister.queued_cache_len());
}

#[tokio::test]
async fn testInsertTransactionCommitShouldPutCache() {
    let f = entity_persister_test_case::Fixture::new(create_persister, create_region());
    let entity = slc::country("Foo");
    let persister = f.create_persister_default();

    f.entity_persister
        .recorder
        .will_return("getInserts", Ret::Objects(vec![entity.clone()]));

    f.register_managed(&entity);

    persister.add_insert(&entity);
    persister.execute_inserts().await.unwrap();

    assert_eq!(1, persister.queued_cache_len());

    persister.after_transaction_complete().unwrap();

    assert_eq!(0, persister.queued_cache_len());

    f.region.recorder.assert_once_with(
        "put",
        &[RegionMock::key(&key()), RegionMock::entry(&entry())],
    );
    f.entity_persister
        .recorder
        .assert_once_with("addInsert", &[Arg::object(&entity)]);
    f.entity_persister.recorder.assert_count("getInserts", 1);
    f.entity_persister
        .recorder
        .assert_count("executeInserts", 1);
}

#[tokio::test]
async fn testUpdateTransactionCommitShouldPutCache() {
    let f = entity_persister_test_case::Fixture::new(create_persister, create_region());
    let entity = slc::country("Foo");
    let persister = f.create_persister_default();

    f.register_managed(&entity);

    CommitPersister::update(&persister, &entity).await.unwrap();

    assert_eq!(1, persister.queued_cache_len());

    persister.after_transaction_complete().unwrap();

    assert_eq!(0, persister.queued_cache_len());

    f.region.recorder.assert_once_with(
        "put",
        &[RegionMock::key(&key()), RegionMock::entry(&entry())],
    );
    f.entity_persister
        .recorder
        .assert_once_with("update", &[Arg::object(&entity)]);
}

#[tokio::test]
async fn testDeleteTransactionCommitShouldEvictCache() {
    let f = entity_persister_test_case::Fixture::new(create_persister, create_region());
    let entity = slc::country("Foo");
    let persister = f.create_persister_default();

    f.register_managed(&entity);

    CommitPersister::delete(&persister, &entity).await.unwrap();

    assert_eq!(1, persister.queued_cache_len());

    persister.after_transaction_complete().unwrap();

    assert_eq!(0, persister.queued_cache_len());

    f.region
        .recorder
        .assert_once_with("evict", &[RegionMock::key(&key())]);
    f.entity_persister
        .recorder
        .assert_once_with("delete", &[Arg::object(&entity)]);
}
