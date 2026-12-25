//! The entity manager on a connection that waits (the connection parameter
//! `async`): the async methods load, and synchronous code that needs the
//! database gets a `LogicException` that names what to await.
//!
//! Upstream: none

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::collection_object::downcast;
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::object::EntityObject;
use php2rs_doctrine_orm::persistent_collection::PersistentCollection;
use php2rs_doctrine_orm::run_now::{PENDING, run_now};
use php2rs_doctrine_orm::tools::SchemaTool;

use crate::orm::{
    CMS_ADDRESS, CMS_MODELS, CMS_USER, assert_loose_eq, create_schema, entity_manager, get,
    new_object, s, set,
};
use crate::server::{Server, set_up as set_up_server};
use crate::waiting_connection::waiting_connection;

const SEQUENCE_ENTITY: &str = "Doctrine\\Tests\\ORM\\Functional\\SequenceEntity";

/// An entity manager on a waiting connection with the schema of the CMS
/// models.
async fn set_up() -> Arc<dyn EntityManagerInterface> {
    let em = entity_manager(waiting_connection(), None);
    em.connect().await.unwrap();
    create_schema(&em, &CMS_MODELS).await;
    em
}

fn user(username: &str) -> Object {
    let user = new_object(CMS_USER);
    set(&user, "username", username);
    set(&user, "name", "A name");
    set(&user, "status", "active");
    user
}

/// Stores an address with its user and gives the address, whose user is a
/// proxy that is not loaded.
async fn address_with_lazy_user(em: &dyn EntityManagerInterface) -> Object {
    let user = user("romanb");
    let address = new_object(CMS_ADDRESS);
    for (name, value) in [("country", "DE"), ("zip", "1"), ("city", "Berlin")] {
        set(&address, name, value);
    }
    set(&address, "user", Value::Object(user.clone()));
    em.persist(&user).unwrap();
    em.persist(&address).unwrap();
    em.flush().await.unwrap();
    let id = get(&address, "id");
    em.clear().unwrap();
    em.find(CMS_ADDRESS, id).await.unwrap().unwrap()
}

fn read(object: &Object, name: &str) -> Result<Option<Value>, Thrown> {
    downcast::<EntityObject>(object).unwrap().read(name)
}

#[tokio::test]
async fn a_property_of_an_object_that_is_not_loaded_gives_an_error() {
    let em = set_up().await;
    let address = address_with_lazy_user(&*em).await;
    let user = get(&address, "user").as_object().unwrap().clone();

    let error = read(&user, "username").unwrap_err();

    assert_eq!(error.class, "LogicException");
    assert_eq!(
        error.message.to_string_lossy(),
        "The property Doctrine\\Tests\\Models\\CMS\\CmsUser::$username is not loaded, and the \
         connection is asynchronous. Await EntityManagerInterface::initialize_object() on its \
         object before you use the property."
    );
}

#[tokio::test]
async fn an_awaited_object_can_be_read() {
    let em = set_up().await;
    let address = address_with_lazy_user(&*em).await;
    let user = get(&address, "user").as_object().unwrap().clone();

    // The failed read does not make the object unusable.
    read(&user, "username").unwrap_err();
    em.initialize_object(&user).await.unwrap();

    assert!(get(&user, "username").identical(&s("romanb")));
}

#[tokio::test]
async fn an_awaited_collection_can_be_counted() {
    let em = set_up().await;
    let id = {
        let user = user("romanb");
        em.persist(&user).unwrap();
        em.flush().await.unwrap();
        get(&user, "id")
    };
    em.clear().unwrap();
    let user = em.find(CMS_USER, id).await.unwrap().unwrap();
    let phonenumbers = PersistentCollection::from_value(&get(&user, "phonenumbers")).unwrap();

    let error = run_now(phonenumbers.count()).unwrap_err();
    assert_eq!(error.message.to_string_lossy(), PENDING);

    phonenumbers.initialize().await.unwrap();
    assert_eq!(run_now(phonenumbers.count()).unwrap(), 0);
}

/// A flush that cannot wait must not leave a transaction open.
#[tokio::test]
async fn a_synchronous_flush_leaves_no_transaction() {
    let em = set_up().await;
    em.persist(&user("romanb")).unwrap();

    run_now(em.flush()).unwrap_err();
    assert!(!em.get_connection().is_transaction_active());

    em.flush().await.unwrap();
    let count = em
        .create_query("SELECT COUNT(u.id) FROM Doctrine\\Tests\\Models\\CMS\\CmsUser u")
        .get_single_scalar_result()
        .await
        .unwrap();
    assert_loose_eq(&Value::Int(1), &count);
}

#[tokio::test]
async fn the_sql_of_a_query_needs_the_platform() {
    let em = entity_manager(waiting_connection(), None);
    let query = em.create_query("SELECT u FROM Doctrine\\Tests\\Models\\CMS\\CmsUser u");

    let error = query.get_single_sql().unwrap_err();
    assert_eq!(
        error.message.to_string_lossy(),
        "A synchronous call needs the database platform, but the connection is asynchronous. \
         Await EntityManagerInterface::connect() first, or give the connection the parameter \
         \"serverVersion\"."
    );

    em.connect().await.unwrap();
    assert!(query.get_single_sql().unwrap().starts_with("SELECT "));
}

#[tokio::test]
async fn the_schema_sql_can_wait() {
    let em = entity_manager(waiting_connection(), None);
    em.connect().await.unwrap();
    let classes = [em.get_class_metadata(CMS_USER).unwrap()];

    let sql = SchemaTool::new(&em)
        .get_create_schema_sql_async(&classes)
        .await
        .unwrap();

    assert!(sql[0].starts_with("CREATE TABLE cms_users "), "{sql:?}");
}

/// The next value of a sequence is a query (`PostgreSQL`).
#[tokio::test]
async fn an_id_from_a_sequence_needs_persist_async() {
    let test = "an_id_from_a_sequence_needs_persist_async";
    let Some(server_em) = set_up_server(test, Server::PgSql, &[SEQUENCE_ENTITY]).await else {
        return;
    };
    let mut params = Server::PgSql.params().unwrap();
    if !params
        .get(&"driver".into())
        .is_some_and(|driver| driver.identical(&s("pdo_pgsql")))
    {
        eprintln!("{test}: skipped: only pdo_pgsql has the async mode");
        return;
    }
    params.insert("async", Value::Bool(true));
    let em = entity_manager(crate::server::connection(params, &Arc::default()), None);
    em.connect().await.unwrap();
    let entity = new_object(SEQUENCE_ENTITY);

    let error = em.persist(&entity).unwrap_err();
    assert_eq!(
        error.message.to_string_lossy(),
        "The ID of a new Doctrine\\Tests\\ORM\\Functional\\SequenceEntity or of an object that \
         it references comes from the database, and the connection is asynchronous. Await \
         EntityManagerInterface::persist_async()."
    );

    em.persist_async(&entity).await.unwrap();
    em.flush().await.unwrap();
    assert!(get(&entity, "id").identical(&Value::Int(1)));
    drop(server_em);
}
