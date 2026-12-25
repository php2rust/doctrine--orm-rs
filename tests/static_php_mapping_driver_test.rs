//! Port of `StaticPHPMappingDriverTest`, and of the `MappingDriverTestCase`
//! tests it inherits (in `common/mapping_driver_test_case.rs`).
//!
//! The `StaticPHPDriver` calls a class's static `loadMetadata()`. Those
//! methods are PHP code, so each one is written below as a Rust fn of the
//! same calls on the metadata, and declared on the class
//! (`common/load_metadata.rs`). A class without its own
//! method inherits its parent's, as PHP's static methods do.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Mapping/StaticPHPMappingDriverTest.php

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]
#![allow(non_snake_case)]
#![allow(
    clippy::unnecessary_wraps,
    clippy::too_many_lines,
    reason = "every loadMetadata() has the signature the driver calls, at upstream's length"
)]

#[path = "common/mapping_driver_test_case.rs"]
mod mapping_driver_test_case;
use std::sync::Arc;

use mapping_driver_test_case::{create_class_metadata, model};
use php2rs_doctrine_persistence::mapping::driver::{
    MappingDriver, StaticPHPDriver, StaticPHPDriverPaths,
};

use crate::{models, naming};

/// Uses the XML driver (`$this->loadDriver() instanceof XmlDriver`).
pub const USES_XML_DRIVER: bool = false;

#[tokio::test]
async fn testMappedSuperclassWithRepository() {
    mapping_driver_test_case::testMappedSuperclassWithRepository().await;
}

/// `loadDriver()`: `new StaticPHPDriver(__DIR__ . DIRECTORY_SEPARATOR . 'php')`.
pub fn load_driver() -> Arc<dyn MappingDriver> {
    models::register();
    let dir = format!("{}/tests/data/Mapping/php", env!("CARGO_MANIFEST_DIR"));
    Arc::new(StaticPHPDriver::new(StaticPHPDriverPaths::Paths(vec![dir])))
}

// MappingDriverTestCase

#[test]
fn testEntityTableNameAndInheritance() {
    mapping_driver_test_case::testEntityTableNameAndInheritance();
}

#[test]
fn testEntityIndexes() {
    mapping_driver_test_case::testEntityIndexes();
}

#[test]
fn testEntityIndexFlagsAndPartialIndexes() {
    mapping_driver_test_case::testEntityIndexFlagsAndPartialIndexes();
}

#[test]
fn testEntityUniqueConstraints() {
    mapping_driver_test_case::testEntityUniqueConstraints();
}

#[test]
fn testEntityOptions() {
    mapping_driver_test_case::testEntityOptions();
}

#[test]
fn testEntitySequence() {
    mapping_driver_test_case::testEntitySequence();
}

#[test]
fn testEntityCustomGenerator() {
    mapping_driver_test_case::testEntityCustomGenerator();
}

#[test]
fn testCustomGeneratorStrategy() {
    mapping_driver_test_case::testCustomGeneratorStrategy();
}

#[test]
fn testFieldMappings() {
    mapping_driver_test_case::testFieldMappings();
}

#[test]
fn testVersionedField() {
    mapping_driver_test_case::testVersionedField();
}

#[test]
fn testFieldMappingsColumnNames() {
    mapping_driver_test_case::testFieldMappingsColumnNames();
}

#[test]
fn testStringFieldMappings() {
    mapping_driver_test_case::testStringFieldMappings();
}

#[test]
fn testFieldTypeFromReflection() {
    mapping_driver_test_case::testFieldTypeFromReflection();
}

#[test]
fn testCustomFieldTypeFromReflection() {
    mapping_driver_test_case::testCustomFieldTypeFromReflection();
}

#[test]
fn testFieldOptions() {
    mapping_driver_test_case::testFieldOptions();
}

#[test]
fn testIdFieldOptions() {
    mapping_driver_test_case::testIdFieldOptions();
}

#[test]
fn testIdentifier() {
    mapping_driver_test_case::testIdentifier();
}

#[test]
fn testBooleanValuesForOptionIsSetCorrectly() {
    mapping_driver_test_case::testBooleanValuesForOptionIsSetCorrectly();
}

#[test]
fn testAssociations() {
    mapping_driver_test_case::testAssociations();
}

#[test]
fn testOwningOneToOneAssociation() {
    mapping_driver_test_case::testOwningOneToOneAssociation();
}

#[test]
fn testInverseOneToManyAssociation() {
    mapping_driver_test_case::testInverseOneToManyAssociation();
}

#[test]
fn testOrderByWithStringValues() {
    mapping_driver_test_case::testOrderByWithStringValues();
}

#[test]
fn testOrderByWithInvalidDirection() {
    mapping_driver_test_case::testOrderByWithInvalidDirection();
}

#[test]
fn testManyToManyAssociationWithCascadeAll() {
    mapping_driver_test_case::testManyToManyAssociationWithCascadeAll();
}

#[test]
fn testLifecycleCallbacks() {
    mapping_driver_test_case::testLifecycleCallbacks();
}

#[test]
fn testLifecycleCallbacksSupportMultipleMethodNames() {
    mapping_driver_test_case::testLifecycleCallbacksSupportMultipleMethodNames();
}

#[test]
fn testJoinColumnUniqueAndNullable() {
    mapping_driver_test_case::testJoinColumnUniqueAndNullable();
}

#[test]
fn testColumnDefinition() {
    mapping_driver_test_case::testColumnDefinition();
}

#[test]
fn testJoinColumnOnDelete() {
    mapping_driver_test_case::testJoinColumnOnDelete();
}

#[test]
fn testDefaultFieldType() {
    mapping_driver_test_case::testDefaultFieldType();
}

#[test]
fn testIdentifierColumnDefinition() {
    mapping_driver_test_case::testIdentifierColumnDefinition();
}

#[test]
fn testNamingStrategy() {
    mapping_driver_test_case::testNamingStrategy();
}

#[test]
fn testDiscriminatorColumnDefinition() {
    mapping_driver_test_case::testDiscriminatorColumnDefinition();
}

#[test]
fn testDiscriminatorColumnEnumTypeDefinition() {
    mapping_driver_test_case::testDiscriminatorColumnEnumTypeDefinition();
}

#[test]
fn testIdentifierRequiredShouldMentionParentClasses() {
    mapping_driver_test_case::testIdentifierRequiredShouldMentionParentClasses();
}

#[test]
fn testInversedByOverrideMapping() {
    mapping_driver_test_case::testInversedByOverrideMapping();
}

#[test]
fn testFetchOverrideMapping() {
    mapping_driver_test_case::testFetchOverrideMapping();
}

#[test]
fn testAssociationOverridesMapping() {
    mapping_driver_test_case::testAssociationOverridesMapping();
}

#[test]
fn testAttributeOverridesMapping() {
    mapping_driver_test_case::testAttributeOverridesMapping();
}

#[test]
fn testEntityListeners() {
    mapping_driver_test_case::testEntityListeners();
}

#[test]
fn testEntityListenersOverride() {
    mapping_driver_test_case::testEntityListenersOverride();
}

#[test]
fn testEntityListenersNamingConvention() {
    mapping_driver_test_case::testEntityListenersNamingConvention();
}

#[test]
fn testSecondLevelCacheMapping() {
    mapping_driver_test_case::testSecondLevelCacheMapping();
}

#[test]
fn testReservedWordInTableColumn() {
    mapping_driver_test_case::testReservedWordInTableColumn();
}

#[test]
fn testInsertableColumn() {
    mapping_driver_test_case::testInsertableColumn();
}

#[test]
fn testUpdatableColumn() {
    mapping_driver_test_case::testUpdatableColumn();
}

#[test]
fn testEnumType() {
    mapping_driver_test_case::testEnumType();
}

#[test]
fn testCustomNamingStrategyIsRespected() {
    mapping_driver_test_case::testCustomNamingStrategyIsRespected();
}

// StaticPHPMappingDriverTest

/// All class with `static::loadMetadata` are entities for php driver
#[test]
fn testinvalidEntityOrMappedSuperClassShouldMentionParentClasses() {
    let class = create_class_metadata(&model("DDC889\\DDC889Class"));
    assert_eq!(model("DDC889\\DDC889Class"), class.get_name());
}
