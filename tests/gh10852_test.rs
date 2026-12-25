//! Ticket/GH10852Test.php, on `SQLite` (its own models).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH10852Test.php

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
use php2rs_doctrine_orm::abstract_query::HYDRATE_OBJECT;
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::query::context::Hint;
use php2rs_doctrine_orm::query::dql_query::{HINT_REFRESH, HINT_REFRESH_ENTITY};
use ticket::class;

use crate::{orm, ticket};

fn clubs() -> Value {
    ticket::case(&class("GH10852Suit"), "Clubs")
}

async fn set_up() -> Arc<dyn EntityManagerInterface> {
    let em = ticket::set_up(&["GH10852Card", "GH10852Hand"]).await;

    let card = ticket::new("GH10852Card");
    set(&card, "suit", clubs());
    set(&card, "label", "clubs");
    em.persist(&card).unwrap();
    let hand = ticket::new("GH10852Hand");
    set(&hand, "id", 1);
    set_obj(&hand, "card", &card);
    em.persist(&hand).unwrap();
    em.flush().await.unwrap();
    em.clear().unwrap();
    em
}

fn assert_flat_identifier(em: &Arc<dyn EntityManagerInterface>, card: &Object) {
    let identifier = em.get_unit_of_work().get_entity_identifier(card).unwrap();
    assert_eq!(php_array! { "suit" => "C" }, identifier);
}

#[tokio::test]
async fn testRehydratingAManagedEntityKeepsItsEnumIdentifierFlattened() {
    let em = set_up().await;
    let card = ticket::find(&*em, "GH10852Card", clubs()).await.unwrap();

    assert_flat_identifier(&em, &card);

    rehydrate(&em, &card).await;

    assert_flat_identifier(&em, &card);
}

#[tokio::test]
async fn testRehydratedEntityWithEnumIdentifierCanBeBoundAsQueryParameter() {
    let em = set_up().await;
    let card = ticket::find(&*em, "GH10852Card", clubs()).await.unwrap();

    rehydrate(&em, &card).await;

    assert_eq!(1, hands_holding(&em, &card).await.len());
}

#[tokio::test]
async fn testInitializingALazyReferenceKeepsItsEnumIdentifierFlattened() {
    let em = set_up().await;
    let hand = ticket::find(&*em, "GH10852Hand", Value::Int(1))
        .await
        .unwrap();
    let card = get_object(&hand, "card").unwrap();

    assert_flat_identifier(&em, &card);

    // Reading anything but the identifier initializes the reference, which re-hydrates
    // the entity through the very same refresh hints.
    assert_eq!(s("clubs"), get(&card, "label"));

    assert_flat_identifier(&em, &card);
    assert_eq!(1, hands_holding(&em, &card).await.len());
}

/// Reloads an instance the `UnitOfWork` already manages, the way the ORM does
/// it internally when it initializes a lazy reference.
async fn rehydrate(em: &Arc<dyn EntityManagerInterface>, card: &Object) {
    let query = em.create_query(&format!("SELECT c FROM {} c", class("GH10852Card")));
    query.set_hint(HINT_REFRESH, Hint::Value(Value::Bool(true)));
    query.set_hint(
        HINT_REFRESH_ENTITY,
        Hint::Value(Value::Object(card.clone())),
    );
    query.get_single_result(None).await.unwrap();
}

async fn hands_holding(em: &Arc<dyn EntityManagerInterface>, card: &Object) -> Vec<Value> {
    let query = em.create_query(&format!(
        "SELECT h FROM {} h WHERE h.card = :card",
        class("GH10852Hand")
    ));
    query.set_parameter("card", Value::Object(card.clone()), None);
    list(&query.get_result(HYDRATE_OBJECT).await.unwrap())
}
