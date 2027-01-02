//! The methods of the expression objects by their PHP names, for code that
//! holds an expression as a `php_value` object (`getDQLPart('join')` in an
//! application's own repository, for example). Scalars become strings, as
//! for a caller without `strict_types`.
//!
//! Upstream: none

use php2rs_compatibility_tools::value::args::{Parameter, bind};
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value};

use super::base::Base;
use super::order_by::{Order, OrderBy};
use super::php;
use crate::query::SortDirection;

/// A method: its PHP name and its body.
pub(crate) type Method<T> = (&'static str, fn(&T, &[Value]) -> Result<Value, Thrown>);

/// `$object->$name(...$arguments)` in a table of methods (PHP matches the
/// names without case).
pub(crate) fn call<T: super::DqlExpression>(
    object: &T,
    methods: &[Method<T>],
    name: &str,
    arguments: &[Value],
) -> Option<Result<Value, Thrown>> {
    if name.eq_ignore_ascii_case("__toString") {
        return Some(object.try_to_string().map(Value::String));
    }
    methods
        .iter()
        .find(|(method, _)| method.eq_ignore_ascii_case(name))
        .map(|(_, body)| body(object, arguments))
}

/// `Base`'s `add()`, `addMultiple()` and `count()`, and `getParts()` for a
/// class that has it. `this` is the object that the fluent methods return.
pub(crate) fn call_base(
    base: &Base,
    get_parts: bool,
    this: impl FnOnce() -> Value,
    name: &str,
    arguments: &[Value],
) -> Option<Result<Value, Thrown>> {
    const BASE: &str = "Doctrine\\ORM\\Query\\Expr\\Base";
    Some(match name.to_ascii_lowercase().as_str() {
        "add" => first(
            &format!("{BASE}::add"),
            &[Parameter::required("arg")],
            arguments,
        )
        .and_then(|arg| base.add(arg))
        .map(|()| this()),
        "addmultiple" => first(
            &format!("{BASE}::addMultiple"),
            &[Parameter::optional("args", Value::Array(PhpArray::new()))],
            arguments,
        )
        .and_then(|args| match args {
            // A scalar is a string for `array|string|object`.
            Value::Int(_) | Value::Float(_) | Value::Bool(_) => {
                base.add_multiple(&Value::String(php::to_string(&args)?))
            }
            args => base.add_multiple(&args),
        })
        .map(|()| this()),
        "count" => Ok(count(base.count())),
        "getparts" if get_parts => Ok(Value::Array(PhpArray::list(base.parts()))),
        "__tostring" => base.try_to_string().map(Value::String),
        _ => return None,
    })
}

/// The value of a method's first parameter.
fn first(function: &str, parameters: &[Parameter], arguments: &[Value]) -> Result<Value, Thrown> {
    let bound = bind(
        function,
        parameters,
        &PhpArray::list(arguments.iter().cloned()),
    )?;
    Ok(bound.into_iter().next().unwrap_or_default())
}

/// A count as a PHP int.
pub(crate) fn count(count: usize) -> Value {
    Value::Int(i64::try_from(count).unwrap_or(i64::MAX))
}

/// `OrderBy::add($sort, $order)`.
pub(crate) fn order_by_add(order_by: &OrderBy, arguments: &[Value]) -> Result<Value, Thrown> {
    const ADD: &str = "Doctrine\\ORM\\Query\\Expr\\OrderBy::add";
    let parameters = [
        Parameter::required("sort"),
        Parameter::optional("order", Value::Null),
    ];
    let sort = first(ADD, &parameters, arguments)?;
    let sort = text(&sort).ok_or_else(|| type_error(ADD, 1, "sort", "string", &sort))?;
    let order =
        match arguments.get(1) {
            None => None,
            Some(Value::Null) => Some(Order::Null),
            Some(value) => Some(match direction(value) {
                Some(direction) => Order::Direction(direction),
                None => Order::Name(text(value).ok_or_else(|| {
                    type_error(ADD, 2, "order", "SortDirection|string|null", value)
                })?),
            }),
        };
    order_by.add(&sort, order);
    Ok(Value::Null)
}

/// A `string` parameter's value; `None` where PHP refuses it.
fn text(value: &Value) -> Option<String> {
    match value {
        Value::Null | Value::Array(_) => None,
        Value::Object(object) if !object.is_stringable() => None,
        value => php::to_string(value)
            .ok()
            .map(|text| String::from_utf8_lossy(text.as_bytes()).into_owned()),
    }
}

/// The case of `SortDirection` that an enum object is.
fn direction(value: &Value) -> Option<SortDirection> {
    let object = value
        .as_object()
        .filter(|object| object.class() == SortDirection::CLASS)?;
    let name = object.properties().values().next().cloned()?;
    SortDirection::CASES
        .into_iter()
        .find(|case| Value::from(case.name()) == name)
}

fn type_error(function: &str, index: u8, name: &str, expected: &str, given: &Value) -> Thrown {
    Thrown::new(
        "TypeError",
        format!(
            "{function}(): Argument #{index} (${name}) must be of type {expected}, {} given",
            given.debug_type()
        ),
        0,
    )
}
