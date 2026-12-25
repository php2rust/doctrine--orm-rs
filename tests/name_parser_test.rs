//! Upstream: doctrine/orm tests/Tests/ORM/Internal/Name/NameParserTest.php

#![allow(
    clippy::unwrap_used,
    reason = "test helpers; a panic is a test failure"
)]
#![allow(non_snake_case)]

use php2rs_doctrine_dbal::schema::name::Identifier;
use php2rs_doctrine_orm::internal::name_parser;

#[test]
fn testUnqualified() {
    let name = name_parser::parse_unqualified_name("\"a\"\"b\"").unwrap();

    assert!(name.get_identifier().is_quoted());
    assert_eq!("a\"b", name.get_identifier().get_value());
}

#[test]
fn testBacktick() {
    let name = name_parser::parse_unqualified_name("`a-b`").unwrap();

    assert!(name.get_identifier().is_quoted());
    assert_eq!("a-b", name.get_identifier().get_value());
}

#[test]
fn testSquareBrackets() {
    let name = name_parser::parse_optionally_qualified_name("[s].[a]]b]").unwrap();

    assert_eq!(Some("s"), name.get_qualifier().map(Identifier::get_value));
    assert!(name.get_unqualified_name().is_quoted());
    assert_eq!("a]b", name.get_unqualified_name().get_value());
}

#[test]
fn testOptionallyQualified() {
    let name = name_parser::parse_optionally_qualified_name("s.\"t\"").unwrap();

    assert_eq!(Some("s"), name.get_qualifier().map(Identifier::get_value));
    assert!(name.get_unqualified_name().is_quoted());
    assert_eq!("t", name.get_unqualified_name().get_value());
}

/// `invalidProvider()`.
#[test]
fn testInvalid() {
    for input in [
        "", "a.", ".a", "a..b", "a.b.c", "\"\"", "\"a", "`a", "``", "[a", "[]", "\"a\"b", "a b",
    ] {
        let error = name_parser::parse_optionally_qualified_name(input).unwrap_err();
        assert_eq!("InvalidArgumentException", error.class, "{input}");
    }
}
