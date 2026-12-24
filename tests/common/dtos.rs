//! The DTO classes of the `NEW` operator and of the native queries' object
//! mappings (`Doctrine\Tests\Models\CMS\*DTO*`). Each registers its
//! constructor for the hydrator (`register_new_object_class_with_arguments()`),
//! which binds the positional and named arguments and coerces them to the
//! parameter types as PHP does for a call from
//! `ReflectionClass::newInstanceArgs()` (coercive typing). The classes
//! themselves come from `tests/data/query_models.json`.
//!
//! Upstream: doctrine/orm tests/Tests/Models/CMS/CmsUserDTO.php tests/Tests/Models/CMS/CmsAddressDTO.php
//! Upstream: doctrine/orm tests/Tests/Models/CMS/CmsAddressDTONamedArgs.php tests/Tests/Models/CMS/CmsDumbDTO.php
//! Upstream: doctrine/orm tests/Tests/Models/CMS/CmsUserDTONamedArgs.php tests/Tests/Models/CMS/CmsUserDTOVariadicArg.php
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/NewOperatorTest.php

#![allow(dead_code, reason = "each test binary uses a part of the helpers")]

use std::sync::{Arc, Once};

use php2rs_compatibility_tools::value::object::GenericObject;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::internal::hydration::register_new_object_class_with_arguments;
use php2rs_doctrine_persistence::php_reflection::{
    ClassInfo, MethodInfo, Visibility, register_class,
};

pub const CMS_USER_DTO: &str = "Doctrine\\Tests\\Models\\CMS\\CmsUserDTO";
pub const CMS_ADDRESS_DTO: &str = "Doctrine\\Tests\\Models\\CMS\\CmsAddressDTO";
pub const CMS_ADDRESS_DTO_NAMED_ARGS: &str = "Doctrine\\Tests\\Models\\CMS\\CmsAddressDTONamedArgs";
pub const CMS_DUMB_DTO: &str = "Doctrine\\Tests\\Models\\CMS\\CmsDumbDTO";
pub const CMS_USER_DTO_NAMED_ARGS: &str = "Doctrine\\Tests\\Models\\CMS\\CmsUserDTONamedArgs";
pub const CMS_USER_DTO_VARIADIC_ARG: &str = "Doctrine\\Tests\\Models\\CMS\\CmsUserDTOVariadicArg";
pub const CLASS_WITH_TOO_MUCH_ARGS: &str = "Doctrine\\Tests\\ORM\\Functional\\ClassWithTooMuchArgs";
pub const CLASS_WITH_PRIVATE_CONSTRUCTOR: &str =
    "Doctrine\\Tests\\ORM\\Functional\\ClassWithPrivateConstructor";

// The DTOs

/// A constructor parameter's declared type.
#[derive(Clone, Copy)]
enum Ty {
    /// `string|null`.
    String,
    /// `int|null`.
    Int,
    /// `mixed`.
    Mixed,
    /// `SomeClass|string|null`.
    ClassOrString(&'static str),
    /// `SomeClass|null`.
    Class(&'static str),
}

fn type_name(ty: Ty) -> String {
    match ty {
        Ty::String => "?string".to_owned(),
        Ty::Int => "?int".to_owned(),
        Ty::Mixed => "mixed".to_owned(),
        Ty::ClassOrString(class) => format!("{class}|string|null"),
        Ty::Class(class) => format!("?{class}"),
    }
}

fn instance_of(value: &Value, class: &str) -> bool {
    value
        .as_object()
        .is_some_and(|o| o.class() == class || o.instance_of(class))
}

/// Coercive typing of an argument (`ReflectionClass::newInstanceArgs()`
/// calls the constructor from internal code).
fn coerce(class: &str, n: usize, name: &str, ty: Ty, value: Value) -> Result<Value, Thrown> {
    let type_error = |value: &Value| {
        Thrown::new(
            "TypeError",
            format!(
                "{class}::__construct(): Argument #{n} (${name}) must be of type {}, {} given",
                type_name(ty),
                value.value_name()
            ),
            0,
        )
    };
    let to_string = |value: Value| -> Result<Value, Thrown> {
        match &value {
            Value::Null | Value::String(_) => Ok(value),
            Value::Int(_) | Value::Float(_) | Value::Bool(_) => {
                Ok(Value::String(value.to_php_string().unwrap_or_default()))
            }
            _ => Err(type_error(&value)),
        }
    };
    match ty {
        Ty::Mixed => Ok(value),
        Ty::String => to_string(value),
        Ty::Int => match &value {
            Value::Null | Value::Int(_) => Ok(value),
            Value::Bool(b) => Ok(Value::Int(i64::from(*b))),
            Value::String(text) => text
                .to_string_lossy()
                .trim()
                .parse::<i64>()
                .map(Value::Int)
                .map_err(|_| type_error(&value)),
            _ => Err(type_error(&value)),
        },
        Ty::ClassOrString(expected) => {
            if instance_of(&value, expected) {
                Ok(value)
            } else {
                to_string(value)
            }
        }
        Ty::Class(expected) => {
            if value.is_null() || instance_of(&value, expected) {
                Ok(value)
            } else {
                Err(type_error(&value))
            }
        }
    }
}

/// Binds `newInstanceArgs($args)` to the parameters: the positional
/// arguments first, then the named ones; the rest goes to the variadic
/// parameter when there is one.
fn bind(
    class: &str,
    params: &[(&str, Ty)],
    args: &PhpArray,
    variadic: bool,
) -> Result<(Vec<Value>, PhpArray), Thrown> {
    let mut bound: Vec<Option<Value>> = vec![None; params.len()];
    let mut rest = PhpArray::new();
    let mut position = 0;
    let mut named = false;
    for (key, value) in args.iter() {
        match key {
            Key::Int(_) => {
                if named {
                    return Err(Thrown::new(
                        "Error",
                        "Cannot use positional argument after named argument during unpacking",
                        0,
                    ));
                }
                if position < params.len() {
                    bound[position] = Some(value.clone());
                } else if variadic {
                    rest.push(value.clone()).map_err(|_| {
                        Thrown::new(
                            "Error",
                            "Cannot add element to the array as the next element is already occupied",
                            0,
                        )
                    })?;
                }
                position += 1;
            }
            Key::Str(name) => {
                named = true;
                let name = name.to_string_lossy().into_owned();
                match params.iter().position(|(p, _)| *p == name) {
                    Some(at) => {
                        if bound[at].is_some() {
                            return Err(Thrown::new(
                                "Error",
                                format!("Named parameter ${name} overwrites previous argument"),
                                0,
                            ));
                        }
                        bound[at] = Some(value.clone());
                    }
                    None if variadic => {
                        rest.insert(name.as_str(), value.clone());
                    }
                    None => {
                        return Err(Thrown::new(
                            "Error",
                            format!("Unknown named parameter ${name}"),
                            0,
                        ));
                    }
                }
            }
        }
    }
    let mut values = Vec::with_capacity(params.len());
    for (n, ((name, ty), value)) in params.iter().zip(bound).enumerate() {
        // Every parameter defaults to null.
        values.push(coerce(
            class,
            n + 1,
            name,
            *ty,
            value.unwrap_or(Value::Null),
        )?);
    }
    Ok((values, rest))
}

/// A DTO class whose constructor promotes its parameters.
fn register_dto(class: &'static str, params: &'static [(&'static str, Ty)]) {
    register_new_object_class_with_arguments(
        class,
        Arc::new(move |args| {
            let (values, _) = bind(class, params, args, false)?;
            let mut properties = PhpArray::new();
            for ((name, _), value) in params.iter().zip(values) {
                properties.insert(*name, value);
            }
            Ok(Value::Object(Arc::new(GenericObject::new(
                class, properties,
            ))))
        }),
    );
}

/// Registers the DTO constructors (and declares the test's classes),
/// once per process.
pub fn register_dtos() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        super::models::register_query_models();
        register_dto(
            CMS_USER_DTO,
            &[
                ("name", Ty::String),
                ("email", Ty::String),
                ("address", Ty::ClassOrString(CMS_ADDRESS_DTO)),
                ("phonenumbers", Ty::Int),
            ],
        );
        register_dto(
            CMS_ADDRESS_DTO,
            &[
                ("country", Ty::String),
                ("city", Ty::String),
                ("zip", Ty::String),
                ("address", Ty::String),
                ("other", Ty::Class(CMS_DUMB_DTO)),
            ],
        );
        register_dto(
            CMS_ADDRESS_DTO_NAMED_ARGS,
            &[
                ("country", Ty::String),
                ("city", Ty::String),
                ("zip", Ty::String),
                ("address", Ty::ClassOrString(CMS_ADDRESS_DTO)),
            ],
        );
        register_dto(
            CMS_DUMB_DTO,
            &[
                ("val1", Ty::Mixed),
                ("val2", Ty::Mixed),
                ("val3", Ty::Mixed),
                ("val4", Ty::Mixed),
                ("val5", Ty::Mixed),
            ],
        );
        register_dto(
            CMS_USER_DTO_NAMED_ARGS,
            &[
                ("name", Ty::String),
                ("email", Ty::String),
                ("address", Ty::String),
                ("phonenumbers", Ty::Int),
                ("addressDto", Ty::Class(CMS_ADDRESS_DTO)),
                ("addressDtoNamedArgs", Ty::Class(CMS_ADDRESS_DTO_NAMED_ARGS)),
                ("dumb", Ty::Class(CMS_DUMB_DTO)),
                ("addressEntity", Ty::Class(super::orm::CMS_ADDRESS)),
            ],
        );
        // `__construct(...$args)`.
        register_new_object_class_with_arguments(
            CMS_USER_DTO_VARIADIC_ARG,
            Arc::new(|args| {
                let (_, args) = bind(CMS_USER_DTO_VARIADIC_ARG, &[], args, true)?;
                let arg = |name: &str| args.get(&Key::from(name)).cloned().unwrap_or_default();
                let mut properties = PhpArray::new();
                properties.insert("name", arg("name"));
                properties.insert("email", arg("email"));
                properties.insert("address", arg("address"));
                properties.insert("phonenumbers", arg("phonenumbers"));
                properties.insert("otherProperties", Value::Array(args.clone()));
                Ok(Value::Object(Arc::new(GenericObject::new(
                    CMS_USER_DTO_VARIADIC_ARG,
                    properties,
                ))))
            }),
        );
        // The classes the test file declares.
        register_class(
            ClassInfo::class(CLASS_WITH_TOO_MUCH_ARGS)
                .method(MethodInfo::new("__construct").required_parameters(2)),
        );
        register_class(
            ClassInfo::class(CLASS_WITH_PRIVATE_CONSTRUCTOR).method(
                MethodInfo::new("__construct")
                    .required_parameters(1)
                    .visibility(Visibility::Private),
            ),
        );
    });
}
