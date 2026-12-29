//! What the ORM and DBAL keep in a cache pool, as the PHP values that
//! `serialize()` writes: a pool that keeps strings (Redis, Memcached,
//! files, a table) shares them between processes, and with PHP.
//!
//! A query cache profile inside a parser result, and an SQL finalizer of
//! an application's own class, have no serialized form here: the pool does
//! not save them.
//!
//! Upstream: none

use php2rs_compatibility_tools::value::deep_clone::{DeepCloner, NotInstantiable};
use php2rs_compatibility_tools::value::object::GenericObject;
use php2rs_compatibility_tools::value::serialize::serialize;
use php2rs_compatibility_tools::value::value::new_object;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, PhpObject, Thrown, Value};
use php2rs_doctrine_dbal::cache::ArrayResult;
use php2rs_doctrine_dbal::driver::Result as DriverResult;

use super::cache_entry::ASSOCIATION_CACHE_ENTRY;
use super::pool::{CachedParserResult, CachedResult, MetadataCacheValue, PoolValue};
use super::{
    AssociationCacheEntry, CacheEntry, CacheKey, CollectionCacheEntry, CollectionCacheKey,
    EntityCacheEntry, EntityCacheKey, QueryCacheEntry, QueryCacheKey, TimestampCacheEntry,
    TimestampCacheKey,
};
use crate::mapping::ClassMetadata;
use crate::query::ParserResult;

const ENTITY_CACHE_ENTRY: &str = "Doctrine\\ORM\\Cache\\EntityCacheEntry";
const COLLECTION_CACHE_ENTRY: &str = "Doctrine\\ORM\\Cache\\CollectionCacheEntry";
const QUERY_CACHE_ENTRY: &str = "Doctrine\\ORM\\Cache\\QueryCacheEntry";
const TIMESTAMP_CACHE_ENTRY: &str = "Doctrine\\ORM\\Cache\\TimestampCacheEntry";
const ENTITY_CACHE_KEY: &str = "Doctrine\\ORM\\Cache\\EntityCacheKey";
const COLLECTION_CACHE_KEY: &str = "Doctrine\\ORM\\Cache\\CollectionCacheKey";
const QUERY_CACHE_KEY: &str = "Doctrine\\ORM\\Cache\\QueryCacheKey";
const TIMESTAMP_CACHE_KEY: &str = "Doctrine\\ORM\\Cache\\TimestampCacheKey";

/// The classes of the values, which a reader builds as plain objects with
/// their properties. [`AssociationCacheEntry`] is not one of them: see
/// [`association_entry`].
pub fn classes() -> impl Iterator<Item = &'static str> {
    [
        ENTITY_CACHE_ENTRY,
        COLLECTION_CACHE_ENTRY,
        QUERY_CACHE_ENTRY,
        TIMESTAMP_CACHE_ENTRY,
        ENTITY_CACHE_KEY,
        COLLECTION_CACHE_KEY,
        QUERY_CACHE_KEY,
        TIMESTAMP_CACHE_KEY,
        ArrayResult::CLASS,
    ]
    .into_iter()
    .chain(ParserResult::serialized_classes())
    .chain(ClassMetadata::serialized_classes())
}

/// The class and the constructor of the entry that sits inside an entity's
/// data.
pub const ASSOCIATION_ENTRY: &str = ASSOCIATION_CACHE_ENTRY;

/// An [`AssociationCacheEntry`] of its unserialized properties.
pub fn association_entry(properties: &PhpArray) -> AssociationCacheEntry {
    AssociationCacheEntry::new(
        text(properties, "class").unwrap_or_default(),
        array(properties, "identifier").unwrap_or_default(),
    )
}

/// The PHP value of a pool item.
///
/// # Errors
///
/// PHP's `Exception` "Serialization of '...' is not allowed" for a value
/// without a serialized form.
pub fn to_value(value: &PoolValue) -> Result<Value, Thrown> {
    match value {
        PoolValue::Value(value) => Ok(value.clone()),
        PoolValue::Results(results) => results
            .iter()
            .map(|(key, result)| {
                Ok((
                    key.clone(),
                    match result {
                        CachedResult::ArrayResult(result) => {
                            array_result_value(result).ok_or_else(|| not_allowed(value))?
                        }
                        CachedResult::Value(value) => value.clone(),
                    },
                ))
            })
            .collect::<Result<PhpArray, Thrown>>()
            .map(Value::Array),
        PoolValue::Object(_) => {
            if let Some(entry) = value.downcast_ref::<CacheEntry>() {
                Ok(entry_value(entry))
            } else if let Some(CachedParserResult(result)) = value.downcast_ref() {
                result.to_value()
            } else if let Some(metadata) = value
                .downcast_ref::<MetadataCacheValue>()
                .and_then(MetadataCacheValue::metadata)
            {
                Ok(metadata.to_value())
            } else {
                Err(not_allowed(value))
            }
        }
    }
}

/// The pool item of a PHP value: an object of the classes above as the
/// Rust value it was, any other value as it is.
///
/// # Errors
///
/// A `TypeError` for a property with a value of another type.
pub fn from_value(value: Value) -> Result<PoolValue, Thrown> {
    let object = match value {
        Value::Array(array) => return Ok(results(array)),
        Value::Object(object) => object,
        other => return Ok(PoolValue::Value(other)),
    };
    let class = object.class();
    if class == ParserResult::CLASS {
        return Ok(PoolValue::object(CachedParserResult(
            ParserResult::from_object(&object)?.into(),
        )));
    }
    if class == ClassMetadata::CLASS {
        return Ok(PoolValue::object(MetadataCacheValue::new(
            ClassMetadata::from_object(&object)?,
        )));
    }
    Ok(match entry(&object) {
        Some(entry) => PoolValue::object(entry),
        None => PoolValue::Value(Value::Object(object)),
    })
}

fn not_allowed(value: &PoolValue) -> Thrown {
    Thrown::new(
        "Exception",
        format!("Serialization of '{value:?}' is not allowed"),
        0,
    )
}

fn object<const N: usize>(class: &str, properties: [(&str, Value); N]) -> Value {
    let properties = properties
        .into_iter()
        .map(|(name, value)| (Key::from(name), value))
        .collect();
    Value::new_object(GenericObject::new(class, properties))
}

fn text(properties: &PhpArray, name: &str) -> Option<String> {
    match properties.get(&Key::from(name))? {
        Value::String(text) => Some(text.to_string_lossy().into_owned()),
        _ => None,
    }
}

fn array(properties: &PhpArray, name: &str) -> Option<PhpArray> {
    match properties.get(&Key::from(name))? {
        Value::Array(array) => Some(array.clone()),
        _ => None,
    }
}

fn int(properties: &PhpArray, name: &str) -> Option<i64> {
    match properties.get(&Key::from(name))? {
        Value::Int(int) => Some(*int),
        _ => None,
    }
}

fn time(properties: &PhpArray) -> Option<f64> {
    match properties.get(&Key::from("time"))? {
        Value::Float(time) => Some(*time),
        _ => None,
    }
}

/// An `ArrayResult` with the array of its `__serialize()`.
#[derive(Debug, Clone)]
struct ArrayResultObject(PhpArray);

impl PhpObject for ArrayResultObject {
    fn class(&self) -> &'static str {
        ArrayResult::CLASS
    }

    fn properties(&self) -> PhpArray {
        self.0.clone()
    }

    fn magic_serialize(&self) -> Option<PhpArray> {
        Some(self.0.clone())
    }

    fn deep_clone(&self, _: &mut DeepCloner) -> Result<Object, NotInstantiable> {
        Ok(new_object(self.clone()))
    }
}

/// `serialize()` writes the array of `__serialize()` as the object's
/// properties: the column names and the rows.
///
/// `None` for a failed read, which rows in memory do not have.
fn array_result_value(result: &ArrayResult) -> Option<Value> {
    // A copy: reading moves the row pointer.
    let mut result = result.clone();
    let columns = i64::try_from(result.column_count().ok()?).ok()?;
    let names = (0..columns)
        .map(|index| result.get_column_name(index)?.ok().map(Value::String))
        .collect::<Option<Vec<_>>>()?;
    let rows = result.fetch_all_numeric().ok()?;
    let rows = rows.into_iter().map(Value::Array);
    let data = PhpArray::list([PhpArray::list(names), PhpArray::list(rows)].map(Value::Array));
    Some(Value::new_object(ArrayResultObject(data)))
}

fn cached_result(value: Value) -> CachedResult {
    let is_result = matches!(&value, Value::Object(object) if object.class() == ArrayResult::CLASS);
    let result = is_result
        .then(|| ArrayResult::unserialize(serialize(&value).as_bytes()))
        .flatten();
    result.map_or(CachedResult::Value(value), CachedResult::ArrayResult)
}

/// An array with an `ArrayResult` is the result cache's.
fn results(array: PhpArray) -> PoolValue {
    let is_result =
        |value: &Value| matches!(value, Value::Object(o) if o.class() == ArrayResult::CLASS);
    if !array.values().any(is_result) {
        return PoolValue::Value(Value::Array(array));
    }
    PoolValue::Results(
        array
            .iter()
            .map(|(key, value)| (key.clone(), cached_result(value.clone())))
            .collect(),
    )
}

fn entry_value(entry: &CacheEntry) -> Value {
    match entry {
        CacheEntry::Entity(entry) => object(
            ENTITY_CACHE_ENTRY,
            [
                ("class", Value::string(entry.class.as_str())),
                ("data", Value::Array(entry.data.clone())),
            ],
        ),
        CacheEntry::Collection(entry) => {
            let identifiers = entry
                .identifiers
                .iter()
                .map(|(index, key)| (index.clone(), key_value(key)))
                .collect();
            object(
                COLLECTION_CACHE_ENTRY,
                [("identifiers", Value::Array(identifiers))],
            )
        }
        CacheEntry::Association(entry) => entry.clone().into_value(),
        CacheEntry::Query(entry) => object(
            QUERY_CACHE_ENTRY,
            [
                ("time", Value::Float(entry.time)),
                ("result", Value::Array(entry.result.clone())),
            ],
        ),
        CacheEntry::Timestamp(entry) => {
            object(TIMESTAMP_CACHE_ENTRY, [("time", Value::Float(entry.time))])
        }
        CacheEntry::Other { class, data } => {
            Value::new_object(GenericObject::new(class.as_str(), data.clone()))
        }
    }
}

/// `None` for an object of another class, or without the properties of its
/// class.
fn entry(object: &Object) -> Option<CacheEntry> {
    if let Some(entry) = object.downcast_ref::<AssociationCacheEntry>() {
        return Some(CacheEntry::Association(entry.clone()));
    }
    let properties = object.properties();
    Some(match object.class() {
        ENTITY_CACHE_ENTRY => CacheEntry::Entity(EntityCacheEntry::new(
            text(&properties, "class")?,
            array(&properties, "data")?,
        )),
        COLLECTION_CACHE_ENTRY => CacheEntry::Collection(CollectionCacheEntry::new(
            array(&properties, "identifiers")?
                .iter()
                .map(|(index, value)| match value {
                    Value::Object(object) => Some((index.clone(), key(object)?)),
                    _ => None,
                })
                .collect::<Option<_>>()?,
        )),
        QUERY_CACHE_ENTRY => CacheEntry::Query(QueryCacheEntry {
            result: array(&properties, "result")?,
            time: time(&properties)?,
        }),
        TIMESTAMP_CACHE_ENTRY => CacheEntry::Timestamp(TimestampCacheEntry {
            time: time(&properties)?,
        }),
        _ => return None,
    })
}

fn key_value(key: &CacheKey) -> Value {
    let hash = ("hash", Value::string(key.hash()));
    let class = key.class();
    match key {
        CacheKey::Entity(key) => object(
            class,
            [
                hash,
                ("identifier", Value::Array(key.identifier.clone())),
                ("entityClass", Value::string(key.entity_class.as_str())),
            ],
        ),
        CacheKey::Collection(key) => object(
            class,
            [
                hash,
                (
                    "ownerIdentifier",
                    Value::Array(key.owner_identifier.clone()),
                ),
                ("entityClass", Value::string(key.entity_class.as_str())),
                ("association", Value::string(key.association.as_str())),
            ],
        ),
        CacheKey::Query(key) => object(
            class,
            [
                hash,
                ("lifetime", Value::Int(key.lifetime)),
                ("cacheMode", Value::Int(key.cache_mode)),
                (
                    "timestampKey",
                    key.timestamp_key.as_ref().map_or(Value::Null, |key| {
                        object(
                            TIMESTAMP_CACHE_KEY,
                            [("hash", Value::string(key.hash.as_str()))],
                        )
                    }),
                ),
            ],
        ),
        CacheKey::Timestamp(_) | CacheKey::Other { .. } => object(class, [hash]),
    }
}

fn key(object: &Object) -> Option<CacheKey> {
    let properties = object.properties();
    let hash = text(&properties, "hash")?;
    Some(match object.class() {
        ENTITY_CACHE_KEY => CacheKey::Entity(EntityCacheKey {
            hash,
            entity_class: text(&properties, "entityClass")?,
            identifier: array(&properties, "identifier")?,
        }),
        COLLECTION_CACHE_KEY => CacheKey::Collection(CollectionCacheKey {
            hash,
            entity_class: text(&properties, "entityClass")?,
            association: text(&properties, "association")?,
            owner_identifier: array(&properties, "ownerIdentifier")?,
        }),
        QUERY_CACHE_KEY => CacheKey::Query(QueryCacheKey {
            hash,
            lifetime: int(&properties, "lifetime")?,
            cache_mode: int(&properties, "cacheMode")?,
            timestamp_key: match properties.get(&Key::from("timestampKey"))? {
                Value::Object(key) => {
                    Some(TimestampCacheKey::new(text(&key.properties(), "hash")?))
                }
                _ => None,
            },
        }),
        TIMESTAMP_CACHE_KEY => CacheKey::Timestamp(TimestampCacheKey { hash }),
        class => CacheKey::other(class, hash),
    })
}
