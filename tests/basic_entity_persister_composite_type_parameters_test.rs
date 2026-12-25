//! Port of tests/Tests/ORM/Persisters/BasicEntityPersisterCompositeTypeParametersTest.php.
//! `getTestEntityManager()` (`EntityManagerMock`) is an entity manager on
//! an in-memory `SQLite` database; the persister takes it with each call.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Persisters/BasicEntityPersisterCompositeTypeParametersTest.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;

use orm::{new_object, s, set, set_obj};
use php2rs_compatibility_tools::value::{Object, Value, php_array};
use php2rs_doctrine_collections::Criteria;
use php2rs_doctrine_dbal::{ArrayParameterType, WrapperParameterType};
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::persisters::BasicEntityPersister;

use crate::{orm, ticket};

const COUNTRY: &str = "Doctrine\\Tests\\Models\\GeoNames\\Country";
const ADMIN1: &str = "Doctrine\\Tests\\Models\\GeoNames\\Admin1";
const ADMIN1_ALTERNATE_NAME: &str = "Doctrine\\Tests\\Models\\GeoNames\\Admin1AlternateName";

const SUIT: &str = "Doctrine\\Tests\\Models\\Enums\\Suit";

struct Test {
    persister: BasicEntityPersister,
    entity_manager: Arc<dyn EntityManagerInterface>,
}

fn set_up() -> Test {
    let entity_manager = orm::entity_manager(orm::connection(), None);

    entity_manager.get_class_metadata(COUNTRY).unwrap();
    entity_manager.get_class_metadata(ADMIN1).unwrap();
    entity_manager
        .get_class_metadata(ADMIN1_ALTERNATE_NAME)
        .unwrap();

    let persister = BasicEntityPersister::new(
        &entity_manager,
        entity_manager
            .get_class_metadata(ADMIN1_ALTERNATE_NAME)
            .unwrap(),
    );
    Test {
        persister,
        entity_manager,
    }
}

/// `new Country('IT', 'Italy')` and `new Admin1(10, 'Rome', $country)`.
fn admin1() -> Object {
    admin1_of(10, "Rome", "IT", "Italy")
}

fn admin1_of(id: i64, name: &str, country_id: &str, country_name: &str) -> Object {
    let country = new_object(COUNTRY);
    set(&country, "id", s(country_id));
    set(&country, "name", s(country_name));
    let admin1 = new_object(ADMIN1);
    set(&admin1, "id", Value::Int(id));
    set(&admin1, "name", s(name));
    set_obj(&admin1, "country", &country);
    admin1
}

fn expected_types() -> Vec<WrapperParameterType> {
    vec![
        WrapperParameterType::Name("integer".into()),
        WrapperParameterType::Name("string".into()),
    ]
}

#[test]
fn testExpandParametersWillExpandCompositeEntityKeys() {
    let t = set_up();
    let admin1 = admin1();

    let (values, types) = t
        .persister
        .expand_parameters(
            &*t.entity_manager,
            &php_array!["admin1" => Value::Object(admin1)],
        )
        .unwrap();

    assert_eq!(types, expected_types());
    assert_eq!(values, vec![Value::Int(10), s("IT")]);
}

#[test]
fn testExpandCriteriaParametersWillExpandCompositeEntityKeys() {
    let t = set_up();
    let admin1 = admin1();

    // `Criteria::ASC` is not defined (doctrine/collections 3).
    let mut criteria = Criteria::create();
    criteria
        .and_where(Criteria::expr().eq("admin1", Value::Object(admin1)))
        .unwrap();

    let (values, types) = t
        .persister
        .expand_criteria_parameters(&*t.entity_manager, &criteria)
        .unwrap();

    assert_eq!(types, expected_types());
    assert_eq!(values, vec![Value::Int(10), s("IT")]);
}

fn suit(case: &str) -> Value {
    ticket::case(SUIT, case)
}

/// `'string'` and `'integer'` types.
fn types_of(names: &[&str]) -> Vec<WrapperParameterType> {
    names
        .iter()
        .map(|name| WrapperParameterType::Name((*name).into()))
        .collect()
}

#[test]
fn testExpandParametersPreservesCompositeIdentifierAndCriteriaOrder() {
    let t = set_up();
    let rome = Value::Object(admin1());
    let paris = Value::Object(admin1_of(20, "Paris", "FR", "France"));

    let (values, types) = t
        .persister
        .expand_parameters(
            &*t.entity_manager,
            &php_array![
                "name" => php_array![
                    "first" => "Rome",
                    7 => Value::Null,
                    "nested" => php_array!["enum" => suit("Hearts"), "city" => "Paris"],
                    "last" => "Rome",
                ],
                "admin1" => php_array![
                    9 => rome.clone(),
                    "skip" => Value::Null,
                    2 => paris,
                    "duplicate" => rome,
                ],
                "id" => "suffix",
            ],
        )
        .unwrap();

    assert_eq!(
        values,
        vec![
            s("Rome"),
            Value::Array(php_array![s("H"), s("Paris")]),
            s("Rome"),
            Value::Int(10),
            s("IT"),
            Value::Int(20),
            s("FR"),
            Value::Int(10),
            s("IT"),
            s("suffix"),
        ]
    );
    let mut expected = types_of(&[
        "string", "string", "string", "integer", "string", "integer", "string", "integer",
        "string", "string",
    ]);
    expected[1] = WrapperParameterType::Array(ArrayParameterType::String);
    assert_eq!(types, expected);
}

#[test]
fn testExpandCriteriaParametersPreservesValueAndTypeOrder() {
    let t = set_up();
    let rome = Value::Object(admin1());
    let paris = Value::Object(admin1_of(20, "Paris", "FR", "France"));

    let expr = Criteria::expr();
    let mut criteria = Criteria::create();
    criteria.r#where(expr.r#in(
        "name",
        php_array!["first" => suit("Hearts"), 9 => Value::Null, "duplicate" => suit("Hearts")],
    ));
    for expression in [
        expr.not_in(
            "admin1",
            php_array![7 => rome.clone(), "null" => Value::Null, 2 => paris, "duplicate" => rome],
        ),
        expr.eq("id", suit("Spades")),
        expr.eq("name", Value::Null),
        expr.neq("id", Value::Null),
    ] {
        criteria.and_where(expression).unwrap();
    }

    let (values, types) = t
        .persister
        .expand_criteria_parameters(&*t.entity_manager, &criteria)
        .unwrap();

    assert_eq!(
        values,
        vec![
            s("H"),
            s("H"),
            Value::Int(10),
            s("IT"),
            Value::Int(20),
            s("FR"),
            Value::Int(10),
            s("IT"),
            s("S"),
        ]
    );
    assert_eq!(
        types,
        types_of(&[
            "string", "string", "integer", "string", "integer", "string", "integer", "string",
            "string",
        ])
    );
}
