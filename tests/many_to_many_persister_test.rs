//! Port of `ManyToManyPersisterTest`. The mocked connection is the
//! stubbed driver (`SQLitePlatform`) with `executeStatement()` replaced
//! ([`ConnectionOverrides`]): it records its calls, and
//! `expects($this->once())` counts the calls made after it.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Persisters/ManyToManyPersisterTest.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::{Arc, Mutex};

use orm::{append, get, new_object, set};
use php2rs_compatibility_tools::value::{Object, PhpArray, Value};
use php2rs_doctrine_dbal::driver::BoxFuture;
use php2rs_doctrine_dbal::{Connection, ConnectionOverrides, Exception, ParameterTypes};
use php2rs_doctrine_orm::collection_object::ArrayCollectionObject;
use php2rs_doctrine_orm::persistent_collection::PersistentCollection;
use php2rs_doctrine_orm::persisters::collection;

use crate::{orm, stub_connection};

/// The mocked `executeStatement()`: the SQL and parameters of each call.
#[derive(Default)]
struct ExecuteStatementMock {
    calls: Mutex<Vec<(String, PhpArray)>>,
}

impl ConnectionOverrides for ExecuteStatementMock {
    fn execute_statement<'a>(
        &'a self,
        _connection: &'a Connection,
        sql: &'a str,
        params: &'a PhpArray,
        _types: &'a ParameterTypes,
    ) -> Option<BoxFuture<'a, Result<i64, Exception>>> {
        self.calls
            .lock()
            .unwrap()
            .push((sql.to_owned(), params.clone()));
        Some(Box::pin(std::future::ready(Ok(0))))
    }
}

const NS: &str = "Doctrine\\Tests\\Models\\ManyToManyPersister\\";

fn class(short: &str) -> String {
    format!("{NS}{short}")
}

/// `new ParentClass($id)`.
fn parent_class(id: i64) -> Object {
    let parent = new_object(&class("ParentClass"));
    set(&parent, "id", Value::Int(id));
    set(
        &parent,
        "children",
        ArrayCollectionObject::value(PhpArray::new()),
    );
    parent
}

/// `new OtherParentClass($id)`.
fn other_parent_class(id: i64) -> Object {
    let other = new_object(&class("OtherParentClass"));
    set(&other, "id", Value::Int(id));
    other
}

/// `new ChildClass($id1, $otherParent)`.
fn child_class(id1: i64, other_parent: &Object) -> Object {
    let child = new_object(&class("ChildClass"));
    set(&child, "id1", Value::Int(id1));
    set(&child, "otherParent", Value::Object(other_parent.clone()));
    set(
        &child,
        "parents",
        ArrayCollectionObject::value(PhpArray::new()),
    );
    child
}

#[tokio::test]
async fn testDeleteManyToManyCollection() {
    let connection = Arc::new(ExecuteStatementMock::default());
    let em = orm::entity_manager(
        stub_connection::stub_connection_with(connection.clone()),
        None,
    );

    let parent = parent_class(1);
    let other_parent = other_parent_class(42);
    let child = child_class(1, &other_parent);

    append(&parent, "children", Value::Object(child.clone()));
    append(&child, "parents", Value::Object(parent.clone()));

    em.persist(&parent).unwrap();
    em.flush().await.unwrap();

    let mut id = PhpArray::new();
    id.insert("id1", Value::Int(1));
    id.insert("otherParent", Value::Object(other_parent.clone()));
    let child_reloaded = em
        .find(&class("ChildClass"), Value::Array(id))
        .await
        .unwrap()
        .expect("a ChildClass");
    assert_eq!(child_reloaded.class(), class("ChildClass"));

    // $connection->expects($this->once())->method('executeStatement')
    connection.calls.lock().unwrap().clear();

    let parents = PersistentCollection::from_value(&get(&child_reloaded, "parents"))
        .expect("a persistent collection");
    collection::delete(&em, &parents).await.unwrap();

    let calls = connection.calls.lock().unwrap();
    assert_eq!(calls.len(), 1, "{calls:#?}");
    assert_eq!(
        calls[0].0,
        "DELETE FROM parent_child WHERE child_id1 = ? AND child_id2 = ?"
    );
    let expected = Value::Array(PhpArray::list([Value::Int(1), Value::Int(42)]));
    let params = Value::Array(calls[0].1.clone());
    assert!(params.identical(&expected), "{params:?}");
}
