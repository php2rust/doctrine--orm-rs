//! `Expr\Comparison`.
//!
//! Upstream: doctrine/orm src/Query/Expr/Comparison.php

use php2rs_compatibility_tools::value::{PhpString, Thrown, Value};

use super::php::{self, expression_object};

/// Expression class for DQL comparison expressions.
#[derive(Debug, Clone)]
pub struct Comparison {
    left_expr: Value,
    operator: String,
    right_expr: Value,
}

impl Comparison {
    pub const CLASS: &'static str = "Doctrine\\ORM\\Query\\Expr\\Comparison";

    pub const EQ: &'static str = "=";
    pub const NEQ: &'static str = "<>";
    pub const LT: &'static str = "<";
    pub const LTE: &'static str = "<=";
    pub const GT: &'static str = ">";
    pub const GTE: &'static str = ">=";

    /// Creates a comparison expression with the given arguments.
    pub fn new(
        left_expr: impl Into<Value>,
        operator: impl Into<String>,
        right_expr: impl Into<Value>,
    ) -> Self {
        Self {
            left_expr: left_expr.into(),
            operator: operator.into(),
            right_expr: right_expr.into(),
        }
    }

    pub fn get_left_expr(&self) -> &Value {
        &self.left_expr
    }

    pub fn get_operator(&self) -> &str {
        &self.operator
    }

    pub fn get_right_expr(&self) -> &Value {
        &self.right_expr
    }

    fn properties_in_order(&self) -> Vec<(&'static str, Value)> {
        vec![
            ("leftExpr", self.left_expr.clone()),
            ("operator", Value::from(self.operator.as_str())),
            ("rightExpr", self.right_expr.clone()),
        ]
    }

    /// `__toString()`.
    pub fn try_to_string(&self) -> Result<PhpString, Thrown> {
        Ok(php::concat(&[
            php::to_string(&self.left_expr)?.as_bytes(),
            b" ",
            self.operator.as_bytes(),
            b" ",
            php::to_string(&self.right_expr)?.as_bytes(),
        ]))
    }
}

expression_object!(Comparison, [
    "getLeftExpr" => |e, _| Ok(e.get_left_expr().clone()),
    "getOperator" => |e, _| Ok(Value::from(e.get_operator())),
    "getRightExpr" => |e, _| Ok(e.get_right_expr().clone()),
]);
