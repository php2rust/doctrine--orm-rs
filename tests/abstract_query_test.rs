//! Port of tests/Tests/ORM/AbstractQueryTest.php.
//!
//! `TestQuery extends AbstractQuery` is a type that holds a
//! [`QueryState`] and expands `abstract_query_methods!()` (the inherited
//! methods), with the test's `getSQL()`, `_doExecute()` and
//! `getResultCache()`. `createStub(EntityManagerInterface::class)` with
//! `getConfiguration()` is an `EntityManagerDecorator` whose
//! `get_configuration()` returns the test's configuration; its other
//! methods are those of a default manager, as a stub's are defaults. The
//! stub pool is an `ArrayAdapter`, compared by identity.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/AbstractQueryTest.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::Thrown;
use php2rs_doctrine_dbal::cache::{ArrayAdapter, CacheItemPool, QueryCacheProfile};
use php2rs_doctrine_orm::abstract_query::{Executed, QueryState};
use php2rs_doctrine_orm::abstract_query_methods;
use php2rs_doctrine_orm::configuration::Configuration;
use php2rs_doctrine_orm::decorator::entity_manager_decorator::{Decorated, EntityManagerDecorator};
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::query::ResultSetMapping;

use crate::orm;

/// `$this->createStub(EntityManagerInterface::class)` with
/// `->method('getConfiguration')->willReturn($configuration)`.
struct EntityManagerStub {
    wrapped: Arc<dyn EntityManagerInterface>,
    configuration: Configuration,
}

impl EntityManagerDecorator for EntityManagerStub {
    fn wrapped(&self) -> &Arc<dyn EntityManagerInterface> {
        &self.wrapped
    }

    fn get_configuration(&self) -> &Configuration {
        &self.configuration
    }
}

fn entity_manager_stub(configuration: Configuration) -> Arc<dyn EntityManagerInterface> {
    Arc::new(Decorated(EntityManagerStub {
        wrapped: orm::entity_manager(orm::connection(), None),
        configuration,
    }))
}

/// `class TestQuery extends AbstractQuery`.
struct TestQuery {
    state: QueryState,
}

#[allow(
    dead_code,
    clippy::unused_self,
    reason = "the inherited AbstractQuery methods, and the overrides of upstream's TestQuery"
)]
impl TestQuery {
    fn new(em: &Arc<dyn EntityManagerInterface>) -> Self {
        Self {
            state: QueryState::new(em),
        }
    }

    fn state(&self) -> &QueryState {
        &self.state
    }

    abstract_query_methods!();

    fn get_sql(&self) -> String {
        String::new()
    }

    fn do_execute(&self) -> impl Future<Output = Result<Executed, Thrown>> {
        std::future::ready(Ok(Executed::Count(0)))
    }

    /// The SQL of the hydration cache key (`getSQL()`).
    #[allow(clippy::unnecessary_wraps, reason = "the DQL query's can fail")]
    fn hydration_cache_sql(&self) -> Result<String, Thrown> {
        Ok(self.get_sql())
    }

    /// `AbstractQuery::getHash()`.
    fn get_hash(&self) -> Result<String, Thrown> {
        self.state.get_hash(&self.get_sql())
    }

    /// `AbstractQuery::getResultSetMapping()`.
    fn get_result_set_mapping(&self) -> Result<ResultSetMapping, Thrown> {
        self.state
            .get_result_set_mapping()
            .ok_or_else(|| Thrown::new("TypeError", "No result set mapping.", 0))
    }

    fn get_result_cache(&self) -> Option<Arc<dyn CacheItemPool>> {
        self.state
            .get_query_cache_profile()
            .and_then(|profile| profile.get_result_cache().cloned())
    }
}

fn stub() -> Arc<dyn CacheItemPool> {
    Arc::new(ArrayAdapter::new())
}

fn same(a: &Arc<dyn CacheItemPool>, b: Option<&Arc<dyn CacheItemPool>>) -> bool {
    b.is_some_and(|b| Arc::ptr_eq(a, b))
}

#[test]
fn testItMakesHydrationCacheProfilesAwareOfTheResultCache() {
    let cache = stub();

    let configuration = Configuration::new();
    configuration.set_hydration_cache(cache.clone());
    let entity_manager = entity_manager_stub(configuration);
    let query = TestQuery::new(&entity_manager);
    let cache_profile = QueryCacheProfile::default();

    query.set_hydration_cache_profile(Some(cache_profile));
    assert!(same(
        &cache,
        query
            .get_hydration_cache_profile()
            .unwrap()
            .get_result_cache()
    ));
}

#[test]
fn testItMakesResultCacheProfilesAwareOfTheResultCache() {
    let cache = stub();

    let configuration = Configuration::new();
    configuration.set_result_cache(cache.clone());
    let entity_manager = entity_manager_stub(configuration);
    let query = TestQuery::new(&entity_manager);
    query.set_result_cache_profile(Some(QueryCacheProfile::default()));

    assert!(same(&cache, query.get_result_cache().as_ref()));
}

#[test]
fn testSettingTheResultCacheIsPossibleWithoutCallingDeprecatedMethods() {
    let cache = stub();

    let entity_manager = entity_manager_stub(Configuration::new());
    let query = TestQuery::new(&entity_manager);
    query.set_result_cache(Some(cache.clone())).unwrap();

    assert!(same(&cache, query.get_result_cache().as_ref()));
}
