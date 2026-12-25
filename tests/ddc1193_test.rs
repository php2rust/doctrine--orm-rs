//! Ticket/DDC1193Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite` (its own models).
//! A lazy proxy's `isUninitializedObject()` is the entity manager's.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/DDC1193Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use orm::*;
use php2rs_compatibility_tools::value::Value;

use crate::orm;

const COMPANY: &str = "Doctrine\\Tests\\ORM\\Functional\\Ticket\\DDC1193Company";
const PERSON: &str = "Doctrine\\Tests\\ORM\\Functional\\Ticket\\DDC1193Person";
const ACCOUNT: &str = "Doctrine\\Tests\\ORM\\Functional\\Ticket\\DDC1193Account";

#[tokio::test]
async fn testIssue() {
    let em = orm::set_up(&[COMPANY, PERSON, ACCOUNT]).await;

    let company = new_object(COMPANY);
    let person = new_object(PERSON);
    let account = new_object(ACCOUNT);

    set_obj(&person, "account", &account);
    set_obj(&company, "member", &person);

    em.persist(&company).unwrap();

    em.flush().await.unwrap();

    let company_id = get(&company, "id");

    em.clear().unwrap();

    let company = em.find(COMPANY, company_id).await.unwrap().unwrap();

    let uow = em.get_unit_of_work();
    assert!(
        uow.is_in_identity_map(&company).unwrap(),
        "Company is in identity map."
    );
    let member = get_object(&company, "member").unwrap();
    assert!(
        em.is_uninitialized_object(&Value::Object(member.clone())),
        "Pre-Condition"
    );
    assert!(
        uow.is_in_identity_map(&member).unwrap(),
        "Member is in identity map."
    );

    em.remove(&company).await.unwrap();
    em.flush().await.unwrap();

    assert_eq!(
        0,
        em.get_repository(ACCOUNT)
            .unwrap()
            .find_all()
            .await
            .unwrap()
            .len()
    );
}
