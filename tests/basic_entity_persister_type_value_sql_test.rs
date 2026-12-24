//! Upstream: doctrine/orm tests/Tests/ORM/Persisters/BasicEntityPersisterTypeValueSqlTest.php
//! Upstream: doctrine/orm tests/Tests/Models/Generic/NonAlphaColumnsEntity.php
//!
//! The entity manager is a `SQLite` one (`tests/common/orm.rs`) in place
//! of `EntityManagerMock`: the protected methods called by reflection are
//! public.
//! The mocked connections are the stubbed driver with `executeStatement()`
//! or `delete()` replaced ([`ConnectionOverrides`]): each records its
//! arguments.

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::{Arc, Mutex};

use custom_types::{CUSTOM_TYPE_CHILD, CUSTOM_TYPE_PARENT, add_my_friend, custom_type_parent};
use orm::{new_object, set};
use php2rs_compatibility_tools::value::{Key, PhpArray, PhpString, Value, php_array};
use php2rs_doctrine_collections::Criteria;
use php2rs_doctrine_collections::expr::Comparison;
use php2rs_doctrine_dbal::driver::BoxFuture;
use php2rs_doctrine_dbal::{
    Connection, ConnectionOverrides, Exception, ParameterTypes, WrapperParameterType,
};
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::mapping::AssociationMapping;
use php2rs_doctrine_orm::mapping::association_mapping::{AssociationClass, AssociationKind};
use php2rs_doctrine_orm::persisters::{BasicEntityPersister, PersisterCriteria};

use crate::{custom_types, orm, query_log, stub_connection};

/// The mocked `executeStatement()`: the SQL of each call.
#[derive(Default)]
struct ExecuteStatementMock {
    calls: Mutex<Vec<String>>,
}

impl ConnectionOverrides for ExecuteStatementMock {
    fn execute_statement<'a>(
        &'a self,
        _connection: &'a Connection,
        sql: &'a str,
        _params: &'a PhpArray,
        _types: &'a ParameterTypes,
    ) -> Option<BoxFuture<'a, Result<i64, Exception>>> {
        self.calls.lock().unwrap().push(sql.to_owned());
        Some(Box::pin(std::future::ready(Ok(1))))
    }
}

/// The mocked `delete()`: the arguments of each call.
#[derive(Default)]
struct DeleteMock {
    calls: Mutex<Vec<(String, PhpArray, ParameterTypes)>>,
}

impl ConnectionOverrides for DeleteMock {
    fn delete<'a>(
        &'a self,
        _connection: &'a Connection,
        table: &'a str,
        criteria: &'a PhpArray,
        types: &'a ParameterTypes,
    ) -> Option<BoxFuture<'a, Result<i64, Exception>>> {
        self.calls
            .lock()
            .unwrap()
            .push((table.to_owned(), criteria.clone(), types.clone()));
        Some(Box::pin(std::future::ready(Ok(1))))
    }
}

const NON_ALPHA_COLUMNS_ENTITY: &str = "Doctrine\\Tests\\Models\\Generic\\NonAlphaColumnsEntity";

struct Test {
    em: Arc<dyn EntityManagerInterface>,
    persister: BasicEntityPersister,
}

async fn set_up() -> Test {
    custom_types::register_types();
    let (em, _log) = query_log::set_up_logged(&[
        CUSTOM_TYPE_CHILD,
        CUSTOM_TYPE_PARENT,
        NON_ALPHA_COLUMNS_ENTITY,
    ])
    .await;
    let persister = persister(&em, CUSTOM_TYPE_PARENT);
    Test { em, persister }
}

fn persister(em: &Arc<dyn EntityManagerInterface>, class: &str) -> BasicEntityPersister {
    BasicEntityPersister::new(em, em.get_class_metadata(class).unwrap())
}

/// `new OneToManyAssociationMapping('foo', 'bar', 'baz')`.
fn one_to_many() -> AssociationMapping {
    AssociationMapping::new(
        AssociationClass::Final(AssociationKind::OneToMany),
        "foo",
        "bar",
        "baz",
    )
}

fn id(value: i64) -> PhpArray {
    php_array!["id" => value]
}

#[tokio::test]
async fn testGetInsertSQLUsesTypeValuesSQL() {
    let t = set_up().await;
    let sql = t.persister.get_insert_sql(&t.em).unwrap();

    assert_eq!(
        "INSERT INTO customtype_parents (customInteger, child_id) VALUES (ABS(?), ?)",
        sql
    );
}

#[tokio::test]
async fn testUpdateUsesTypeValuesSQL() {
    custom_types::register_types();
    let connection = Arc::new(ExecuteStatementMock::default());
    let entity_manager = orm::entity_manager(
        stub_connection::stub_connection_with(connection.clone()),
        None,
    );

    let child = new_object(CUSTOM_TYPE_CHILD);

    let parent = custom_type_parent();
    set(&parent, "customInteger", Value::Int(1));
    set(&parent, "child", Value::Object(child.clone()));

    let uow = entity_manager.get_unit_of_work();
    uow.register_managed(
        &parent,
        id(1),
        php_array!["customInteger" => 0, "child" => Value::Null],
    )
    .unwrap();
    uow.register_managed(&child, id(1), PhpArray::new())
        .unwrap();

    uow.property_changed(&parent, "customInteger", Value::Int(0), Value::Int(1))
        .unwrap();
    uow.property_changed(&parent, "child", Value::Null, Value::Object(child.clone()))
        .unwrap();

    let persister = persister(&entity_manager, CUSTOM_TYPE_PARENT);

    persister.update(&parent).await.unwrap();

    let calls = connection.calls.lock().unwrap();
    assert_eq!(
        vec!["UPDATE customtype_parents SET customInteger = ABS(?), child_id = ? WHERE id = ?"],
        *calls
    );
}

#[tokio::test]
async fn testGetSelectConditionSQLUsesTypeValuesSQL() {
    let t = set_up().await;
    let sql = t
        .persister
        .get_select_condition_sql(&t.em, &php_array!["customInteger" => 1, "child" => 1], None)
        .unwrap();

    assert_eq!("t0.customInteger = ABS(?) AND t0.child_id = ?", sql);
}

/// DDC-1719
#[tokio::test]
async fn testStripNonAlphanumericCharactersFromSelectColumnListSQL() {
    let t = set_up().await;
    let persister = persister(&t.em, NON_ALPHA_COLUMNS_ENTITY);

    assert_eq!(
        "t0.\"simple-entity-id\" AS simpleentityid_1, t0.\"simple-entity-value\" AS simpleentityvalue_2",
        persister.get_select_columns_sql(&t.em).unwrap()
    );
}

/// DDC-2073
#[tokio::test]
async fn testSelectConditionStatementIsNull() {
    let t = set_up().await;
    let association_mapping = one_to_many();
    let statement = t
        .persister
        .get_select_condition_statement_sql(
            &t.em,
            "test",
            &Value::Null,
            Some(&association_mapping),
            Some(Comparison::IS),
        )
        .unwrap();
    assert_eq!("test IS NULL", statement);
}

#[tokio::test]
async fn testSelectConditionStatementEqNull() {
    let t = set_up().await;
    let association_mapping = one_to_many();
    let statement = t
        .persister
        .get_select_condition_statement_sql(
            &t.em,
            "test",
            &Value::Null,
            Some(&association_mapping),
            Some(Comparison::EQ),
        )
        .unwrap();
    assert_eq!("test IS NULL", statement);
}

#[tokio::test]
async fn testSelectConditionStatementNeqNull() {
    let t = set_up().await;
    let association_mapping = one_to_many();
    let statement = t
        .persister
        .get_select_condition_statement_sql(
            &t.em,
            "test",
            &Value::Null,
            Some(&association_mapping),
            Some(Comparison::NEQ),
        )
        .unwrap();
    assert_eq!("test IS NOT NULL", statement);
}

/// DDC-3056, GH12254
#[tokio::test]
async fn testSelectConditionStatementWithMultipleValuesContainingNull() {
    let t = set_up().await;
    let sql = |values: PhpArray| {
        t.persister
            .get_select_condition_statement_sql(&t.em, "id", &Value::Array(values), None, None)
            .unwrap()
    };

    assert_eq!("t0.id IS NULL", sql(php_array![Value::Null]));

    assert_eq!(
        "(t0.id IN (?) OR t0.id IS NULL)",
        sql(php_array![Value::Null, 123])
    );

    assert_eq!(
        "(t0.id IN (?) OR t0.id IS NULL)",
        sql(php_array![123, Value::Null])
    );

    assert_eq!(
        "(t0.id IN (?, ?) OR t0.id IS NULL)",
        sql(php_array![123, Value::Null, 234])
    );

    assert_eq!("1=0", sql(PhpArray::new()));
}

#[tokio::test]
async fn testCountCondition() {
    let t = set_up().await;
    let persister = persister(&t.em, NON_ALPHA_COLUMNS_ENTITY);

    // Using a criteria as array
    let criteria = php_array!["value" => "bar"];
    let statement = persister
        .get_count_sql(&t.em, PersisterCriteria::Array(&criteria))
        .unwrap();
    assert_eq!(
        "SELECT COUNT(*) FROM \"not-a-simple-entity\" t0 WHERE t0.\"simple-entity-value\" = ?",
        statement
    );

    // Using a criteria object
    let mut criteria = Criteria::create();
    criteria.r#where(Criteria::expr().eq("value", Value::string("bar")));
    let statement = persister
        .get_count_sql(&t.em, PersisterCriteria::Criteria(&criteria))
        .unwrap();
    assert_eq!(
        "SELECT COUNT(*) FROM \"not-a-simple-entity\" t0 WHERE t0.\"simple-entity-value\" = ?",
        statement
    );
}

#[tokio::test]
async fn testCountEntities() {
    let t = set_up().await;
    assert_eq!(0, t.persister.count(&PhpArray::new()).await.unwrap());
}

#[tokio::test]
async fn testDeleteManyToManyUsesTypeValuesSQL() {
    let t = set_up().await;
    let connection = Arc::new(DeleteMock::default());
    let entity_manager = orm::entity_manager(
        stub_connection::stub_connection_with(connection.clone()),
        None,
    );

    let persister = BasicEntityPersister::new(
        &entity_manager,
        t.em.get_class_metadata(CUSTOM_TYPE_PARENT).unwrap(),
    );

    let friend = custom_type_parent();
    let parent = custom_type_parent();
    add_my_friend(&parent, &friend);

    let uow = entity_manager.get_unit_of_work();
    uow.register_managed(&parent, id(1), PhpArray::new())
        .unwrap();
    uow.register_managed(&friend, id(2), PhpArray::new())
        .unwrap();

    persister.delete(&parent).await.unwrap();

    let delete_calls: Vec<_> = connection
        .calls
        .lock()
        .unwrap()
        .iter()
        .take(2)
        .cloned()
        .collect();
    let integer = || {
        ParameterTypes::from([(
            Key::Int(0),
            WrapperParameterType::Name(PhpString::from("integer")),
        )])
    };
    assert_eq!(
        vec![
            (
                "customtype_parent_friends".to_owned(),
                php_array!["friend_customtypeparent_id" => 1],
                integer(),
            ),
            (
                "customtype_parent_friends".to_owned(),
                php_array!["customtypeparent_id" => 1],
                integer(),
            ),
        ],
        delete_calls
    );
}
