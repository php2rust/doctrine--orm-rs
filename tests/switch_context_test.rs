//! Functional/Ticket/SwitchContextWithFilter/SwitchContextTest.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite` (`tests/common/orm.rs`). The models' constructors and
//! `getPrimaryInsurances()`/`getSecondaryInsurances()` are their methods
//! (D2); the filter loads the lazy collection through `run_now`.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/SwitchContextWithFilter/SwitchContextTest.php
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/SwitchContextWithFilter/AbstractTestCase.php
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/SwitchContextWithFilter/Entity/Insurance.php
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/SwitchContextWithFilter/Entity/Patient.php
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/SwitchContextWithFilter/Entity/PatientInsurance.php
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/SwitchContextWithFilter/Entity/Practice.php
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/SwitchContextWithFilter/Entity/PrimaryPatInsurance.php
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/SwitchContextWithFilter/Entity/SecondaryPatInsurance.php
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/SwitchContextWithFilter/SQLFilter/PracticeContextSQLFilter.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;

use orm::*;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::collection_object::{self as coll, ArrayCollectionObject};
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::mapping::ClassMetadataInfo;
use php2rs_doctrine_orm::object::{
    construct as construct_object, method, register_method, void_method,
};
use php2rs_doctrine_orm::query::{FilterConstraint, SqlFilter, register_filter_class};
use php2rs_doctrine_orm::run_now::run_now;

use crate::model_methods::{assign, prop};
use crate::orm;

const NS: &str = "Doctrine\\Tests\\ORM\\Functional\\Ticket\\SwitchContextWithFilter\\Entity\\";
const PRACTICE_CONTEXT_SQL_FILTER: &str = "Doctrine\\Tests\\ORM\\Functional\\Ticket\\SwitchContextWithFilter\\SQLFilter\\PracticeContextSQLFilter";

fn class(short: &str) -> String {
    format!("{NS}{short}")
}

/// `PracticeContextSQLFilter extends SQLFilter`.
struct PracticeContextSqlFilter;

impl FilterConstraint for PracticeContextSqlFilter {
    fn add_filter_constraint(
        &self,
        filter: &SqlFilter,
        target_entity: &ClassMetadataInfo,
        target_table_alias: &str,
    ) -> Result<String, Thrown> {
        // `getParameter()` returns the quoted value, never `null`.
        if !filter.has_parameter("practiceId") {
            return Ok(String::new());
        }

        if target_entity.name == class("Insurance") {
            return Ok(format!(
                "{target_table_alias}.{} = {}",
                target_entity
                    .association_mappings
                    .get("practice")
                    .unwrap()
                    .join_columns[0]
                    .name,
                filter.get_parameter("practiceId")?
            ));
        }

        Ok(String::new())
    }
}

async fn set_up() -> (Arc<dyn EntityManagerInterface>, Arc<SqlFilter>) {
    register_filter_class(
        PRACTICE_CONTEXT_SQL_FILTER,
        Arc::new(|em| {
            SqlFilter::new(
                em,
                PRACTICE_CONTEXT_SQL_FILTER,
                Box::new(PracticeContextSqlFilter),
            )
        }),
    );
    let em = orm::set_up(&[
        &class("Practice"),
        &class("Patient"),
        &class("PatientInsurance"),
        &class("PrimaryPatInsurance"),
        &class("SecondaryPatInsurance"),
        &class("Insurance"),
    ])
    .await;
    em.get_configuration()
        .add_filter(PRACTICE_CONTEXT_SQL_FILTER, PRACTICE_CONTEXT_SQL_FILTER);
    let sql_filter = em
        .get_filters()
        .enable(PRACTICE_CONTEXT_SQL_FILTER)
        .unwrap();
    (em, sql_filter)
}

/// The models' methods (D2).
fn register_methods() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        // Practice::__construct(string $name)
        register_method(
            &class("Practice"),
            "__construct",
            void_method(|this, call| assign(this, "name", call.argument(0))),
        );
        // Insurance::__construct(Practice $practice, string $name)
        register_method(
            &class("Insurance"),
            "__construct",
            void_method(|this, call| {
                assign(this, "practice", call.argument(0))?;
                assign(this, "name", call.argument(1))
            }),
        );
        // PatientInsurance::__construct(Patient $patient, Insurance $insurance)
        register_method(
            &class("PatientInsurance"),
            "__construct",
            void_method(|this, call| {
                assign(this, "patient", call.argument(0))?;
                assign(this, "insurance", call.argument(1))
            }),
        );
        // Patient::__construct(string $name)
        register_method(
            &class("Patient"),
            "__construct",
            void_method(|this, call| {
                assign(this, "name", call.argument(0))?;
                assign(
                    this,
                    "insurances",
                    ArrayCollectionObject::value(PhpArray::new()),
                )
            }),
        );
        // return $this->insurances->filter(static fn (PatientInsurance
        // $insurances) => $insurances instanceof $class);
        for (name, short) in [
            ("getPrimaryInsurances", "PrimaryPatInsurance"),
            ("getSecondaryInsurances", "SecondaryPatInsurance"),
        ] {
            let filtered = class(short);
            register_method(
                &class("Patient"),
                name,
                method(move |this, _| {
                    let mut matching = PhpArray::new();
                    let insurances = prop(this, "insurances")?;
                    for (key, value) in run_now(coll::to_array(&insurances))?.iter() {
                        if matches!(value, Value::Object(o) if o.instance_of(&filtered)) {
                            matching.insert(key.clone(), value.clone());
                        }
                    }
                    Ok(ArrayCollectionObject::value(matching))
                }),
            );
        }
        // $this->insurances[] = new $class($this, $insurance);
        for (name, short) in [
            ("addPrimaryInsurance", "PrimaryPatInsurance"),
            ("addSecondaryInsurance", "SecondaryPatInsurance"),
        ] {
            let insurance_class = class(short);
            register_method(
                &class("Patient"),
                name,
                void_method(move |this, call| {
                    let insurance = construct_object(
                        &insurance_class,
                        &[Value::Object(this.clone()), call.argument(0)],
                    )?;
                    coll::add(&prop(this, "insurances")?, Value::Object(insurance))
                }),
            );
        }
    });
}

/// `new Practice($name)`.
fn practice(name: &str) -> Object {
    register_methods();
    construct(&class("Practice"), &[s(name)])
}

/// `new Insurance($practice, $name)`.
fn insurance(practice: &Object, name: &str) -> Object {
    construct(
        &class("Insurance"),
        &[Value::Object(practice.clone()), s(name)],
    )
}

/// `new Patient($name)`.
fn patient(name: &str) -> Object {
    register_methods();
    construct(&class("Patient"), &[s(name)])
}

/// `$patient->addPrimaryInsurance($insurance)` (or the secondary one).
fn add_insurance(patient: &Object, class_name: &str, insurance: &Object) {
    let method = if class_name == "PrimaryPatInsurance" {
        "addPrimaryInsurance"
    } else {
        "addSecondaryInsurance"
    };
    call(patient, method, &[Value::Object(insurance.clone())]);
}

/// `$patient->getPrimaryInsurances()->first()` (or the secondary ones).
async fn first_insurance(patient: &Object, class_name: &str) -> Object {
    let method = if class_name == "PrimaryPatInsurance" {
        "getPrimaryInsurances"
    } else {
        "getSecondaryInsurances"
    };
    obj(&coll::first(&call(patient, method, &[])).await.unwrap())
}

async fn insurance_name(patient: &Object, class_name: &str) -> Value {
    let insurance = get_object(&first_insurance(patient, class_name).await, "insurance").unwrap();
    get(&insurance, "name")
}

async fn fixture_generate(em: &Arc<dyn EntityManagerInterface>) -> (Object, Object) {
    let practice_a = practice("Practice A");
    let practice_b = practice("Practice B");
    let insurance_aetna = insurance(&practice_a, "Aetna in Practice A");
    let insurance_b_humana = insurance(&practice_b, "Humana in Practice B");
    let insurance_b_custom = insurance(&practice_b, "Custom in Practice B");

    let patient_egor = patient("Egor");
    add_insurance(&patient_egor, "PrimaryPatInsurance", &insurance_aetna);
    add_insurance(&patient_egor, "PrimaryPatInsurance", &insurance_b_humana);

    let patient_gena = patient("Gena");
    add_insurance(&patient_gena, "PrimaryPatInsurance", &insurance_b_humana);
    add_insurance(&patient_gena, "SecondaryPatInsurance", &insurance_b_custom);

    for entity in [
        &practice_a,
        &practice_b,
        &insurance_aetna,
        &insurance_b_humana,
        &insurance_b_custom,
        &patient_egor,
        &patient_gena,
    ] {
        em.persist(entity).unwrap();
    }
    em.flush().await.unwrap();
    em.clear().unwrap();

    (
        em.get_reference(&class("Patient"), get(&patient_egor, "id"))
            .await
            .unwrap()
            .unwrap(),
        em.get_reference(&class("Patient"), get(&patient_gena, "id"))
            .await
            .unwrap()
            .unwrap(),
    )
}

/// `clearCachedData(...$entities)`.
async fn clear_cached_data(em: &dyn EntityManagerInterface, entities: &[&Object]) {
    for entity in entities {
        em.refresh(entity).await.unwrap();
    }
}

async fn find_practice(em: &Arc<dyn EntityManagerInterface>, name: &str) -> Object {
    let mut criteria = PhpArray::new();
    criteria.insert("name", s(name));
    em.get_repository(&class("Practice"))
        .unwrap()
        .find_one_by(&criteria, None)
        .await
        .unwrap()
        .expect("a practice")
}

#[tokio::test]
async fn testSwitchContext() {
    let (em, sql_filter) = set_up().await;
    let (patient_egor, patent_gena) = fixture_generate(&em).await;

    let practice_a = find_practice(&em, "Practice A").await;
    let practice_b = find_practice(&em, "Practice B").await;

    // switchPracticeContext($practiceA, ...)
    sql_filter
        .set_parameter("practiceId", get(&practice_a, "id"), None)
        .unwrap();
    clear_cached_data(&*em, &[&patent_gena, &patient_egor]).await;
    assert_eq!(
        1,
        coll::count(&get(&patient_egor, "insurances"))
            .await
            .unwrap()
    );
    first_insurance(&patient_egor, "PrimaryPatInsurance").await;
    assert_loose_eq(
        &s("Aetna in Practice A"),
        &insurance_name(&patient_egor, "PrimaryPatInsurance").await,
    );
    assert_eq!(
        0,
        coll::count(&get(&patent_gena, "insurances")).await.unwrap()
    );
    sql_filter
        .set_parameter("practiceId", Value::Null, None)
        .unwrap();

    // switchPracticeContext($practiceB, ...)
    sql_filter
        .set_parameter("practiceId", get(&practice_b, "id"), None)
        .unwrap();
    clear_cached_data(&*em, &[&patent_gena, &patient_egor]).await;
    assert_eq!(
        1,
        coll::count(&get(&patient_egor, "insurances"))
            .await
            .unwrap()
    );
    first_insurance(&patient_egor, "PrimaryPatInsurance").await;
    assert_loose_eq(
        &s("Humana in Practice B"),
        &insurance_name(&patient_egor, "PrimaryPatInsurance").await,
    );
    assert_eq!(
        2,
        coll::count(&get(&patent_gena, "insurances")).await.unwrap()
    );
    first_insurance(&patent_gena, "PrimaryPatInsurance").await;
    first_insurance(&patent_gena, "SecondaryPatInsurance").await;
    assert_loose_eq(
        &s("Humana in Practice B"),
        &insurance_name(&patent_gena, "PrimaryPatInsurance").await,
    );
    assert_loose_eq(
        &s("Custom in Practice B"),
        &insurance_name(&patent_gena, "SecondaryPatInsurance").await,
    );
    sql_filter
        .set_parameter("practiceId", Value::Null, None)
        .unwrap();
}
