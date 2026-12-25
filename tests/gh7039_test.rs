//! Ticket/GH7039Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite`. The data provider's rows run in one test, labelled.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH7039Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use company::{COMPANY_MODELS, company_employee, company_manager};
use orm::*;
use php2rs_compatibility_tools::value::Value;
use php2rs_doctrine_orm::tools::pagination::Paginator;

use crate::{company, orm};

const PERSON: &str = "Doctrine\\Tests\\Models\\Company\\CompanyPerson";
const MANAGER: &str = "Doctrine\\Tests\\Models\\Company\\CompanyManager";
const USER: &str = "Doctrine\\Tests\\Models\\Pagination\\User";
const USER1: &str = "Doctrine\\Tests\\Models\\Pagination\\User1";

#[tokio::test]
async fn testCountWithInstanceOfParameter() {
    for (data_set, root_class, sub_class, use_output_walkers) in [
        ("JOINED, output walkers", PERSON, MANAGER, true),
        ("JOINED, tree walkers", PERSON, MANAGER, false),
        ("SINGLE_TABLE, output walkers", USER, USER1, true),
        ("SINGLE_TABLE, tree walkers", USER, USER1, false),
    ] {
        // setUp()
        company::register_listeners();
        let mut classes = COMPANY_MODELS.to_vec();
        classes.extend([USER, USER1]);
        let em = orm::set_up(&classes).await;

        let user = new_object(USER1);
        set(&user, "name", s("foo"));
        set(&user, "email", s("foo@example.com"));

        em.persist(&company_employee("emp", 1000, "IT")).unwrap();
        em.persist(&company_manager("mgr", 2000, "IT", "boss"))
            .unwrap();
        em.persist(&user).unwrap();
        em.flush().await.unwrap();
        em.clear().unwrap();

        let query = em.create_query(&format!(
            "SELECT e FROM {root_class} e WHERE e INSTANCE OF :type"
        ));
        let metadata = em.get_class_metadata(sub_class).unwrap();
        query.set_parameter("type", Value::Object(metadata), None);

        let mut paginator = Paginator::new(query, true);
        paginator.set_use_output_walkers(Some(use_output_walkers));

        assert_eq!(
            1,
            paginator.get_iterator().await.unwrap().len(),
            "{data_set}"
        );
        assert_eq!(1, paginator.count().await.unwrap(), "{data_set}");
    }
}
