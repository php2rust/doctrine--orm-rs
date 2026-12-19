//! An object of a class declared in persistence's class registry
//! (`php_reflection::register_class`).
//!
//! It stands in for the instances of the PHP classes the ORM maps: its
//! properties are those the class and its parents declare, initialized to their
//! defaults (typed properties without a default stay uninitialized), as
//! `Instantiator::instantiate()` creates an object without calling its
//! constructor. Reflection reads and writes them through
//! `php_reflection::ReflectionObject`.
//!
//! An object may be one of PHP 8.4's native lazy ghosts:
//! [`EntityObject::new_lazy_ghost`] makes one,
//! [`EntityObject::reset_as_lazy_ghost`] turns an object back into one, and
//! the first access to a property that is still lazy runs the initializer.
//! The object counts as initialized while its initializer runs. The
//! `DocumentObject` of php2rust/doctrine--mongodb-odm-rs has the same
//! methods.
//!
//! When a class redeclares a private property of a parent, the object has a
//! value for each, as in PHP. The child's goes by the property's name, the
//! parent's by PHP's `(array)` key for it, `"\0Parent\0name"`, in every
//! method here; `ReflectionProperty` finds the right one.
//!
//! Upstream: doctrine/orm src/Proxy/InternalProxy.php

use std::borrow::Cow;
use std::sync::{Arc, Mutex, RwLock, Weak};

use php_value::lazy_properties::LazyProperties;
use php_value::{Object, PhpArray, PhpObject, Thrown, Value};
use php2rust_doctrine_collections::reflection::RawProperties;
use php2rust_doctrine_persistence::php_reflection::{
    self, ReflectionObject, ReflectionProperty, register_reflection_object,
};
use php2rust_doctrine_persistence::proxy::Proxy;

use crate::poison::IgnorePoison;

/// The proxy state of an object whose class implements
/// `Doctrine\ORM\Proxy\InternalProxy`.
#[derive(Debug, Default)]
struct ProxyState {
    initialized: bool,
    /// How many times `__setInitialized()` was called.
    set_initialized_calls: u64,
}

/// The declared properties of an object, in order; `None` is an
/// uninitialized typed property (or one that is still lazy).
type Properties = Vec<(String, Option<Value>)>;

/// A lazy ghost's initializer (`newLazyGhost($initializer)`): it gets the
/// object and loads its state.
pub type Initializer = Arc<dyn Fn(&Object) -> Result<(), Thrown> + Send + Sync>;

/// Who loads a lazy ghost.
#[derive(Clone)]
enum Loader {
    /// The initializer its maker gave it.
    Own(Initializer),
    /// The entity manager that made it (`ProxyFactory::getProxy()`), which
    /// can also load it asynchronously (`UnitOfWork::initialize_object()`).
    /// The initializer loads it where a property is read.
    Manager(Initializer),
}

/// The lazy ghost state of an object (none for an ordinary object).
#[derive(Default)]
struct Ghost {
    lazy: LazyProperties,
    /// What loads the object; set while it is an uninitialized ghost.
    loader: Option<Loader>,
    /// The initializer is running: the object is not lazy meanwhile.
    initializing: bool,
}

/// An instance of a registered class.
pub struct EntityObject {
    class: String,
    /// The object itself, for `$this` in the bodies of its methods.
    this: Weak<Self>,
    properties: RwLock<Properties>,
    /// Whether a class and a parent both declare a private property of the
    /// same name.
    has_shadowed: bool,
    /// The `readonly` properties, with the class that declares each.
    readonly: Vec<(String, String)>,
    proxy: Option<RwLock<ProxyState>>,
    ghost: Mutex<Ghost>,
}

/// PHP's `(array)` key for the private property `$name` of `$class`.
fn private_key(class: &str, name: &str) -> String {
    format!("\0{class}\0{name}")
}

/// The declared name of the property that goes by `key`.
fn declared_name(key: &str) -> &str {
    key.rsplit_once('\0').map_or(key, |(_, name)| name)
}

/// The non-static properties `$class` and its parents declare, with their
/// defaults, and the `readonly` ones with their declaring class. `None`
/// when the class is not declared.
fn declared_properties(class: &str) -> Option<(Properties, Vec<(String, String)>)> {
    let mut properties = Properties::new();
    let mut readonly = Vec::new();
    let mut current = Some(php_reflection::class_info(class)?);
    let mut depth = 0;
    while let Some(class_info) = current {
        for property in class_info.properties() {
            let name = property.name();
            let Ok(reflection) = ReflectionProperty::new(class_info.name(), name) else {
                continue;
            };
            if reflection.is_static() {
                continue;
            }
            let name = if properties.iter().all(|(known, _)| known != name) {
                name.to_owned()
            } else if reflection.is_private() {
                private_key(class_info.name(), name)
            } else {
                continue;
            };
            if reflection.is_readonly() {
                readonly.push((name.clone(), class_info.name().to_owned()));
            }
            let value = reflection
                .has_default_value()
                .then(|| reflection.get_default_value())
                .or_else(|| (!reflection.has_type()).then_some(Value::Null));
            properties.push((name, value));
        }
        depth += 1;
        current = class_info
            .parent()
            .filter(|_| depth < 64)
            .and_then(php_reflection::class_info);
    }
    Some((properties, readonly))
}

impl std::fmt::Debug for EntityObject {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EntityObject")
            .field("class", &self.class)
            .field("properties", &self.properties)
            .field("proxy", &self.proxy)
            .field("lazy", &self.is_uninitialized_lazy_object())
            .finish_non_exhaustive()
    }
}

/// `Doctrine\ORM\Proxy\InternalProxy`.
pub const INTERNAL_PROXY: &str = "Doctrine\\ORM\\Proxy\\InternalProxy";

impl EntityObject {
    /// `(new Instantiator())->instantiate($class)`: `None` when the class
    /// is not declared.
    pub fn instantiate(class: &str) -> Option<Arc<Self>> {
        register_reflection_object::<Self>();
        let info = php_reflection::class_info(class)?;
        let (properties, readonly) = declared_properties(class)?;
        let proxy = php_reflection::is_a(info.name(), INTERNAL_PROXY)
            .then(|| RwLock::new(ProxyState::default()));
        Some(Arc::new_cyclic(|this| Self {
            class: info.name().to_owned(),
            this: this.clone(),
            has_shadowed: properties.iter().any(|(name, _)| name.starts_with('\0')),
            properties: RwLock::new(properties),
            readonly,
            proxy,
            ghost: Mutex::default(),
        }))
    }

    /// `(new ReflectionClass($class))->newLazyGhost($initializer)`: an
    /// uninitialized lazy ghost whose first access to a property runs
    /// `initializer` with the object. `None` when the class is not
    /// declared.
    pub fn new_lazy_ghost(
        class: &str,
        initializer: impl Fn(&Object) -> Result<(), Thrown> + Send + Sync + 'static,
    ) -> Option<Object> {
        let ghost = Self::instantiate(class)?;
        ghost.make_lazy(Loader::Own(Arc::new(initializer)));
        Some(ghost)
    }

    /// `ReflectionClass::resetAsLazyGhost($object, $initializer)`: the
    /// object loses its state and becomes an uninitialized lazy ghost. An
    /// object of a final class keeps its initialized `readonly`
    /// properties.
    ///
    /// # Errors
    ///
    /// `ReflectionException` for an object that is lazy already, `Error`
    /// while its initializer is running.
    pub fn reset_as_lazy_ghost(
        &self,
        initializer: impl Fn(&Object) -> Result<(), Thrown> + Send + Sync + 'static,
    ) -> Result<(), Thrown> {
        let (lazy, initializing) = {
            let ghost = self.ghost.lock().ignore_poison();
            (ghost.lazy.is_uninitialized(), ghost.initializing)
        };
        if initializing {
            return Err(Thrown::new(
                "Error",
                "Can not reset an object while it is being initialized",
                0,
            ));
        }
        if lazy {
            return Err(Thrown::new(
                "ReflectionException",
                "Object is already lazy",
                0,
            ));
        }
        self.make_lazy(Loader::Own(Arc::new(initializer)));
        Ok(())
    }

    /// Makes a new object a lazy ghost that its entity manager loads
    /// (`ProxyFactory::getProxy()`).
    pub(crate) fn make_managed_ghost(&self, initializer: Initializer) {
        self.make_lazy(Loader::Manager(initializer));
    }

    fn make_lazy(&self, loader: Loader) {
        let is_final = php_reflection::class_info(&self.class).is_some_and(|info| info.is_final());
        let mut names = Vec::new();
        for (name, value) in self.properties.write().ignore_poison().iter_mut() {
            let kept = is_final && value.is_some() && self.is_readonly(name);
            if !kept {
                *value = None;
                names.push(name.clone());
            }
        }
        *self.ghost.lock().ignore_poison() = Ghost {
            lazy: LazyProperties::new(names),
            loader: Some(loader),
            initializing: false,
        };
    }

    /// As a `php_value::Object`.
    pub fn object(class: &str) -> Option<Object> {
        Self::instantiate(class).map(|object| object as Object)
    }

    /// `((array) $object)[$name] ?? null`: the value of an initialized
    /// property. It does not initialize a lazy ghost: use [`Self::read`]
    /// for `$object->name`.
    pub fn get(&self, name: &str) -> Option<Value> {
        self.properties
            .read()
            .ignore_poison()
            .iter()
            .find(|(known, _)| known == name)
            .and_then(|(_, value)| value.clone())
    }

    /// `$object->name`: the value of a property, after the lazy ghost's
    /// initializer ran when the property is lazy (`None` for an
    /// uninitialized or undeclared property). Fails with the initializer's
    /// error; the object stays lazy then.
    ///
    /// # Errors
    ///
    /// What the initializer throws.
    pub fn read(&self, name: &str) -> Result<Option<Value>, Thrown> {
        self.initialize_for(name)?;
        Ok(self.get(name))
    }

    /// `$object->name = $value` on a lazy ghost: the initializer runs first
    /// when the property is lazy. `false` when the class declares no such
    /// property.
    ///
    /// # Errors
    ///
    /// What the initializer throws.
    pub fn assign(&self, name: &str, value: Value) -> Result<bool, Thrown> {
        self.initialize_for(name)?;
        self.check_readonly(name, "modify")?;
        Ok(self.set(name, value))
    }

    /// PHP's `Error` for a write (`modify`) or `unset` of a `readonly`
    /// property that is initialized already.
    fn check_readonly(&self, name: &str, action: &str) -> Result<(), Thrown> {
        match self.readonly.iter().find(|(known, _)| known == name) {
            Some((_, class)) if self.is_initialized(name) => Err(Thrown::new(
                "Error",
                format!(
                    "Cannot {action} readonly property {class}::${}",
                    declared_name(name)
                ),
                0,
            )),
            _ => Ok(()),
        }
    }

    /// Whether a declared property is `readonly`.
    pub fn is_readonly(&self, name: &str) -> bool {
        self.readonly.iter().any(|(known, _)| known == name)
    }

    /// Initializes the object when `name` is one of its lazy properties.
    ///
    /// # Errors
    ///
    /// What the initializer throws.
    pub fn initialize_for(&self, name: &str) -> Result<(), Thrown> {
        if self.is_lazy_property(name) {
            self.initialize()?;
        }
        Ok(())
    }

    /// `ReflectionClass::initializeLazyObject($object)`: runs the
    /// initializer of an uninitialized lazy ghost, once. The lazy
    /// properties get their defaults first.
    ///
    /// # Errors
    ///
    /// What the initializer throws; the object is as it was before, and
    /// still lazy, then.
    pub fn initialize(&self) -> Result<(), Thrown> {
        let Some(this) = self.this.upgrade() else {
            return Ok(());
        };
        let Some(initialization) = self.begin_initialization() else {
            return Ok(());
        };
        let (Loader::Own(initializer) | Loader::Manager(initializer)) = &initialization.loader;
        initializer(&(this as Object))?;
        initialization.finish();
        Ok(())
    }

    /// Starts the initialization of an uninitialized lazy ghost (`None` for
    /// another object): its lazy properties get their defaults, and it is
    /// not lazy from now on. It is a ghost again, as it was before, when
    /// the result is dropped without [`Initialization::finish`].
    pub(crate) fn begin_initialization(&self) -> Option<Initialization<'_>> {
        let mut ghost = self.ghost.lock().ignore_poison();
        if !ghost.lazy.is_uninitialized() {
            return None;
        }
        let loader = ghost.loader.take()?;
        let before = self.properties.read().ignore_poison().clone();
        let lazy_names = before
            .iter()
            .filter(|(name, _)| ghost.lazy.is_lazy(name))
            .map(|(name, _)| name.clone())
            .collect();
        self.write_lazy_defaults(&ghost.lazy);
        ghost.lazy.mark_initialized();
        ghost.initializing = true;
        drop(ghost);
        Some(Initialization {
            entity: self,
            loader,
            before: Some((before, lazy_names)),
        })
    }

    /// Whether the object is an uninitialized lazy ghost that its entity
    /// manager loads, not an initializer of its own.
    pub(crate) fn is_loaded_by_manager(&self) -> bool {
        matches!(
            self.ghost.lock().ignore_poison().loader,
            Some(Loader::Manager(_))
        )
    }

    /// `ReflectionProperty::setRawValueWithoutLazyInitialization($object,
    /// $value)`: writes a declared property, `readonly` or not, without
    /// initializing a lazy ghost; `false` when the class declares no such
    /// property.
    pub fn set(&self, name: &str, value: Value) -> bool {
        let written = self.write(name, Some(value)).is_some();
        if written {
            self.complete_property(name);
        }
        written
    }

    /// The same, with PHP's `Error` for a `readonly` property that is
    /// initialized already.
    pub(crate) fn set_without_initialization(
        &self,
        name: &str,
        value: Value,
    ) -> Result<(), Thrown> {
        self.check_readonly(name, "modify")?;
        if self.set(name, value) {
            Ok(())
        } else {
            Err(Thrown::new(
                "ReflectionException",
                format!("Property {}::${name} does not exist", self.class),
                0,
            ))
        }
    }

    /// Whether a declared property is initialized (a lazy one is not).
    pub fn is_initialized(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    /// The proxy's initialized flag and the number of
    /// `__setInitialized()` calls.
    pub fn proxy_state(&self) -> Option<(bool, u64)> {
        self.proxy.as_ref().map(|state| {
            let state = state.read().ignore_poison();
            (state.initialized, state.set_initialized_calls)
        })
    }

    /// `ReflectionClass::isUninitializedLazyObject($object)`: `false` while
    /// the initializer runs.
    pub fn is_uninitialized_lazy_object(&self) -> bool {
        self.ghost.lock().ignore_poison().lazy.is_uninitialized()
    }

    /// `ReflectionClass::markLazyObjectAsInitialized($object)`: the lazy
    /// properties get their defaults, and the initializer does not run.
    pub fn mark_lazy_object_as_initialized(&self) {
        let mut ghost = self.ghost.lock().ignore_poison();
        if ghost.lazy.is_uninitialized() {
            self.write_lazy_defaults(&ghost.lazy);
            ghost.lazy.mark_initialized();
            ghost.loader = None;
        }
    }

    /// `ReflectionProperty::skipLazyInitialization($object)`: the property
    /// gets its default and no longer runs the initializer.
    pub fn skip_lazy_property(&self, name: &str) {
        if !self.is_lazy_property(name) {
            return;
        }
        let default = declared_properties(&self.class)
            .and_then(|(declared, _)| declared.into_iter().find(|(known, _)| known == name))
            .and_then(|(_, value)| value);
        self.write(name, default);
        self.complete_property(name);
    }

    fn is_lazy_property(&self, name: &str) -> bool {
        self.ghost.lock().ignore_poison().lazy.is_lazy(name)
    }

    /// The property is no longer lazy; nor is the object, after its last
    /// lazy property.
    fn complete_property(&self, name: &str) {
        let mut ghost = self.ghost.lock().ignore_poison();
        if ghost.lazy.is_uninitialized() {
            ghost.lazy.complete_property(name);
            if !ghost.lazy.is_uninitialized() {
                ghost.loader = None;
            }
        }
    }

    fn write_lazy_defaults(&self, lazy: &LazyProperties) {
        let Some((declared, _)) = declared_properties(&self.class) else {
            return;
        };
        for (name, default) in declared {
            if lazy.is_lazy(&name) {
                self.write(&name, default);
            }
        }
    }

    /// Writes a declared property; `None` when the class has none of this
    /// name.
    fn write(&self, name: &str, value: Option<Value>) -> Option<()> {
        self.properties
            .write()
            .ignore_poison()
            .iter_mut()
            .find(|(known, _)| known == name)?
            .1 = value;
        Some(())
    }
}

/// A lazy ghost whose initializer is running
/// ([`EntityObject::begin_initialization`]).
pub(crate) struct Initialization<'a> {
    entity: &'a EntityObject,
    loader: Loader,
    /// The properties and the names of the lazy ones before, which a
    /// failed initializer leaves; `None` once it succeeded.
    before: Option<(Properties, Vec<String>)>,
}

impl Initialization<'_> {
    /// The initializer returned: the object stays initialized.
    pub(crate) fn finish(mut self) {
        self.before = None;
    }
}

impl Drop for Initialization<'_> {
    fn drop(&mut self) {
        let mut ghost = self.entity.ghost.lock().ignore_poison();
        ghost.initializing = false;
        if let Some((properties, lazy_names)) = self.before.take() {
            *self.entity.properties.write().ignore_poison() = properties;
            ghost.lazy = LazyProperties::new(lazy_names);
            ghost.loader = Some(self.loader.clone());
        }
    }
}

impl PhpObject for EntityObject {
    fn class(&self) -> &str {
        &self.class
    }

    /// `(array) $object`: a lazy ghost stays uninitialized, and its lazy
    /// properties are missing.
    fn properties(&self) -> PhpArray {
        let mut array = PhpArray::new();
        for (name, value) in self.properties.read().ignore_poison().iter() {
            if let Some(value) = value {
                array.insert(name.as_str(), value.clone());
            }
        }
        array
    }

    /// `$object->name`. An error of a lazy ghost's initializer reads as no
    /// value here; [`EntityObject::read`] and `try_property()` give it.
    fn property(&self, name: &[u8]) -> Option<Value> {
        self.try_property(name).ok()?
    }

    fn try_property(&self, name: &[u8]) -> Result<Option<Value>, Thrown> {
        str::from_utf8(name).map_or(Ok(None), |name| self.read(name))
    }

    fn instance_of(&self, class: &str) -> bool {
        php_reflection::is_a(&self.class, class)
            || (class.eq_ignore_ascii_case("Stringable") && self.is_stringable())
    }

    /// `(string) $entity`: the body of its `__toString()` (decision D2).
    /// A failing `__toString()` gives `None`.
    fn to_php_string(&self) -> Option<php_value::PhpString> {
        let body = find_method(&self.class, "__toString")?;
        let this: Object = self.this.upgrade()?;
        match body(&this, Call::default()) {
            Ok(Value::String(string)) => Some(string),
            _ => None,
        }
    }

    fn is_stringable(&self) -> bool {
        find_method(&self.class, "__toString").is_some()
    }

    /// `$entity->$name(...$arguments)`: the registered body of the method
    /// (decision D2), `None` when the class has none.
    fn call_method(&self, name: &str, arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        let body = find_method(&self.class, name)?;
        let this: Object = self.this.upgrade()?;
        Some(body(&this, Call::with(arguments)))
    }
}

/// The arguments of a call to an entity method (D2).
///
/// They are the PHP arguments, and the event arguments when the ORM calls
/// a lifecycle callback (`$entity->$callback($eventArgs)`; event arguments
/// are not PHP values in the port).
#[derive(Clone, Copy, Default)]
pub struct Call<'a> {
    /// The arguments, in order.
    pub arguments: &'a [Value],
    /// The event arguments of a lifecycle callback.
    pub event: Option<&'a dyn php2rust_doctrine_event_manager::EventArgs>,
}

impl std::fmt::Debug for Call<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Call")
            .field("arguments", &self.arguments)
            .field("event", &self.event.is_some())
            .finish()
    }
}

impl<'a> Call<'a> {
    /// A call with these arguments.
    pub const fn with(arguments: &'a [Value]) -> Self {
        Self {
            arguments,
            event: None,
        }
    }

    /// The argument at `index`, or `null` when the call passed fewer (an
    /// optional parameter's default).
    pub fn argument(&self, index: usize) -> Value {
        self.arguments.get(index).cloned().unwrap_or(Value::Null)
    }
}

/// The body of an entity method (decision D2): what the converter emits
/// for the PHP method. It gets `$this` and the call's arguments and
/// returns the method's return value (`null` for `void`).
pub type MethodBody = Arc<dyn Fn(&Object, Call<'_>) -> Result<Value, Thrown> + Send + Sync>;

/// A [`MethodBody`] from a closure.
pub fn method(
    body: impl Fn(&Object, Call<'_>) -> Result<Value, Thrown> + Send + Sync + 'static,
) -> MethodBody {
    Arc::new(body)
}

/// A [`MethodBody`] for a `void` method.
pub fn void_method(
    body: impl Fn(&Object, Call<'_>) -> Result<(), Thrown> + Send + Sync + 'static,
) -> MethodBody {
    Arc::new(move |this, call| body(this, call).map(|()| Value::Null))
}

static METHODS: RwLock<Vec<(String, String, MethodBody)>> = RwLock::new(Vec::new());

/// Declares the body of `$class::$method()`.
pub fn register_method(class: &str, method: &str, body: MethodBody) {
    let mut methods = METHODS.write().ignore_poison();
    methods.retain(|(c, m, _)| !(c == class && m.eq_ignore_ascii_case(method)));
    methods.push((class.to_owned(), method.to_owned(), body));
}

/// The body of `$class::$method()`, looked up through the parent classes
/// (class and method names are case-insensitive).
pub fn find_method(class: &str, method: &str) -> Option<MethodBody> {
    let methods = METHODS.read().ignore_poison();
    let mut current = Some(class.to_owned());
    let mut depth = 0;
    while let Some(name) = current {
        if let Some((_, _, body)) = methods
            .iter()
            .find(|(c, m, _)| c.eq_ignore_ascii_case(&name) && m.eq_ignore_ascii_case(method))
        {
            return Some(body.clone());
        }
        depth += 1;
        current = php_reflection::class_info(&name)
            .and_then(|info| info.parent().map(str::to_owned))
            .filter(|_| depth < 64);
    }
    None
}

/// PHP's `Error` for a call to a method the class does not have.
fn undefined_method(class: &str, method: &str) -> Thrown {
    Thrown::new(
        "Error",
        format!("Call to undefined method {class}::{method}()"),
        0,
    )
}

/// `$object->$method(...$arguments)` for an entity, or for any other
/// object through `PhpObject::call_method()`: PHP's `Error` for an
/// undefined method.
///
/// # Errors
///
/// What the method throws, or the `Error` for an undefined method.
pub fn invoke(object: &Object, method: &str, call: Call<'_>) -> Result<Value, Thrown> {
    if let Some(body) = find_method(object.class(), method) {
        return body(object, call);
    }
    if call.event.is_none()
        && let Some(result) = object.call_method(method, call.arguments)
    {
        return result;
    }
    Err(undefined_method(object.class(), method))
}

/// `$object->$method($eventArgs)`: a lifecycle callback. PHP's `Error` for
/// an undefined method.
///
/// # Errors
///
/// What the callback throws, or the `Error` for an undefined method.
pub fn call_method(
    object: &Object,
    method: &str,
    args: &dyn php2rust_doctrine_event_manager::EventArgs,
) -> Result<(), Thrown> {
    invoke(
        object,
        method,
        Call {
            arguments: &[],
            event: Some(args),
        },
    )
    .map(drop)
}

/// `new $class(...$arguments)`: an instance of a registered class, with
/// its constructor's body run when the class (or a parent) declares one.
///
/// # Errors
///
/// PHP's `Error` for a class that is not declared, or what the
/// constructor throws.
pub fn construct(class: &str, arguments: &[Value]) -> Result<Object, Thrown> {
    let object = EntityObject::object(class)
        .ok_or_else(|| Thrown::new("Error", format!("Class \"{class}\" not found"), 0))?;
    if let Some(body) = find_method(class, "__construct") {
        body(&object, Call::with(arguments))?;
    }
    Ok(object)
}

/// `clone $object` (PHP 8.4).
///
/// An uninitialized lazy ghost is initialized first. Then the clone gets
/// a copy of every property (objects stay shared handles), is not lazy,
/// and runs the class's `__clone()` body when one is registered
/// (decision D2).
///
/// # Errors
///
/// What the initializer or `__clone()` throws, or PHP's `Error` for an
/// object that is not an entity (`Trying to clone an uncloneable object`).
///
/// A `PersistentCollection` clones through its own `__clone()`
/// ([`crate::persistent_collection::PersistentCollection::clone_collection`]),
/// and an `ArrayCollection` copies its elements.
pub fn clone_object(object: &Object) -> Result<Object, Thrown> {
    if let Some(collection) = crate::persistent_collection::PersistentCollection::from_value(
        &Value::Object(object.clone()),
    ) {
        let copy = crate::run_now::run_now(collection.clone_collection())?;
        return Ok(copy);
    }
    if let Some(collection) =
        crate::collection_object::ArrayCollectionObject::from_value(&Value::Object(object.clone()))
    {
        // `clone $arrayCollection`: a copy of its elements.
        let elements = collection.lock().to_array();
        return Ok(crate::collection_object::ArrayCollectionObject::new(
            elements,
        ));
    }
    let Some(entity) = object.downcast_ref::<EntityObject>() else {
        return Err(Thrown::new(
            "Error",
            format!(
                "Trying to clone an uncloneable object of class {}",
                object.class()
            ),
            0,
        ));
    };
    entity.initialize()?;
    let properties = entity.properties.read().ignore_poison().clone();
    let proxy = entity.proxy.as_ref().map(|state| {
        let state = state.read().ignore_poison();
        RwLock::new(ProxyState {
            initialized: state.initialized,
            set_initialized_calls: 0,
        })
    });
    let clone: Arc<EntityObject> = Arc::new_cyclic(|this| EntityObject {
        class: entity.class.clone(),
        this: this.clone(),
        properties: RwLock::new(properties),
        has_shadowed: entity.has_shadowed,
        readonly: entity.readonly.clone(),
        proxy,
        ghost: Mutex::default(),
    });
    let clone: Object = clone;
    if let Some(body) = find_method(clone.class(), "__clone") {
        body(&clone, Call::default())?;
    }
    Ok(clone)
}

impl RawProperties for EntityObject {
    /// `ReflectionProperty::getValue($this)`: the initializer runs first
    /// when the property is lazy.
    fn raw_property(&self, name: &str) -> Option<Result<Value, Thrown>> {
        if let Err(error) = self.initialize_for(name) {
            return Some(Err(error));
        }
        let properties = self.properties.read().ignore_poison();
        let (_, value) = properties.iter().find(|(known, _)| known == name)?;
        Some(value.clone().ok_or_else(|| {
            Thrown::new(
                "Error",
                format!(
                    "Typed property {}::${} must not be accessed before initialization",
                    name.strip_prefix('\0')
                        .and_then(|key| key.rsplit_once('\0'))
                        .map_or(self.class.as_str(), |(class, _)| class),
                    declared_name(name)
                ),
                0,
            )
        }))
    }
}

impl ReflectionObject for EntityObject {
    fn set_raw_property(&self, name: &str, value: Value) -> Option<Result<(), Thrown>> {
        if let Err(error) = self
            .initialize_for(name)
            .and_then(|()| self.check_readonly(name, "modify"))
        {
            return Some(Err(error));
        }
        self.write(name, Some(value)).map(Ok)
    }

    fn unset_raw_property(&self, name: &str) -> Option<Result<(), Thrown>> {
        if let Err(error) = self
            .initialize_for(name)
            .and_then(|()| self.check_readonly(name, "unset"))
        {
            return Some(Err(error));
        }
        self.write(name, None).map(Ok)
    }

    fn raw_property_key<'a>(&self, class: &str, name: &'a str) -> Cow<'a, str> {
        if self.has_shadowed {
            let key = private_key(class, name);
            let properties = self.properties.read().ignore_poison();
            if properties.iter().any(|(known, _)| *known == key) {
                return Cow::Owned(key);
            }
        }
        Cow::Borrowed(name)
    }

    fn as_proxy(&self) -> Option<&dyn Proxy> {
        self.proxy.as_ref().map(|_| self as &dyn Proxy)
    }
}

impl Proxy for EntityObject {
    /// `__load()`: initializes the lazy ghost.
    fn load(&self) -> Result<(), Thrown> {
        self.initialize()
    }

    fn is_initialized(&self) -> bool {
        self.proxy
            .as_ref()
            .is_some_and(|state| state.read().ignore_poison().initialized)
    }

    fn set_initialized(&self, initialized: bool) -> Option<()> {
        let state = self.proxy.as_ref()?;
        let mut state = state.write().ignore_poison();
        state.initialized = initialized;
        state.set_initialized_calls += 1;
        Some(())
    }
}

/// The body of an entity listener's method
/// (`$listener->$method($entity, $eventArgs)`): it gets the listener
/// instance, the entity and the event arguments.
pub type ListenerMethodBody = Arc<
    dyn Fn(&Object, &Object, &dyn php2rust_doctrine_event_manager::EventArgs) -> Result<(), Thrown>
        + Send
        + Sync,
>;

static LISTENER_METHODS: RwLock<Vec<(String, String, ListenerMethodBody)>> =
    RwLock::new(Vec::new());

/// Declares the body of the entity listener method `$class::$method()`.
pub fn register_listener_method(class: &str, method: &str, body: ListenerMethodBody) {
    let mut methods = LISTENER_METHODS.write().ignore_poison();
    methods.retain(|(c, m, _)| !(c == class && m.eq_ignore_ascii_case(method)));
    methods.push((class.to_owned(), method.to_owned(), body));
}

/// `$listener->$method($entity, $eventArgs)`.
pub fn call_listener_method(
    listener: &Object,
    method: &str,
    entity: &Object,
    args: &dyn php2rust_doctrine_event_manager::EventArgs,
) -> Result<(), Thrown> {
    let body = {
        let methods = LISTENER_METHODS.read().ignore_poison();
        let mut current = Some(listener.class().to_owned());
        let mut found = None;
        let mut depth = 0;
        while let Some(name) = current {
            if let Some((_, _, body)) = methods
                .iter()
                .find(|(c, m, _)| *c == name && m.eq_ignore_ascii_case(method))
            {
                found = Some(body.clone());
                break;
            }
            depth += 1;
            current = php_reflection::class_info(&name)
                .and_then(|info| info.parent().map(str::to_owned))
                .filter(|_| depth < 64);
        }
        found
    };
    match body {
        Some(body) => body(listener, entity, args),
        None => Err(Thrown::new(
            "Error",
            format!("Call to undefined method {}::{method}()", listener.class()),
            0,
        )),
    }
}
