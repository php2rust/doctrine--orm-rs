//! Upstream: doctrine/orm tests/Tests/ORM/Hydration/AbstractHydratorTest.php
//!
//! `buildEnumForTesting()` is [`build_enum`]. `DummyHydrator` is an
//! `AbstractHydrator` implementation; the stubbed result is an empty
//! `SQLite` result of the test entity manager's connection. In
//! `testToIterableIfYieldAndBreakBeforeFinishAlwaysCleansUp` the `break`
//! of the `foreach` is the drop of the iterable.

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use extended_hydrator::{LEGACY_OVERRIDE, expect_deprecation};
use php2rs_compatibility_tools::php_array;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};
use php2rs_doctrine_dbal::{Connection, Result as DbalResult};
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::internal::hydration::{
    AbstractHydrator, HydrationContext, RowIds, RowMethod, RowState, build_enum, hydrate_all_in,
    hydrate_all_with, to_iterable_with,
};
use php2rs_doctrine_orm::query::ResultSetMapping;
use php2rs_doctrine_orm::query::context::HYDRATE_OBJECT;
use php2rs_doctrine_orm::utility::to_text;
use php2rs_doctrine_orm::{deprecations, events};
use php2rs_doctrine_persistence::php_reflection;

use crate::{extended_hydrator, models, orm, php_test};

const ACCESS_LEVEL: &str = "Doctrine\\Tests\\Models\\Enums\\AccessLevel";
const USER_STATUS: &str = "Doctrine\\Tests\\Models\\Enums\\UserStatus";

/// `$enum::Case`.
fn case(enum_type: &str, name: &str) -> Value {
    models::register();
    let class = php_reflection::class_info(enum_type).expect("the enum is declared");
    let case = class
        .cases()
        .iter()
        .find(|case| {
            case.property(b"name")
                .is_some_and(|n| n == Value::string(name))
        })
        .cloned()
        .expect("the case is declared");
    Value::Object(case)
}

fn list(values: Vec<Value>) -> Value {
    Value::Array(PhpArray::list(values))
}

#[test]
fn testEnumCastsIntegerBackedEnumValues() {
    models::register();
    let access_level = build_enum(&Value::string("2"), ACCESS_LEVEL).unwrap();
    let user_status = build_enum(&Value::string("active"), USER_STATUS).unwrap();

    assert!(case(ACCESS_LEVEL, "User").identical(&access_level));
    assert!(case(USER_STATUS, "Active").identical(&user_status));
}

#[test]
fn testEnumCastsIntegerBackedEnumArrayValues() {
    models::register();
    let access_levels = build_enum(
        &list(vec![Value::string("1"), Value::string("2")]),
        ACCESS_LEVEL,
    )
    .unwrap();
    let user_status = build_enum(
        &list(vec![Value::string("active"), Value::string("inactive")]),
        USER_STATUS,
    )
    .unwrap();

    assert!(
        list(vec![
            case(ACCESS_LEVEL, "Admin"),
            case(ACCESS_LEVEL, "User")
        ])
        .identical(&access_levels)
    );
    assert!(
        list(vec![
            case(USER_STATUS, "Active"),
            case(USER_STATUS, "Inactive")
        ])
        .identical(&user_status)
    );
}

/// `DummyHydrator`.
#[derive(Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent flags of the test double's state"
)]
struct DummyHydrator {
    throw_exception: bool,
    has_listener: bool,
}

impl AbstractHydrator for DummyHydrator {
    fn class(&self) -> &'static str {
        "Doctrine\\Tests\\ORM\\Hydration\\DummyHydrator"
    }

    fn hydrate_all_data(
        &mut self,
        _context: &mut HydrationContext<'_, '_>,
    ) -> Result<Value, Thrown> {
        if self.throw_exception {
            return Err(Thrown::new("LogicException", "", 0));
        }

        Ok(Value::Array(PhpArray::new()))
    }

    fn prepare(&mut self, context: &mut HydrationContext<'_, '_>) -> Result<(), Thrown> {
        self.has_listener = context
            .em
            .get_event_manager()
            .has_listeners(events::ON_CLEAR);
        Ok(())
    }
}

/// `setUp()`: the entity manager and its `onClear` listeners.
fn set_up() -> Arc<dyn EntityManagerInterface> {
    orm::entity_manager(orm::connection(), None)
}

fn has_on_clear_listeners(em: &dyn EntityManagerInterface) -> bool {
    em.get_event_manager().has_listeners(events::ON_CLEAR)
}

/// The result stub, whose `fetchAssociative()` gives `false`.
const NO_ROWS: &str = "SELECT 1 WHERE 0";

/// Verify that the number of added events to the event listener from the
/// abstract hydrator class is equal to the number of removed events
/// (DDC-3146, #1515).
#[tokio::test]
async fn testOnClearEventListenerIsDetachedOnCleanup() {
    let em = set_up();
    let mut hydrator = DummyHydrator::default();
    let rsm = ResultSetMapping::new();
    let connection = em.get_connection().clone();
    let mut result = connection
        .execute_query(
            NO_ROWS,
            &PhpArray::new(),
            &php2rs_doctrine_dbal::ParameterTypes::new(),
        )
        .await
        .unwrap();

    let iterator = to_iterable_with(&mut hydrator, &em, &mut result, &rsm, PhpArray::new());
    let values: Vec<_> = iterator.collect();
    assert_eq!(values.len(), 0);
    assert!(hydrator.has_listener);
    assert!(!has_on_clear_listeners(&*em));
}

/// #6623.
#[tokio::test]
async fn testHydrateAllRegistersAndClearsAllAttachedListeners() {
    let em = set_up();
    let mut hydrator = DummyHydrator::default();
    let rsm = ResultSetMapping::new();
    let connection = em.get_connection().clone();
    let mut result = connection
        .execute_query(
            NO_ROWS,
            &PhpArray::new(),
            &php2rs_doctrine_dbal::ParameterTypes::new(),
        )
        .await
        .unwrap();

    hydrate_all_with(&mut hydrator, &em, &mut result, &rsm, PhpArray::new()).unwrap();
    assert!(hydrator.has_listener);
    assert!(!has_on_clear_listeners(&*em));
}

/// #8482.
#[tokio::test]
async fn testHydrateAllClearsAllAttachedListenersEvenOnError() {
    let em = set_up();
    let mut hydrator = DummyHydrator {
        throw_exception: true,
        ..DummyHydrator::default()
    };
    let rsm = ResultSetMapping::new();
    let connection = em.get_connection().clone();
    let mut result = connection
        .execute_query(
            NO_ROWS,
            &PhpArray::new(),
            &php2rs_doctrine_dbal::ParameterTypes::new(),
        )
        .await
        .unwrap();

    let e = hydrate_all_with(&mut hydrator, &em, &mut result, &rsm, PhpArray::new()).unwrap_err();

    assert!(hydrator.has_listener);
    assert!(!has_on_clear_listeners(&*em));
    assert_eq!("LogicException", e.class);
}

const SIMPLE_ENTITY: &str = "Doctrine\\Tests\\Models\\Hydration\\SimpleEntity";

fn on_clear_listener_count(em: &dyn EntityManagerInterface) -> usize {
    em.get_event_manager().get_listeners(events::ON_CLEAR).len()
}

#[tokio::test]
async fn testToIterableIfYieldAndBreakBeforeFinishAlwaysCleansUp() {
    models::register();
    let em = orm::set_up(&[SIMPLE_ENTITY]).await;

    let entity1 = orm::new_object(SIMPLE_ENTITY);
    em.persist(&entity1).unwrap();
    let entity2 = orm::new_object(SIMPLE_ENTITY);
    em.persist(&entity2).unwrap();

    em.flush().await.unwrap();
    em.clear().unwrap();

    let q = em.create_query(&format!("SELECT e.id FROM {SIMPLE_ENTITY} e"));

    // select two entities, but do no iterate
    let _ = q.to_iterable(None, HYDRATE_OBJECT).await.unwrap();
    assert_eq!(0, on_clear_listener_count(&*em));

    // select two entities, but abort after first record
    let mut iterable = q.to_iterable(None, HYDRATE_OBJECT).await.unwrap();
    if let Some(result) = iterable.next().await {
        result.unwrap();
        assert_eq!(1, on_clear_listener_count(&*em));
    }
    drop(iterable);

    assert_eq!(0, on_clear_listener_count(&*em));
}

/// `RowStateHydrator`.
struct RowStateHydrator;

/// `RowStateHydrator::state()` after row `$v`: `$rowIdTemplate`,
/// `$gatheredRowId` and `$gatheredNonemptyComponents` are set.
fn row_state(v: i64) -> RowState {
    let alias = || "a".to_owned();
    RowState {
        hydration_result: PhpArray::new(),
        row_id_template: HashMap::from([(alias(), String::new())]),
        gathered: RowIds {
            id: HashMap::from([(alias(), format!("|{v}"))]),
            nonempty_components: HashSet::from([alias()]),
        },
    }
}

impl AbstractHydrator for RowStateHydrator {
    fn class(&self) -> &'static str {
        "Doctrine\\Tests\\ORM\\Hydration\\RowStateHydrator"
    }

    fn prepare(&mut self, context: &mut HydrationContext<'_, '_>) -> Result<(), Thrown> {
        context.state.row_id_template = HashMap::from([("a".to_owned(), String::new())]);
        Ok(())
    }

    fn hydrate_all_data(
        &mut self,
        context: &mut HydrationContext<'_, '_>,
    ) -> Result<Value, Thrown> {
        self.hydrate_all_rows(context)?;

        Ok(Value::Array(context.take_result()))
    }

    fn hydrate_row(
        &mut self,
        context: &mut HydrationContext<'_, '_>,
        row: &PhpArray,
    ) -> Result<(), Thrown> {
        let v = row.get(&Key::from("v")).unwrap();
        if *v == Value::string("fail") {
            return Err(Thrown::new("LogicException", "", 0));
        }

        let state = &mut context.state;
        let id = format!("{}|{}", state.row_id_template["a"], to_text(v));
        state.gathered = RowIds {
            id: HashMap::from([("a".to_owned(), id)]),
            nonempty_components: HashSet::from(["a".to_owned()]),
        };
        state.hydration_result.push(v.clone()).unwrap();
        Ok(())
    }
}

/// `LegacyRowHydrator`: a custom hydrator written against the deprecated
/// by-reference API.
struct LegacyRowHydrator;

impl AbstractHydrator for LegacyRowHydrator {
    fn class(&self) -> &'static str {
        "Doctrine\\Tests\\ORM\\Hydration\\LegacyRowHydrator"
    }

    fn overrides(&self) -> &[RowMethod] {
        &[RowMethod::HydrateRowData, RowMethod::GatherScalarRowData]
    }

    fn hydrate_all_data(
        &mut self,
        context: &mut HydrationContext<'_, '_>,
    ) -> Result<Value, Thrown> {
        let mut result = PhpArray::new();

        while let Some(row) = context.statement().fetch_associative().unwrap() {
            self.hydrate_row_data(context, &row, &mut result)?;
        }

        Ok(Value::Array(result))
    }

    fn hydrate_row_data(
        &mut self,
        _context: &mut HydrationContext<'_, '_>,
        row: &PhpArray,
        result: &mut PhpArray,
    ) -> Result<(), Thrown> {
        // gatherScalarRowData() gives its argument.
        let Some(Value::Int(v)) = row.get(&Key::from("v")) else {
            panic!("not a row of the test: {row:?}");
        };
        result.push(Value::Int(v * 10)).unwrap();
        Ok(())
    }
}

/// `createRowsResult($rows)`.
fn create_rows_result(connection: &Connection, values: Vec<Value>) -> DbalResult<'_> {
    let rows = values.into_iter().map(|v| php_array! { "v" => v });
    php_test::create_wrapper_result_from_array(
        &Value::Array(PhpArray::list(rows.map(Value::Array))),
        connection,
    )
}

#[test]
fn testHydrateAllReturnsRowResultsAndResetsState() {
    let em = set_up();
    let connection = em.get_connection().clone();
    let mut result = create_rows_result(&connection, vec![Value::Int(1), Value::Int(2)]);
    let rsm = ResultSetMapping::new();
    let mut context = HydrationContext::new(&em, &mut result, &rsm, PhpArray::new());

    let result = hydrate_all_in(&mut RowStateHydrator, &mut context).unwrap();

    assert_eq!(list(vec![Value::Int(1), Value::Int(2)]), result);
    assert_eq!(RowState::default(), context.state);
}

#[test]
fn testToIterableYieldsEachRowResultAndResetsState() {
    let em = set_up();
    let connection = em.get_connection().clone();
    let mut result = create_rows_result(&connection, vec![Value::Int(1), Value::Int(2)]);
    let rsm = ResultSetMapping::new();
    let mut hydrator = RowStateHydrator;
    let mut iterable = to_iterable_with(&mut hydrator, &em, &mut result, &rsm, PhpArray::new());

    for v in [1, 2] {
        assert_eq!(Value::Int(v), iterable.next().unwrap().unwrap());
        assert_eq!(row_state(v), *iterable.state());
    }

    assert!(iterable.next().is_none());
    assert_eq!(RowState::default(), *iterable.state());
}

#[test]
fn testHydrateAllResetsStateEvenOnError() {
    let em = set_up();
    let connection = em.get_connection().clone();
    let mut result = create_rows_result(&connection, vec![Value::Int(1), Value::string("fail")]);
    let rsm = ResultSetMapping::new();
    let mut context = HydrationContext::new(&em, &mut result, &rsm, PhpArray::new());

    let e = hydrate_all_in(&mut RowStateHydrator, &mut context).unwrap_err();

    assert_eq!("LogicException", e.class);
    assert_eq!(RowState::default(), context.state);
}

#[tokio::test]
async fn testLegacyHydrateRowDataOverrideIsUsedByHydrateAll() {
    let em = set_up();
    let connection = em.get_connection().clone();
    let mut result = create_rows_result(&connection, vec![Value::Int(1), Value::Int(2)]);
    let rsm = ResultSetMapping::new();

    let result = expect_deprecation(LEGACY_OVERRIDE, async || {
        hydrate_all_with(
            &mut LegacyRowHydrator,
            &em,
            &mut result,
            &rsm,
            PhpArray::new(),
        )
    })
    .await
    .unwrap();

    assert_eq!(list(vec![Value::Int(10), Value::Int(20)]), result);
}

#[tokio::test]
async fn testLegacyHydrateRowDataOverrideIsUsedByToIterable() {
    let em = set_up();
    let connection = em.get_connection().clone();
    let mut result = create_rows_result(&connection, vec![Value::Int(1), Value::Int(2)]);
    let rsm = ResultSetMapping::new();
    let mut hydrator = LegacyRowHydrator;

    let values: Result<Vec<_>, _> = expect_deprecation(LEGACY_OVERRIDE, async || {
        to_iterable_with(&mut hydrator, &em, &mut result, &rsm, PhpArray::new()).collect()
    })
    .await;

    assert_eq!([Value::Int(10), Value::Int(20)], values.unwrap()[..]);
}

#[test]
fn testNewApiDoesNotTriggerDeprecation() {
    let em = set_up();
    let connection = em.get_connection().clone();
    let mut result = create_rows_result(&connection, vec![Value::Int(1), Value::Int(2)]);
    let rsm = ResultSetMapping::new();
    deprecations::enable_tracking_deprecations();
    let before = deprecations::count(LEGACY_OVERRIDE);

    let result = hydrate_all_with(
        &mut RowStateHydrator,
        &em,
        &mut result,
        &rsm,
        PhpArray::new(),
    )
    .unwrap();

    assert_eq!(list(vec![Value::Int(1), Value::Int(2)]), result);
    assert_eq!(before, deprecations::count(LEGACY_OVERRIDE));
}
