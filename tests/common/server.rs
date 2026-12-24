//! The `MySQL` and `PostgreSQL` servers of the tests that upstream runs
//! only there (it skips them on `SQLite`): upstream reads the connection
//! from `phpunit.xml`, here from the variables of the DBAL port's tests,
//! `DBAL_TEST_MYSQL_URL` (`mysql://` on `pdo_mysql`, `mysqli://` on
//! mysqli) and `DBAL_TEST_PGSQL_URL` (`postgres://` on `pdo_pgsql`,
//! `pgsql://` on pgsql). Without the variable a test passes with a note on
//! stderr. A set variable without the driver's cargo feature fails the
//! test.
//!
//! Each test drops and creates the URL's database first, so the URL must
//! name a database the tests may own. All integration tests build as one
//! binary, so the lock below is process-wide: the server tests run one
//! after the other, as PHPUnit runs them.
//!
//! Upstream: none

#![allow(dead_code, reason = "each test binary uses a part of the helpers")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use php2rs_doctrine_dbal::schema::AbstractSchemaManager as _;
use php2rs_doctrine_dbal::tools::DsnParser;
use php2rs_doctrine_dbal::{Configuration, Connection, DriverManager, Exception};
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use tokio::sync::{Mutex, MutexGuard};

use crate::query_log::{LoggingMiddleware, QueryLog};

/// A database server of the tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Server {
    MySql,
    PgSql,
}

impl Server {
    /// The variable that holds the server's URL.
    pub fn env(self) -> &'static str {
        match self {
            Self::MySql => "DBAL_TEST_MYSQL_URL",
            Self::PgSql => "DBAL_TEST_PGSQL_URL",
        }
    }

    /// The URL schemes, and the driver of each.
    fn schemes(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::MySql => &[("mysql", "pdo_mysql"), ("mysqli", "mysqli")],
            Self::PgSql => &[
                ("postgres", "pdo_pgsql"),
                ("postgresql", "pdo_pgsql"),
                ("pgsql", "pgsql"),
            ],
        }
    }

    /// Whether this build has the driver of `driver`.
    fn enabled(driver: &str) -> bool {
        (driver == "pdo_mysql" && cfg!(feature = "pdo_mysql"))
            || (driver == "mysqli" && cfg!(feature = "mysqli"))
            || (driver == "pdo_pgsql" && cfg!(feature = "pdo_pgsql"))
            || (driver == "pgsql" && cfg!(feature = "pgsql"))
    }

    /// The connection parameters of the server's URL, or `None` when its
    /// variable is not set.
    pub fn params(self) -> Option<PhpArray> {
        let url = std::env::var(self.env()).ok()?;
        let mut params = DsnParser::new(self.schemes().iter().copied())
            .parse(url.as_bytes())
            .unwrap_or_else(|e| panic!("{}: {e}", self.env()));
        if params.get(&Key::from("driver")).is_none() {
            params.insert("driver", Value::string(self.schemes()[0].1));
        }
        if self == Self::MySql && params.get(&Key::from("defaultTableOptions")).is_none() {
            // As upstream's CI (ci/github/phpunit/pdo_mysql.xml).
            let mut options = PhpArray::new();
            options.insert("charset", Value::string("utf8mb4"));
            options.insert("collation", Value::string("utf8mb4_unicode_ci"));
            options.insert("engine", Value::string("InnoDB"));
            params.insert("defaultTableOptions", Value::Array(options));
        }
        let driver = params
            .get(&Key::from("driver"))
            .and_then(Value::to_php_string)
            .map_or_default(|d| d.to_string_lossy().into_owned());
        assert!(
            Self::enabled(&driver),
            "{} is set, but the {driver} feature is not enabled: run the tests with --features {driver}",
            self.env()
        );
        Some(params)
    }
}

/// The one lock of the server tests (process-wide).
static LOCK: Mutex<()> = Mutex::const_new(());

/// A test's entity manager on a server, its query log, and the lock it
/// holds on the server's database.
pub struct ServerEm {
    pub em: Arc<dyn EntityManagerInterface>,
    pub log: Arc<QueryLog>,
    pub server: Server,
    _guard: MutexGuard<'static, ()>,
}

impl std::ops::Deref for ServerEm {
    type Target = Arc<dyn EntityManagerInterface>;

    fn deref(&self) -> &Self::Target {
        &self.em
    }
}

impl ServerEm {
    /// `$this->getEntityManager(TestUtil::getConnection())`: an entity
    /// manager on a second connection to the same database.
    pub fn other_entity_manager(&self) -> Arc<dyn EntityManagerInterface> {
        let params = self.server.params().expect("the server's variable is set");
        crate::orm::entity_manager(connection(params, &Arc::new(QueryLog::default())), None)
    }

    /// `createSchemaManager()`'s connection.
    pub fn connection(&self) -> &Arc<Connection> {
        self.em.get_connection()
    }
}

/// `markTestSkipped()` when the server's variable is not set: a note on
/// stderr, and the test passes.
pub fn skipped(test: &str, server: Server) {
    eprintln!(
        "{test}: skipped: it runs on a server; set {} to run it",
        server.env()
    );
}

/// A connection to the server (the URL's database), whose statements go
/// to `log`.
pub fn connection(params: PhpArray, log: &Arc<QueryLog>) -> Arc<Connection> {
    let mut configuration = Configuration::new();
    configuration.set_middlewares(vec![Arc::new(LoggingMiddleware(log.clone()))]);
    Arc::new(DriverManager::get_connection(params, Some(configuration)).unwrap())
}

/// `setUp()` on the server: `None` (with the note) when its variable is
/// not set; otherwise a new database with the schema of `classes`, and an
/// entity manager on it.
pub async fn set_up(test: &str, server: Server, classes: &[&str]) -> Option<ServerEm> {
    let Some(params) = server.params() else {
        skipped(test, server);
        return None;
    };
    let guard = LOCK.lock().await;
    initialize_database(server, &params).await;
    let log = Arc::new(QueryLog::default());
    let em = crate::orm::entity_manager(connection(params, &log), None);
    if !classes.is_empty() {
        crate::orm::create_schema(&em, classes).await;
    }
    Some(ServerEm {
        em,
        log,
        server,
        _guard: guard,
    })
}

/// `initializeDatabase()`: drops and creates the database of the
/// parameters, on a connection without it (`PostgreSQL`: on the
/// `postgres` database).
async fn initialize_database(server: Server, params: &PhpArray) {
    let Some(Value::String(dbname)) = params.get(&Key::from("dbname")).cloned() else {
        panic!("You must have a database configured in your connection.");
    };
    let dbname = dbname.to_string_lossy().into_owned();
    let mut privileged = params.clone();
    privileged.remove(&Key::from("dbname"));
    if server == Server::PgSql {
        privileged.insert("dbname", Value::string("postgres"));
    }
    let connection = DriverManager::get_connection(privileged, None).unwrap();
    if server == Server::PgSql {
        // Connections of an earlier test may still be open.
        connection
            .execute_statement(
                &format!("DROP DATABASE IF EXISTS \"{dbname}\" WITH (FORCE)"),
                &PhpArray::new(),
                &php2rs_doctrine_dbal::ParameterTypes::new(),
            )
            .await
            .unwrap();
    }
    let schema_manager = connection.create_schema_manager().await.unwrap();
    match schema_manager.drop_database(&dbname).await {
        Ok(()) => {}
        Err(e) if e.is_instance_of(Exception::DATABASE_OBJECT_NOT_FOUND_EXCEPTION) => {}
        Err(e) => panic!("{e}"),
    }
    schema_manager.create_database(&dbname).await.unwrap();
    drop(schema_manager);
    connection.close();
}

/// Runs `body` on each server whose variable is set (`MySQL`, then
/// `PostgreSQL`), as upstream runs the test on the configured database,
/// with the query log on (`OrmFunctionalTestCase::setUp()`).
pub async fn on_servers(test: &str, classes: &[&str], body: impl AsyncFn(&ServerEm)) {
    for server in [Server::MySql, Server::PgSql] {
        if let Some(server_em) = set_up(test, server, classes).await {
            server_em.log.reset_and_enable();
            body(&server_em).await;
        }
    }
}

/// `$platform instanceof MySQLPlatform` (`MySQL` 8.0 and 8.4 extend it;
/// `MariaDB`'s platforms do not).
pub fn is_mysql_platform(em: &dyn EntityManagerInterface) -> bool {
    em.get_platform()
        .class()
        .starts_with("Doctrine\\DBAL\\Platforms\\MySQL")
}

/// `$platform instanceof PostgreSQLPlatform`.
pub fn is_postgresql_platform(em: &dyn EntityManagerInterface) -> bool {
    em.get_platform()
        .class()
        .starts_with("Doctrine\\DBAL\\Platforms\\PostgreSQL")
}

/// `assertThat($actual, logicalOr(equalTo(...), ...))`.
pub fn assert_one_of(actual: &str, expected: &[&str]) {
    assert!(
        expected.contains(&actual),
        "{actual}\nis none of\n{expected:#?}"
    );
}
