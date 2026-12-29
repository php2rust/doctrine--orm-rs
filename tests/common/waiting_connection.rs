//! A `pdo_sqlite` connection that waits, as one with the parameter `async`
//! does for its server: each call gives its thread back once before it
//! starts, so a synchronous caller cannot get its result.
//!
//! Upstream: none

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Key, PhpArray, PhpString, Value};
use php2rs_doctrine_dbal::driver::api::ExceptionConverter;
use php2rs_doctrine_dbal::driver::middleware::Middleware;
use php2rs_doctrine_dbal::driver::{
    BoxFuture, Connection as DriverConnection, Driver, NativeConnection, PlatformBox,
    Result as DriverResult, Statement,
};
use php2rs_doctrine_dbal::{
    Configuration, Connection, DriverManager, Exception, ParameterType, ServerVersionProvider,
};

/// The connection of [`crate::orm::connection`] that waits.
pub fn waiting_connection() -> Arc<Connection> {
    let mut params = PhpArray::new();
    params.insert("driver", Value::string("pdo_sqlite"));
    params.insert("memory", Value::Bool(true));
    params.insert("async", Value::Bool(true));
    let mut configuration = Configuration::new();
    configuration.set_middlewares(vec![Arc::new(Waiting)]);
    Arc::new(DriverManager::get_connection(params, Some(configuration)).unwrap())
}

/// `call`, after one wait.
fn wait<'a, T: 'a>(call: BoxFuture<'a, T>) -> BoxFuture<'a, T> {
    Box::pin(async move {
        tokio::task::yield_now().await;
        call.await
    })
}

struct Waiting;

struct WaitingDriver(Arc<dyn Driver>);

struct WaitingConnection(Arc<dyn DriverConnection>);

struct WaitingStatement(Box<dyn Statement>);

impl Middleware for Waiting {
    fn wrap(&self, driver: Arc<dyn Driver>) -> Arc<dyn Driver> {
        Arc::new(WaitingDriver(driver))
    }
}

impl Driver for WaitingDriver {
    fn class(&self) -> &str {
        self.0.class()
    }

    fn connect<'a>(
        &'a self,
        params: &'a PhpArray,
    ) -> BoxFuture<'a, Result<Arc<dyn DriverConnection>, Exception>> {
        wait(Box::pin(async move {
            let connection = self.0.connect(params).await?;
            Ok(Arc::new(WaitingConnection(connection)) as Arc<dyn DriverConnection>)
        }))
    }

    /// As a server's platform, which depends on the version of the server.
    fn get_database_platform<'a>(
        &'a self,
        version_provider: &'a dyn ServerVersionProvider,
    ) -> BoxFuture<'a, Result<PlatformBox, Exception>> {
        wait(self.0.get_database_platform(version_provider))
    }

    fn get_exception_converter(&self) -> Arc<dyn ExceptionConverter> {
        self.0.get_exception_converter()
    }
}

impl DriverConnection for WaitingConnection {
    fn prepare<'a>(&'a self, sql: &'a str) -> BoxFuture<'a, Result<Box<dyn Statement>, Exception>> {
        wait(Box::pin(async move {
            let statement = self.0.prepare(sql).await?;
            Ok(Box::new(WaitingStatement(statement)) as Box<dyn Statement>)
        }))
    }

    fn query<'a>(
        &'a self,
        sql: &'a str,
    ) -> BoxFuture<'a, Result<Box<dyn DriverResult>, Exception>> {
        wait(self.0.query(sql))
    }

    fn quote(&self, value: &[u8]) -> Result<PhpString, Exception> {
        self.0.quote(value)
    }

    fn exec<'a>(&'a self, sql: &'a str) -> BoxFuture<'a, Result<i64, Exception>> {
        wait(self.0.exec(sql))
    }

    fn last_insert_id(&self) -> BoxFuture<'_, Result<Value, Exception>> {
        wait(self.0.last_insert_id())
    }

    fn begin_transaction(&self) -> BoxFuture<'_, Result<(), Exception>> {
        wait(self.0.begin_transaction())
    }

    fn commit(&self) -> BoxFuture<'_, Result<(), Exception>> {
        wait(self.0.commit())
    }

    fn roll_back(&self) -> BoxFuture<'_, Result<(), Exception>> {
        wait(self.0.roll_back())
    }

    fn get_server_version(&self) -> BoxFuture<'_, Result<String, Exception>> {
        self.0.get_server_version()
    }

    fn get_native_connection(&self) -> NativeConnection {
        self.0.get_native_connection()
    }
}

impl Statement for WaitingStatement {
    fn bind_value(
        &mut self,
        param: &Key,
        value: Value,
        r#type: ParameterType,
    ) -> Result<(), Exception> {
        self.0.bind_value(param, value, r#type)
    }

    fn execute(&mut self) -> BoxFuture<'_, Result<Box<dyn DriverResult>, Exception>> {
        wait(self.0.execute())
    }
}
