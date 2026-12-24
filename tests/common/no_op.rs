//! `Doctrine\Tests\ORM\Functional\NoOp`, the custom DQL function of
//! `CustomFunctionsTest`, which `QueryDqlFunctionTest` uses too.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/CustomFunctionsTest.php

#![allow(dead_code, reason = "each test binary uses a part of the helpers")]

use php2rs_compatibility_tools::value::Thrown;
use php2rs_doctrine_orm::query::ast::Node;
use php2rs_doctrine_orm::query::ast::functions::FunctionNode;
use php2rs_doctrine_orm::query::sql_walker::dispatch;
use php2rs_doctrine_orm::query::{Parser, SqlWalker, TokenType};

pub const NO_OP: &str = "Doctrine\\Tests\\ORM\\Functional\\NoOp";

/// `NoOp extends FunctionNode`.
#[derive(Debug)]
pub struct NoOp {
    pub name: String,
    pub field: Option<Node>,
}

impl NoOp {
    /// `new NoOp($name)`.
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            field: None,
        }
    }
}

impl FunctionNode for NoOp {
    fn class(&self) -> &str {
        NO_OP
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn parse(&mut self, parser: &mut Parser<'_>) -> Result<(), Thrown> {
        parser.match_token(TokenType::T_IDENTIFIER)?;
        parser.match_token(TokenType::T_OPEN_PARENTHESIS)?;
        self.field = Some(parser.arithmetic_primary()?);
        parser.match_token(TokenType::T_CLOSE_PARENTHESIS)
    }

    fn get_sql(&self, sql_walker: &mut dyn SqlWalker<'_>) -> Result<String, Thrown> {
        let field = self
            .field
            .as_ref()
            .ok_or_else(|| Thrown::new("Error", "NoOp::$field is not parsed", 0))?;
        dispatch(sql_walker, field)
    }
}
