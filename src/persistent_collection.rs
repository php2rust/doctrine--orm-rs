//! A `PersistentCollection` represents a collection of elements that have
//! persistent state.
//!
//! Collections of entities represent only the associations (links) to
//! those entities. That means, if the collection is part of a many-many
//! mapping and you remove entities from the collection, only the links in
//! the relation table are removed (on flush). Similarly, if you remove
//! entities from a collection that is part of a one-many mapping this
//! will only result in the nulling out of the foreign keys on flush.
//!
//! The collection is a PHP object (an entity's property holds it); the
//! methods that make PHP initialize it (`count()`, `get()`, `toArray()`,
//! ...) are `async` here, as loading reads the database. `add()` does not
//! initialize the collection and stays synchronous. `matching()` gives
//! the matched collection as a value: an `ArrayCollection` object or a
//! `LazyCriteriaCollection`. The owner is held weakly (PHP holds it).
//!
//! Upstream: doctrine/orm src/PersistentCollection.php src/PersistentCollectionImplementation.php

use std::sync::{Arc, Mutex, MutexGuard, Weak};

use php2rs_compatibility_tools::value as php_value;
use php2rs_compatibility_tools::value::object::GenericObject;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, PhpObject, Thrown, Value};
use php2rs_doctrine_collections::{ArrayCollection, Criteria, SortDirection};

use crate::collection_object::{
    ArrayCollectionObject, CollectionRef, METHODS, MethodCall, downcast, key_argument, pairs,
};
use crate::entity_manager_interface::EntityManagerInterface;
use crate::internal::object_id;
use crate::lazy_criteria_collection::LazyCriteriaCollection;
use crate::mapping::class_metadata::FETCH_EXTRA_LAZY;
use crate::mapping::{AssociationMapping, ClassMetadata};
use crate::persisters::collection::CollectionPersister;
use crate::poison::IgnorePoison;
use crate::run_now::run_now;
use crate::utility::to_text;

/// `Doctrine\ORM\PersistentCollection`.
pub const CLASS: &str = "Doctrine\\ORM\\PersistentCollection";

/// `AbstractLazyCollection::class`.
const ABSTRACT_LAZY_COLLECTION: &str = "Doctrine\\Common\\Collections\\AbstractLazyCollection";

/// `AbstractLazyCollection`'s protected `$collection`, as serialized.
const COLLECTION_PROPERTY: &str = "\0*\0collection";
/// `AbstractLazyCollection`'s protected `$initialized`, as serialized.
const INITIALIZED_PROPERTY: &str = "\0*\0initialized";
/// `ArrayCollection`'s private `$elements`, as serialized.
const ARRAY_COLLECTION_ELEMENTS: &str =
    "\0Doctrine\\Common\\Collections\\ArrayCollection\0elements";

#[derive(Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent flags that mirror PHP's properties"
)]
struct State {
    collection: ArrayCollection,
    initialized: bool,
    /// A snapshot of the collection at the moment it was fetched from the
    /// database. This is used to create a diff of the collection at
    /// commit time.
    snapshot: PhpArray,
    /// The entity that owns this collection.
    owner: Option<Weak<dyn PhpObject>>,
    /// The association mapping the collection belongs to.
    association: Option<AssociationMapping>,
    /// The name of the field on the target entities that points to the
    /// owner of the collection. This is only set if the association is
    /// bi-directional.
    back_ref_field_name: Option<String>,
    /// Whether the collection is dirty and needs to be synchronized with
    /// the database when the `UnitOfWork` that manages its persistent state
    /// commits.
    is_dirty: bool,
}

/// `Doctrine\ORM\PersistentCollection`.
pub struct PersistentCollection {
    /// `$this`, for the PHP functions and operators that load it.
    this: Weak<Self>,
    em: Mutex<Option<Weak<dyn EntityManagerInterface>>>,
    type_class: Option<Arc<ClassMetadata>>,
    state: Mutex<State>,
}

impl std::fmt::Debug for PersistentCollection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PersistentCollection")
            .finish_non_exhaustive()
    }
}

/// The key of a private property of `PersistentCollection`, as `(array)`
/// gives it.
fn private_property(name: &str) -> Key {
    Key::from_bytes(format!("\0{CLASS}\0{name}").as_bytes())
}

fn no_em() -> Thrown {
    Thrown::new(
        "Error",
        "Call to a member function getUnitOfWork() on null",
        0,
    )
}

impl PersistentCollection {
    /// Creates a new persistent collection.
    pub fn new(
        em: Option<&Arc<dyn EntityManagerInterface>>,
        type_class: Option<Arc<ClassMetadata>>,
        collection: ArrayCollection,
    ) -> Arc<Self> {
        Arc::new_cyclic(|this| Self {
            this: Weak::clone(this),
            em: Mutex::new(em.map(Arc::downgrade)),
            type_class,
            state: Mutex::new(State {
                collection,
                initialized: true,
                snapshot: PhpArray::new(),
                owner: None,
                association: None,
                back_ref_field_name: None,
                is_dirty: false,
            }),
        })
    }

    fn st(&self) -> MutexGuard<'_, State> {
        self.state.lock().ignore_poison()
    }

    /// `$this`: a caller of a PHP function holds the collection.
    fn this(&self) -> Result<Arc<Self>, Thrown> {
        self.this
            .upgrade()
            .ok_or_else(|| Thrown::new("Error", "The collection is being destroyed", 0))
    }

    fn em(&self) -> Option<Arc<dyn EntityManagerInterface>> {
        self.em
            .lock()
            .ignore_poison()
            .as_ref()
            .and_then(Weak::upgrade)
    }

    fn entity_manager(&self) -> Result<Arc<dyn EntityManagerInterface>, Thrown> {
        self.em().ok_or_else(no_em)
    }

    /// The collection as a property value.
    pub fn value(self: &Arc<Self>) -> Value {
        Value::Object(self.clone())
    }

    /// The collection behind a property value, when it is one.
    pub fn from_value(value: &Value) -> Option<Arc<Self>> {
        match value {
            Value::Object(object) => crate::collection_object::downcast(object),
            _ => None,
        }
    }

    /// `spl_object_id()` of the collection.
    pub fn oid(self: &Arc<Self>) -> usize {
        let object: Object = self.clone();
        object_id(&object)
    }

    /// Sets the collection's owning entity together with the
    /// `AssociationMapping` that describes the association between the owner
    /// and the elements of the collection.
    pub fn set_owner(&self, entity: &Object, assoc: &AssociationMapping) {
        let mut st = self.st();
        st.owner = Some(Arc::downgrade(entity));
        st.association = Some(assoc.clone());
        st.back_ref_field_name = if assoc.is_owning_side() {
            assoc.inversed_by.clone()
        } else {
            assoc.mapped_by.clone()
        };
    }

    /// Gets the collection owner.
    pub fn get_owner(&self) -> Option<Object> {
        self.st().owner.as_ref().and_then(Weak::upgrade)
    }

    pub fn get_type_class(&self) -> Option<&Arc<ClassMetadata>> {
        self.type_class.as_ref()
    }

    /// INTERNAL: Adds an element to a collection during hydration. This
    /// will automatically complete bidirectional associations in the case
    /// of a one-to-many association.
    #[allow(
        clippy::needless_pass_by_value,
        reason = "the collection takes the element, as PHP's method does"
    )]
    pub fn hydrate_add(&self, element: Value) -> Result<(), Thrown> {
        let (back_ref, is_one_to_many, owner) = {
            let mut st = self.st();
            st.collection.add(element.clone())?;
            (
                st.back_ref_field_name.clone(),
                st.association
                    .as_ref()
                    .is_some_and(AssociationMapping::is_one_to_many),
                st.owner.as_ref().and_then(Weak::upgrade),
            )
        };
        if let (Some(back_ref), true, Value::Object(element)) = (back_ref, is_one_to_many, &element)
            && !back_ref.is_empty()
        {
            let owner_value = owner.map_or(Value::Null, Value::Object);
            if let Some(type_class) = &self.type_class {
                type_class
                    .read()
                    .set_field_value(element, &back_ref, owner_value.clone())?;
            }
            self.entity_manager()?
                .get_unit_of_work()
                .set_original_entity_property(object_id(element), &back_ref, owner_value);
        }
        Ok(())
    }

    /// INTERNAL: Sets a keyed element in the collection during hydration.
    #[allow(
        clippy::needless_pass_by_value,
        reason = "the collection takes the element, as PHP's method does"
    )]
    pub fn hydrate_set(&self, key: Key, element: Value) -> Result<(), Thrown> {
        let (back_ref, is_one_to_many, owner) = {
            let mut st = self.st();
            st.collection.set(key, element.clone());
            (
                st.back_ref_field_name.clone(),
                st.association
                    .as_ref()
                    .is_some_and(AssociationMapping::is_one_to_many),
                st.owner.as_ref().and_then(Weak::upgrade),
            )
        };
        if let (Some(back_ref), true, Value::Object(element)) = (back_ref, is_one_to_many, &element)
            && !back_ref.is_empty()
            && let Some(type_class) = &self.type_class
        {
            type_class.read().set_field_value(
                element,
                &back_ref,
                owner.map_or(Value::Null, Value::Object),
            )?;
        }
        Ok(())
    }

    /// Initializes the collection by loading its contents from the
    /// database if the collection is not yet initialized.
    pub async fn initialize(self: &Arc<Self>) -> Result<(), Thrown> {
        {
            let st = self.st();
            if st.initialized || st.association.is_none() {
                return Ok(());
            }
        }
        self.do_initialize().await?;
        self.st().initialized = true;
        Ok(())
    }

    /// INTERNAL: Tells this collection to take a snapshot of its current
    /// state.
    pub fn take_snapshot(&self) {
        let mut st = self.st();
        st.snapshot = st.collection.to_array();
        st.is_dirty = false;
    }

    /// INTERNAL: Returns the last snapshot of the elements in the
    /// collection.
    pub fn get_snapshot(&self) -> PhpArray {
        self.st().snapshot.clone()
    }

    fn by_oid(array: &PhpArray) -> Vec<(Option<usize>, Value)> {
        array
            .values()
            .map(|v| match v {
                Value::Object(o) => (Some(object_id(o)), v.clone()),
                _ => (None, v.clone()),
            })
            .collect()
    }

    fn diff(left: &PhpArray, right: &PhpArray) -> Vec<Value> {
        // array_diff_key() over array_combine(array_map('spl_object_id', ...)):
        // later duplicates replace earlier ones under the same key.
        let right: Vec<Option<usize>> = Self::by_oid(right).into_iter().map(|(k, _)| k).collect();
        let mut seen: Vec<usize> = Vec::new();
        let mut out: Vec<(usize, Value)> = Vec::new();
        for (oid, value) in Self::by_oid(left) {
            let Some(oid) = oid else { continue };
            if right.contains(&Some(oid)) {
                continue;
            }
            if let Some(at) = seen.iter().position(|k| *k == oid) {
                out[at].1 = value;
                continue;
            }
            seen.push(oid);
            out.push((oid, value));
        }
        out.into_iter().map(|(_, v)| v).collect()
    }

    /// INTERNAL: getDeleteDiff: the elements of the snapshot that are no
    /// longer in the collection.
    pub fn get_delete_diff(&self) -> Vec<Value> {
        let st = self.st();
        Self::diff(&st.snapshot, &st.collection.to_array())
    }

    /// INTERNAL: getInsertDiff: the elements of the collection that are
    /// not in the snapshot.
    pub fn get_insert_diff(&self) -> Vec<Value> {
        let st = self.st();
        Self::diff(&st.collection.to_array(), &st.snapshot)
    }

    /// INTERNAL: Gets the association mapping of the collection.
    pub fn get_mapping(&self) -> Result<AssociationMapping, Thrown> {
        self.st().association.clone().ok_or_else(|| {
            Thrown::new(
                "UnexpectedValueException",
                "The underlying association mapping is null although it should not be",
                0,
            )
        })
    }

    /// Marks this collection as changed/dirty.
    fn changed(&self) {
        let mut st = self.st();
        if st.is_dirty {
            return;
        }
        st.is_dirty = true;
    }

    /// Gets a boolean flag indicating whether this collection is dirty
    /// which means its state needs to be synchronized with the database.
    pub fn is_dirty(&self) -> bool {
        self.st().is_dirty
    }

    /// Sets a boolean flag, indicating whether this collection is dirty.
    pub fn set_dirty(&self, dirty: bool) {
        self.st().is_dirty = dirty;
    }

    /// Sets the initialized flag of the collection, forcing it into that
    /// state.
    pub fn set_initialized(&self, initialized: bool) {
        self.st().initialized = initialized;
    }

    /// Is the lazy collection already initialized?
    pub fn is_initialized(&self) -> bool {
        self.st().initialized
    }

    /// Retrieves the wrapped Collection instance (a copy of its elements).
    pub fn unwrap(&self) -> PhpArray {
        self.st().collection.to_array()
    }

    /// Calls `visit` with the wrapped collection and the snapshot, and gives
    /// the owner. A collection that is locked is not visited.
    pub(crate) fn visit_contents(
        &self,
        visit: impl FnOnce(&mut ArrayCollection, &mut PhpArray),
    ) -> Option<Object> {
        let mut state = self.state.try_lock().ok()?;
        let State {
            collection,
            snapshot,
            owner,
            ..
        } = &mut *state;
        visit(collection, snapshot);
        owner.as_ref().and_then(Weak::upgrade)
    }

    /// The wrapped collection, for a change that does not go through the
    /// persistent collection (PHP's `$coll->unwrap()->...`).
    pub fn with_unwrapped<R>(&self, f: impl FnOnce(&mut ArrayCollection) -> R) -> R {
        f(&mut self.st().collection)
    }

    fn orphan_removal_applies(&self) -> bool {
        let st = self.st();
        st.association
            .as_ref()
            .is_some_and(|a| a.is_to_many() && a.orphan_removal)
            && st.owner.as_ref().and_then(Weak::upgrade).is_some()
    }

    /// `remove($key)`.
    pub async fn remove(self: &Arc<Self>, key: &Key) -> Result<Value, Thrown> {
        self.initialize().await?;
        let removed = self.st().collection.remove(key);
        if !removed.is_truthy() {
            return Ok(removed);
        }
        self.changed();
        if self.orphan_removal_applies()
            && let Value::Object(entity) = &removed
        {
            self.entity_manager()?
                .get_unit_of_work()
                .schedule_orphan_removal(entity);
        }
        Ok(removed)
    }

    /// `removeElement($element)`.
    pub async fn remove_element(self: &Arc<Self>, element: &Value) -> Result<bool, Thrown> {
        self.initialize().await?;
        let removed = self.st().collection.remove_element(element);
        if !removed {
            return Ok(removed);
        }
        self.changed();
        if self.orphan_removal_applies()
            && let Value::Object(entity) = element
        {
            self.entity_manager()?
                .get_unit_of_work()
                .schedule_orphan_removal(entity);
        }
        Ok(removed)
    }

    /// Whether the collection is not initialized and its association is
    /// `EXTRA_LAZY`.
    fn is_extra_lazy_uninitialized(&self) -> Result<bool, Thrown> {
        if self.is_initialized() {
            return Ok(false);
        }
        Ok(self.get_mapping()?.fetch == Some(FETCH_EXTRA_LAZY))
    }

    /// `$this->getUnitOfWork()->getCollectionPersister($this->getMapping())`.
    fn collection_persister(
        &self,
        em: &Arc<dyn EntityManagerInterface>,
    ) -> Result<Arc<dyn CollectionPersister>, Thrown> {
        em.get_unit_of_work()
            .get_collection_persister(&self.get_mapping()?)
    }

    /// `containsKey($key)`.
    pub async fn contains_key(self: &Arc<Self>, key: &Key) -> Result<bool, Thrown> {
        if self.is_extra_lazy_uninitialized()? && self.get_mapping()?.index_by.is_some() {
            if self.st().collection.contains_key(key) {
                return Ok(true);
            }
            let em = self.entity_manager()?;
            return self
                .collection_persister(&em)?
                .contains_key(self, key)
                .await;
        }
        self.initialize().await?;
        Ok(self.st().collection.contains_key(key))
    }

    /// `contains($element)`.
    pub async fn contains(self: &Arc<Self>, element: &Value) -> Result<bool, Thrown> {
        if self.is_extra_lazy_uninitialized()? {
            if self.st().collection.contains(element) {
                return Ok(true);
            }
            let Value::Object(element) = element else {
                return Err(Thrown::new(
                    "TypeError",
                    "Doctrine\\ORM\\Persisters\\Collection\\CollectionPersister::contains(): Argument #2 ($element) must be of type object",
                    0,
                ));
            };
            let em = self.entity_manager()?;
            return self
                .collection_persister(&em)?
                .contains(self, element)
                .await;
        }
        self.initialize().await?;
        Ok(self.st().collection.contains(element))
    }

    /// `get($key)`.
    pub async fn get(self: &Arc<Self>, key: &Key) -> Result<Value, Thrown> {
        if self.is_extra_lazy_uninitialized()?
            && let Some(index_by) = self.get_mapping()?.index_by
        {
            let em = self.entity_manager()?;
            if let Some(type_class) = &self.type_class {
                let (composite, is_identifier, name) = {
                    let info = type_class.read();
                    (
                        info.is_identifier_composite,
                        info.is_identifier(&index_by),
                        info.name.clone(),
                    )
                };
                if !composite && is_identifier {
                    return Ok(em
                        .find(&name, key.to_value())
                        .await?
                        .map_or(Value::Null, Value::Object));
                }
            }
            return Ok(self
                .collection_persister(&em)?
                .get(self, &key.to_value())
                .await?
                .map_or(Value::Null, Value::Object));
        }
        self.initialize().await?;
        Ok(self.st().collection.get(key))
    }

    /// `count()`.
    pub async fn count(self: &Arc<Self>) -> Result<usize, Thrown> {
        let extra_lazy = !self.is_initialized()
            && self
                .st()
                .association
                .as_ref()
                .is_some_and(|a| a.fetch == Some(FETCH_EXTRA_LAZY));
        if extra_lazy {
            let em = self.entity_manager()?;
            let count = self.collection_persister(&em)?.count(self).await?;
            let dirty = if self.is_dirty() {
                self.st().collection.count()
            } else {
                0
            };
            return Ok(usize::try_from(count).unwrap_or(0) + dirty);
        }
        self.initialize().await?;
        Ok(self.st().collection.count())
    }

    /// `set($key, $value)`.
    pub async fn set(self: &Arc<Self>, key: Key, value: Value) -> Result<(), Thrown> {
        self.initialize().await?;
        self.st().collection.set(key, value.clone());
        self.changed();
        if let (Value::Object(entity), Some(em)) = (&value, self.em()) {
            em.get_unit_of_work().cancel_orphan_removal(entity);
        }
        Ok(())
    }

    /// `add($value)`: does not initialize the collection.
    #[allow(
        clippy::needless_pass_by_value,
        reason = "the collection takes the element, as PHP's method does"
    )]
    pub fn add(&self, value: Value) -> Result<(), Thrown> {
        self.st().collection.add(value.clone())?;
        self.changed();
        if let (Value::Object(entity), Some(em)) = (&value, self.em()) {
            em.get_unit_of_work().cancel_orphan_removal(entity);
        }
        Ok(())
    }

    /// `isEmpty()`.
    pub async fn is_empty(self: &Arc<Self>) -> Result<bool, Thrown> {
        let empty = self.st().collection.is_empty();
        Ok(empty && self.count().await? == 0)
    }

    /// `clear()`.
    pub async fn clear(self: &Arc<Self>) -> Result<(), Thrown> {
        let initialized = self.is_initialized();
        if initialized && self.is_empty().await? {
            self.st().collection.clear();
            return Ok(());
        }
        let em = self.entity_manager()?;
        let uow = em.get_unit_of_work();
        let association = self.get_mapping()?;
        let has_owner = self.get_owner().is_some();
        if association.is_to_many() && association.orphan_removal && has_owner {
            self.initialize().await?;
            for element in self.unwrap().values() {
                if let Value::Object(entity) = element {
                    uow.schedule_orphan_removal(entity);
                }
            }
        }
        {
            let mut st = self.st();
            st.collection.clear();
            st.initialized = true; // direct call, {@link initialize()} is too expensive
        }
        if association.is_owning_side() && has_owner {
            self.changed();
            uow.schedule_collection_deletion(self);
            self.take_snapshot();
        }
        Ok(())
    }

    /// `first()`.
    pub async fn first(self: &Arc<Self>) -> Result<Value, Thrown> {
        if !self.is_dirty() && self.is_extra_lazy_uninitialized()? {
            let em = self.entity_manager()?;
            let slice = self
                .collection_persister(&em)?
                .slice(self, 0, Some(1))
                .await?;
            return Ok(slice.values().next().cloned().unwrap_or(Value::Bool(false)));
        }
        self.initialize().await?;
        Ok(self.st().collection.first())
    }

    /// `last()`.
    pub async fn last(self: &Arc<Self>) -> Result<Value, Thrown> {
        self.initialize().await?;
        Ok(self.st().collection.last())
    }

    /// `key()`: the key at the collection's internal pointer
    /// (`AbstractLazyCollection::key()` initializes the collection).
    pub async fn key(self: &Arc<Self>) -> Result<Option<Key>, Thrown> {
        self.initialize().await?;
        Ok(self.st().collection.key())
    }

    /// `current()`: the element at the collection's internal pointer
    /// (`AbstractLazyCollection::current()` initializes the collection).
    pub async fn current(self: &Arc<Self>) -> Result<Value, Thrown> {
        self.initialize().await?;
        Ok(self.st().collection.current())
    }

    /// `next()`: moves the internal pointer to the next element and returns
    /// it (`AbstractLazyCollection::next()` initializes the collection).
    pub async fn next(self: &Arc<Self>) -> Result<Value, Thrown> {
        self.initialize().await?;
        Ok(self.st().collection.next())
    }

    /// `slice($offset, $length)`.
    pub async fn slice(
        self: &Arc<Self>,
        offset: i64,
        length: Option<i64>,
    ) -> Result<PhpArray, Thrown> {
        if !self.is_dirty() && self.is_extra_lazy_uninitialized()? {
            let em = self.entity_manager()?;
            return self
                .collection_persister(&em)?
                .slice(self, offset, length)
                .await;
        }
        self.initialize().await?;
        Ok(self.st().collection.slice(offset, length))
    }

    /// Selects all elements from a selectable that match the expression
    /// and return a new collection containing these elements.
    pub async fn matching(self: &Arc<Self>, criteria: &Criteria) -> Result<Value, Thrown> {
        if self.is_dirty() {
            self.initialize().await?;
        }

        if self.is_initialized() {
            let matched = self.st().collection.matching(criteria)?;
            return Ok(ArrayCollectionObject::value(matched.to_array()));
        }

        let association = self.get_mapping()?;
        let em = self.entity_manager()?;
        if association.is_many_to_many() {
            let elements = self
                .collection_persister(&em)?
                .load_criteria(self, criteria)
                .await?;
            return Ok(ArrayCollectionObject::value(PhpArray::list(elements)));
        }

        let builder = Criteria::expr();
        let back_ref_field_name = self.st().back_ref_field_name.clone().unwrap_or_default();
        let owner_expression = builder.eq(
            &back_ref_field_name,
            self.get_owner().map_or(Value::Null, Value::Object),
        );
        let expression: php2rs_doctrine_collections::expr::Expression =
            match criteria.get_where_expression() {
                Some(expression) => builder
                    .and_x([expression.clone(), owner_expression.into()])?
                    .into(),
                None => owner_expression.into(),
            };

        let mut criteria = criteria.clone();
        criteria.r#where(expression);

        order_criteria_by_association(&mut criteria, &association);

        // `getEntityPersister()`: the cached persister when the target
        // entity is cached.
        let persister = em
            .get_unit_of_work()
            .get_entity_persister_interface(&association.target_entity)?;

        if association.fetch == Some(FETCH_EXTRA_LAZY) {
            return Ok(LazyCriteriaCollection::new(persister, criteria).value());
        }
        let elements = persister.load_criteria(&criteria).await?;
        Ok(ArrayCollectionObject::value(PhpArray::list(elements)))
    }

    /// `toArray()`.
    pub async fn to_array(self: &Arc<Self>) -> Result<PhpArray, Thrown> {
        self.initialize().await?;
        Ok(self.st().collection.to_array())
    }

    /// `getValues()`.
    pub async fn get_values(self: &Arc<Self>) -> Result<PhpArray, Thrown> {
        self.initialize().await?;
        Ok(self.st().collection.get_values())
    }

    /// `getKeys()`.
    pub async fn get_keys(self: &Arc<Self>) -> Result<PhpArray, Thrown> {
        self.initialize().await?;
        Ok(self.st().collection.get_keys())
    }

    /// `clone $collection` (`__clone()`): a new initialized collection with
    /// the elements, without an owner or snapshot, marked dirty.
    pub async fn clone_collection(self: &Arc<Self>) -> Result<Arc<Self>, Thrown> {
        let em = self.em();
        let elements = self.unwrap();
        let initialized = self.is_initialized();
        let association = self.st().association.clone();
        // `clone` copies the owner, which initialize() loads through.
        let owner = self.st().owner.clone();
        let copy = Self::new(
            em.as_ref(),
            self.type_class.clone(),
            ArrayCollection::new(elements),
        );
        {
            let mut st = copy.st();
            st.initialized = initialized;
            st.association = association;
            st.owner = owner;
        }
        copy.initialize().await?;
        {
            let mut st = copy.st();
            st.owner = None;
            st.snapshot = PhpArray::new();
        }
        copy.changed();
        Ok(copy)
    }

    /// The properties that `__sleep()` names: the `collection` (an
    /// `ArrayCollection` of the elements) and `initialized`.
    fn sleep(&self) -> PhpArray {
        let (elements, initialized) = {
            let st = self.st();
            (st.collection.to_array(), st.initialized)
        };
        let mut collection = PhpArray::new();
        collection.insert(ARRAY_COLLECTION_ELEMENTS, Value::Array(elements));
        let mut properties = PhpArray::new();
        properties.insert(
            COLLECTION_PROPERTY,
            Value::Object(Arc::new(GenericObject::new(
                crate::collection_object::ARRAY_COLLECTION,
                collection,
            ))),
        );
        properties.insert(INITIALIZED_PROPERTY, Value::Bool(initialized));
        properties
    }

    /// `serialize($collection)`, with `__sleep()`.
    pub fn serialize(&self) -> php_value::PhpString {
        php_value::serialize::serialize(&Value::Object(Arc::new(GenericObject::new(
            CLASS,
            self.sleep(),
        ))))
    }

    /// `unserialize($data, ['allowed_classes' => ...])` of a serialized
    /// collection: `classes` are the classes its elements may have. The
    /// collection is woken up by `__wakeup()`, so it has no entity manager,
    /// owner or association. `None` when the data is not a collection.
    pub fn unserialize(data: &[u8], classes: &php_value::serialize::Classes) -> Option<Arc<Self>> {
        let mut classes = classes.clone();
        classes
            .allow(CLASS)
            .allow(crate::collection_object::ARRAY_COLLECTION);
        let Value::Object(object) = php_value::serialize::unserialize(
            data,
            &classes,
            &php_value::constants::Registry::default(),
        )?
        else {
            return None;
        };
        if !object.class().eq_ignore_ascii_case(CLASS) {
            return None;
        }
        Self::woken_up(&object.properties())
    }

    /// The collection with the serialized `properties`, after `__wakeup()`.
    /// `None` when they have no inner collection.
    fn woken_up(properties: &PhpArray) -> Option<Arc<Self>> {
        let Some(Value::Object(inner)) = properties.get(&Key::from(COLLECTION_PROPERTY)) else {
            return None;
        };
        let elements = match downcast::<ArrayCollectionObject>(inner) {
            Some(inner) => inner.lock().to_array(),
            None => match inner
                .properties()
                .get(&Key::from(ARRAY_COLLECTION_ELEMENTS))
            {
                Some(Value::Array(elements)) => elements.clone(),
                _ => PhpArray::new(),
            },
        };
        let initialized = properties
            .get(&Key::from(INITIALIZED_PROPERTY))
            .is_some_and(Value::is_truthy);
        let collection = Self::new(None, None, ArrayCollection::new(elements));
        collection.set_initialized(initialized);
        collection.wakeup();
        Some(collection)
    }

    /// `__wakeup()`: an unserialized collection has no entity manager.
    pub fn wakeup(&self) {
        *self.em.lock().ignore_poison() = None;
    }

    async fn do_initialize(self: &Arc<Self>) -> Result<(), Thrown> {
        // Has NEW objects added through add(). Remember them.
        let newly_added_dirty_objects = if self.is_dirty() {
            self.unwrap()
        } else {
            PhpArray::new()
        };
        self.st().collection.clear();
        self.entity_manager()?
            .get_unit_of_work()
            .load_collection(self)
            .await?;
        self.take_snapshot();
        if !newly_added_dirty_objects.is_empty() {
            self.restore_new_objects_in_dirty_collection(&newly_added_dirty_objects)?;
        }
        Ok(())
    }

    /// The collection was dirty: the objects added before the
    /// initialization that the database did not give back are added again.
    fn restore_new_objects_in_dirty_collection(
        &self,
        new_objects: &PhpArray,
    ) -> Result<(), Thrown> {
        let loaded = self.unwrap();
        let loaded_oids: Vec<usize> = loaded
            .values()
            .filter_map(|v| match v {
                Value::Object(o) => Some(object_id(o)),
                _ => None,
            })
            .collect();
        let not_loaded = Self::diff(new_objects, &loaded);
        let _ = loaded_oids;
        if !not_loaded.is_empty() {
            let mut st = self.st();
            for object in not_loaded {
                st.collection.add(object)?;
            }
            st.is_dirty = true;
        }
        Ok(())
    }
}

/// `CompatOrderings::orderCriteriaByAssociation()` (collections 3.1): the
/// criteria's orderings, or else the association's `orderBy`.
fn order_criteria_by_association(criteria: &mut Criteria, association: &AssociationMapping) {
    if !criteria.get_orderings().is_empty() {
        let orderings = criteria.get_orderings();
        criteria.order_by(orderings);
        return;
    }
    let orderings: Vec<(String, SortDirection)> = association
        .order_by()
        .iter()
        .map(|(field, order)| {
            let direction = match order {
                Value::Object(o) if o.class().ends_with("SortDirection") => {
                    match o.property(b"name").map(|n| to_text(&n)).as_deref() {
                        Some("Ascending") => SortDirection::Ascending,
                        _ => SortDirection::Descending,
                    }
                }
                other => {
                    if to_text(other).eq_ignore_ascii_case("ASC") {
                        SortDirection::Ascending
                    } else {
                        SortDirection::Descending
                    }
                }
            };
            (crate::utility::key_text(field), direction)
        })
        .collect();
    criteria.order_by(orderings);
}

/// The methods that only this collection has.
const OWN_METHODS: [&str; 11] = [
    "isInitialized",
    "setInitialized",
    "initialize",
    "getOwner",
    "isDirty",
    "setDirty",
    "takeSnapshot",
    "getSnapshot",
    "getDeleteDiff",
    "getInsertDiff",
    "unwrap",
];

impl PersistentCollection {
    /// `$collection->$name(...$arguments)` for [`OWN_METHODS`].
    fn call_own_method(&self, name: &str, arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        let method = OWN_METHODS
            .into_iter()
            .find(|method| method.eq_ignore_ascii_case(name))?;
        let flag = || arguments.first().is_some_and(Value::is_truthy);
        Some(Ok(match method {
            "isInitialized" => self.is_initialized().into(),
            "setInitialized" => {
                self.set_initialized(flag());
                Value::Null
            }
            "initialize" => {
                let initialized = self.this().and_then(|this| run_now(this.initialize()));
                return Some(initialized.map(|()| Value::Null));
            }
            "getOwner" => self.get_owner().map_or(Value::Null, Value::Object),
            "isDirty" => self.is_dirty().into(),
            "setDirty" => {
                self.set_dirty(flag());
                Value::Null
            }
            "takeSnapshot" => {
                self.take_snapshot();
                Value::Null
            }
            "getSnapshot" => self.get_snapshot().into(),
            "getDeleteDiff" => PhpArray::list(self.get_delete_diff()).into(),
            "getInsertDiff" => PhpArray::list(self.get_insert_diff()).into(),
            "unwrap" => Value::Object(ArrayCollectionObject::new(self.unwrap())),
            _ => return None,
        }))
    }
}

/// Lets each `unserialize()` that allows all classes make the collections of
/// an entity ([`PersistentCollection`] and `ArrayCollection`).
///
/// In PHP the autoloader finds them, for example for the user that the
/// Security component keeps in the session.
pub fn declare_unserialize() {
    php_value::serialize::declare_class(
        CLASS,
        Arc::new(|properties: PhpArray| {
            let collection = PersistentCollection::woken_up(&properties).unwrap_or_else(|| {
                PersistentCollection::new(None, None, ArrayCollection::default())
            });
            Ok(collection as Object)
        }),
    );
    php2rs_doctrine_collections::object::declare_unserialize();
}

impl PhpObject for PersistentCollection {
    fn class(&self) -> &str {
        CLASS
    }

    /// `(array) $collection`: `AbstractLazyCollection`'s `$collection`
    /// (an `ArrayCollection` of the elements) and `$initialized`, then the
    /// collection's private properties in declaration order. `$em`,
    /// `$typeClass` and `$association` are [`crate::php_view`] objects.
    fn properties(&self) -> PhpArray {
        let mut properties = PhpArray::new();
        {
            let st = self.st();
            let mut collection = PhpArray::new();
            collection.insert(
                ARRAY_COLLECTION_ELEMENTS,
                Value::Array(st.collection.to_array()),
            );
            properties.insert(
                COLLECTION_PROPERTY,
                Value::Object(Arc::new(GenericObject::new(
                    crate::collection_object::ARRAY_COLLECTION,
                    collection,
                ))),
            );
            properties.insert(INITIALIZED_PROPERTY, Value::Bool(st.initialized));
            properties.insert(
                private_property("snapshot"),
                Value::Array(st.snapshot.clone()),
            );
            properties.insert(
                private_property("owner"),
                st.owner
                    .as_ref()
                    .and_then(Weak::upgrade)
                    .map_or(Value::Null, Value::Object),
            );
            properties.insert(
                private_property("association"),
                st.association.as_ref().map_or(Value::Null, |association| {
                    Value::Object(crate::php_view::association_mapping_object(
                        association.class_name(),
                    ))
                }),
            );
            properties.insert(
                private_property("backRefFieldName"),
                st.back_ref_field_name
                    .as_deref()
                    .map_or(Value::Null, Value::from),
            );
            properties.insert(private_property("isDirty"), Value::Bool(st.is_dirty));
        }
        properties.insert(
            private_property("em"),
            self.em()
                .map_or(Value::Null, |em| Value::Object(em.php_object())),
        );
        properties.insert(
            private_property("typeClass"),
            self.type_class.as_ref().map_or(Value::Null, |_| {
                Value::Object(crate::php_view::class_metadata_object())
            }),
        );
        properties
    }

    /// `serialize()` writes only what `__sleep()` names.
    fn magic_serialize(&self) -> Option<PhpArray> {
        Some(self.sleep())
    }

    fn instance_of(&self, class: &str) -> bool {
        [
            CLASS,
            ABSTRACT_LAZY_COLLECTION,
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
        let methods = METHODS.iter().chain(&OWN_METHODS);
        methods.map(|&method| method.to_owned()).collect()
    }

    /// `$collection->$name(...$arguments)`, which loads it when it must.
    fn call_method(&self, name: &str, arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        if let Some(result) = self.call_own_method(name, arguments) {
            return Some(result);
        }
        let call = MethodCall::new(CLASS, name, arguments)?;
        Some(call.and_then(|call| {
            let mut collection = CollectionRef::Persistent(self.this()?);
            call.apply(&mut collection)
        }))
    }

    /// `count($collection)`: `count()`, a `COUNT` query for an extra-lazy
    /// collection that is not loaded. A synchronous caller: see
    /// [`run_now`].
    fn php_count(&self) -> Option<Result<i64, Thrown>> {
        Some(self.this().and_then(|this| {
            run_now(this.count()).map(|count| i64::try_from(count).unwrap_or(i64::MAX))
        }))
    }

    /// `foreach ($collection as ...)`: `getIterator()` loads it.
    fn traverse(&self) -> Option<Result<Vec<(Value, Value)>, Thrown>> {
        Some(
            self.this()
                .and_then(|this| run_now(this.to_array()))
                .map(|elements| pairs(&elements)),
        )
    }

    /// `$collection[$offset]`: `offsetGet()` calls `get($offset)`.
    fn offset_get(&self, offset: &Value) -> Option<Result<Value, Thrown>> {
        Some(key_argument(CLASS, "get", offset).and_then(|key| run_now(self.this()?.get(&key))))
    }

    /// `isset($collection[$offset])`: `offsetExists()` calls
    /// `containsKey($offset)`, whose own parameter is `mixed`: the parent's
    /// refuses other keys.
    fn offset_exists(&self, offset: &Value) -> Option<Result<bool, Thrown>> {
        Some(
            key_argument(ABSTRACT_LAZY_COLLECTION, "containsKey", offset)
                .and_then(|key| run_now(self.this()?.contains_key(&key))),
        )
    }

    /// `$collection[$offset] = $value`: `offsetSet()` calls `add($value)`
    /// for a `null` offset, else `set($offset, $value)`.
    fn offset_set(&self, offset: Option<&Value>, value: Value) -> Option<Result<(), Thrown>> {
        Some(match offset {
            None | Some(Value::Null) => self.add(value),
            Some(offset) => key_argument(CLASS, "set", offset)
                .and_then(|key| run_now(self.this()?.set(key, value))),
        })
    }

    /// `unset($collection[$offset])`: `offsetUnset()` calls
    /// `remove($offset)`.
    fn offset_unset(&self, offset: &Value) -> Option<Result<(), Thrown>> {
        Some(
            key_argument(CLASS, "remove", offset)
                .and_then(|key| run_now(self.this()?.remove(&key)))
                .map(drop),
        )
    }
}
