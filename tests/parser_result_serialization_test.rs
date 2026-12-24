//! Port of `ParserResultSerializationTest`, on `SQLite` with the `company`
//! model set.
//!
//! `provideToSerializedAndBack`'s native serialization is
//! [`ParserResult::serialize`] and [`ParserResult::unserialize`]. Its
//! `symfony/var-exporter` case, and `testSymfony44ProvidedData`, run
//! exported PHP code with `eval()`, which Rust cannot do.
//! `serialized_bytes_match_php` compares the bytes with PHP 8.4.27's
//! (`oracle/recorders/orm_parser_result.php`).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/ParserResultSerializationTest.php

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]
#![allow(non_snake_case)]

use company::COMPANY_MODELS;
use dql::ExpectDeprecation;
use php2rs_compatibility_tools::value::{Key, Value, php_array, vectors};
use php2rs_doctrine_orm::query::context::{HINT_CUSTOM_OUTPUT_WALKER, Hint};
use php2rs_doctrine_orm::query::exec::{
    ExecutorKind, PreparedExecutorFinalizer, SingleSelectSqlFinalizer, SqlExecutor, SqlStatements,
};
use php2rs_doctrine_orm::query::sql_walker::DefaultSqlWalker;
use php2rs_doctrine_orm::query::{Parser, ParserResult, Query};

use crate::{company, dql, orm};

const DQL: &str =
    "SELECT u FROM Doctrine\\Tests\\Models\\Company\\CompanyEmployee u WHERE u.name = :name";

fn parse_query(query: &Query) -> ParserResult {
    let shared = Parser::new(query).unwrap().parse().unwrap();
    let result = shared.borrow();
    result.clone()
}

fn assert_unserialized(unserialized: &ParserResult) {
    assert_eq!(
        &php_array!["name" => Value::Array(php_array![0 => 0])],
        unserialized.get_parameter_mappings()
    );
}

fn assert_serialized_and_back(query: &Query) {
    let parser_result = parse_query(query);
    let unserialized = ParserResult::unserialize(parser_result.serialize().unwrap().as_bytes())
        .unwrap()
        .unwrap();

    assert_unserialized(&unserialized);
    let executor = unserialized.prepare_sql_executor(query).unwrap();
    // More than upstream checks: the result set mapping and the executor
    // are the ones before.
    assert_eq!(parser_result.prepare_sql_executor(query).unwrap(), executor);
    assert_eq!(
        format!("{:?}", parser_result.get_result_set_mapping()),
        format!("{:?}", unserialized.get_result_set_mapping())
    );
}

#[tokio::test]
async fn testSerializeParserResultForQueryWithSqlWalker() {
    let em = orm::set_up(&COMPANY_MODELS).await;
    let query = em.create_query(DQL);

    // Use the (legacy) SqlWalker which directly puts an SqlExecutor instance into the parser result
    query.set_hint(
        HINT_CUSTOM_OUTPUT_WALKER,
        Hint::OutputWalker(DefaultSqlWalker::CLASS),
    );

    assert_serialized_and_back(&query);
}

#[tokio::test]
async fn testSerializeParserResultForQueryWithSqlOutputWalker() {
    let em = orm::set_up(&COMPANY_MODELS).await;
    let query = em.create_query(DQL);

    assert_serialized_and_back(&query);
}

/// `ParserResults/single_select_2_17_0.txt`, recorded with the others.
#[test]
fn testUnserializeSingleSelectResult() {
    let serialized = recorded("2.17.0");
    let unserialized = ParserResult::unserialize(&serialized).unwrap().unwrap();

    assert_unserialized(&unserialized);

    let _deprecation = ExpectDeprecation::new("https://github.com/doctrine/orm/pull/11188");
    let executor = unserialized.get_sql_executor().unwrap();
    assert_eq!(&ExecutorKind::SingleSelect, executor.kind());
    assert!(matches!(
        executor.get_sql_statements(),
        SqlStatements::One(_)
    ));
}

fn prepared(kind: ExecutorKind, statements: SqlStatements) -> ParserResult {
    let mut result = ParserResult::new();
    result.set_sql_finalizer(Box::new(PreparedExecutorFinalizer::new(SqlExecutor::new(
        kind, statements,
    ))));
    result
}

fn one(sql: &str) -> SqlStatements {
    SqlStatements::One(sql.to_owned())
}

fn many(sql: [&str; 2]) -> SqlStatements {
    SqlStatements::Many(sql.map(str::to_owned).to_vec())
}

/// The bytes that PHP recorded under `name`.
fn recorded(name: &str) -> Vec<u8> {
    let data: serde_json::Value =
        serde_json::from_str(include_str!("data/parser_result.json")).unwrap();
    vectors::base64(data[name].as_str().unwrap()).unwrap()
}

/// The recorder's results.
fn results() -> Vec<(&'static str, ParserResult)> {
    let mut single = ParserResult::new();
    single.set_sql_finalizer(Box::new(SingleSelectSqlFinalizer::new("SELECT é".into())));
    let rsm = single.get_result_set_mapping_mut();
    rsm.add_entity_result("App\\User", "u", Some("user"));
    rsm.mark_partial_entity_result("u");
    rsm.add_field_result("u", "id_0", "id", Some("App\\Person"));
    rsm.add_joined_entity_result("App\\Address", "a", "u", "address", false);
    rsm.add_meta_result("u", "address_id_1", "address_id", true, Some("integer"));
    rsm.set_discriminator_column("u", "discr_2");
    rsm.add_index_by("u", "id");
    rsm.add_scalar_result("sclr_3", 1, "integer");
    rsm.add_scalar_result("sclr_4", "total", "string");
    rsm.add_scalar_result("5", Key::Str("7".into()), "string");
    rsm.add_enum_result("sclr_4", "App\\Suit");
    rsm.add_metadata_parameter_mapping("p", "discriminatorValue");
    single.add_parameter_mapping(Key::from("name"), 0);
    single.add_parameter_mapping(Key::from("name"), 2);
    single.add_parameter_mapping(Key::Int(1), 1);

    let mut legacy = ParserResult::new();
    legacy.set_sql_executor(SqlExecutor::new(
        ExecutorKind::SingleSelect,
        one("SELECT 1"),
    ));

    let (create, remove, insert) = ("CREATE", "DROP", "INSERT");
    vec![
        ("empty", ParserResult::new()),
        ("single select", single),
        (
            "finalized select",
            prepared(ExecutorKind::FinalizedSelect, one("SELECT 1")),
        ),
        (
            "single table",
            prepared(ExecutorKind::SingleTableDeleteUpdate, one("DELETE")),
        ),
        (
            "multi table delete",
            prepared(
                ExecutorKind::MultiTableDelete {
                    create_temp_table_sql: create.to_owned(),
                    drop_temp_table_sql: remove.to_owned(),
                    insert_sql: insert.to_owned(),
                },
                many(["D1", "D2"]),
            ),
        ),
        (
            "multi table update",
            prepared(
                ExecutorKind::MultiTableUpdate {
                    create_temp_table_sql: create.to_owned(),
                    drop_temp_table_sql: remove.to_owned(),
                    insert_sql: insert.to_owned(),
                    sql_parameters: vec![vec!["a".to_owned(), "1".to_owned()], Vec::new()],
                    num_parameters_in_update_clause: 2,
                },
                many(["U1", "U2"]),
            ),
        ),
        ("legacy executor", legacy),
    ]
}

#[test]
fn serialized_bytes_match_php() {
    for (name, result) in results() {
        let php = recorded(name);
        let rust = result.serialize().unwrap();
        assert_eq!(
            String::from_utf8_lossy(&php),
            String::from_utf8_lossy(rust.as_bytes()),
            "{name}"
        );
        let back = ParserResult::unserialize(&php).unwrap().unwrap();
        assert_eq!(rust, back.serialize().unwrap(), "{name}");
    }
}

#[test]
fn unserialize_refuses_other_data() {
    assert!(ParserResult::unserialize(b"").unwrap().is_none());
    assert!(ParserResult::unserialize(b"i:1;").unwrap().is_none());
    assert!(
        ParserResult::unserialize(b"O:8:\"stdClass\":0:{}")
            .unwrap()
            .is_none()
    );
    let error = ParserResult::unserialize(
        b"O:31:\"Doctrine\\ORM\\Query\\ParserResult\":1:{s:44:\"\0Doctrine\\ORM\\Query\\ParserResult\0sqlExecutor\";i:1;}",
    )
    .unwrap_err();
    assert_eq!("TypeError", error.class);
}
