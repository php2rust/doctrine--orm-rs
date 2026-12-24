//! An `ArrayCollection` as a PHP object that an entity's property holds
//! (`$this->phonenumbers = new ArrayCollection()`): collections'
//! `ArrayCollection` behind a lock, shared like PHP's object.
//!
//! The functions below are the `Collection` methods an entity's code and
//! the ORM call on a property value that is either such an object or a
//! [`PersistentCollection`]. The methods that make a persistent
//! collection load its elements are `async` (PHP loads them on the spot).
//!
//! Upstream: none

use std::any::Any;
use std::sync::{Arc, Mutex, MutexGuard};

use php2rs_compatibility_tools::value::{Key, Object, PhpArray, PhpObject, Thrown, Value};
use php2rs_doctrine_collections::ArrayCollection;

use crate::lazy_criteria_collection::LazyCriteriaCollection;
use crate::mapping::property_value::value_name;
use crate::persistent_collection::PersistentCollection;
use crate::poison::IgnorePoison;

/// `Doctrine\Common\Collections\ArrayCollection`.
pub const ARRAY_COLLECTION: &str = "Doctrine\\Common\\Collections\\ArrayCollection";

const COLLECTION_INTERFACES: [&str; 7] = [
    ARRAY_COLLECTION,
    "Doctrine\\Common\\Collections\\Collection",
    "Doctrine\\Common\\Collections\\ReadableCollection",
    "Doctrine\\Common\\Collections\\Selectable",
    "ArrayAccess",
    "Countable",
    "Traversable",
];

/// A `new ArrayCollection($elements)` object.
#[derive(Debug, Default)]
pub struct ArrayCollectionObject {
    inner: Mutex<ArrayCollection>,
}

impl ArrayCollectionObject {
    pub fn new(elements: PhpArray) -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(ArrayCollection::new(elements)),
        })
    }

    /// `new ArrayCollection($elements)` as a property value.
    pub fn value(elements: PhpArray) -> Value {
        Value::Object(Self::new(elements))
    }

    /// The collection, locked.
    pub fn lock(&self) -> MutexGuard<'_, ArrayCollection> {
        self.inner.lock().ignore_poison()
    }

    /// The object behind a value, when it is one.
    pub fn from_value(value: &Value) -> Option<Arc<Self>> {
        match value {
            Value::Object(object) => downcast(object),
            _ => None,
        }
    }
}

/// `$object instanceof T`, as the shared object.
pub fn downcast<T: PhpObject>(object: &Object) -> Option<Arc<T>> {
    let any: Arc<dyn Any + Send + Sync> = object.clone();
    any.downcast::<T>().ok()
}

impl PhpObject for ArrayCollectionObject {
    fn class(&self) -> &str {
        ARRAY_COLLECTION
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn instance_of(&self, class: &str) -> bool {
        COLLECTION_INTERFACES
            .iter()
            .any(|known| known.eq_ignore_ascii_case(class))
    }

    fn php_count(&self) -> Option<Result<i64, Thrown>> {
        Some(Ok(i64::try_from(self.lock().count()).unwrap_or(i64::MAX)))
    }

    fn traverse(&self) -> Option<Result<Vec<(Value, Value)>, Thrown>> {
        Some(Ok(pairs(&self.lock().to_array())))
    }

    /// `$collection[$offset]`: `offsetGet()` calls `get($offset)`.
    fn offset_get(&self, offset: &Value) -> Option<Result<Value, Thrown>> {
        Some(key_argument(ARRAY_COLLECTION, "get", offset).map(|key| self.lock().offset_get(&key)))
    }

    /// `isset($collection[$offset])`: `offsetExists()` calls
    /// `containsKey($offset)`.
    fn offset_exists(&self, offset: &Value) -> Option<Result<bool, Thrown>> {
        Some(
            key_argument(ARRAY_COLLECTION, "containsKey", offset)
                .map(|key| self.lock().offset_exists(&key)),
        )
    }

    /// `$collection[$offset] = $value`: `offsetSet()` calls `add($value)`
    /// for a `null` offset (`$collection[] = $value` too), else
    /// `set($offset, $value)`.
    fn offset_set(&self, offset: Option<&Value>, value: Value) -> Option<Result<(), Thrown>> {
        let key = match offset {
            None | Some(Value::Null) => None,
            Some(offset) => match key_argument(ARRAY_COLLECTION, "set", offset) {
                Ok(key) => Some(key),
                Err(error) => return Some(Err(error)),
            },
        };
        Some(self.lock().offset_set(key, value))
    }

    /// `unset($collection[$offset])`: `offsetUnset()` calls
    /// `remove($offset)`.
    fn offset_unset(&self, offset: &Value) -> Option<Result<(), Thrown>> {
        Some(
            key_argument(ARRAY_COLLECTION, "remove", offset)
                .map(|key| self.lock().offset_unset(&key)),
        )
    }
}

/// A collection's elements, as `foreach` gives them.
pub(crate) fn pairs(elements: &PhpArray) -> Vec<(Value, Value)> {
    elements
        .iter()
        .map(|(k, v)| (k.to_value(), v.clone()))
        .collect()
}

/// The `string|int $key` argument of the method of `class` that an
/// `ArrayAccess` method calls (under `strict_types`): PHP's `TypeError`
/// for any other value, without its `, called in <file> on line <n>` part.
pub(crate) fn key_argument(class: &str, method: &str, offset: &Value) -> Result<Key, Thrown> {
    match offset {
        Value::Int(i) => Ok(Key::Int(*i)),
        Value::String(s) => Ok(Key::from(s.clone())),
        _ => Err(Thrown::new(
            "TypeError",
            format!(
                "{class}::{method}(): Argument #1 ($key) must be of type string|int, {} given",
                value_name(offset)
            ),
            0,
        )),
    }
}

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
