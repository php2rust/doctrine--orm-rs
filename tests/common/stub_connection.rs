//! The `UnitOfWorkTest` connection: a driver connection stub whose
//! statements run nothing and give no rows, and whose `lastInsertId()`
//! gives 1, 2, 3, ... (PHPUnit's `createStub()` with
//! `willReturnOnConsecutiveCalls()`). A failing commit or rollback is
//! `new class (...) extends Connection` (or a mock with
//! `onlyMethods(['commit'])`) whose `commit()` or `rollBack()` throws.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/UnitOfWorkTest.php

#![allow(dead_code, reason = "each test binary uses a part of the helpers")]

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use php2rs_compatibility_tools::value as php_value;
use php2rs_compatibility_tools::value::{PhpArray, PhpString, Value, php_array};
use php2rs_doctrine_dbal::driver::api::ExceptionConverter;
use php2rs_doctrine_dbal::driver::{
    BoxFuture, Connection as DriverConnection, Driver, PlatformBox, Result as DriverResult,
    Statement, pdo_sqlite,
};
use php2rs_doctrine_dbal::{
    Connection, ConnectionOverrides, Exception, ParameterType, ServerVersionProvider,
};

/// What fails.
#[derive(Debug, Clone, Copy, Default)]
pub struct Failures {
    pub commit: Option<&'static str>,
    pub roll_back: Option<&'static str>,
    /// What an overridden `isTransactionActive()` gives.
    pub is_transaction_active: Option<bool>,
}

struct StubDriver {
    inner: pdo_sqlite::Driver,
    /// The platform, when it is not the inner driver's.
    platform: Option<fn() -> PlatformBox>,
}

struct StubConnection {
    last_insert_id: AtomicI64,
}

struct StubStatement;

/// A result with no rows, or with one row of the default schema's name.
struct StubResult {
    schema_name: Option<&'static str>,
}

const NO_ROWS: StubResult = StubResult { schema_name: None };

/// `throw new Exception($message)`.
fn failure(message: &str) -> Exception {
    Exception::new("Exception", message)
}

impl ConnectionOverrides for Failures {
    fn is_transaction_active(&self, _connection: &Connection) -> Option<bool> {
        self.is_transaction_active
    }

    fn commit<'a>(
        &'a self,
        _connection: &'a Connection,
    ) -> Option<BoxFuture<'a, Result<(), Exception>>> {
        let message = self.commit?;
        Some(Box::pin(std::future::ready(Err(failure(message)))))
    }

    fn roll_back<'a>(
        &'a self,
        _connection: &'a Connection,
    ) -> Option<BoxFuture<'a, Result<(), Exception>>> {
        let message = self.roll_back?;
        Some(Box::pin(std::future::ready(Err(failure(message)))))
    }
}

impl Driver for StubDriver {
    fn class(&self) -> &'static str {
        "Doctrine\\DBAL\\Driver"
    }

    fn connect<'a>(
        &'a self,
        _params: &'a PhpArray,
    ) -> BoxFuture<'a, Result<Arc<dyn DriverConnection>, Exception>> {
        Box::pin(async move {
            Ok(Arc::new(StubConnection {
                last_insert_id: AtomicI64::new(0),
            }) as Arc<dyn DriverConnection>)
        })
    }

    fn get_database_platform<'a>(
        &'a self,
        version_provider: &'a dyn ServerVersionProvider,
    ) -> BoxFuture<'a, Result<PlatformBox, Exception>> {
        match self.platform {
            Some(platform) => Box::pin(std::future::ready(Ok(platform()))),
            None => self.inner.get_database_platform(version_provider),
        }
    }

    fn get_exception_converter(&self) -> Arc<dyn ExceptionConverter> {
        self.inner.get_exception_converter()
    }
}

impl DriverConnection for StubConnection {
    fn prepare<'a>(
        &'a self,
        _sql: &'a str,
    ) -> BoxFuture<'a, Result<Box<dyn Statement>, Exception>> {
        Box::pin(async { Ok(Box::new(StubStatement) as Box<dyn Statement>) })
    }

    fn query<'a>(
        &'a self,
        sql: &'a str,
    ) -> BoxFuture<'a, Result<Box<dyn DriverResult>, Exception>> {
        let result = StubResult {
            // SQL Server's schema manager needs a schema name.
            schema_name: (sql == "SELECT SCHEMA_NAME()").then_some("dbo"),
        };
        Box::pin(async { Ok(Box::new(result) as Box<dyn DriverResult>) })
    }

    fn quote(&self, value: &[u8]) -> Result<PhpString, Exception> {
        Ok(PhpString::from(value))
    }

    fn exec<'a>(&'a self, _sql: &'a str) -> BoxFuture<'a, Result<i64, Exception>> {
        Box::pin(async { Ok(0) })
    }

    fn last_insert_id(&self) -> BoxFuture<'_, Result<Value, Exception>> {
        let id = self.last_insert_id.fetch_add(1, Ordering::SeqCst) + 1;
        Box::pin(async move { Ok(Value::Int(id)) })
    }

    fn begin_transaction(&self) -> BoxFuture<'_, Result<(), Exception>> {
        Box::pin(async { Ok(()) })
    }

    fn commit(&self) -> BoxFuture<'_, Result<(), Exception>> {
        Box::pin(async { Ok(()) })
    }

    fn roll_back(&self) -> BoxFuture<'_, Result<(), Exception>> {
        Box::pin(async { Ok(()) })
    }

    fn get_server_version(&self) -> BoxFuture<'_, Result<String, Exception>> {
        Box::pin(async { Ok("3.0.0".to_owned()) })
    }

    /// A stub's native connection: an object of no class.
    fn get_native_connection(&self) -> php2rs_doctrine_dbal::driver::NativeConnection {
        std::sync::Arc::new(())
    }
}

impl Statement for StubStatement {
    fn bind_value(
        &mut self,
        _param: &php_value::Key,
        _value: Value,
        _type: ParameterType,
    ) -> Result<(), Exception> {
        Ok(())
    }

    fn execute(&mut self) -> BoxFuture<'_, Result<Box<dyn DriverResult>, Exception>> {
        Box::pin(async { Ok(Box::new(NO_ROWS) as Box<dyn DriverResult>) })
    }
}

impl DriverResult for StubResult {
    fn fetch_numeric(&mut self) -> Result<Option<PhpArray>, Exception> {
        Ok(self.schema_name.take().map(|name| php_array![name]))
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
        "Doctrine\\DBAL\\Driver\\Result"
    }
}

/// The stubbed connection.
pub fn stub_connection(failures: Failures) -> Arc<Connection> {
    stub_connection_with(Arc::new(failures))
}

/// `getMockBuilder(Connection::class)->setConstructorArgs([[], $driver])
/// ->onlyMethods([...])->getMock()` over the stubbed driver (whose
/// platform is `SQLitePlatform`): `overrides` are the mocked methods.
pub fn stub_connection_with(overrides: Arc<dyn ConnectionOverrides>) -> Arc<Connection> {
    Arc::new(Connection::with_overrides(
        PhpArray::new(),
        Arc::new(StubDriver {
            inner: pdo_sqlite::Driver::new(),
            platform: None,
        }),
        None,
        overrides,
    ))
}

/// `createConnectionMock($platform)`: the stubbed driver with a platform.
pub fn stub_connection_on(platform: fn() -> PlatformBox) -> Arc<Connection> {
    Arc::new(Connection::new(
        PhpArray::new(),
        Arc::new(StubDriver {
            inner: pdo_sqlite::Driver::new(),
            platform: Some(platform),
        }),
        None,
    ))
}
