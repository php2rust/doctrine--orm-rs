//! Collections' synchronous `Collection` interface over an ORM
//! collection value ([`CollectionRef`]), so code written against
//! `Doctrine\Common\Collections\Collection` uses a `PersistentCollection`
//! or a `LazyCriteriaCollection` as PHP code does: the method that needs
//! the elements loads them on the spot (PLAN.md, D1, option a).
//!
//! The load runs through [`run_now`]: on a driver whose calls finish at
//! the first poll (`pdo_sqlite`) it loads; on an asynchronous driver the
//! method throws `run_now`'s `LogicException`.
//!
//! `PersistentCollection`'s own methods (extra-lazy `count()`,
//! `contains()`, `containsKey()`, `get()`, `slice()`, `matching()`, the
//! changes that mark it dirty, ...) are the ones it overrides upstream;
//! the others are `AbstractLazyCollection`'s: `initialize()`, then the
//! wrapped collection's method.
//!
//! Upstream: none (doctrine/orm src/PersistentCollection.php and
//! doctrine/collections src/AbstractLazyCollection.php, as a Rust trait
//! implementation)

use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};
use php2rs_doctrine_collections::{
    ArrayCollection, Collection, Criteria, Partition, ReadableCollection, Selectable,
};

use crate::collection_object::CollectionRef;
use crate::run_now::run_now;

impl CollectionRef {
    /// `AbstractLazyCollection`'s delegation: `initialize()`, then `f` on
    /// the wrapped collection.
    fn loaded<R>(
        &self,
        f: impl FnOnce(&mut ArrayCollection) -> Result<R, Thrown>,
    ) -> Result<R, Thrown> {
        match self {
            Self::Array(c) => f(&mut c.lock()),
            Self::Persistent(c) => {
                run_now(c.initialize())?;
                c.with_unwrapped(f)
            }
            Self::Lazy(c) => run_now(c.with_collection(f))?,
        }
    }
}

/// The matched collection as collections' trait object.
fn boxed(value: &Value) -> Result<Box<dyn Collection>, Thrown> {
    CollectionRef::of(value)
        .map(|c| Box::new(c) as Box<dyn Collection>)
        .ok_or_else(|| Thrown::new("LogicException", "matching() gave no collection", 0))
}

impl Selectable for CollectionRef {
    fn matching(&mut self, criteria: &Criteria) -> Result<Box<dyn Collection>, Thrown> {
        match self {
            Self::Array(c) => Selectable::matching(&mut *c.lock(), criteria),
            Self::Persistent(c) => boxed(&run_now(c.matching(criteria))?),
            Self::Lazy(c) => boxed(&run_now(c.matching(criteria))?),
        }
    }
}

impl ReadableCollection for CollectionRef {
    fn contains(&mut self, element: &Value) -> Result<bool, Thrown> {
        match self {
            Self::Persistent(c) => run_now(c.contains(element)),
            Self::Lazy(c) => run_now(c.contains(element)),
            Self::Array(_) => self.loaded(|c| ReadableCollection::contains(c, element)),
        }
    }

    fn is_empty(&mut self) -> Result<bool, Thrown> {
        match self {
            Self::Persistent(c) => run_now(c.is_empty()),
            Self::Lazy(c) => run_now(c.is_empty()),
            Self::Array(_) => self.loaded(ReadableCollection::is_empty),
        }
    }

    fn contains_key(&mut self, key: &Key) -> Result<bool, Thrown> {
        match self {
            Self::Persistent(c) => run_now(c.contains_key(key)),
            Self::Lazy(c) => run_now(c.contains_key(key)),
            Self::Array(_) => self.loaded(|c| ReadableCollection::contains_key(c, key)),
        }
    }

    fn get(&mut self, key: &Key) -> Result<Value, Thrown> {
        match self {
            Self::Persistent(c) => run_now(c.get(key)),
            Self::Lazy(c) => run_now(c.get(key)),
            Self::Array(_) => self.loaded(|c| ReadableCollection::get(c, key)),
        }
    }

    fn get_keys(&mut self) -> Result<PhpArray, Thrown> {
        match self {
            Self::Persistent(c) => run_now(c.get_keys()),
            _ => self.loaded(ReadableCollection::get_keys),
        }
    }

    fn get_values(&mut self) -> Result<PhpArray, Thrown> {
        match self {
            Self::Persistent(c) => run_now(c.get_values()),
            Self::Lazy(c) => run_now(c.get_values()),
            Self::Array(_) => self.loaded(ReadableCollection::get_values),
        }
    }

    fn to_array(&mut self) -> Result<PhpArray, Thrown> {
        match self {
            Self::Persistent(c) => run_now(c.to_array()),
            Self::Lazy(c) => run_now(c.to_array()),
            Self::Array(_) => self.loaded(ReadableCollection::to_array),
        }
    }

    fn first(&mut self) -> Result<Value, Thrown> {
        match self {
            Self::Persistent(c) => run_now(c.first()),
            Self::Lazy(c) => run_now(c.first()),
            Self::Array(_) => self.loaded(ReadableCollection::first),
        }
    }

    fn last(&mut self) -> Result<Value, Thrown> {
        match self {
            Self::Persistent(c) => run_now(c.last()),
            _ => self.loaded(ReadableCollection::last),
        }
    }

    fn key(&mut self) -> Result<Option<Key>, Thrown> {
        match self {
            Self::Persistent(c) => run_now(c.key()),
            _ => self.loaded(ReadableCollection::key),
        }
    }

    fn current(&mut self) -> Result<Value, Thrown> {
        match self {
            Self::Persistent(c) => run_now(c.current()),
            _ => self.loaded(ReadableCollection::current),
        }
    }

    fn next(&mut self) -> Result<Value, Thrown> {
        match self {
            Self::Persistent(c) => run_now(c.next()),
            _ => self.loaded(ReadableCollection::next),
        }
    }

    fn slice(&mut self, offset: i64, length: Option<i64>) -> Result<PhpArray, Thrown> {
        match self {
            Self::Persistent(c) => run_now(c.slice(offset, length)),
            Self::Lazy(c) => run_now(c.slice(offset, length)),
            Self::Array(_) => self.loaded(|c| ReadableCollection::slice(c, offset, length)),
        }
    }

    fn exists(&mut self, p: &mut dyn FnMut(&Key, &Value) -> bool) -> Result<bool, Thrown> {
        self.loaded(|c| ReadableCollection::exists(c, p))
    }

    fn filter(
        &mut self,
        p: &mut dyn FnMut(&Value, &Key) -> bool,
    ) -> Result<Box<dyn Collection>, Thrown> {
        self.loaded(|c| ReadableCollection::filter(c, p))
    }

    fn map(
        &mut self,
        func: &mut dyn FnMut(&Value) -> Value,
    ) -> Result<Box<dyn Collection>, Thrown> {
        self.loaded(|c| ReadableCollection::map(c, func))
    }

    fn partition(&mut self, p: &mut dyn FnMut(&Key, &Value) -> bool) -> Result<Partition, Thrown> {
        self.loaded(|c| ReadableCollection::partition(c, p))
    }

    fn for_all(&mut self, p: &mut dyn FnMut(&Key, &Value) -> bool) -> Result<bool, Thrown> {
        self.loaded(|c| ReadableCollection::for_all(c, p))
    }

    fn index_of(&mut self, element: &Value) -> Result<Option<Key>, Thrown> {
        self.loaded(|c| ReadableCollection::index_of(c, element))
    }

    fn find_first(&mut self, p: &mut dyn FnMut(&Key, &Value) -> bool) -> Result<Value, Thrown> {
        self.loaded(|c| ReadableCollection::find_first(c, p))
    }

    fn reduce(
        &mut self,
        func: &mut dyn FnMut(Value, &Value) -> Value,
        initial: Value,
    ) -> Result<Value, Thrown> {
        self.loaded(|c| ReadableCollection::reduce(c, func, initial))
    }

    fn count(&mut self) -> Result<usize, Thrown> {
        match self {
            Self::Persistent(c) => run_now(c.count()),
            Self::Lazy(c) => {
                let count = run_now(c.count())?;
                Ok(usize::try_from(count).unwrap_or(0))
            }
            Self::Array(_) => self.loaded(ReadableCollection::count),
        }
    }

    fn get_iterator(&mut self) -> Result<PhpArray, Thrown> {
        self.loaded(ReadableCollection::get_iterator)
    }
}

impl Collection for CollectionRef {
    fn add(&mut self, element: Value) -> Result<(), Thrown> {
        match self {
            Self::Persistent(c) => c.add(element),
            _ => self.loaded(|c| Collection::add(c, element)),
        }
    }

    fn clear(&mut self) -> Result<(), Thrown> {
        match self {
            Self::Persistent(c) => run_now(c.clear()),
            _ => self.loaded(Collection::clear),
        }
    }

    fn remove(&mut self, key: &Key) -> Result<Value, Thrown> {
        match self {
            Self::Persistent(c) => run_now(c.remove(key)),
            _ => self.loaded(|c| Collection::remove(c, key)),
        }
    }

    fn remove_element(&mut self, element: &Value) -> Result<bool, Thrown> {
        match self {
            Self::Persistent(c) => run_now(c.remove_element(element)),
            _ => self.loaded(|c| Collection::remove_element(c, element)),
        }
    }

    fn set(&mut self, key: Key, value: Value) -> Result<(), Thrown> {
        match self {
            Self::Persistent(c) => run_now(c.set(key, value)),
            _ => self.loaded(|c| Collection::set(c, key, value)),
        }
    }

    /// `PersistentCollection::offsetExists()` is `containsKey()`.
    fn offset_exists(&mut self, offset: &Key) -> Result<bool, Thrown> {
        match self {
            Self::Persistent(_) => ReadableCollection::contains_key(self, offset),
            _ => self.loaded(|c| Collection::offset_exists(c, offset)),
        }
    }

    /// `PersistentCollection::offsetGet()` is `get()`.
    fn offset_get(&mut self, offset: &Key) -> Result<Value, Thrown> {
        match self {
            Self::Persistent(_) => ReadableCollection::get(self, offset),
            _ => self.loaded(|c| Collection::offset_get(c, offset)),
        }
    }

    /// `PersistentCollection::offsetSet()`: `add()` without an offset,
    /// else `set()`.
    fn offset_set(&mut self, offset: Option<Key>, value: Value) -> Result<(), Thrown> {
        match (self, offset) {
            (Self::Persistent(c), None) => c.add(value),
            (Self::Persistent(c), Some(key)) => run_now(c.set(key, value)),
            (this, offset) => this.loaded(|c| Collection::offset_set(c, offset, value)),
        }
    }

    /// `PersistentCollection::offsetUnset()` is `remove()`.
    fn offset_unset(&mut self, offset: &Key) -> Result<(), Thrown> {
        match self {
            Self::Persistent(c) => run_now(c.remove(offset)).map(|_| ()),
            _ => self.loaded(|c| Collection::offset_unset(c, offset)),
        }
    }
}
