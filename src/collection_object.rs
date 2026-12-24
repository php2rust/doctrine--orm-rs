//! An `ArrayCollection` as a PHP object that an entity's property holds
//! (`$this->phonenumbers = new ArrayCollection()`): the object of the
//! collections crate.
//!
//! The functions below are the `Collection` methods an entity's code and
//! the ORM call on a property value that is either such an object or a
//! [`PersistentCollection`]. The methods that make a persistent
//! collection load its elements are `async` (PHP loads them on the spot).
//!
//! Upstream: none

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};
use php2rs_doctrine_collections::ArrayCollection;
pub use php2rs_doctrine_collections::object::{
    ARRAY_COLLECTION, ArrayCollectionObject, METHODS, MethodCall, downcast,
};
pub(crate) use php2rs_doctrine_collections::object::{key_argument, pairs};

use crate::lazy_criteria_collection::LazyCriteriaCollection;
use crate::persistent_collection::PersistentCollection;

/// A collection-valued property: an `ArrayCollection`, a
/// `PersistentCollection`, or a plain array.
#[derive(Debug, Clone)]
pub enum CollectionRef {
    Array(Arc<ArrayCollectionObject>),
    Persistent(Arc<PersistentCollection>),
    Lazy(Arc<LazyCriteriaCollection>),
}

impl CollectionRef {
    /// The collection behind a property value (`None` for `null` and other
    /// values).
    pub fn of(value: &Value) -> Option<Self> {
        let Value::Object(object) = value else {
            return None;
        };
        if let Some(c) = downcast::<ArrayCollectionObject>(object) {
            return Some(Self::Array(c));
        }
        if let Some(c) = downcast::<PersistentCollection>(object) {
            return Some(Self::Persistent(c));
        }
        downcast::<LazyCriteriaCollection>(object).map(Self::Lazy)
    }
}

fn not_a_collection(value: &Value) -> Thrown {
    Thrown::new(
        "Error",
        format!(
            "Call to a member function on {}",
            match value {
                Value::Object(o) => o.class().to_owned(),
                Value::Null => "null".to_owned(),
                Value::Array(_) => "array".to_owned(),
                _ => "a scalar".to_owned(),
            }
        ),
        0,
    )
}

fn of(value: &Value) -> Result<CollectionRef, Thrown> {
    CollectionRef::of(value).ok_or_else(|| not_a_collection(value))
}

/// `$collection->add($element)` / `$collection[] = $element`.
pub fn add(collection: &Value, element: Value) -> Result<(), Thrown> {
    match of(collection)? {
        CollectionRef::Array(c) => c.lock().add(element),
        CollectionRef::Persistent(c) => c.add(element),
        CollectionRef::Lazy(c) => {
            crate::run_now::run_now(c.with_collection(|inner| inner.add(element)))?
        }
    }
}

/// `$collection->toArray()`.
pub async fn to_array(collection: &Value) -> Result<PhpArray, Thrown> {
    match of(collection)? {
        CollectionRef::Array(c) => Ok(c.lock().to_array()),
        CollectionRef::Persistent(c) => c.to_array().await,
        CollectionRef::Lazy(c) => c.to_array().await,
    }
}

/// `count($collection)`.
pub async fn count(collection: &Value) -> Result<usize, Thrown> {
    match of(collection)? {
        CollectionRef::Array(c) => Ok(c.lock().count()),
        CollectionRef::Persistent(c) => c.count().await,
        CollectionRef::Lazy(c) => Ok(usize::try_from(c.count().await?).unwrap_or(0)),
    }
}

/// `$collection->get($key)` / `$collection[$key]`.
pub async fn get(collection: &Value, key: impl Into<Key>) -> Result<Value, Thrown> {
    let key = key.into();
    match of(collection)? {
        CollectionRef::Array(c) => Ok(c.lock().get(&key)),
        CollectionRef::Persistent(c) => c.get(&key).await,
        CollectionRef::Lazy(c) => c.get(&key).await,
    }
}

/// `$collection->set($key, $value)`.
pub async fn set(collection: &Value, key: impl Into<Key>, value: Value) -> Result<(), Thrown> {
    let key = key.into();
    match of(collection)? {
        CollectionRef::Array(c) => {
            c.lock().set(key, value);
            Ok(())
        }
        CollectionRef::Persistent(c) => c.set(key, value).await,
        CollectionRef::Lazy(c) => c.with_collection(|c| c.set(key, value)).await,
    }
}

/// `$collection->remove($key)` / `unset($collection[$key])`.
pub async fn remove(collection: &Value, key: impl Into<Key>) -> Result<Value, Thrown> {
    let key = key.into();
    match of(collection)? {
        CollectionRef::Array(c) => Ok(c.lock().remove(&key)),
        CollectionRef::Persistent(c) => c.remove(&key).await,
        CollectionRef::Lazy(c) => c.with_collection(|c| c.remove(&key)).await,
    }
}

/// `$collection->removeElement($element)`.
pub async fn remove_element(collection: &Value, element: &Value) -> Result<bool, Thrown> {
    match of(collection)? {
        CollectionRef::Array(c) => Ok(c.lock().remove_element(element)),
        CollectionRef::Persistent(c) => c.remove_element(element).await,
        CollectionRef::Lazy(c) => c.with_collection(|c| c.remove_element(element)).await,
    }
}

/// `$collection->contains($element)`.
pub async fn contains(collection: &Value, element: &Value) -> Result<bool, Thrown> {
    match of(collection)? {
        CollectionRef::Array(c) => Ok(c.lock().contains(element)),
        CollectionRef::Persistent(c) => c.contains(element).await,
        CollectionRef::Lazy(c) => c.contains(element).await,
    }
}

/// `isset($collection[$key])`.
pub async fn contains_key(collection: &Value, key: impl Into<Key>) -> Result<bool, Thrown> {
    let key = key.into();
    match of(collection)? {
        CollectionRef::Array(c) => Ok(c.lock().contains_key(&key)),
        CollectionRef::Persistent(c) => c.contains_key(&key).await,
        CollectionRef::Lazy(c) => c.contains_key(&key).await,
    }
}

/// `$collection->clear()`.
pub async fn clear(collection: &Value) -> Result<(), Thrown> {
    match of(collection)? {
        CollectionRef::Array(c) => {
            c.lock().clear();
            Ok(())
        }
        CollectionRef::Persistent(c) => c.clear().await,
        CollectionRef::Lazy(c) => c.with_collection(ArrayCollection::clear).await,
    }
}

/// `$collection->isEmpty()`.
pub async fn is_empty(collection: &Value) -> Result<bool, Thrown> {
    match of(collection)? {
        CollectionRef::Array(c) => Ok(c.lock().is_empty()),
        CollectionRef::Persistent(c) => c.is_empty().await,
        CollectionRef::Lazy(c) => c.is_empty().await,
    }
}

/// `$collection->first()` (`false` when empty).
pub async fn first(collection: &Value) -> Result<Value, Thrown> {
    match of(collection)? {
        CollectionRef::Array(c) => Ok(c.lock().first()),
        CollectionRef::Persistent(c) => c.first().await,
        CollectionRef::Lazy(c) => c.first().await,
    }
}

/// `$collection->last()` (`false` when empty).
pub async fn last(collection: &Value) -> Result<Value, Thrown> {
    match of(collection)? {
        CollectionRef::Array(c) => Ok(c.lock().last()),
        CollectionRef::Persistent(c) => c.last().await,
        CollectionRef::Lazy(c) => c.with_collection(ArrayCollection::last).await,
    }
}

/// `$collection->map($func)`: a new `ArrayCollection` object of the
/// mapped elements, keys kept. A lazy collection is initialized first, as
/// `AbstractLazyCollection::map()` does.
pub async fn map(collection: &Value, func: impl FnMut(&Value) -> Value) -> Result<Value, Thrown> {
    let mapped = match of(collection)? {
        CollectionRef::Array(c) => c.lock().map(func),
        CollectionRef::Persistent(c) => ArrayCollection::new(c.to_array().await?).map(func),
        CollectionRef::Lazy(c) => c.with_collection(|c| c.map(func)).await?,
    };
    Ok(ArrayCollectionObject::value(mapped.to_array()))
}

/// `$collection->getValues()`.
pub async fn get_values(collection: &Value) -> Result<Vec<Value>, Thrown> {
    Ok(to_array(collection).await?.values().cloned().collect())
}

/// `$collection->matching($criteria)`: the matched collection (an
/// `ArrayCollection` object, or a `LazyCriteriaCollection` for an
/// uninitialized extra-lazy one-to-many collection).
pub async fn matching(
    collection: &Value,
    criteria: &php2rs_doctrine_collections::Criteria,
) -> Result<Value, Thrown> {
    match of(collection)? {
        CollectionRef::Array(c) => {
            let matched = c.lock().matching(criteria)?;
            Ok(ArrayCollectionObject::value(matched.to_array()))
        }
        CollectionRef::Persistent(c) => c.matching(criteria).await,
        CollectionRef::Lazy(c) => c.matching(criteria).await,
    }
}

/// `$collection->slice($offset, $length)`.
pub async fn slice(
    collection: &Value,
    offset: i64,
    length: Option<i64>,
) -> Result<PhpArray, Thrown> {
    match of(collection)? {
        CollectionRef::Array(c) => Ok(c.lock().slice(offset, length)),
        CollectionRef::Persistent(c) => c.slice(offset, length).await,
        CollectionRef::Lazy(c) => c.slice(offset, length).await,
    }
}
