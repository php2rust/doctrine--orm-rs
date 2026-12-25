//! Ticket/GH11386/GH11386Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite` (its own models). `clone $cart->getCustomer()` is
//! `object::clone_object()` (PHP 8.4 initializes a lazy object before
//! cloning it).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH11386/GH11386Test.php
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH11386/GH11386EntityCart.php
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH11386/GH11386EntityCustomer.php
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH11386/GH11386EnumType.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use orm::*;
use php2rs_compatibility_tools::value::Value;

use crate::{orm, ticket};

const GH11386_ENTITY_CART: &str =
    "Doctrine\\Tests\\ORM\\Functional\\Ticket\\GH11386\\GH11386EntityCart";
const GH11386_ENTITY_CUSTOMER: &str =
    "Doctrine\\Tests\\ORM\\Functional\\Ticket\\GH11386\\GH11386EntityCustomer";
const GH11386_ENUM_TYPE: &str =
    "Doctrine\\Tests\\ORM\\Functional\\Ticket\\GH11386\\GH11386EnumType";

#[tokio::test]
async fn testInitializeClonedProxy() {
    let em = orm::set_up(&[GH11386_ENTITY_CART, GH11386_ENTITY_CUSTOMER]).await;
    let cart = new_object(GH11386_ENTITY_CART);
    set(&cart, "amount", Value::Int(1000));
    let customer = new_object(GH11386_ENTITY_CUSTOMER);
    set(&customer, "name", s("John Doe"));
    set(&customer, "type", ticket::case(GH11386_ENUM_TYPE, "MALE"));
    // $customer->setCart($cart)
    set_obj(&cart, "customer", &customer);
    set_obj(&customer, "cart", &cart);

    em.persist(&cart).unwrap();
    em.flush().await.unwrap();
    em.clear().unwrap();

    let cart = em
        .find(GH11386_ENTITY_CART, Value::Int(1))
        .await
        .unwrap()
        .expect("a cart");
    // $customer = clone $cart->getCustomer();
    let customer =
        php2rs_doctrine_orm::object::clone_object(&get_object(&cart, "customer").unwrap()).unwrap();

    assert_loose_eq(&s("John Doe"), &get(&customer, "name"));
}
