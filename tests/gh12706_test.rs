//! Ticket/GH12706/GH12706Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite`.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH12706/GH12706Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;

use orm::*;
use php2rs_compatibility_tools::php_array;
use php2rs_compatibility_tools::value::{Object, Value};
use php2rs_doctrine_dbal::ParameterTypes;
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::object::EntityObject;

use crate::orm;

const ADDRESS: &str = "Doctrine\\Tests\\ORM\\Functional\\Ticket\\GH12706\\Address";
const STUDIO: &str = "Doctrine\\Tests\\ORM\\Functional\\Ticket\\GH12706\\Studio";

/// `new Address($city)`.
fn construct(address: &Object, city: &str) {
    let address = address.downcast_ref::<EntityObject>().unwrap();
    address.set("city", s(city));
    address.set("label", Value::Null);
}

/// `(new ReflectionClass(Address::class))->newLazyGhost(...)`.
fn lazy_address() -> Object {
    EntityObject::new_lazy_ghost(ADDRESS, |address| {
        construct(address, "Paris");
        Ok(())
    })
    .unwrap()
}

/// `new Studio($address)`.
fn studio(address: &Object) -> Object {
    let studio = new_object(STUDIO);
    set_obj(&studio, "address", address);
    studio
}

async fn stored_city(em: &Arc<dyn EntityManagerInterface>, studio: &Object) -> Value {
    fetch_one_with(
        &**em,
        "SELECT address_city FROM gh12706_studio WHERE id = ?",
        vec![get(studio, "id")],
    )
    .await
}

#[tokio::test]
async fn testUninitializedLazyEmbeddableIsPersisted() {
    let em = orm::set_up(&[STUDIO]).await;

    let studio = studio(&lazy_address());
    em.persist(&studio).unwrap();
    em.flush().await.unwrap();

    assert_eq!(s("Paris"), stored_city(&em, &studio).await);
}

#[tokio::test]
async fn testRefreshingIntoUninitializedLazyEmbeddableIsNotOverwrittenByItsInitializer() {
    let em = orm::set_up(&[STUDIO]).await;

    let address = new_object(ADDRESS);
    construct(&address, "Paris");
    let studio = studio(&address);
    em.persist(&studio).unwrap();
    em.flush().await.unwrap();

    em.get_connection()
        .update(
            "gh12706_studio",
            &php_array!["address_city" => "Lyon"],
            &php_array!["id" => get(&studio, "id")],
            &ParameterTypes::default(),
        )
        .await
        .unwrap();

    set_obj(&studio, "address", &lazy_address());

    em.refresh(&studio).await.unwrap();
    em.flush().await.unwrap();

    assert_eq!(
        s("Lyon"),
        get(&get_object(&studio, "address").unwrap(), "city")
    );
    assert_eq!(s("Lyon"), stored_city(&em, &studio).await);
}
