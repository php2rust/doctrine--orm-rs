//! `Doctrine\ORM\Internal\Name\NameParser`: parses the names of the
//! mapping (`schema.table`), with every platform's quotes.
//!
//! Upstream: doctrine/orm src/Internal/Name/NameParser.php

use php2rs_compatibility_tools::value::Thrown;
use php2rs_doctrine_dbal::schema::name::{Identifier, OptionallyQualifiedName, UnqualifiedName};

use crate::exception::from_dbal;

fn invalid_argument(message: String) -> Thrown {
    Thrown::new("InvalidArgumentException", message, 0)
}

/// `NameParser::parseUnqualifiedName()`.
pub fn parse_unqualified_name(input: &str) -> Result<UnqualifiedName, Thrown> {
    let mut identifiers = parse_identifiers(input)?;

    if identifiers.len() > 1 {
        return Err(invalid_argument(format!(
            "An unqualified name must consist of 1 identifier, {} given in \"{input}\".",
            identifiers.len()
        )));
    }

    Ok(UnqualifiedName::new(identifiers.remove(0)))
}

/// `NameParser::parseOptionallyQualifiedName()`.
pub fn parse_optionally_qualified_name(input: &str) -> Result<OptionallyQualifiedName, Thrown> {
    let identifiers = parse_identifiers(input)?;

    match identifiers.as_slice() {
        [name] => Ok(OptionallyQualifiedName::new(name.clone(), None)),
        [qualifier, name] => Ok(OptionallyQualifiedName::new(
            name.clone(),
            Some(qualifier.clone()),
        )),
        _ => Err(invalid_argument(format!(
            "An optionally qualified name must consist of 1 or 2 identifiers, {} given in \"{input}\".",
            identifiers.len()
        ))),
    }
}

/// The identifiers of `input`, at least one.
fn parse_identifiers(input: &str) -> Result<Vec<Identifier>, Thrown> {
    let mut offset = 0;
    let mut identifiers = Vec::new();

    loop {
        let rest = &input[offset..];
        if rest.is_empty() {
            return Err(invalid_argument(format!(
                "Expected an identifier at offset {offset} in \"{input}\"."
            )));
        }

        let Some((identifier, length)) = parse_identifier(rest)? else {
            return Err(invalid_argument(format!(
                "Unable to parse an identifier at offset {offset} in \"{input}\"."
            )));
        };
        identifiers.push(identifier);
        offset += length;

        match input[offset..].chars().next() {
            None => return Ok(identifiers),
            Some('.') => offset += 1,
            Some(_) => {
                return Err(invalid_argument(format!(
                    "Expected a dot at offset {offset} in \"{input}\"."
                )));
            }
        }
    }
}

/// `IDENTIFIER_PATTERN` at the start of `input`: the identifier and the
/// length of its source.
fn parse_identifier(input: &str) -> Result<Option<(Identifier, usize)>, Thrown> {
    let close = match input.chars().next() {
        Some(quote @ ('"' | '`')) => quote,
        Some('[') => ']',
        _ => {
            let length = input
                .find(|c: char| {
                    matches!(c, '.' | '"' | '`' | '[' | ']' | '\u{b}') || c.is_ascii_whitespace()
                })
                .unwrap_or(input.len());
            if length == 0 {
                return Ok(None);
            }
            let identifier = Identifier::unquoted(&input[..length]).map_err(|e| from_dbal(&e))?;
            return Ok(Some((identifier, length)));
        }
    };

    let Some((value, length)) = quoted_value(&input[1..], close) else {
        return Ok(None);
    };
    let identifier = Identifier::quoted(&value).map_err(|e| from_dbal(&e))?;
    Ok(Some((identifier, length + 1)))
}

/// The value before the closing quote, where a doubled quote stands for one,
/// and its length in the source with the closing quote. The value does not
/// start with a quote.
fn quoted_value(input: &str, close: char) -> Option<(String, usize)> {
    if input.starts_with(close) {
        return None;
    }

    let mut value = String::new();
    let mut characters = input.char_indices().peekable();
    while let Some((index, character)) = characters.next() {
        if character == close && characters.next_if(|(_, next)| *next == close).is_none() {
            return Some((value, index + 1));
        }
        value.push(character);
    }
    None
}
