//! `Doctrine\ORM\Query\ParserResult`: the result of parsing a DQL query,
//! the SQL finalizer (or legacy executor), the result set mapping and the
//! parameter mappings.
//!
//! Upstream: doctrine/orm src/Query/ParserResult.php

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Key, Object, PhpArray, PhpString, Thrown, Value};

use crate::deprecations;
use crate::query::context::DqlQuery;
use crate::query::exec::{SqlExecutor, SqlFinalizer};
use crate::query::serialization::{self, PARSER_RESULT};
use crate::query::{ResultSetMapping, query_exception};

const SQL_EXECUTOR_DEPRECATION: &str = "https://github.com/doctrine/orm/pull/11188";

fn array(value: Option<&Value>) -> PhpArray {
    match value {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    }
}

/// A `ParserResult` the parser, the query and the walkers share.
#[expect(
    clippy::disallowed_types,
    reason = "the parser, the query and the walkers share one ParserResult, as PHP shares the object"
)]
pub type SharedParserResult = std::rc::Rc<std::cell::RefCell<ParserResult>>;

/// `ParserResult`. A clone shares the finalizer (PHP's query cache
/// keeps a copy of the whole result).
#[derive(Clone)]
pub struct ParserResult {
    sql_executor: Option<SqlExecutor>,
    sql_finalizer: Option<Arc<dyn SqlFinalizer>>,
    result_set_mapping: ResultSetMapping,
    /// The mappings of DQL parameter names/positions to SQL parameter
    /// positions.
    parameter_mappings: PhpArray,
}

impl std::fmt::Debug for ParserResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ParserResult")
            .field("sql_executor", &self.sql_executor)
            .field("result_set_mapping", &self.result_set_mapping)
            .field("parameter_mappings", &self.parameter_mappings)
            .finish_non_exhaustive()
    }
}

impl Default for ParserResult {
    fn default() -> Self {
        Self::new()
    }
}

impl ParserResult {
    pub fn new() -> Self {
        Self {
            sql_executor: None,
            sql_finalizer: None,
            result_set_mapping: ResultSetMapping::new(),
            parameter_mappings: PhpArray::new(),
        }
    }

    #[cfg(feature = "symfony-cache")]
    pub(crate) const CLASS: &'static str = PARSER_RESULT;

    /// The classes of a serialized parser result.
    #[cfg(feature = "symfony-cache")]
    pub(crate) fn serialized_classes() -> impl Iterator<Item = &'static str> {
        serialization::CLASSES.into_iter()
    }

    /// `serialize($parserResult)`: PHP's bytes, for a query cache that
    /// outlives the process.
    ///
    /// # Errors
    ///
    /// An `Exception` for a part without a serialized form: a finalizer of
    /// an application's own class, or an executor with a query cache
    /// profile.
    pub fn serialize(&self) -> Result<PhpString, Thrown> {
        Ok(serialization::serialize(&self.to_value()?))
    }

    /// The object `serialize()` writes.
    pub(crate) fn to_value(&self) -> Result<Value, Thrown> {
        let mut properties = PhpArray::new();
        let mut own = |name: &str, value: Value| {
            properties.insert(serialization::private(PARSER_RESULT, name), value);
        };
        own(
            "sqlExecutor",
            match &self.sql_executor {
                Some(executor) => executor.to_value()?,
                None => Value::Null,
            },
        );
        own(
            "sqlFinalizer",
            match &self.sql_finalizer {
                Some(finalizer) => serialization::finalizer_to_value(finalizer.as_ref())?,
                None => Value::Null,
            },
        );
        own("resultSetMapping", self.result_set_mapping.to_value());
        own(
            "parameterMappings",
            Value::Array(self.parameter_mappings.clone()),
        );
        Ok(serialization::object(PARSER_RESULT, properties))
    }

    /// `unserialize($data)`: `None` where PHP returns `false`, or for a
    /// value that is no `ParserResult`. A property that the data does not
    /// have (an older ORM wrote it) keeps its default.
    ///
    /// # Errors
    ///
    /// A `TypeError` for a property with a value of another type.
    pub fn unserialize(data: &[u8]) -> Result<Option<Self>, Thrown> {
        let Some(Value::Object(object)) = serialization::unserialize(data)? else {
            return Ok(None);
        };
        if object.class() != PARSER_RESULT {
            return Ok(None);
        }
        Self::from_object(&object).map(Some)
    }

    /// The parser result of an unserialized object.
    pub(crate) fn from_object(object: &Object) -> Result<Self, Thrown> {
        let properties = object.properties();
        let own = |name: &str| {
            properties
                .get(&Key::from(serialization::private(PARSER_RESULT, name)))
                .cloned()
                .unwrap_or_default()
        };
        let error = |name: &str| serialization::type_error(PARSER_RESULT, name);
        let sql_executor = match own("sqlExecutor") {
            Value::Null => None,
            Value::Object(executor) => {
                Some(SqlExecutor::from_object(&executor)?.ok_or_else(|| error("sqlExecutor"))?)
            }
            _ => return Err(error("sqlExecutor")),
        };
        let sql_finalizer = match own("sqlFinalizer") {
            Value::Null => None,
            Value::Object(finalizer) => Some(
                serialization::finalizer_from_object(&finalizer)?
                    .ok_or_else(|| error("sqlFinalizer"))?,
            ),
            _ => return Err(error("sqlFinalizer")),
        };
        let result_set_mapping = match own("resultSetMapping") {
            Value::Object(rsm) => ResultSetMapping::from_object(&rsm)?,
            _ => return Err(error("resultSetMapping")),
        };
        let parameter_mappings = match own("parameterMappings") {
            Value::Null => PhpArray::new(),
            Value::Array(mappings) => mappings,
            _ => return Err(error("parameterMappings")),
        };
        Ok(Self {
            sql_executor,
            sql_finalizer: sql_finalizer.map(Arc::from),
            result_set_mapping,
            parameter_mappings,
        })
    }

    /// Gets the `ResultSetMapping` for the parsed query.
    pub fn get_result_set_mapping(&self) -> &ResultSetMapping {
        &self.result_set_mapping
    }

    /// The `ResultSetMapping`, to fill it.
    pub fn get_result_set_mapping_mut(&mut self) -> &mut ResultSetMapping {
        &mut self.result_set_mapping
    }

    /// Sets the `ResultSetMapping` of the parsed query.
    pub fn set_result_set_mapping(&mut self, rsm: ResultSetMapping) {
        self.result_set_mapping = rsm;
    }

    /// Sets the SQL executor that should be used for this `ParserResult`.
    pub fn set_sql_executor(&mut self, executor: SqlExecutor) {
        deprecations::trigger(SQL_EXECUTOR_DEPRECATION, || {
            "The SqlExecutor will be removed from Doctrine\\ORM\\Query\\ParserResult in 4.0. Provide a Doctrine\\ORM\\Query\\Exec\\SqlFinalizer instead that can create the executor.".to_owned()
        });
        self.sql_executor = Some(executor);
    }

    /// Gets the SQL executor used by this `ParserResult`.
    pub fn get_sql_executor(&self) -> Result<&SqlExecutor, Thrown> {
        deprecations::trigger(SQL_EXECUTOR_DEPRECATION, || {
            "The SqlExecutor will be removed from Doctrine\\ORM\\Query\\ParserResult in 4.0. Provide a Doctrine\\ORM\\Query\\Exec\\SqlFinalizer instead that can create the executor.".to_owned()
        });
        self.sql_executor.as_ref().ok_or_else(|| {
            query_exception::logic(
                "Executor not set yet. Call Doctrine\\ORM\\Query\\ParserResult::setSqlExecutor() first.",
            )
        })
    }

    pub fn set_sql_finalizer(&mut self, finalizer: Box<dyn SqlFinalizer>) {
        self.sql_finalizer = Some(Arc::from(finalizer));
    }

    /// The SQL finalizer, if one is set.
    pub fn get_sql_finalizer(&self) -> Option<&dyn SqlFinalizer> {
        self.sql_finalizer.as_deref()
    }

    pub fn prepare_sql_executor(&self, query: &dyn DqlQuery) -> Result<SqlExecutor, Thrown> {
        if let Some(finalizer) = &self.sql_finalizer {
            return finalizer.create_executor(query);
        }
        if let Some(executor) = &self.sql_executor {
            return Ok(executor.clone());
        }
        Err(query_exception::logic(
            "This ParserResult lacks both the SqlFinalizer as well as the (legacy) SqlExecutor",
        ))
    }

    /// Adds a DQL to SQL parameter mapping. One DQL parameter name/position
    /// can map to several SQL parameter positions.
    pub fn add_parameter_mapping(&mut self, dql_position: Key, sql_position: i64) {
        let mut positions = array(self.parameter_mappings.get(&dql_position));
        // A list: the next index is always free.
        let _ = positions.push(Value::Int(sql_position));
        self.parameter_mappings
            .insert(dql_position, Value::Array(positions));
    }

    /// Gets all DQL to SQL parameter mappings.
    pub fn get_parameter_mappings(&self) -> &PhpArray {
        &self.parameter_mappings
    }

    /// Gets the SQL parameter positions for a DQL parameter name/position.
    pub fn get_sql_parameter_positions(&self, dql_position: &Key) -> Option<Vec<i64>> {
        match self.parameter_mappings.get(dql_position) {
            Some(Value::Array(positions)) => Some(
                positions
                    .values()
                    .filter_map(|v| match v {
                        Value::Int(i) => Some(*i),
                        _ => None,
                    })
                    .collect(),
            ),
            _ => None,
        }
    }
}
