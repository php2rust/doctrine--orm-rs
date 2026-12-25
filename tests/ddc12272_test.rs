//! Ticket/DDC12272Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61.
//! The two tests for a DBAL without `getUnquotedIdentifierFolding()` are
//! skipped upstream with this DBAL.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/DDC12272Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use php2rs_doctrine_dbal::schema::name::UnquotedIdentifierFolding;
use php2rs_doctrine_orm::mapping::{DefaultQuoteStrategy, QuoteStrategy};
use platform::TestPlatform;

use crate::platform;

fn lower_folding_platform(class: &str) -> TestPlatform {
    TestPlatform::new(class)
        .max_identifier_length(30)
        .unquoted_identifier_folding(UnquotedIdentifierFolding::Lower)
}

#[test]
fn testColumnAliasUsesPlatformIdentifierFolding() {
    let platform = lower_folding_platform("Doctrine\\DBAL\\Platforms\\OraclePlatform");

    assert_eq!(
        "country_0",
        DefaultQuoteStrategy::new().get_column_alias("country", 0, &platform, None)
    );
}

#[test]
fn testColumnAliasUsesIdentifierFoldingForEveryPlatform() {
    let platform = lower_folding_platform("Doctrine\\DBAL\\Platforms\\SQLitePlatform");

    assert_eq!(
        "country_0",
        DefaultQuoteStrategy::new().get_column_alias("COUNTRY", 0, &platform, None)
    );
}
