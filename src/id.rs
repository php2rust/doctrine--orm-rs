//! The identifier generators `ClassMetadata::$idGenerator` holds.
//!
//! The ORM's own `Doctrine\ORM\Id` classes are the [`IdGenerator`] variants:
//! the generator's class and its settings, as `ClassMetadataFactory`
//! configures them. A custom generator (`#[CustomIdGenerator]`) is an
//! object, as in PHP: an [`AbstractIdGenerator`] instance that may hold
//! services (Symfony's `UlidGenerator` holds its `UlidFactory`). The
//! metadata factory builds it with `new $class()` from the constructor
//! registered for its class; a bundle can also set an instance its
//! container built ([`IdGenerator::custom`], as `DoctrineBundle`'s
//! `ClassMetadataFactory` does).
//!
//! `AssignedGenerator` generates through the unit of work;
//! `SequenceGenerator` allocates its values from the connection.
//!
//! Upstream: doctrine/orm src/Id/AssignedGenerator.php src/Id/SequenceGenerator.php
//! Upstream: doctrine/orm src/Id/AbstractIdGenerator.php src/Id/BigIntegerIdentityGenerator.php src/Id/IdentityGenerator.php

use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::sync::{Arc, LazyLock, OnceLock, RwLock};

use php2rs_compatibility_tools::value as php_value;
use php2rs_compatibility_tools::value::constants::Registry;
use php2rs_compatibility_tools::value::serialize::{self, Classes};
use php2rs_compatibility_tools::value::{
    Key, Object, PhpArray, PhpString, Thrown, Value, php_array,
};

use crate::entity_manager_interface::EntityManagerInterface;
use crate::poison::IgnorePoison;

/// `Doctrine\ORM\Id\AbstractIdGenerator`: a generator object, which a
/// custom generator class extends.
///
/// A closure or function `Fn(&dyn EntityManagerInterface,
/// Option<&Object>) -> Result<Value, Thrown>` is a pre-insert generator
/// whose `generateId()` is its body.
pub trait AbstractIdGenerator: Send + Sync {
    /// `generateId($em, $entity)`: generates an identifier for an entity.
    ///
    /// # Errors
    ///
    /// What the generator throws.
    fn generate_id(
        &self,
        em: &dyn EntityManagerInterface,
        entity: Option<&Object>,
    ) -> Result<Value, Thrown>;

    /// `isPostInsertGenerator()`: whether the identifier is generated
    /// after the entity's row is inserted. `false`, as upstream.
    fn is_post_insert_generator(&self) -> bool {
        false
    }

    /// The properties that `serialize()` writes of the generator, with PHP's
    /// names (`"\0Class\0name"` for a private one): a metadata cache keeps
    /// the generator with the metadata of its entity. `None` for a generator
    /// that cannot be serialized.
    ///
    /// The cache makes the generator again with `new $class()`
    /// ([`register_custom_generator_class`]), or from these properties
    /// ([`register_serialized_generator`]).
    fn serialized_properties(&self) -> Option<PhpArray> {
        Some(PhpArray::new())
    }
}

impl<F> AbstractIdGenerator for F
where
    F: Fn(&dyn EntityManagerInterface, Option<&Object>) -> Result<Value, Thrown> + Send + Sync,
{
    fn generate_id(
        &self,
        em: &dyn EntityManagerInterface,
        entity: Option<&Object>,
    ) -> Result<Value, Thrown> {
        self(em, entity)
    }
}

/// A custom generator object held by [`IdGenerator::Custom`]. Two are
/// equal when they are the same object (PHP's `===`): a subclass inherits
/// its parent's instance.
#[derive(Clone)]
pub struct CustomIdGenerator(pub Arc<dyn AbstractIdGenerator>);

impl CustomIdGenerator {
    /// The generator object.
    pub fn instance(&self) -> &Arc<dyn AbstractIdGenerator> {
        &self.0
    }
}

impl fmt::Debug for CustomIdGenerator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("CustomIdGenerator")
            .field(&Arc::as_ptr(&self.0).cast::<()>())
            .finish()
    }
}

impl PartialEq for CustomIdGenerator {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for CustomIdGenerator {}

/// `AbstractIdGenerator::class`.
pub const ABSTRACT_ID_GENERATOR: &str = "Doctrine\\ORM\\Id\\AbstractIdGenerator";

/// A generator object as a PHP value: a container's id generator service
/// (`$object instanceof AbstractIdGenerator`), of its class.
#[derive(Clone)]
pub struct IdGeneratorObject {
    class: String,
    generator: Arc<dyn AbstractIdGenerator>,
}

impl IdGeneratorObject {
    /// The generator, an object of `class`, as a PHP value.
    pub fn value(class: impl Into<String>, generator: Arc<dyn AbstractIdGenerator>) -> Value {
        Value::Object(Arc::new(Self {
            class: class.into(),
            generator,
        }))
    }

    /// The generator a value holds, and its class: `None` when the value
    /// is no generator object.
    pub fn of(value: &Value) -> Option<(&str, &Arc<dyn AbstractIdGenerator>)> {
        let object = value.as_object()?.downcast_ref::<Self>()?;
        Some((object.class.as_str(), &object.generator))
    }
}

impl fmt::Debug for IdGeneratorObject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.class)
    }
}

impl php_value::PhpObject for IdGeneratorObject {
    fn class(&self) -> &str {
        &self.class
    }

    fn properties(&self) -> php_value::PhpArray {
        php_value::PhpArray::new()
    }

    fn instance_of(&self, class: &str) -> bool {
        class
            .trim_start_matches('\\')
            .eq_ignore_ascii_case(ABSTRACT_ID_GENERATOR)
    }

    fn methods(&self) -> Vec<String> {
        vec!["generateId".to_owned(), "isPostInsertGenerator".to_owned()]
    }

    /// `isPostInsertGenerator()`; `generateId()` takes the entity
    /// manager, which is no PHP value here: call the generator.
    fn call_method(&self, name: &str, arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        let _ = arguments;
        name.eq_ignore_ascii_case("isPostInsertGenerator")
            .then(|| Ok(Value::Bool(self.generator.is_post_insert_generator())))
    }
}

/// The `new $class()` of a custom generator class.
type Constructor = Arc<dyn Fn() -> Arc<dyn AbstractIdGenerator> + Send + Sync>;

fn custom_generators() -> &'static RwLock<HashMap<String, Constructor>> {
    static GENERATORS: OnceLock<RwLock<HashMap<String, Constructor>>> = OnceLock::new();
    GENERATORS.get_or_init(Default::default)
}

fn key(class_name: &str) -> String {
    class_name.trim_start_matches('\\').to_ascii_lowercase()
}

/// Register a custom pre-insert generator by its PHP class name: the
/// class's `generateId()`. Every `new $class()` gives this one object, so
/// what the closure captures is shared, as a container's service is.
pub fn register_custom_generator(
    class_name: &str,
    generator: impl Fn(&dyn EntityManagerInterface, Option<&Object>) -> Result<Value, Thrown>
    + Send
    + Sync
    + 'static,
) {
    let generator: Arc<dyn AbstractIdGenerator> = Arc::new(generator);
    register_custom_generator_class(class_name, move || Arc::clone(&generator));
}

/// Register the constructor of a custom generator class: the metadata
/// factory's `new $definition['class']()` calls it once for each class
/// whose metadata it completes.
pub fn register_custom_generator_class(
    class_name: &str,
    constructor: impl Fn() -> Arc<dyn AbstractIdGenerator> + Send + Sync + 'static,
) {
    custom_generators()
        .write()
        .ignore_poison()
        .insert(key(class_name), Arc::new(constructor));
    SERIALIZED_GENERATORS
        .write()
        .ignore_poison()
        .add_class(class_name);
}

/// Builds a generator from its serialized properties.
type Restore = Arc<dyn Fn(&PhpArray) -> Option<Arc<dyn AbstractIdGenerator>> + Send + Sync>;

/// The generators that a metadata cache makes from their properties.
#[derive(Default)]
struct SerializedGenerators {
    restore: HashMap<String, Restore>,
    /// The names of their classes and of the classes of their properties.
    classes: BTreeSet<String>,
}

impl SerializedGenerators {
    fn add_class(&mut self, class: &str) {
        let class = class.trim_start_matches('\\');
        self.classes.insert(class.to_owned());
        #[cfg(feature = "symfony-cache")]
        crate::cache::register_object_class(class);
    }
}

static SERIALIZED_GENERATORS: LazyLock<RwLock<SerializedGenerators>> =
    LazyLock::new(Default::default);

/// Registers how a metadata cache makes a generator of `class_name` again.
///
/// `restore` takes the
/// [`serialized_properties()`](AbstractIdGenerator::serialized_properties).
/// `property_classes` are the classes of the objects in these properties:
/// they come back with their class and properties only.
pub fn register_serialized_generator(
    class_name: &str,
    property_classes: &[&str],
    restore: impl Fn(&PhpArray) -> Option<Arc<dyn AbstractIdGenerator>> + Send + Sync + 'static,
) {
    let mut generators = SERIALIZED_GENERATORS.write().ignore_poison();
    generators
        .restore
        .insert(key(class_name), Arc::new(restore));
    for class in property_classes.iter().chain([&class_name]) {
        generators.add_class(class);
    }
}

/// The classes of the registered generators and of their properties.
pub(crate) fn serialized_generator_classes() -> Vec<String> {
    let generators = SERIALIZED_GENERATORS.read().ignore_poison();
    generators.classes.iter().cloned().collect()
}

/// `new $class()` of a registered custom generator class, or `None` when
/// no Rust implementation is registered for it.
pub fn new_custom_generator(class_name: &str) -> Option<Arc<dyn AbstractIdGenerator>> {
    let constructor = custom_generators()
        .read()
        .ignore_poison()
        .get(&key(class_name))
        .cloned()?;
    Some(constructor())
}

/// `Doctrine\ORM\Id\AbstractIdGenerator` and its subclasses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdGenerator {
    /// `Doctrine\ORM\Id\AssignedGenerator`.
    Assigned,
    /// `Doctrine\ORM\Id\IdentityGenerator`.
    Identity,
    /// `Doctrine\ORM\Id\BigIntegerIdentityGenerator`.
    BigIntegerIdentity,
    /// `Doctrine\ORM\Id\SequenceGenerator`.
    Sequence {
        sequence_name: String,
        allocation_size: i64,
    },
    /// An object of a custom generator class (`#[CustomIdGenerator]`).
    /// `instance` is `None` when the class has no registered Rust
    /// implementation yet; the unit of work then builds one when it
    /// generates.
    Custom {
        class: String,
        instance: Option<CustomIdGenerator>,
    },
}

impl IdGenerator {
    /// A custom generator object (`$class->setIdGenerator($generator)`
    /// with an instance a container built).
    pub fn custom(class: impl Into<String>, instance: Arc<dyn AbstractIdGenerator>) -> Self {
        Self::Custom {
            class: class.into(),
            instance: Some(CustomIdGenerator(instance)),
        }
    }

    /// `$class->setIdGenerator($value)` with a container's generator
    /// service ([`IdGeneratorObject`]): `None` for a value that is none.
    pub fn from_service(value: &Value) -> Option<Self> {
        let (class, generator) = IdGeneratorObject::of(value)?;
        Some(Self::custom(class, Arc::clone(generator)))
    }

    /// A custom generator of the class, built with `new $class()` when the
    /// class has a registered implementation.
    pub fn new_custom(class: impl Into<String>) -> Self {
        let class = class.into();
        let instance = new_custom_generator(&class).map(CustomIdGenerator);
        Self::Custom { class, instance }
    }

    /// The custom generator that a cache had with these properties.
    pub(crate) fn restored(class: &str, properties: &PhpArray) -> Self {
        let restore = SERIALIZED_GENERATORS
            .read()
            .ignore_poison()
            .restore
            .get(&key(class))
            .cloned();
        restore.and_then(|restore| restore(properties)).map_or_else(
            || Self::new_custom(class),
            |generator| Self::custom(class, generator),
        )
    }

    /// The custom generator's object: its own, or a new one of its class.
    pub fn custom_instance(&self) -> Option<Arc<dyn AbstractIdGenerator>> {
        match self {
            Self::Custom {
                instance: Some(instance),
                ..
            } => Some(Arc::clone(instance.instance())),
            Self::Custom {
                class,
                instance: None,
            } => new_custom_generator(class),
            _ => None,
        }
    }

    /// The generator's class name.
    pub fn class_name(&self) -> &str {
        match self {
            Self::Assigned => "Doctrine\\ORM\\Id\\AssignedGenerator",
            Self::Identity => "Doctrine\\ORM\\Id\\IdentityGenerator",
            Self::BigIntegerIdentity => "Doctrine\\ORM\\Id\\BigIntegerIdentityGenerator",
            Self::Sequence { .. } => "Doctrine\\ORM\\Id\\SequenceGenerator",
            Self::Custom { class, .. } => class,
        }
    }

    /// `isPostInsertGenerator()`.
    pub fn is_post_insert_generator(&self) -> bool {
        match self {
            Self::Identity | Self::BigIntegerIdentity => true,
            Self::Custom { .. } => self
                .custom_instance()
                .is_some_and(|generator| generator.is_post_insert_generator()),
            _ => false,
        }
    }

    /// `generateId()` of a post-insert generator, from the connection's
    /// `lastInsertId()`: `IdentityGenerator` gives `(int)`,
    /// `BigIntegerIdentityGenerator` gives `(string)` (so ids beyond the
    /// int range keep their digits). Other generators keep the value.
    pub fn post_insert_id(&self, last_insert_id: &Value) -> Value {
        match self {
            Self::Identity => Value::Int(php_value::numeric::int_cast(last_insert_id)),
            Self::BigIntegerIdentity => last_insert_id
                .to_php_string()
                .map_or_else(|| last_insert_id.clone(), Value::String),
            _ => last_insert_id.clone(),
        }
    }
}

/// Special generator for application-assigned identifiers (doesn't
/// really generate anything).
#[derive(Debug, Clone, Copy, Default)]
pub struct AssignedGenerator;

impl AssignedGenerator {
    pub fn new() -> Self {
        Self
    }

    /// Returns the identifier assigned to the given entity.
    #[expect(
        clippy::unused_self,
        reason = "an instance method in PHP; callers keep its call shape"
    )]
    pub fn generate_id(
        self,
        em: &dyn EntityManagerInterface,
        entity: &Object,
    ) -> Result<PhpArray, Thrown> {
        em.get_unit_of_work().generate_assigned_id(em, entity)
    }
}

/// Represents an ID generator that uses a database sequence.
#[derive(Debug)]
pub struct SequenceGenerator {
    sequence_name: String,
    allocation_size: i64,
    /// `$nextValue` and `$maxValue`.
    values: std::sync::Mutex<(i64, Option<i64>)>,
}

impl SequenceGenerator {
    /// Initializes a new sequence generator.
    pub fn new(sequence_name: impl Into<String>, allocation_size: i64) -> Self {
        Self {
            sequence_name: sequence_name.into(),
            allocation_size,
            values: std::sync::Mutex::new((0, None)),
        }
    }

    fn values(&self) -> std::sync::MutexGuard<'_, (i64, Option<i64>)> {
        self.values.lock().ignore_poison()
    }

    /// `generateId($em, $entity)`.
    pub async fn generate_id(
        &self,
        em: &dyn EntityManagerInterface,
        _entity: Option<&Object>,
    ) -> Result<i64, Thrown> {
        let (next_value, max_value) = *self.values();
        if max_value.is_none_or(|max_value| next_value == max_value) {
            // Allocate new values
            let connection = em.get_connection();
            let sql = connection
                .get_database_platform()
                .await
                .map_err(|e| crate::exception::from_dbal(&e))?
                .get_sequence_next_val_sql(&self.sequence_name)
                .map_err(|e| crate::exception::from_dbal(&e))?;

            let fetched = connection
                .fetch_one(
                    &sql,
                    &PhpArray::new(),
                    &php2rs_doctrine_dbal::ParameterTypes::new(),
                )
                .await
                .map_err(|e| crate::exception::from_dbal(&e))?
                .unwrap_or(Value::Bool(false));
            let next_value = php_value::ops::to_int(&fetched);
            *self.values() = (next_value, Some(next_value + self.allocation_size));
        }

        let mut values = self.values();
        let id = values.0;
        values.0 += 1;
        Ok(id)
    }

    /// Gets the maximum value of the currently allocated bag of values.
    pub fn get_current_max_value(&self) -> Option<i64> {
        self.values().1
    }

    /// Gets the next value that will be returned by `generate()`.
    pub fn get_next_value(&self) -> i64 {
        self.values().0
    }

    /// `serialize()` (deprecated): `serialize($this->__serialize())`.
    pub fn serialize(&self) -> PhpString {
        crate::deprecations::trigger(SERIALIZABLE_DEPRECATION, || {
            serializable_message("serialize", "__serialize")
        });
        serialize::serialize(&Value::Array(self.magic_serialize()))
    }

    /// `__serialize()`: the allocated values are not part of it.
    pub fn magic_serialize(&self) -> PhpArray {
        php_array![
            "allocationSize" => self.allocation_size,
            "sequenceName" => self.sequence_name.as_str(),
        ]
    }

    /// `unserialize($serialized)` (deprecated).
    ///
    /// # Errors
    ///
    /// The `TypeError` of data that is not `__serialize()`'s.
    pub fn unserialize(&mut self, serialized: &[u8]) -> Result<(), Thrown> {
        crate::deprecations::trigger(SERIALIZABLE_DEPRECATION, || {
            serializable_message("unserialize", "__unserialize")
        });
        let data = serialize::unserialize(serialized, &Classes::new(), &Registry::empty());
        let Some(Value::Array(data)) = data else {
            return Err(wrong_data());
        };
        self.magic_unserialize(&data)
    }

    /// `__unserialize($data)`.
    ///
    /// # Errors
    ///
    /// The `TypeError` of data that is not `__serialize()`'s.
    pub fn magic_unserialize(&mut self, data: &PhpArray) -> Result<(), Thrown> {
        let (Some(Value::String(sequence_name)), Some(&Value::Int(allocation_size))) = (
            data.get(&Key::from("sequenceName")),
            data.get(&Key::from("allocationSize")),
        ) else {
            return Err(wrong_data());
        };
        self.sequence_name = sequence_name.to_string_lossy().into_owned();
        self.allocation_size = allocation_size;
        Ok(())
    }
}

const SERIALIZABLE_DEPRECATION: &str = "https://github.com/doctrine/orm/pull/11468";

fn serializable_message(method: &str, instead: &str) -> String {
    const CLASS: &str = "Doctrine\\ORM\\Id\\SequenceGenerator";
    format!(
        "{CLASS}::{method}() is deprecated, use {instead}() instead. {CLASS} won't implement the Serializable interface anymore in ORM 4."
    )
}

fn wrong_data() -> Thrown {
    Thrown::new(
        "TypeError",
        "The data is not that of a serialized Doctrine\\ORM\\Id\\SequenceGenerator",
        0,
    )
}
