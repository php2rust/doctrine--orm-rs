//! Upstream: doctrine/orm tests/Tests/ORM/Functional/QueryCacheTest.php
//!
//! A `#[Depends('testQueryCacheDependsOnHints')]` test runs that test
//! first and takes its query and cache. `createMock(CacheItemPoolInterface)`
//! is a pool that records its `getItem()` keys and saved items, and gives
//! a cache item whose `CacheItemObserver` is the item mock: it sees the
//! item's `get()` and `set()` calls, and `save()` knows the item by it. The
//! `AbstractSqlExecutor` stub, which returns 10, is an `UPDATE` of no rows
//! (an executor is data here); the test checks that the cached parser
//! result's finalizer made it.

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use orm::CMS_MODELS;
use php2rs_compatibility_tools::value::{Thrown, Value};
use php2rs_doctrine_orm::cache::pool::{
    ArrayAdapter, CacheItem, CacheItemObserver, CacheItemPool, CachedParserResult, PoolValue,
};
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::query::ParserResult;
use php2rs_doctrine_orm::query::context::{DqlQuery, Hint};
use php2rs_doctrine_orm::query::dql_query::Query;
use php2rs_doctrine_orm::query::exec::{ExecutorKind, SqlExecutor, SqlFinalizer, SqlStatements};

use crate::orm;

const DQL: &str = "select ux from Doctrine\\Tests\\Models\\CMS\\CmsUser ux";

/// `setUp()`.
async fn set_up() -> Arc<dyn EntityManagerInterface> {
    orm::set_up(&CMS_MODELS).await
}

/// `createMock(CacheItemInterface::class)`: it counts `get()` and keeps
/// the values of `set()`.
#[derive(Debug, Default)]
struct CacheItemMock {
    get_calls: AtomicUsize,
    set_values: Mutex<Vec<PoolValue>>,
}

impl CacheItemObserver for CacheItemMock {
    fn get(&self, _item: &CacheItem) {
        self.get_calls.fetch_add(1, Ordering::SeqCst);
    }

    fn set(&self, _item: &CacheItem, value: &PoolValue) {
        self.set_values.lock().unwrap().push(value.clone());
    }
}

/// `createMock(CacheItemPoolInterface::class)`: `getItem()` gives the
/// cache item mock (`willReturn($cacheItem)`) and records its keys,
/// `save()` records its items; the other methods give their defaults.
#[derive(Debug)]
struct PoolMock {
    item: CacheItem,
    item_mock: Arc<dyn CacheItemObserver>,
    /// The key of each `getItem()`.
    get_item_keys: Mutex<Vec<String>>,
    /// The item of each `save()`.
    saved: Mutex<Vec<CacheItem>>,
}

impl PoolMock {
    /// The pool mock and its cache item mock, whose `isHit()` is true
    /// when it has a value (`get()`).
    fn new(value: Option<PoolValue>) -> (Arc<Self>, Arc<CacheItemMock>) {
        let item_mock = Arc::new(CacheItemMock::default());
        let pool = Arc::new(Self {
            item: CacheItem::new("item", value).with_observer(item_mock.clone()),
            item_mock: item_mock.clone(),
            get_item_keys: Mutex::default(),
            saved: Mutex::default(),
        });
        (pool, item_mock)
    }
}

impl CacheItemPool for PoolMock {
    fn get_item(&self, key: &str) -> Result<CacheItem, Thrown> {
        self.get_item_keys.lock().unwrap().push(key.to_owned());
        Ok(self.item.clone())
    }

    fn get_items(&self, _keys: &[String]) -> Result<Vec<CacheItem>, Thrown> {
        Ok(Vec::new())
    }

    fn has_item(&self, _key: &str) -> Result<bool, Thrown> {
        Ok(false)
    }

    fn clear(&self, _prefix: &str) -> bool {
        false
    }

    fn delete_item(&self, _key: &str) -> Result<bool, Thrown> {
        Ok(false)
    }

    fn save(&self, item: CacheItem) -> bool {
        self.saved.lock().unwrap().push(item);
        true
    }
}

async fn query_cache_depends_on_hints(
    em: &Arc<dyn EntityManagerInterface>,
) -> (Query, Arc<ArrayAdapter>) {
    let query = em.create_query(DQL);

    let cache = Arc::new(ArrayAdapter::new());
    query.set_query_cache(Some(cache.clone()));

    query.get_object_result().await.unwrap();
    assert_eq!(1, cache.get_values().len());

    query.set_hint("foo", Hint::Value(Value::string("bar")));

    query.get_object_result().await.unwrap();
    assert_eq!(2, cache.get_values().len());

    (query, cache)
}

#[tokio::test]
async fn testQueryCacheDependsOnHints() {
    let em = set_up().await;
    query_cache_depends_on_hints(&em).await;
}

#[tokio::test]
async fn testQueryCacheDoesNotDependOnFirstResultForDefaultOutputWalker() {
    let em = set_up().await;
    let (query, cache) = query_cache_depends_on_hints(&em).await;

    let cache_count = cache.get_values().len();

    query.set_first_result(10);
    query.set_max_results(Some(9999));

    query.get_object_result().await.unwrap();
    assert_eq!(cache_count, cache.get_values().len());
}

#[tokio::test]
async fn testQueryCacheDoesNotDependOnMaxResultsForDefaultOutputWalker() {
    let em = set_up().await;
    let (query, cache) = query_cache_depends_on_hints(&em).await;

    let cache_count = cache.get_values().len();

    query.set_max_results(Some(10));

    query.get_object_result().await.unwrap();
    assert_eq!(cache_count, cache.get_values().len());
}

#[tokio::test]
async fn testQueryCacheDependsOnHydrationMode() {
    let em = set_up().await;
    let (query, cache) = query_cache_depends_on_hints(&em).await;

    let cache_count = cache.get_values().len();

    query.get_array_result().await.unwrap();
    assert_eq!(cache_count + 1, cache.get_values().len());
}

#[tokio::test]
async fn testQueryCacheNoHitSaveParserResult() {
    let em = set_up().await;
    em.get_configuration()
        .set_query_cache(Arc::new(ArrayAdapter::new()));

    let query = em.create_query(DQL);

    let (cache, cache_item) = PoolMock::new(None);
    query.set_query_cache(Some(cache.clone()));

    query.get_object_result().await.unwrap();

    // $cacheItem->expects(self::never())->method('get')
    assert_eq!(0, cache_item.get_calls.load(Ordering::SeqCst));
    // $cacheItem->expects(self::once())->method('set')
    //     ->with(self::isInstanceOf(ParserResult::class))
    let set_values = cache_item.set_values.lock().unwrap();
    assert_eq!(1, set_values.len());
    assert!(set_values[0].downcast_ref::<CachedParserResult>().is_some());
    // $cache->expects(self::once())->method('getItem')->with(self::isType('string'))
    assert_eq!(1, cache.get_item_keys.lock().unwrap().len());
    // $cache->expects(self::once())->method('save')->with(self::identicalTo($cacheItem))
    let saved = cache.saved.lock().unwrap();
    assert_eq!(1, saved.len());
    assert!(saved[0].is_observed_by(&cache.item_mock));
}

/// `createMock(SqlFinalizer::class)`: `createExecutor($query)` returns
/// the executor stub.
#[derive(Debug, Default)]
struct SqlFinalizerMock {
    /// The DQL of each `createExecutor()` query.
    calls: Mutex<Vec<String>>,
}

impl SqlFinalizer for SqlFinalizerMock {
    fn class(&self) -> &'static str {
        "SqlFinalizerMock"
    }

    fn create_executor(&self, query: &dyn DqlQuery) -> Result<SqlExecutor, Thrown> {
        self.calls.lock().unwrap().push(query.get_dql());
        Ok(SqlExecutor::new(
            ExecutorKind::SingleTableDeleteUpdate,
            SqlStatements::One("UPDATE cms_users SET status = status".to_owned()),
        ))
    }
}

/// The finalizer mock, shared with the test.
#[derive(Debug)]
struct Shared(Arc<SqlFinalizerMock>);

impl SqlFinalizer for Shared {
    fn class(&self) -> &str {
        self.0.class()
    }

    fn create_executor(&self, query: &dyn DqlQuery) -> Result<SqlExecutor, Thrown> {
        self.0.create_executor(query)
    }
}

#[tokio::test]
async fn testQueryCacheHitDoesNotSaveParserResult() {
    let em = set_up().await;
    em.get_configuration()
        .set_query_cache(Arc::new(ArrayAdapter::new()));

    let query = em.create_query(DQL);

    let sql_finalizer_mock = Arc::new(SqlFinalizerMock::default());

    let mut parser_result_mock = ParserResult::new();
    parser_result_mock.set_sql_finalizer(Box::new(Shared(sql_finalizer_mock.clone())));

    // isHit() is true, get() is the parser result
    let (cache, cache_item) = PoolMock::new(Some(PoolValue::object(CachedParserResult(Arc::new(
        parser_result_mock,
    )))));

    query.set_query_cache(Some(cache.clone()));

    query.get_object_result().await.unwrap();

    // $cacheItem->expects(self::never())->method('set')
    assert!(cache_item.set_values.lock().unwrap().is_empty());
    // $cache->expects(self::once())->method('getItem')->with(self::isType('string'))
    assert_eq!(1, cache.get_item_keys.lock().unwrap().len());
    // $cache->expects(self::never())->method('save')
    assert!(cache.saved.lock().unwrap().is_empty());
    // $sqlFinalizerMock->method('createExecutor')->with($query)
    assert_eq!(
        vec![DQL.to_owned()],
        *sql_finalizer_mock.calls.lock().unwrap()
    );
}
