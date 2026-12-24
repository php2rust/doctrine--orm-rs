//! Upstream: doctrine/orm tests/Tests/ORM/EntityManagerTest.php
//!
//! The `EntityManagerMock` is an entity manager on an in-memory `SQLite`
//! connection. `assertInstanceOf()` of a getter's class is its type. The
//! data provider rows run in one test each; `new stdClass()` is a generic
//! object. A closure that throws a `TypeError` returns it.
//!
//! `testItDoesNotAttemptToRollbackIfNoTransactionIsActive`'s connection
//! subclass is a driver connection stub (`tests/common/stub_connection.rs`)
//! whose commit fails: DBAL's `commit()` then ends the transaction, so
//! `isTransactionActive()` is false, and a rollback would fail with the
//! `Assert::fail()` message, which would replace the commit's.
//!
//! `testLazyGhostEntityManager`'s lazy ghost is
//! `EntityManager::new_lazy_ghost()`, over the test connection and
//! configuration (a Rust entity manager is not built without them); its
//! initializer sets a unit of work whose `clear()` does nothing (a
//! `UnitOfWorkOverrides`).

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;

use orm::CMS_USER;
use php2rs_compatibility_tools::value::object::GenericObject;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::configuration::Configuration;
use php2rs_doctrine_orm::entity_manager::{EntityManager, EntityManagerInitializer};
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::exception::ENTITY_MANAGER_CLOSED;
use php2rs_doctrine_orm::mapping::driver::AttributeDriver;
use php2rs_doctrine_orm::query::ResultSetMapping;
use php2rs_doctrine_orm::unit_of_work::{UnitOfWork, UnitOfWorkOverrides};

use crate::{orm, stub_connection};

fn set_up() -> Arc<dyn EntityManagerInterface> {
    orm::entity_manager(orm::connection(), None)
}

#[test]
fn testIsOpen() {
    let entity_manager = set_up();
    assert!(entity_manager.is_open());
    entity_manager.close();
    assert!(!entity_manager.is_open());
}

#[test]
fn testGetConnection() {
    let entity_manager = set_up();
    let _: &Arc<php2rs_doctrine_dbal::Connection> = entity_manager.get_connection();
}

#[test]
fn testGetMetadataFactory() {
    let entity_manager = set_up();
    let _: &Arc<php2rs_doctrine_orm::mapping::ClassMetadataFactory> =
        entity_manager.get_metadata_factory();
}

#[test]
fn testGetProxyFactory() {
    let entity_manager = set_up();
    let _: php2rs_doctrine_orm::proxy::ProxyFactory = entity_manager.get_proxy_factory();
}

#[test]
fn testGetConfiguration() {
    let entity_manager = set_up();
    let _: &php2rs_doctrine_orm::configuration::Configuration = entity_manager.get_configuration();
}

#[test]
fn testGetUnitOfWork() {
    let entity_manager = set_up();
    let _: &php2rs_doctrine_orm::unit_of_work::UnitOfWork = entity_manager.get_unit_of_work();
}

#[test]
fn testGetEventManager() {
    let entity_manager = set_up();
    let event_manager = entity_manager.get_event_manager();
    assert!(event_manager.get_all_listeners().is_empty());
}

#[test]
fn testCreateNativeQuery() {
    let entity_manager = set_up();
    let rsm = ResultSetMapping::new();
    let query = entity_manager
        .create_native_query("SELECT foo", rsm)
        .unwrap();
    assert_eq!("SELECT foo", query.get_sql());
}

#[test]
fn testCreateQueryBuilder() {
    let entity_manager = set_up();
    let _: php2rs_doctrine_orm::query_builder::QueryBuilder = entity_manager.create_query_builder();
}

#[test]
fn testCreateQueryBuilderAliasValid() {
    let entity_manager = set_up();
    let mut q = entity_manager.create_query_builder();
    q.select(vec![Value::string("u")])
        .unwrap()
        .from(CMS_USER, "u", None)
        .unwrap();
    let q2 = q.clone();

    assert_eq!(
        Some("SELECT u FROM Doctrine\\Tests\\Models\\CMS\\CmsUser u".to_owned()),
        q.get_query().unwrap().get_dql()
    );
    assert_eq!(
        Some("SELECT u FROM Doctrine\\Tests\\Models\\CMS\\CmsUser u".to_owned()),
        q2.get_query().unwrap().get_dql()
    );

    let q3 = q.clone();

    assert_eq!(
        Some("SELECT u FROM Doctrine\\Tests\\Models\\CMS\\CmsUser u".to_owned()),
        q3.get_query().unwrap().get_dql()
    );
}

#[test]
fn testCreateQueryDqlIsOptional() {
    let entity_manager = set_up();
    let _: php2rs_doctrine_orm::query::Query = entity_manager.create_query("");
}

#[test]
fn testCreateQuery() {
    let entity_manager = set_up();
    let q = entity_manager.create_query("SELECT 1");
    assert_eq!(Some("SELECT 1".to_owned()), q.get_dql());
}

/// `new stdClass()`.
fn std_class() -> Object {
    Arc::new(GenericObject::new("stdClass", PhpArray::new()))
}

#[tokio::test]
async fn testAffectedByErrorIfClosedException() {
    for method_name in ["flush", "persist", "remove", "refresh"] {
        let entity_manager = set_up();
        entity_manager.close();
        let object = std_class();
        let result = match method_name {
            "flush" => entity_manager.flush().await,
            "persist" => entity_manager.persist(&object),
            "remove" => entity_manager.remove(&object).await,
            _ => entity_manager.refresh(&object).await,
        };
        let e = result.unwrap_err();
        assert_eq!(ENTITY_MANAGER_CLOSED, e.class, "{method_name}");
        assert!(
            String::from_utf8_lossy(e.message.as_bytes()).contains("closed"),
            "{method_name}"
        );
    }
}

#[tokio::test]
async fn testWrapInTransactionAcceptsReturn() {
    let expected_values = [
        Value::Array(PhpArray::new()),
        Value::Array(PhpArray::list([Value::Int(1)])),
        Value::Int(0),
        Value::Float(100.5),
        Value::Null,
        Value::Bool(true),
        Value::Bool(false),
        Value::string("foo"),
    ];
    for expected_value in expected_values {
        let entity_manager = set_up();
        let value = expected_value.clone();
        let r#return = entity_manager
            .wrap_in_transaction(|_em| async move { Ok(value) })
            .await
            .unwrap();
        assert!(expected_value.identical(&r#return), "{expected_value:?}");
    }
}

#[tokio::test]
async fn testWrapInTransactionReThrowsThrowables() {
    let entity_manager = set_up();
    let result: Result<(), Thrown> = entity_manager
        .wrap_in_transaction(|_em| async move {
            // this only serves as an IIFE that throws a `TypeError`
            Err(Thrown::new(
                "TypeError",
                "{closure}(): Argument #1 ($value) must be of type array, null given",
                0,
            ))
        })
        .await;
    let e = result.expect_err("TypeError expected to be thrown");
    assert_eq!("TypeError", e.class);
    assert!(!entity_manager.is_open());
}

#[tokio::test]
async fn testItDoesNotAttemptToRollbackIfNoTransactionIsActive() {
    let entity_manager = orm::entity_manager(
        stub_connection::stub_connection(stub_connection::Failures {
            commit: Some("Commit exception that happens after doing the actual commit"),
            roll_back: Some("Should not attempt to rollback if no transaction is active"),
            is_transaction_active: Some(false),
        }),
        None,
    );

    let e = entity_manager
        .wrap_in_transaction(|_em| async move { Ok(()) })
        .await
        .unwrap_err();
    assert!(
        String::from_utf8_lossy(e.message.as_bytes()).contains("Commit exception"),
        "{e:?}"
    );
}

#[tokio::test]
async fn testItPreservesTheOriginalExceptionOnRollbackFailure() {
    let em = orm::entity_manager(
        stub_connection::stub_connection(stub_connection::Failures {
            commit: None,
            roll_back: Some("Rollback exception"),
            ..stub_connection::Failures::default()
        }),
        None,
    );
    let error = em
        .wrap_in_transaction(|_| async {
            Err::<(), _>(Thrown::new("Exception", "Original exception", 0))
        })
        .await
        .unwrap_err();
    assert_eq!("Rollback exception", error.message.to_string_lossy());
    let previous = error.previous.as_deref().unwrap();
    assert_eq!("Original exception", previous.message.to_string_lossy());
}

/// The anonymous `UnitOfWork` subclass of testLazyGhostEntityManager:
/// `clear()` does nothing.
struct NoClearUnitOfWork;

impl UnitOfWorkOverrides for NoClearUnitOfWork {
    fn clear(&self, _unit_of_work: &UnitOfWork) -> Option<Result<(), Thrown>> {
        Some(Ok(()))
    }
}

/// Resetting the `EntityManager` relies on lazy objects until
/// <https://github.com/doctrine/orm/issues/5933> is resolved
#[test]
fn testLazyGhostEntityManager() {
    let config = Configuration::new();
    config.set_metadata_driver_impl(Arc::new(
        AttributeDriver::new(Vec::<String>::new(), true).unwrap(),
    ));
    config.enable_native_lazy_objects(true).unwrap();

    let initializer: EntityManagerInitializer = Arc::new(|em: &EntityManager| {
        em.get_unit_of_work()
            .set_overrides(Some(Arc::new(NoClearUnitOfWork)));
        Ok(())
    });
    let em =
        EntityManager::new_lazy_ghost(orm::connection(), config, None, Arc::clone(&initializer))
            .unwrap();

    assert!(em.is_open());
    em.close();
    assert!(!em.is_open());

    em.reset_as_lazy_ghost(initializer);
    assert!(em.is_open());
}
