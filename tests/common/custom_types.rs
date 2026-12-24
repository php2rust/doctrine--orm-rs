//! The custom DBAL types of the tests (`Doctrine\Tests\DbalTypes`) and
//! the `CustomTypeParent` model's constructor and methods.
//!
//! Upstream: doctrine/orm tests/Tests/DbalTypes/UpperCaseStringType.php tests/Tests/DbalTypes/NegativeToPositiveType.php
//! Upstream: doctrine/orm tests/Tests/DbalTypes/CustomIdObject.php tests/Tests/DbalTypes/CustomIdObjectType.php
//! Upstream: doctrine/orm tests/Tests/Models/CustomType/CustomTypeParent.php

#![allow(dead_code, reason = "each test binary uses a part of the helpers")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Object, PhpArray, PhpObject, PhpString, Value};
use php2rs_doctrine_dbal::platforms::AbstractPlatform;
use php2rs_doctrine_dbal::types::{ConversionError, Type};
use php2rs_doctrine_orm::collection_object::{self as coll, ArrayCollectionObject};

use super::orm::{get, new_object, set};
use super::type_registry::register;

pub const CUSTOM_TYPE_CHILD: &str = "Doctrine\\Tests\\Models\\CustomType\\CustomTypeChild";
pub const CUSTOM_TYPE_PARENT: &str = "Doctrine\\Tests\\Models\\CustomType\\CustomTypeParent";

/// `Doctrine\Tests\DbalTypes\UpperCaseStringType extends StringType`.
#[derive(Debug)]
pub struct UpperCaseStringType;

impl Type for UpperCaseStringType {
    fn class(&self) -> &'static str {
        "Doctrine\\Tests\\DbalTypes\\UpperCaseStringType"
    }

    fn get_sql_declaration(
        &self,
        column: &PhpArray,
        platform: &dyn AbstractPlatform,
    ) -> Result<PhpString, php2rs_doctrine_dbal::Exception> {
        platform.get_string_type_declaration_sql(column)
    }

    fn convert_to_database_value(
        &self,
        value: &Value,
        _platform: &dyn AbstractPlatform,
    ) -> Result<Value, ConversionError> {
        Ok(value.clone())
    }

    fn convert_to_php_value(
        &self,
        value: &Value,
        _platform: &dyn AbstractPlatform,
    ) -> Result<Value, ConversionError> {
        Ok(value.clone())
    }

    fn convert_to_database_value_sql(
        &self,
        sql_expr: &[u8],
        _platform: &dyn AbstractPlatform,
    ) -> PhpString {
        let mut out = b"UPPER(".to_vec();
        out.extend_from_slice(sql_expr);
        out.push(b')');
        PhpString::from(out)
    }

    fn convert_to_php_value_sql(
        &self,
        sql_expr: &[u8],
        _platform: &dyn AbstractPlatform,
    ) -> PhpString {
        let mut out = b"LOWER(".to_vec();
        out.extend_from_slice(sql_expr);
        out.push(b')');
        PhpString::from(out)
    }
}

/// `Doctrine\Tests\DbalTypes\NegativeToPositiveType extends Type`.
#[derive(Debug)]
pub struct NegativeToPositiveType;

impl Type for NegativeToPositiveType {
    fn class(&self) -> &'static str {
        "Doctrine\\Tests\\DbalTypes\\NegativeToPositiveType"
    }

    fn get_sql_declaration(
        &self,
        column: &PhpArray,
        platform: &dyn AbstractPlatform,
    ) -> Result<PhpString, php2rs_doctrine_dbal::Exception> {
        platform.get_integer_type_declaration_sql(column)
    }

    fn convert_to_database_value_sql(
        &self,
        sql_expr: &[u8],
        _platform: &dyn AbstractPlatform,
    ) -> PhpString {
        let mut sql = b"ABS(".to_vec();
        sql.extend_from_slice(sql_expr);
        sql.push(b')');
        PhpString::from(sql)
    }

    fn convert_to_php_value_sql(
        &self,
        sql_expr: &[u8],
        _platform: &dyn AbstractPlatform,
    ) -> PhpString {
        let mut sql = b"-(".to_vec();
        sql.extend_from_slice(sql_expr);
        sql.push(b')');
        PhpString::from(sql)
    }
}

/// `Doctrine\Tests\DbalTypes\CustomIdObject implements Stringable`:
/// `__construct(public string $id)`, and `__toString()` gives the `id`.
#[derive(Debug)]
pub struct CustomIdObject {
    id: PhpString,
}

/// `new CustomIdObject($id)`.
pub fn custom_id_object(id: impl Into<PhpString>) -> Object {
    Arc::new(CustomIdObject { id: id.into() })
}

impl PhpObject for CustomIdObject {
    fn class(&self) -> &'static str {
        "Doctrine\\Tests\\DbalTypes\\CustomIdObject"
    }

    fn properties(&self) -> PhpArray {
        let mut properties = PhpArray::new();
        properties.insert("id", Value::String(self.id.clone()));
        properties
    }

    fn to_php_string(&self) -> Option<PhpString> {
        Some(self.id.clone())
    }

    fn is_stringable(&self) -> bool {
        true
    }

    fn instance_of(&self, class: &str) -> bool {
        class.eq_ignore_ascii_case(self.class()) || class.eq_ignore_ascii_case("Stringable")
    }
}

/// `Doctrine\Tests\DbalTypes\CustomIdObjectType extends Type`, registered
/// as `CustomIdObject`.
#[derive(Debug)]
pub struct CustomIdObjectType;

impl CustomIdObjectType {
    pub const NAME: &'static str = "CustomIdObject";
}

impl Type for CustomIdObjectType {
    fn class(&self) -> &'static str {
        "Doctrine\\Tests\\DbalTypes\\CustomIdObjectType"
    }

    /// `$value->id`.
    fn convert_to_database_value(
        &self,
        value: &Value,
        _platform: &dyn AbstractPlatform,
    ) -> Result<Value, ConversionError> {
        let Value::Object(object) = value else {
            return Ok(value.clone());
        };
        Ok(object.property(b"id").unwrap_or(Value::Null))
    }

    /// `new CustomIdObject($value)`.
    fn convert_to_php_value(
        &self,
        value: &Value,
        _platform: &dyn AbstractPlatform,
    ) -> Result<Value, ConversionError> {
        Ok(Value::Object(custom_id_object(
            value.to_php_string().unwrap_or_default(),
        )))
    }

    fn get_sql_declaration(
        &self,
        column: &PhpArray,
        platform: &dyn AbstractPlatform,
    ) -> Result<PhpString, php2rs_doctrine_dbal::Exception> {
        platform.get_string_type_declaration_sql(column)
    }
}

/// `addType()`/`overrideType()` of `upper_case_string`.
pub fn register_upper_case_string_type() {
    register("upper_case_string", Arc::new(UpperCaseStringType));
}

/// `addType()`/`overrideType()` of `negative_to_positive`.
pub fn register_negative_to_positive_type() {
    register("negative_to_positive", Arc::new(NegativeToPositiveType));
}

/// `addType()`/`overrideType()` of `CustomIdObject`.
pub fn register_custom_id_object_type() {
    register(CustomIdObjectType::NAME, Arc::new(CustomIdObjectType));
}

/// `addType()`/`overrideType()` of `negative_to_positive` and
/// `upper_case_string`, as the tests' `setUp()` does.
pub fn register_types() {
    register_upper_case_string_type();
    register_negative_to_positive_type();
}

/// `new CustomTypeParent()`.
pub fn custom_type_parent() -> Object {
    let parent = new_object(CUSTOM_TYPE_PARENT);
    set(
        &parent,
        "friendsWithMe",
        ArrayCollectionObject::value(PhpArray::new()),
    );
    set(
        &parent,
        "myFriends",
        ArrayCollectionObject::value(PhpArray::new()),
    );
    parent
}

/// `$parent->addMyFriend($friend)`.
pub fn add_my_friend(parent: &Object, friend: &Object) {
    coll::add(&get(parent, "myFriends"), Value::Object(friend.clone())).unwrap();
    coll::add(&get(friend, "friendsWithMe"), Value::Object(parent.clone())).unwrap();
}
