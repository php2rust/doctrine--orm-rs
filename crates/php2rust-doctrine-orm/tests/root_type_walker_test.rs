//! RootTypeWalkerTest.php at doctrine/orm 00c2fd70da291cca1ec75f4dae5344fe3df588fa,
//! on the test entity manager (`tests/common/dql.rs`, `SQLite`), with
//! `Doctrine\Tests\DbalTypes\Rot13Type` registered as `rot13`. The
//! provider's rows run in one test, labelled.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Tools/Pagination/RootTypeWalkerTest.php tests/Tests/DbalTypes/Rot13Type.php

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]
#![allow(non_snake_case)]

use crate::dql;
use crate::rot13;

use php2rust_doctrine_orm::query::context::{HINT_CUSTOM_OUTPUT_WALKER, Hint};
use php2rust_doctrine_orm::tools::pagination::RootTypeWalker;

use dql::TestEntityManager;

fn set_up() -> TestEntityManager {
    let entity_manager = TestEntityManager::new();
    rot13::register_rot13_type();
    entity_manager
}

fn example_queries() -> Vec<(&'static str, &'static str, &'static str)> {
    vec![
        (
            "Entity with #Id column of special type",
            r"SELECT e.id4 FROM Doctrine\Tests\Models\ValueConversionType\AuxiliaryEntity e",
            "rot13",
        ),
        (
            "Entity where #Id is a to-one relation with special type identifier",
            r"SELECT e FROM Doctrine\Tests\Models\ValueConversionType\OwningManyToOneIdForeignKeyEntity e",
            "rot13",
        ),
        (
            "Simple integer ID in a query with a JOIN",
            r"SELECT u, g FROM Doctrine\Tests\ORM\Tools\Pagination\User u JOIN u.groups g",
            "integer",
        ),
    ]
}

#[test]
fn testResolveTypeMapping() {
    let entity_manager = set_up();
    for (label, dql_query, expected_type) in example_queries() {
        let query = entity_manager.create_query(dql_query);
        query.hint(
            HINT_CUSTOM_OUTPUT_WALKER,
            Hint::OutputWalker(RootTypeWalker::CLASS),
        );

        assert_eq!(expected_type, query.get_single_sql().unwrap(), "{label}");
    }
}
