//! A lazy collection that allows a fast count when using criteria object.
//!
//! Once count gets executed once without collection being initialized, result
//! is cached and returned on subsequent calls until collection gets
//! initialized.
//!
//! The methods that load the elements are `async` here (PHP loads them on
//! the spot); `matching()` gives an `ArrayCollection` object.
//!
//! Upstream: doctrine/orm src/LazyCriteriaCollection.php

use std::sync::{Arc, Mutex, MutexGuard};

use php2rs_compatibility_tools::value::{Key, PhpArray, PhpObject, Thrown, Value};
use php2rs_doctrine_collections::{ArrayCollection, Criteria};

use crate::collection_object::{
    ARRAY_COLLECTION, ArrayCollectionObject, METHODS, MethodCall, key_argument, pairs,
};
use crate::persisters::EntityPersister;
use crate::poison::IgnorePoison;
use crate::run_now::run_now;

/// `Doctrine\ORM\LazyCriteriaCollection`.
pub const CLASS: &str = "Doctrine\\ORM\\LazyCriteriaCollection";

#[derive(Debug, Default)]
struct State {
    collection: Option<ArrayCollection>,
    count: Option<i64>,
}

/// `Doctrine\ORM\LazyCriteriaCollection`.
#[derive(Debug)]
pub struct LazyCriteriaCollection {
    entity_persister: Arc<dyn EntityPersister>,
    criteria: Criteria,
    state: Mutex<State>,
}

impl LazyCriteriaCollection {
    pub fn new(entity_persister: Arc<dyn EntityPersister>, criteria: Criteria) -> Arc<Self> {
        Arc::new(Self {
            entity_persister,
            criteria,
            state: Mutex::new(State::default()),
        })
    }

    fn st(&self) -> MutexGuard<'_, State> {
        self.state.lock().ignore_poison()
    }

    /// The collection as a value.
    pub fn value(self: &Arc<Self>) -> Value {
        Value::Object(self.clone())
    }

    /// `isInitialized()`.
    pub fn is_initialized(&self) -> bool {
        self.st().collection.is_some()
    }

    /// `initialize()`.
    pub async fn initialize(&self) -> Result<(), Thrown> {
        if self.is_initialized() {
            return Ok(());
        }
        self.do_initialize().await
    }

    async fn do_initialize(&self) -> Result<(), Thrown> {
        let elements = self.entity_persister.load_criteria(&self.criteria).await?;
        self.st().collection = Some(ArrayCollection::new(PhpArray::list(elements)));
        Ok(())
    }

    /// Runs `f` on the initialized collection (the `AbstractLazyCollection`
    /// methods: `initialize()`, then the wrapped collection's method).
    pub async fn with_collection<R>(
        &self,
        f: impl FnOnce(&mut ArrayCollection) -> R,
    ) -> Result<R, Thrown> {
        self.initialize().await?;
        let mut st = self.st();
        let collection = st.collection.get_or_insert_with(ArrayCollection::default);
        Ok(f(collection))
    }

    /// Do an efficient count on the collection
    pub async fn count(&self) -> Result<i64, Thrown> {
        {
            let st = self.st();
            if let Some(collection) = &st.collection {
                return Ok(i64::try_from(collection.count()).unwrap_or(i64::MAX));
            }
            // Return cached result in case count query was already executed
            if let Some(count) = st.count {
                return Ok(count);
            }
        }
        let count = self.entity_persister.count_criteria(&self.criteria).await?;
        self.st().count = Some(count);
        Ok(count)
    }

    /// check if collection is empty without loading it
    pub async fn is_empty(&self) -> Result<bool, Thrown> {
        if let Some(collection) = &self.st().collection {
            return Ok(collection.is_empty());
        }
        Ok(self.count().await? == 0)
    }

    /// Do an optimized search of an element
    pub async fn contains(&self, element: &Value) -> Result<bool, Thrown> {
        if let Some(collection) = &self.st().collection {
            return Ok(collection.contains(element));
        }
        let Value::Object(entity) = element else {
            return Err(Thrown::new(
                "TypeError",
                "Doctrine\\ORM\\Persisters\\Entity\\BasicEntityPersister::exists(): Argument #1 ($entity) must be of type object",
                0,
            ));
        };
        self.entity_persister
            .exists(entity, Some(&self.criteria))
            .await
    }

    /// `matching($criteria)`: initializes the collection and matches its
    /// elements in memory.
    pub async fn matching(&self, criteria: &Criteria) -> Result<Value, Thrown> {
        let matched = self
            .with_collection(|collection| collection.matching(criteria))
            .await??;
        Ok(ArrayCollectionObject::value(matched.to_array()))
    }

    /// `toArray()`.
    pub async fn to_array(&self) -> Result<PhpArray, Thrown> {
        self.with_collection(|c| c.to_array()).await
    }

    /// `getValues()`.
    pub async fn get_values(&self) -> Result<PhpArray, Thrown> {
        self.with_collection(|c| c.get_values()).await
    }

    /// `get($key)`.
    pub async fn get(&self, key: &Key) -> Result<Value, Thrown> {
        self.with_collection(|c| c.get(key)).await
    }

    /// `containsKey($key)`.
    pub async fn contains_key(&self, key: &Key) -> Result<bool, Thrown> {
        self.with_collection(|c| c.contains_key(key)).await
    }

    /// `first()`.
    pub async fn first(&self) -> Result<Value, Thrown> {
        self.with_collection(ArrayCollection::first).await
    }

    /// `slice($offset, $length)`.
    pub async fn slice(&self, offset: i64, length: Option<i64>) -> Result<PhpArray, Thrown> {
        self.with_collection(|c| c.slice(offset, length)).await
    }
}

impl PhpObject for LazyCriteriaCollection {
    fn class(&self) -> &str {
        CLASS
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn instance_of(&self, class: &str) -> bool {
        [
            CLASS,
            "Doctrine\\Common\\Collections\\AbstractLazyCollection",
            "Doctrine\\Common\\Collections\\Collection",
            "Doctrine\\Common\\Collections\\ReadableCollection",
            "Doctrine\\Common\\Collections\\Selectable",
            "ArrayAccess",
            "Countable",
            "Traversable",
        ]
        .iter()
        .any(|known| known.eq_ignore_ascii_case(class))
    }

    fn methods(&self) -> Vec<String> {
        METHODS.map(str::to_owned).into()
    }

    /// `$collection->$name(...$arguments)`. `count()` and `contains()`
    /// do not load it.
    fn call_method(&self, name: &str, arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        let call = MethodCall::new(CLASS, name, arguments)?;
        Some(call.and_then(|call| match call {
            MethodCall::Count => run_now(self.count()).map(Value::Int),
            MethodCall::Contains(element) => run_now(self.contains(&element)).map(Value::Bool),
            call => run_now(self.with_collection(|collection| call.apply(collection)))?,
        }))
    }

    /// `count($collection)`: `count()`. A synchronous caller: see
    /// [`run_now`].
    fn php_count(&self) -> Option<Result<i64, Thrown>> {
        Some(run_now(self.count()))
    }

    /// `foreach ($collection as ...)`: `getIterator()` loads it.
    fn traverse(&self) -> Option<Result<Vec<(Value, Value)>, Thrown>> {
        Some(run_now(self.to_array()).map(|elements| pairs(&elements)))
    }

    /// `$collection[$offset]`: the loaded collection's `offsetGet()`.
    fn offset_get(&self, offset: &Value) -> Option<Result<Value, Thrown>> {
        Some(key_argument(ARRAY_COLLECTION, "get", offset).and_then(|key| run_now(self.get(&key))))
    }

    /// `isset($collection[$offset])`: the loaded collection's
    /// `offsetExists()`.
    fn offset_exists(&self, offset: &Value) -> Option<Result<bool, Thrown>> {
        Some(
            key_argument(ARRAY_COLLECTION, "containsKey", offset)
                .and_then(|key| run_now(self.contains_key(&key))),
        )
    }

    /// `$collection[$offset] = $value`: the loaded collection's
    /// `offsetSet()`.
    fn offset_set(&self, offset: Option<&Value>, value: Value) -> Option<Result<(), Thrown>> {
        let key = match offset {
            None | Some(Value::Null) => Ok(None),
            Some(offset) => key_argument(ARRAY_COLLECTION, "set", offset).map(Some),
        };
        Some(key.and_then(|key| run_now(self.with_collection(|c| c.offset_set(key, value)))?))
    }

    /// `unset($collection[$offset])`: the loaded collection's
    /// `offsetUnset()`.
    fn offset_unset(&self, offset: &Value) -> Option<Result<(), Thrown>> {
        Some(
            key_argument(ARRAY_COLLECTION, "remove", offset)
                .and_then(|key| run_now(self.with_collection(|c| c.offset_unset(&key)))),
        )
    }
}
