//! `serialize()` and `unserialize()` of a
//! [`ParserResult`](super::ParserResult), as a query cache shared by
//! processes keeps it: PHP's bytes, so that a result PHP wrote (also an
//! older ORM 2.17 one with a legacy SQL executor) reads back here.
//!
//! PHP keeps any object of the graph; here an executor with a query cache
//! profile, or a finalizer of an application's own class, has no serialized
//! form and is refused.
//!
//! Upstream: none

use php2rs_compatibility_tools::value as php_value;
use php2rs_compatibility_tools::value::object::GenericObject;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, PhpString, Thrown, Value};

use super::ResultSetMapping;
use super::exec::{
    ExecutorKind, PreparedExecutorFinalizer, SingleSelectSqlFinalizer, SqlExecutor, SqlFinalizer,
    SqlStatements,
};
use crate::mapping::ordered_map::OrderedMap;

pub(super) const PARSER_RESULT: &str = "Doctrine\\ORM\\Query\\ParserResult";
const RESULT_SET_MAPPING: &str = "Doctrine\\ORM\\Query\\ResultSetMapping";
const SINGLE_SELECT_FINALIZER: &str = "Doctrine\\ORM\\Query\\Exec\\SingleSelectSqlFinalizer";
const PREPARED_FINALIZER: &str = "Doctrine\\ORM\\Query\\Exec\\PreparedExecutorFinalizer";
const FINALIZED_SELECT: &str = "Doctrine\\ORM\\Query\\Exec\\FinalizedSelectExecutor";
const SINGLE_SELECT: &str = "Doctrine\\ORM\\Query\\Exec\\SingleSelectExecutor";
const SINGLE_TABLE: &str = "Doctrine\\ORM\\Query\\Exec\\SingleTableDeleteUpdateExecutor";
const MULTI_TABLE_DELETE: &str = "Doctrine\\ORM\\Query\\Exec\\MultiTableDeleteExecutor";
const MULTI_TABLE_UPDATE: &str = "Doctrine\\ORM\\Query\\Exec\\MultiTableUpdateExecutor";

/// The classes of a serialized parser result.
pub(super) const CLASSES: [&str; 9] = [
    PARSER_RESULT,
    RESULT_SET_MAPPING,
    SINGLE_SELECT_FINALIZER,
    PREPARED_FINALIZER,
    FINALIZED_SELECT,
    SINGLE_SELECT,
    SINGLE_TABLE,
    MULTI_TABLE_DELETE,
    MULTI_TABLE_UPDATE,
];

/// The mangled name of a private property.
pub(super) fn private(class: &str, name: &str) -> String {
    format!("\0{class}\0{name}")
}

pub(super) fn object(class: &str, properties: PhpArray) -> Value {
    Value::new_object(GenericObject::new(class, properties))
}

fn not_allowed(class: &str) -> Thrown {
    Thrown::new(
        "Exception",
        format!("Serialization of '{class}' is not allowed"),
        0,
    )
}

/// The `TypeError` of an unserialized property with a value of another
/// type.
pub(super) fn type_error(class: &str, property: &str) -> Thrown {
    Thrown::new(
        "TypeError",
        format!("Cannot assign the unserialized value to property {class}::${property}"),
        0,
    )
}

/// A type of the serialized properties.
pub(super) trait Serialized: Sized {
    fn to_value(&self) -> Value;

    /// `None` for a value of another type.
    fn from_value(value: &Value) -> Option<Self>;
}

impl Serialized for bool {
    fn to_value(&self) -> Value {
        Value::Bool(*self)
    }

    fn from_value(value: &Value) -> Option<Self> {
        match value {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }
}

impl Serialized for i64 {
    fn to_value(&self) -> Value {
        Value::Int(*self)
    }

    fn from_value(value: &Value) -> Option<Self> {
        match value {
            Value::Int(i) => Some(*i),
            _ => None,
        }
    }
}

impl Serialized for String {
    fn to_value(&self) -> Value {
        Value::string(self.as_str())
    }

    fn from_value(value: &Value) -> Option<Self> {
        match value {
            Value::String(s) => Self::from_utf8(s.as_bytes().to_vec()).ok(),
            _ => None,
        }
    }
}

impl Serialized for Option<String> {
    fn to_value(&self) -> Value {
        self.as_ref().map_or(Value::Null, Serialized::to_value)
    }

    fn from_value(value: &Value) -> Option<Self> {
        match value {
            Value::Null => Some(None),
            value => String::from_value(value).map(Some),
        }
    }
}

impl Serialized for Key {
    fn to_value(&self) -> Value {
        match self {
            Self::Int(i) => Value::Int(*i),
            Self::Str(s) => Value::String(s.clone()),
        }
    }

    fn from_value(value: &Value) -> Option<Self> {
        match value {
            Value::Int(i) => Some(Self::Int(*i)),
            // The alias keeps its type: `"0"` is a string here.
            Value::String(s) => Some(Self::Str(s.clone())),
            _ => None,
        }
    }
}

impl Serialized for PhpArray {
    fn to_value(&self) -> Value {
        Value::Array(self.clone())
    }

    fn from_value(value: &Value) -> Option<Self> {
        match value {
            Value::Array(array) => Some(array.clone()),
            _ => None,
        }
    }
}

impl<T: Serialized> Serialized for Vec<T> {
    fn to_value(&self) -> Value {
        Value::Array(PhpArray::list(self.iter().map(Serialized::to_value)))
    }

    fn from_value(value: &Value) -> Option<Self> {
        match value {
            Value::Array(array) => array.values().map(T::from_value).collect(),
            _ => None,
        }
    }
}

impl<V: Serialized> Serialized for OrderedMap<V> {
    fn to_value(&self) -> Value {
        let mut array = PhpArray::new();
        for (key, value) in self.iter() {
            array.insert(key, value.to_value());
        }
        Value::Array(array)
    }

    fn from_value(value: &Value) -> Option<Self> {
        let Value::Array(array) = value else {
            return None;
        };
        array
            .iter()
            .map(|(key, value)| {
                let key = match key {
                    Key::Int(i) => i.to_string(),
                    Key::Str(s) => s.to_string_lossy().into_owned(),
                };
                Some((key, V::from_value(value)?))
            })
            .collect()
    }
}

/// The property `name` of `class`, `None` when the stream has none (an
/// older version of the class: the property keeps its default).
pub(super) fn read<T: Serialized>(
    properties: &PhpArray,
    class: &str,
    key: &str,
    name: &str,
) -> Result<Option<T>, Thrown> {
    properties
        .get(&Key::from(key))
        .map(|value| T::from_value(value).ok_or_else(|| type_error(class, name)))
        .transpose()
}

macro_rules! result_set_mapping_properties {
    ($($name:literal => $field:ident),+ $(,)?) => {
        impl ResultSetMapping {
            pub(super) fn to_value(&self) -> Value {
                let mut properties = PhpArray::new();
                $(properties.insert($name, Serialized::to_value(&self.$field));)+
                object(RESULT_SET_MAPPING, properties)
            }

            pub(super) fn from_object(object: &Object) -> Result<Self, Thrown> {
                let properties = object.properties();
                let mut rsm = Self::new();
                $(if let Some(value) = read(&properties, RESULT_SET_MAPPING, $name, $name)? {
                    rsm.$field = value;
                })+
                Ok(rsm)
            }
        }
    };
}

result_set_mapping_properties! {
    "isMixed" => is_mixed,
    "isSelect" => is_select,
    "aliasMap" => alias_map,
    "partialAliases" => partial_aliases,
    "relationMap" => relation_map,
    "parentAliasMap" => parent_alias_map,
    "fieldMappings" => field_mappings,
    "columnAliasMappings" => column_alias_mappings,
    "scalarMappings" => scalar_mappings,
    "enumMappings" => enum_mappings,
    "typeMappings" => type_mappings,
    "entityMappings" => entity_mappings,
    "metaMappings" => meta_mappings,
    "columnOwnerMap" => column_owner_map,
    "discriminatorColumns" => discriminator_columns,
    "indexByMap" => index_by_map,
    "declaringClasses" => declaring_classes,
    "isIdentifierColumn" => is_identifier_column,
    "newObjectMappings" => new_object_mappings,
    "newObject" => new_object,
    "nestedNewObjectArguments" => nested_new_object_arguments,
    "metadataParameterMapping" => metadata_parameter_mapping,
    "discriminatorParameters" => discriminator_parameters,
    "nestedEntities" => nested_entities,
}

const SQL_STATEMENTS: &str = "\0*\0sqlStatements";

impl SqlExecutor {
    pub(super) fn to_value(&self) -> Result<Value, Thrown> {
        if self.has_query_cache_profile() {
            return Err(not_allowed("Doctrine\\DBAL\\Cache\\QueryCacheProfile"));
        }
        let class = self.class();
        let mut properties = PhpArray::new();
        properties.insert(
            SQL_STATEMENTS,
            match self.get_sql_statements() {
                SqlStatements::One(sql) => sql.to_value(),
                SqlStatements::Many(sql) => sql.to_value(),
            },
        );
        properties.insert("\0*\0queryCacheProfile", Value::Null);
        let mut own = |name: &str, value: Value| {
            properties.insert(private(class, name), value);
        };
        match self.kind() {
            ExecutorKind::FinalizedSelect
            | ExecutorKind::SingleSelect
            | ExecutorKind::SingleTableDeleteUpdate => {}
            ExecutorKind::MultiTableDelete {
                create_temp_table_sql,
                drop_temp_table_sql,
                insert_sql,
            } => {
                own("createTempTableSql", create_temp_table_sql.to_value());
                own("dropTempTableSql", drop_temp_table_sql.to_value());
                own("insertSql", insert_sql.to_value());
            }
            ExecutorKind::MultiTableUpdate {
                create_temp_table_sql,
                drop_temp_table_sql,
                insert_sql,
                sql_parameters,
                num_parameters_in_update_clause,
            } => {
                own("createTempTableSql", create_temp_table_sql.to_value());
                own("dropTempTableSql", drop_temp_table_sql.to_value());
                own("insertSql", insert_sql.to_value());
                own("sqlParameters", sql_parameters.to_value());
                own(
                    "numParametersInUpdateClause",
                    num_parameters_in_update_clause.to_value(),
                );
            }
        }
        Ok(object(class, properties))
    }

    /// `None` for an object that is no executor.
    pub(super) fn from_object(object: &Object) -> Result<Option<Self>, Thrown> {
        let class = object.class();
        let properties = object.properties();
        let own = |name: &str| -> Result<String, Thrown> {
            read(&properties, class, &private(class, name), name)?
                .ok_or_else(|| type_error(class, name))
        };
        let kind = match class {
            FINALIZED_SELECT => ExecutorKind::FinalizedSelect,
            SINGLE_SELECT => ExecutorKind::SingleSelect,
            SINGLE_TABLE => ExecutorKind::SingleTableDeleteUpdate,
            MULTI_TABLE_DELETE => ExecutorKind::MultiTableDelete {
                create_temp_table_sql: own("createTempTableSql")?,
                drop_temp_table_sql: own("dropTempTableSql")?,
                insert_sql: own("insertSql")?,
            },
            MULTI_TABLE_UPDATE => ExecutorKind::MultiTableUpdate {
                create_temp_table_sql: own("createTempTableSql")?,
                drop_temp_table_sql: own("dropTempTableSql")?,
                insert_sql: own("insertSql")?,
                sql_parameters: read(
                    &properties,
                    class,
                    &private(class, "sqlParameters"),
                    "sqlParameters",
                )?
                .unwrap_or_default(),
                num_parameters_in_update_clause: read(
                    &properties,
                    class,
                    &private(class, "numParametersInUpdateClause"),
                    "numParametersInUpdateClause",
                )?
                .unwrap_or_default(),
            },
            _ => return Ok(None),
        };
        let statements = match properties.get(&Key::from(SQL_STATEMENTS)) {
            Some(value @ Value::Array(_)) => Vec::from_value(value).map(SqlStatements::Many),
            Some(value) => String::from_value(value).map(SqlStatements::One),
            None => None,
        }
        .ok_or_else(|| type_error(class, "sqlStatements"))?;
        Ok(Some(Self::new(kind, statements)))
    }
}

pub(super) fn finalizer_to_value(finalizer: &dyn SqlFinalizer) -> Result<Value, Thrown> {
    let mut properties = PhpArray::new();
    if let Some(single) = finalizer.as_single_select() {
        properties.insert(
            private(SINGLE_SELECT_FINALIZER, "sql"),
            Value::string(single.sql()),
        );
        return Ok(object(SINGLE_SELECT_FINALIZER, properties));
    }
    if let Some(prepared) = finalizer.as_prepared_executor() {
        properties.insert(
            private(PREPARED_FINALIZER, "executor"),
            prepared.executor().to_value()?,
        );
        return Ok(object(PREPARED_FINALIZER, properties));
    }
    Err(not_allowed(finalizer.class()))
}

/// `None` for an object that is no finalizer of the ORM.
pub(super) fn finalizer_from_object(
    object: &Object,
) -> Result<Option<Box<dyn SqlFinalizer>>, Thrown> {
    let class = object.class();
    let properties = object.properties();
    match class {
        SINGLE_SELECT_FINALIZER => {
            let sql = read(&properties, class, &private(class, "sql"), "sql")?
                .ok_or_else(|| type_error(class, "sql"))?;
            Ok(Some(Box::new(SingleSelectSqlFinalizer::new(sql))))
        }
        PREPARED_FINALIZER => {
            let executor = match properties.get(&Key::from(private(class, "executor"))) {
                Some(Value::Object(executor)) => SqlExecutor::from_object(executor)?,
                _ => None,
            }
            .ok_or_else(|| type_error(class, "executor"))?;
            Ok(Some(Box::new(PreparedExecutorFinalizer::new(executor))))
        }
        _ => Ok(None),
    }
}

/// `unserialize($data)` of the ORM's query classes; `None` where PHP
/// returns `false`.
pub(super) fn unserialize(data: &[u8]) -> Result<Option<Value>, Thrown> {
    let mut classes = php_value::serialize::Classes::new();
    for class in CLASSES {
        classes.allow(class);
    }
    let constants = php_value::constants::Registry::default();
    php_value::serialize::Unserializer::new(&classes, &constants).unserialize(data)
}

pub(super) fn serialize(value: &Value) -> PhpString {
    php_value::serialize::serialize(value)
}
