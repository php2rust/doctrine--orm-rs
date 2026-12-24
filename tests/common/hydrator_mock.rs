//! The paginator tests' mocks: a `Connection` mock whose `executeQuery()`
//! records its SQL and parameters and gives a `Result` stub with no rows
//! (`getMockBuilder(Connection::class)->onlyMethods(['executeQuery'])`),
//! and an `EntityManagerDecorator` mock whose `newHydrator()` gives an
//! `AbstractHydrator` stub (`onlyMethods(['newHydrator'])`).
//!
//! The stub's `hydrateAll()` gives the value of its first
//! `willReturn()`, as PHPUnit's first configured matcher answers each
//! call; an array with no elements until one is configured.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Tools/Pagination/PaginatorTest.php

#![allow(dead_code, reason = "each test binary uses a part of the helpers")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::{Arc, Mutex, Weak};

use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value};
use php2rs_doctrine_dbal::driver::{BoxFuture, Result as DriverResult};
use php2rs_doctrine_dbal::{
    Connection, ConnectionOverrides, Exception, ParameterTypes, Result as DbalResult,
};
use php2rs_doctrine_orm::decorator::{Decorated, EntityManagerDecorator};
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::internal::hydration::{AbstractHydrator, HydrationContext};
use php2rs_doctrine_orm::query::Query;

use crate::{orm, stub_connection};

/// The mocked `executeQuery()`: the SQL and parameters of each call.
#[derive(Default)]
pub struct ExecuteQueryMock {
    pub calls: Mutex<Vec<(String, PhpArray)>>,
}

impl ExecuteQueryMock {
    /// The parameters of each call.
    pub fn received_params(&self) -> Vec<PhpArray> {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .map(|(_, params)| params.clone())
            .collect()
    }

    pub fn call_count(&self) -> usize {
        self.calls.lock().unwrap().len()
    }
}

/// `$this->createStub(Result::class)`: no rows.
struct ResultStub;

impl DriverResult for ResultStub {
    fn fetch_numeric(&mut self) -> Result<Option<PhpArray>, Exception> {
        Ok(None)
    }

    fn fetch_associative(&mut self) -> Result<Option<PhpArray>, Exception> {
        Ok(None)
    }

    fn row_count(&self) -> Result<i64, Exception> {
        Ok(0)
    }

    fn column_count(&self) -> Result<usize, Exception> {
        Ok(0)
    }

    fn free(&mut self) {}

    fn class(&self) -> &'static str {
        "Doctrine\\DBAL\\Result"
    }
}

impl ConnectionOverrides for ExecuteQueryMock {
    fn execute_query<'c, 'a>(
        &'a self,
        connection: &'c Connection,
        sql: &'a str,
        params: &'a PhpArray,
        _types: &'a ParameterTypes,
    ) -> Option<BoxFuture<'a, Result<DbalResult<'c>, Exception>>>
    where
        'c: 'a,
    {
        self.calls
            .lock()
            .unwrap()
            .push((sql.to_owned(), params.clone()));
        Some(Box::pin(std::future::ready(Ok(DbalResult::new(
            Box::new(ResultStub),
            connection,
        )))))
    }
}

/// `$this->createStub(AbstractHydrator::class)`.
#[derive(Default)]
pub struct HydratorStub {
    hydrate_all: Mutex<Option<Value>>,
}

impl HydratorStub {
    /// `->method('hydrateAll')->willReturn($value)`.
    pub fn will_return(&self, value: Value) {
        let mut hydrate_all = self.hydrate_all.lock().unwrap();
        if hydrate_all.is_none() {
            *hydrate_all = Some(value);
        }
    }
}

struct StubbedHydrator(Arc<HydratorStub>);

impl AbstractHydrator for StubbedHydrator {
    fn class(&self) -> &'static str {
        "Doctrine\\ORM\\Internal\\Hydration\\AbstractHydrator"
    }

    fn hydrate_all_data(
        &mut self,
        _context: &mut HydrationContext<'_, '_>,
    ) -> Result<Value, Thrown> {
        Ok(self
            .0
            .hydrate_all
            .lock()
            .unwrap()
            .clone()
            .unwrap_or_else(|| Value::Array(PhpArray::new())))
    }
}

/// The `EntityManagerDecorator` mock: `newHydrator()` gives the stub.
/// With `this`, `createQuery()` is mocked too: its queries are bound to
/// the mock (`new Query($this->em)`).
struct EntityManagerMock {
    wrapped: Arc<dyn EntityManagerInterface>,
    hydrator: Arc<HydratorStub>,
    this: Option<Weak<dyn EntityManagerInterface>>,
}

impl EntityManagerDecorator for EntityManagerMock {
    fn wrapped(&self) -> &Arc<dyn EntityManagerInterface> {
        &self.wrapped
    }

    fn new_hydrator(&self, _hydration_mode: &str) -> Result<Box<dyn AbstractHydrator>, Thrown> {
        Ok(Box::new(StubbedHydrator(self.hydrator.clone())))
    }

    fn create_query(&self, dql: &str) -> Query {
        match self.this.as_ref().and_then(Weak::upgrade) {
            Some(this) => {
                let query = Query::new(&this);
                query.set_dql(dql);
                query
            }
            None => self.wrapped.create_query(dql),
        }
    }
}

pub struct Mocks {
    pub em: Arc<dyn EntityManagerInterface>,
    pub connection: Arc<ExecuteQueryMock>,
    pub hydrator: Arc<HydratorStub>,
}

/// `setUp()`: the mocked connection under
/// `createTestEntityManagerWithConnection()`, decorated
/// (`onlyMethods(['newHydrator'])`).
pub fn set_up() -> Mocks {
    mocks(false)
}

/// `setUp()` with `onlyMethods(['newHydrator', 'createQuery'])`.
pub fn set_up_with_create_query() -> Mocks {
    mocks(true)
}

fn mocks(create_query: bool) -> Mocks {
    let connection = Arc::new(ExecuteQueryMock::default());
    let hydrator = Arc::new(HydratorStub::default());
    let wrapped = orm::entity_manager(
        stub_connection::stub_connection_with(connection.clone()),
        None,
    );
    let em: Arc<Decorated<EntityManagerMock>> = Arc::new_cyclic(|this| {
        let this: Weak<dyn EntityManagerInterface> = this.clone();
        Decorated(EntityManagerMock {
            wrapped,
            hydrator: hydrator.clone(),
            this: create_query.then_some(this),
        })
    });
    Mocks {
        em,
        connection,
        hydrator,
    }
}

pub fn params(entries: &[(&str, i64)]) -> PhpArray {
    let mut params = PhpArray::new();
    for (name, value) in entries {
        params.insert(*name, Value::Int(*value));
    }
    params
}

pub fn list(values: impl IntoIterator<Item = Value>) -> Value {
    Value::Array(PhpArray::list(values))
}

/// `assertSame($expected, $receivedParams)`.
pub fn assert_received(expected: &[Value], t: &Mocks) {
    let received: Vec<Value> = t
        .connection
        .received_params()
        .into_iter()
        .map(Value::Array)
        .collect();
    assert_eq!(expected.len(), received.len(), "{received:?}");
    for (expected, received) in expected.iter().zip(&received) {
        assert!(
            expected.identical(received),
            "{expected:?} !== {received:?}"
        );
    }
}
