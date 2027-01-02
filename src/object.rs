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
//! A property with PHP 8.4 hooks has their bodies in
//! [`register_property_hooks`]: `$object->name` ([`EntityObject::read`],
//! [`EntityObject::assign`]) runs them, and the raw value
//! ([`EntityObject::get`], [`EntityObject::set`], reflection) does not.
//!
//! A class and a parent that both declare a private property of the same
//! name share one slot here (PHP keeps both).
//!
//! Upstream: doctrine/orm src/Proxy/InternalProxy.php

use std::borrow::Cow;
use std::collections::HashMap;
use std::mem;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, RwLock, Weak};

use php2rs_compatibility_tools::value as php_value;
use php2rs_compatibility_tools::value::iteration::{PairsIterator, PhpIterator};
use php2rs_compatibility_tools::value::lazy_properties::LazyProperties;
use php2rs_compatibility_tools::value::serialize::{
    Classes, Fill, Instantiate, declare_class_in_two_steps,
};
use php2rs_compatibility_tools::value::{
    Key, Object, PhpArray, PhpObject, Thrown, Value, ops, request_objects,
};
use php2rs_doctrine_collections::reflection::RawProperties;
use php2rs_doctrine_persistence::php_reflection::{
    self, ClassInfo, ReflectionObject, ReflectionProperty, register_reflection_object,
};
use php2rs_doctrine_persistence::proxy::Proxy;

use crate::poison::IgnorePoison;
use crate::run_now::describe_pending;

/// The proxy state of an object whose class implements
/// `Doctrine\ORM\Proxy\InternalProxy`.
#[derive(Debug, Default)]
struct ProxyState {
    initialized: bool,
    /// How many times `__setInitialized()` was called.
    set_initialized_calls: u64,
}

/// A lazy ghost's initializer (`newLazyGhost($initializer)`): loads the
/// object's state.
pub type Initializer = Arc<dyn Fn() -> Result<(), Thrown> + Send + Sync>;

/// What the objects of a class have in common.
struct Template {
    class: String,
    /// The names of the properties.
    names: Vec<String>,
    /// The default values of the properties, in the order of `names`; `None`
    /// is an uninitialized typed property.
    defaults: Vec<Option<Value>>,
    /// The names that `$object->$name` reaches from outside the class;
    /// `None` when a parent of the class is not declared yet.
    public: Option<Vec<String>>,
    /// The `readonly` properties, with the class that declares each.
    readonly: Vec<(String, String)>,
    /// The properties with hooks (virtual ones are not in `names`).
    hooks: Vec<(String, PropertyHooks)>,
    is_proxy: bool,
}

/// The templates of the classes that were instantiated, by the name that was
/// asked for. A declared class does not change; its hooks can
/// ([`register_property_hooks`]).
static TEMPLATES: LazyLock<RwLock<HashMap<String, Arc<Template>>>> = LazyLock::new(RwLock::default);

impl Template {
    /// The template of a class: `None` when the class is not declared.
    fn of(class: &str) -> Option<Arc<Self>> {
        if let Some(template) = TEMPLATES.read().ignore_poison().get(class) {
            return Some(Arc::clone(template));
        }
        // The lock is held while the hooks are read, so a template with old
        // hooks cannot come in after `register_property_hooks()`.
        let mut templates = TEMPLATES.write().ignore_poison();
        let template = request_objects::permanent(|| Self::build(class));
        let template = Arc::new(template?);
        if template.public.is_some() {
            templates.insert(class.to_owned(), Arc::clone(&template));
        }
        Some(template)
    }

    /// The position of the property `name`.
    fn position(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|known| known == name)
    }

    /// The template. A parent that is declared later adds its properties, so
    /// only a template with `public` is complete.
    fn build(class: &str) -> Option<Self> {
        let info = php_reflection::class_info(class)?;
        let mut names: Vec<String> = Vec::new();
        let mut defaults: Vec<Option<Value>> = Vec::new();
        let mut readonly: Vec<(String, String)> = Vec::new();
        let mut hooks: Vec<(String, PropertyHooks)> = Vec::new();
        let mut current = Some(info.clone());
        let mut depth = 0;
        let mut is_complete = true;
        while let Some(class_info) = current {
            for property in class_info.properties() {
                let name = property.name();
                if names.iter().any(|known| known == name)
                    || hooks.iter().any(|(known, _)| known == name)
                {
                    continue;
                }
                let Ok(reflection) = ReflectionProperty::new(class_info.name(), name) else {
                    continue;
                };
                if reflection.is_static() {
                    continue;
                }
                if let Some(own) = property_hooks(class_info.name(), name) {
                    let is_virtual = own.is_virtual;
                    hooks.push((name.to_owned(), own));
                    if is_virtual {
                        continue;
                    }
                }
                if reflection.is_readonly() {
                    readonly.push((name.to_owned(), class_info.name().to_owned()));
                }
                let value = reflection
                    .has_default_value()
                    .then(|| reflection.get_default_value())
                    .or_else(|| (!reflection.has_type()).then_some(Value::Null));
                names.push(name.to_owned());
                defaults.push(value);
            }
            depth += 1;
            let parent = class_info.parent().filter(|_| depth < 64);
            current = parent.and_then(php_reflection::class_info);
            is_complete &= parent.is_none() || current.is_some();
        }
        let public = is_complete.then(|| {
            let hooked = hooks.iter().map(|(name, _)| name);
            let mut public: Vec<String> = names.iter().chain(hooked).cloned().collect();
            public.retain(|name| {
                ReflectionProperty::new(info.name(), name)
                    .is_ok_and(|property| property.is_public())
            });
            public
        });
        Some(Self {
            class: info.name().to_owned(),
            names,
            defaults,
            public,
            readonly,
            hooks,
            is_proxy: php_reflection::is_a(info.name(), INTERNAL_PROXY),
        })
    }
}

/// An instance of a registered class.
pub struct EntityObject {
    template: Arc<Template>,
    /// The object itself, for `$this` in the bodies of its methods.
    this: Weak<Self>,
    /// The values of the declared properties, in the order of the
    /// template's `names`; `None` is an uninitialized typed property.
    values: RwLock<Vec<Option<Value>>>,
    proxy: Option<RwLock<ProxyState>>,
    /// PHP 8.4's lazy ghost state (`ReflectionClass::newLazyGhost()`):
    /// `true` while the object is an uninitialized lazy object.
    lazy: RwLock<LazyProperties>,
    /// What loads the object while it is a lazy ghost.
    initializer: RwLock<Option<Initializer>>,
    /// The initializer is running: PHP marks the object non-lazy while it
    /// runs, so its own reads and writes do not start it again.
    initializing: AtomicBool,
}

impl std::fmt::Debug for EntityObject {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EntityObject")
            .field("class", &self.template.class)
            .field("names", &self.template.names)
            .field("values", &self.values)
            .field("proxy", &self.proxy)
            .field("lazy", &self.lazy)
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
        let template = Template::of(class)?;
        let object = Arc::new_cyclic(|this| Self {
            this: this.clone(),
            values: RwLock::new(template.defaults.clone()),
            proxy: template
                .is_proxy
                .then(|| RwLock::new(ProxyState::default())),
            lazy: RwLock::new(LazyProperties::default()),
            initializer: RwLock::new(None),
            initializing: AtomicBool::new(false),
            template,
        });
        object.list();
        Some(object)
    }

    /// Lets the end of the request free the object.
    fn list(&self) {
        request_objects::add(|| {
            let object: Weak<dyn PhpObject> = self.this.clone();
            object
        });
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
        let this = Arc::downgrade(&ghost);
        ghost.set_initializer(Arc::new(move || match this.upgrade() {
            Some(object) => initializer(&(object as Object)),
            None => Ok(()),
        }));
        ghost.set_lazy(true);
        Some(ghost as Object)
    }

    /// `(new ReflectionClass($this))->resetAsLazyGhost($this, $initializer)`:
    /// the object loses its state and becomes an uninitialized lazy ghost
    /// again, whose first access to a property runs `initializer`.
    ///
    /// The initialized `readonly` properties of a `final` class keep their
    /// values and are not lazy, as in PHP. While the initializer runs, the
    /// other properties have their defaults; when it fails, the object is
    /// an uninitialized lazy ghost again.
    ///
    /// # Errors
    ///
    /// PHP's `ReflectionException` for an uninitialized lazy object, or its
    /// `Error` for an object that is being initialized.
    pub fn reset_as_lazy_ghost(
        &self,
        initializer: impl Fn(&Object) -> Result<(), Thrown> + Send + Sync + 'static,
    ) -> Result<(), Thrown> {
        if self.initializing.load(Ordering::Acquire) {
            return Err(Thrown::new(
                "Error",
                "Can not reset an object while it is being initialized",
                0,
            ));
        }
        if self.is_uninitialized_lazy_object() {
            return Err(Thrown::new(
                "ReflectionException",
                "Object is already lazy",
                0,
            ));
        }

        let is_final =
            php_reflection::class_info(&self.template.class).is_some_and(|class| class.is_final());
        let mut kept = Vec::new();
        let mut values = self.values.write().ignore_poison();
        for (name, value) in self.template.names.iter().zip(values.iter_mut()) {
            if is_final && value.is_some() && self.is_readonly(name) {
                kept.push(name.clone());
            } else {
                *value = None;
            }
        }
        drop(values);

        let this = self.this.clone();
        self.set_initializer(Arc::new(move || {
            let Some(object) = this.upgrade() else {
                return Ok(());
            };
            let uninitialized = object.values.read().ignore_poison().clone();
            object.restore_defaults();
            initializer(&(Arc::clone(&object) as Object)).inspect_err(|_| {
                *object.values.write().ignore_poison() = uninitialized;
            })
        }));
        self.set_lazy(true);
        for name in kept {
            self.skip_lazy_property(&name);
        }
        Ok(())
    }

    /// Gives each uninitialized property its default value.
    fn restore_defaults(&self) {
        let mut values = self.values.write().ignore_poison();
        for (value, default) in values.iter_mut().zip(&self.template.defaults) {
            if value.is_none() {
                value.clone_from(default);
            }
        }
    }

    /// As a `php_value::Object`.
    pub fn object(class: &str) -> Option<Object> {
        Self::instantiate(class).map(|object| object as Object)
    }

    /// Calls `visit` for each initialized property, without hooks and lazy
    /// loading. An object whose properties are locked is not visited.
    pub(crate) fn visit_values(&self, visit: &mut dyn FnMut(&mut Value)) {
        let Ok(mut values) = self.values.try_write() else {
            return;
        };
        values.iter_mut().flatten().for_each(visit);
    }

    /// The value of an initialized property.
    pub fn get(&self, name: &str) -> Option<Value> {
        let position = self.template.position(name)?;
        self.values.read().ignore_poison()[position].clone()
    }

    /// `$object->name`: the value of a property, after the lazy ghost's
    /// initializer ran when the property is lazy (`None` for an
    /// uninitialized or undeclared property). Fails with the initializer's
    /// error; the object stays lazy then. A property with a `get` hook
    /// gives what the hook returns.
    ///
    /// # Errors
    ///
    /// What the initializer or the hook throws, or PHP's `Error` for a
    /// virtual property without a `get` hook.
    pub fn read(&self, name: &str) -> Result<Option<Value>, Thrown> {
        if let Some(hooks) = self.hooks(name) {
            if let Some(get) = &hooks.get {
                return get(self).map(Some);
            }
            if hooks.is_virtual {
                return Err(self.hook_error(name, "write-only"));
            }
        }
        self.read_backing(name)
    }

    /// `$this->name` inside the property's own hook: the backing value.
    ///
    /// # Errors
    ///
    /// What the initializer throws.
    pub fn read_backing(&self, name: &str) -> Result<Option<Value>, Thrown> {
        self.initialize_for(name)?;
        Ok(self.get(name))
    }

    /// `$object->name = $value` on a lazy ghost: the initializer runs first
    /// when the property is lazy. `false` when the class declares no such
    /// property. A property with a `set` hook runs it.
    ///
    /// # Errors
    ///
    /// What the initializer or the hook throws, or PHP's `Error` for a
    /// virtual property without a `set` hook.
    pub fn assign(&self, name: &str, value: Value) -> Result<bool, Thrown> {
        if let Some(hooks) = self.hooks(name) {
            if let Some(set) = &hooks.set {
                return set(self, value).map(|()| true);
            }
            if hooks.is_virtual {
                return Err(self.hook_error(name, "read-only"));
            }
        }
        self.assign_backing(name, value)
    }

    fn hooks(&self, name: &str) -> Option<&PropertyHooks> {
        self.template
            .hooks
            .iter()
            .find(|(known, _)| known == name)
            .map(|(_, hooks)| hooks)
    }

    fn hook_error(&self, name: &str, what: &str) -> Thrown {
        Thrown::new(
            "Error",
            format!("Property {}::${name} is {what}", self.template.class),
            0,
        )
    }

    /// `$this->name = $value` inside the property's own hook: writes the
    /// backing value.
    ///
    /// # Errors
    ///
    /// What the initializer throws.
    pub fn assign_backing(&self, name: &str, value: Value) -> Result<bool, Thrown> {
        self.initialize_for(name)?;
        self.check_readonly(name, "modify")?;
        Ok(self.set(name, value))
    }

    /// PHP's `Error` for a write (`modify`) or `unset` of a `readonly`
    /// property that is initialized already.
    fn check_readonly(&self, name: &str, action: &str) -> Result<(), Thrown> {
        match self
            .template
            .readonly
            .iter()
            .find(|(known, _)| known == name)
        {
            Some((_, class)) if self.is_initialized(name) => Err(Thrown::new(
                "Error",
                format!("Cannot {action} readonly property {class}::${name}"),
                0,
            )),
            _ => Ok(()),
        }
    }

    /// Whether a declared property is `readonly`.
    pub fn is_readonly(&self, name: &str) -> bool {
        self.template
            .readonly
            .iter()
            .any(|(known, _)| known == name)
    }

    /// Sets the initializer of a lazy ghost.
    pub fn set_initializer(&self, initializer: Initializer) {
        *self.initializer.write().ignore_poison() = Some(initializer);
    }

    /// Runs the initializer when `name` is a lazy property and it is not
    /// already running.
    pub(crate) fn initialize_for(&self, name: &str) -> Result<(), Thrown> {
        let lazy = self.lazy.read().ignore_poison().is_lazy(name);
        if lazy {
            self.initialize().map_err(|error| {
                describe_pending(error, || {
                    format!(
                        "The property {}::${name} is not loaded, and the connection is asynchronous. Await EntityManagerInterface::initialize_object() on its object before you use the property.",
                        self.class()
                    )
                })
            })?;
        }
        Ok(())
    }

    /// `ReflectionProperty::isLazy($object)`: not while the initializer
    /// runs.
    pub(crate) fn is_lazy_property(&self, name: &str) -> bool {
        !self.initializing.load(Ordering::Acquire) && self.lazy.read().ignore_poison().is_lazy(name)
    }

    /// Initializes the lazy ghost (`initializeLazyObject()`): runs its
    /// initializer once, unless the object is not lazy, has none, or is
    /// being initialized.
    pub fn initialize(&self) -> Result<(), Thrown> {
        if !self.is_uninitialized_lazy_object() {
            return Ok(());
        }
        let Some(initializer) = self.initializer.read().ignore_poison().clone() else {
            return Ok(());
        };
        if self.initializing.swap(true, Ordering::AcqRel) {
            return Ok(());
        }
        let result = initializer();
        self.initializing.store(false, Ordering::Release);
        if result.is_ok() {
            // PHP marks the object initialized once its initializer returns.
            self.set_lazy(false);
        }
        result
    }

    /// Whether the lazy ghost has an initializer (`newLazyGhost()` gave
    /// it one).
    pub fn has_initializer(&self) -> bool {
        self.initializer.read().ignore_poison().is_some()
    }

    /// Writes a declared property (`$object->name = $value`): `false` when
    /// the class declares no such property.
    pub fn set(&self, name: &str, value: Value) -> bool {
        self.write(name, Some(value)).is_some()
    }

    /// Whether a declared property is initialized.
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

    /// `ReflectionClass::isUninitializedLazyObject()`.
    pub fn is_uninitialized_lazy_object(&self) -> bool {
        self.lazy.read().ignore_poison().is_uninitialized()
    }

    /// Makes the object an uninitialized lazy ghost (`newLazyGhost()`), or
    /// marks it initialized (`markLazyObjectAsInitialized()`).
    pub fn set_lazy(&self, lazy: bool) {
        let mut state = self.lazy.write().ignore_poison();
        if lazy {
            *state = LazyProperties::new(self.template.names.iter().cloned());
        } else {
            state.mark_initialized();
        }
    }

    /// Mark an identifier property as excluded from lazy initialization.
    pub fn skip_lazy_property(&self, name: &str) {
        self.lazy.write().ignore_poison().complete_property(name);
    }

    /// `(array) $this`: the initialized properties under their mangled
    /// names (`"\0Class\0name"` for a private one, `"\0*\0name"` for a
    /// protected one), a parent's first.
    fn mangled_properties(&self) -> PhpArray {
        let mut classes: Vec<Arc<ClassInfo>> = Vec::new();
        let mut current = php_reflection::class_info(&self.template.class);
        while let Some(info) = current.filter(|_| classes.len() < 64) {
            current = info.parent().and_then(php_reflection::class_info);
            classes.push(info);
        }
        let mut done: Vec<&str> = Vec::new();
        let mut array = PhpArray::new();
        for property in classes.iter().rev().flat_map(|info| info.properties()) {
            let name = property.name();
            if done.contains(&name) {
                continue;
            }
            done.push(name);
            let Some(value) = self.get(name) else {
                continue;
            };
            // The slot belongs to the declaration nearest to the class.
            let declared = classes
                .iter()
                .filter(|info| info.properties().iter().any(|p| p.name() == name))
                .find_map(|info| ReflectionProperty::new(info.name(), name).ok());
            let key = match declared {
                Some(p) if p.is_private() => format!("\0{}\0{name}", p.class()),
                Some(p) if p.is_protected() => format!("\0*\0{name}"),
                _ => name.to_owned(),
            };
            array.insert(key, value);
        }
        array
    }

    fn write(&self, name: &str, value: Option<Value>) -> Option<Result<(), Thrown>> {
        let position = self.template.position(name)?;
        self.values.write().ignore_poison()[position] = value;
        Some(Ok(()))
    }
}

impl EntityObject {
    /// `$this->$method(...$arguments)` when the class implements
    /// `interface`; `None` when it does not. An implementation without a
    /// registered body throws PHP's `Error` for an undefined method.
    fn interface_call(
        &self,
        interface: &str,
        method: &str,
        arguments: &[Value],
    ) -> Option<Result<Value, Thrown>> {
        if !php_reflection::is_a(&self.template.class, interface) {
            return None;
        }
        Some(
            self.call_method(method, arguments)
                .unwrap_or_else(|| Err(undefined_method(&self.template.class, method))),
        )
    }

    /// Calls a method that PHP looks for by its name, such as `__sleep()`;
    /// `None` for a class without a registered body. `__call()` is not asked.
    fn magic_call(&self, method: &str, arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        let body = find_method(&self.template.class, method)?;
        let this: Object = self.this.upgrade()?;
        Some(body(&this, Call::with(arguments)))
    }

    /// The array of `__serialize()`; `None` for a class without it.
    fn own_serialize(&self) -> Option<Result<PhpArray, Thrown>> {
        Some(match self.magic_call("__serialize", &[])? {
            Ok(Value::Array(data)) => Ok(data),
            Ok(_) => {
                let class = &self.template.class;
                let message = format!("{class}::__serialize() must return an array");
                Err(Thrown::new("TypeError", message, 0))
            }
            Err(thrown) => Err(thrown),
        })
    }

    /// What `foreach` throws when `getIterator()` gives no iterator.
    fn no_iterator(&self) -> Thrown {
        let class = &self.template.class;
        Thrown::new(
            "Exception",
            format!(
                "Objects returned by {class}::getIterator() must be traversable or implement interface Iterator"
            ),
            0,
        )
    }
}

/// An entity whose class implements `\Iterator`: `foreach` calls its own
/// methods.
struct EntityIterator(Arc<EntityObject>);

impl EntityIterator {
    fn call(&self, method: &str) -> Result<Value, Thrown> {
        self.0
            .call_method(method, &[])
            .unwrap_or_else(|| Err(undefined_method(&self.0.template.class, method)))
    }
}

impl PhpIterator for EntityIterator {
    fn rewind(&mut self) -> Result<(), Thrown> {
        self.call("rewind").map(drop)
    }

    fn valid(&mut self) -> Result<bool, Thrown> {
        self.call("valid").map(|valid| valid.is_truthy())
    }

    fn current(&mut self) -> Result<Value, Thrown> {
        self.call("current")
    }

    fn key(&mut self) -> Result<Value, Thrown> {
        self.call("key")
    }

    fn next(&mut self) -> Result<(), Thrown> {
        self.call("next").map(drop)
    }
}

impl PhpObject for EntityObject {
    fn class(&self) -> &str {
        &self.template.class
    }

    fn release(&self) -> Vec<Value> {
        let initializer = self.initializer.write().ignore_poison().take();
        drop(initializer);
        let mut contents = Vec::new();
        self.visit_values(&mut |value| contents.push(mem::take(value)));
        contents
    }

    /// All initialized properties, also the private ones, which PHP's
    /// Reflection reads.
    fn properties(&self) -> PhpArray {
        let values = self.values.read().ignore_poison();
        let mut array = PhpArray::with_capacity(values.len());
        for (name, value) in self.template.names.iter().zip(values.iter()) {
            if let Some(value) = value {
                array.insert(name.as_str(), value.clone());
            }
        }
        array
    }

    /// What `json_encode($entity)` writes, a parent's properties first. A
    /// lazy ghost is initialized first, as PHP does; one whose initializer
    /// fails gives what it has.
    fn public_properties(&self) -> PhpArray {
        let _ = self.initialize();
        let mut public = PhpArray::new();
        for (name, value) in self.mangled_properties().iter() {
            if !matches!(name, Key::Str(name) if name.as_bytes().starts_with(b"\0")) {
                public.insert(name.clone(), value.clone());
            }
        }
        public
    }

    fn property(&self, name: &[u8]) -> Option<Value> {
        self.get(str::from_utf8(name).ok()?)
    }

    fn has_property(&self, name: &[u8]) -> bool {
        let position = str::from_utf8(name)
            .ok()
            .and_then(|name| self.template.position(name));
        position.is_some_and(|position| self.values.read().ignore_poison()[position].is_some())
    }

    /// Loads a lazy ghost, as PHP does before a property is read or written.
    fn initialize_lazy(&self) -> Result<(), Thrown> {
        self.initialize()
    }

    /// `$entity->$name` from outside the class: only a public property, and
    /// a lazy ghost is initialized first.
    fn try_property(&self, name: &[u8]) -> Result<Option<Value>, Thrown> {
        let name = String::from_utf8_lossy(name);
        if let Some(public) = &self.template.public {
            let is_public = public.iter().any(|known| *known == name);
            return if is_public {
                self.read(&name)
            } else {
                Ok(None)
            };
        }
        match ReflectionProperty::new(&self.template.class, &name) {
            Ok(property) if property.is_public() => self.read(&name),
            _ => Ok(None),
        }
    }

    /// `serialize($entity)` writes the array of the class's `__serialize()`,
    /// or else the mangled properties: all of them, or those that
    /// `__sleep()` names. A lazy ghost is initialized first, as PHP does;
    /// one whose initializer fails writes what it has.
    fn magic_serialize(&self) -> Option<PhpArray> {
        match self.own_serialize() {
            Some(Ok(data)) => return Some(data),
            Some(Err(_)) => return None,
            None => {}
        }
        let _ = self.initialize();
        let properties = self.mangled_properties();
        match self.magic_call("__sleep", &[]) {
            Some(Ok(Value::Array(names))) => Some(named_properties(&properties, &names)),
            _ => Some(properties),
        }
    }

    /// What `__serialize()` or `__sleep()` throws.
    fn serialize_exception(&self) -> Option<Thrown> {
        match self.own_serialize() {
            Some(done) => done.err(),
            None => self.magic_call("__sleep", &[])?.err(),
        }
    }

    fn instance_of(&self, class: &str) -> bool {
        php_reflection::is_a(&self.template.class, class)
            || (class.eq_ignore_ascii_case("Stringable") && self.is_stringable())
    }

    /// `(string) $entity`: the body of its `__toString()` (decision D2).
    /// A failing `__toString()` gives `None`.
    fn to_php_string(&self) -> Option<php_value::PhpString> {
        let body = find_method(&self.template.class, "__toString")?;
        let this: Object = self.this.upgrade()?;
        match body(&this, Call::default()) {
            Ok(Value::String(string)) => Some(string),
            _ => None,
        }
    }

    fn is_stringable(&self) -> bool {
        find_method(&self.template.class, "__toString").is_some()
    }

    /// `$entity->$name(...$arguments)`: the registered body of the method
    /// (decision D2), or of `__call()` when the class has no such method.
    /// `None` when it has neither.
    fn call_method(&self, name: &str, arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        let this: Object = self.this.upgrade()?;
        if let Some(body) = find_method(&self.template.class, name) {
            return Some(body(&this, Call::with(arguments)));
        }
        let magic = find_method(&self.template.class, "__call")?;
        let arguments = PhpArray::list(arguments.iter().cloned());
        Some(magic(
            &this,
            Call::with(&[Value::from(name), Value::Array(arguments)]),
        ))
    }

    /// `get_class_methods($entity)` from outside the class: the public
    /// methods that have a registered body (decision D2), the class's own
    /// before its parents'.
    fn methods(&self) -> Vec<String> {
        public_methods(&self.template.class)
    }

    fn methods_are_of_class(&self) -> bool {
        true
    }

    /// `$entity[$offset]` when the class implements `\ArrayAccess`.
    fn offset_get(&self, offset: &Value) -> Option<Result<Value, Thrown>> {
        self.interface_call("ArrayAccess", "offsetGet", std::slice::from_ref(offset))
    }

    fn offset_exists(&self, offset: &Value) -> Option<Result<bool, Thrown>> {
        let exists =
            self.interface_call("ArrayAccess", "offsetExists", std::slice::from_ref(offset))?;
        Some(exists.map(|exists| exists.is_truthy()))
    }

    fn offset_set(&self, offset: Option<&Value>, value: Value) -> Option<Result<(), Thrown>> {
        let offset = offset.cloned().unwrap_or(Value::Null);
        let done = self.interface_call("ArrayAccess", "offsetSet", &[offset, value])?;
        Some(done.map(drop))
    }

    fn offset_unset(&self, offset: &Value) -> Option<Result<(), Thrown>> {
        let done =
            self.interface_call("ArrayAccess", "offsetUnset", std::slice::from_ref(offset))?;
        Some(done.map(drop))
    }

    /// `count($entity)` when the class implements `\Countable`.
    fn php_count(&self) -> Option<Result<i64, Thrown>> {
        let count = self.interface_call("Countable", "count", &[])?;
        Some(count.map(|count| ops::to_int(&count)))
    }

    /// `foreach ($entity as ...)`: the entity itself when the class
    /// implements `\Iterator`, or what its `getIterator()` gives when it
    /// implements `\IteratorAggregate`.
    fn iterator(&self) -> Option<Result<Box<dyn PhpIterator>, Thrown>> {
        if php_reflection::is_a(&self.template.class, "Iterator") {
            let entity = self.this.upgrade()?;
            return Some(Ok(Box::new(EntityIterator(entity))));
        }
        let iterator = match self.interface_call("IteratorAggregate", "getIterator", &[])? {
            Ok(Value::Object(iterator)) => iterator,
            Ok(_) => return Some(Err(self.no_iterator())),
            Err(thrown) => return Some(Err(thrown)),
        };
        if let Some(own) = iterator.iterator() {
            return Some(own);
        }
        let pairs = iterator
            .traverse()
            .unwrap_or_else(|| Err(self.no_iterator()));
        Some(pairs.map(|pairs| Box::new(PairsIterator::new(pairs)) as Box<dyn PhpIterator>))
    }

    /// `$entity->jsonSerialize()` when the class implements
    /// `\JsonSerializable`. An implementation without a registered body
    /// throws PHP's `Error` for an undefined method.
    fn json_serialize(&self) -> Option<Result<Value, Thrown>> {
        if !php_reflection::is_a(&self.template.class, "JsonSerializable") {
            return None;
        }
        Some(
            self.call_method("jsonSerialize", &[])
                .unwrap_or_else(|| Err(undefined_method(&self.template.class, "jsonSerialize"))),
        )
    }
}

/// The part of the mangled `properties` that `__sleep()` names. A private
/// property of a parent class has its mangled name in the list.
fn named_properties(properties: &PhpArray, names: &PhpArray) -> PhpArray {
    let mut result = PhpArray::new();
    for name in names.values().filter_map(Value::to_php_string) {
        let is_named = |key: &&Key| match key {
            Key::Int(_) => false,
            Key::Str(key) => {
                let own = key.as_bytes().rsplit(|byte| *byte == 0).next();
                key.as_bytes() == name.as_bytes() || own == Some(name.as_bytes())
            }
        };
        if let Some(key) = properties.keys().find(is_named) {
            let value = properties.get(key).cloned().unwrap_or_default();
            result.insert(key.clone(), value);
        }
    }
    result
}

/// Lets `unserialize()` make objects of the registered class `class`.
///
/// The properties of an object start with their defaults. A class with
/// `__unserialize()` gets the unserialized array. In other classes the
/// properties take the unserialized values, under mangled names too, and
/// then `__wakeup()` runs; a name that the class does not declare is
/// dropped. An object can contain itself, as a parent whose children know
/// it.
pub fn allow_unserialize(classes: &mut Classes, class: &str) {
    classes.allow_in_two_steps(class, instantiator(class), filler());
}

/// Makes `class` known to each `unserialize()` that allows all classes.
///
/// In PHP the autoloader finds each class, for example the user in the
/// session of the security component. The objects are those of
/// [`allow_unserialize`]. The collections of an entity become known too.
pub fn declare_unserialize(class: &str) {
    crate::persistent_collection::declare_unserialize();
    declare_class_in_two_steps(class, instantiator(class), filler());
}

/// An object of `$class` without its constructor.
fn instantiator(class: &str) -> Instantiate {
    let name = class.to_owned();
    Arc::new(move || {
        let object = EntityObject::instantiate(&name);
        let object = object.ok_or_else(|| php_reflection::class_does_not_exist(&name))?;
        Ok(object as Object)
    })
}

fn filler() -> Fill {
    Arc::new(|object, properties| fill(object, &properties))
}

/// Gives an unserialized object its properties.
fn fill(object: &Object, properties: &PhpArray) -> Result<(), Thrown> {
    let Some(object) = object.downcast_ref::<EntityObject>() else {
        return Ok(());
    };
    let data = Value::Array(properties.clone());
    if let Some(done) = object.magic_call("__unserialize", &[data]) {
        return done.map(drop);
    }
    for (key, value) in properties.iter() {
        let key = match key {
            Key::Int(i) => i.to_string(),
            Key::Str(s) => s.to_string_lossy().into_owned(),
        };
        let property = key.rsplit('\0').next().unwrap_or_default();
        object.set(property, value.clone());
    }
    if let Some(done) = object.magic_call("__wakeup", &[]) {
        done?;
    }
    Ok(())
}

/// The body of a `get` hook: it gets `$this`.
pub type GetHook = Arc<dyn Fn(&EntityObject) -> Result<Value, Thrown> + Send + Sync>;

/// The body of a `set` hook: it gets `$this` and `$value`.
pub type SetHook = Arc<dyn Fn(&EntityObject, Value) -> Result<(), Thrown> + Send + Sync>;

/// The hooks of a property (PHP 8.4). Their bodies reach the backing value
/// with [`EntityObject::read_backing`] and [`EntityObject::assign_backing`].
#[derive(Clone, Default)]
pub struct PropertyHooks {
    get: Option<GetHook>,
    set: Option<SetHook>,
    is_virtual: bool,
}

impl std::fmt::Debug for PropertyHooks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PropertyHooks")
            .field("get", &self.get.is_some())
            .field("set", &self.set.is_some())
            .field("is_virtual", &self.is_virtual)
            .finish()
    }
}

impl PropertyHooks {
    /// The hooks of a property with a backing value.
    pub fn new() -> Self {
        Self::default()
    }

    /// The hooks of a virtual property: no hook uses a backing value.
    pub fn new_virtual() -> Self {
        Self {
            is_virtual: true,
            ..Self::default()
        }
    }

    /// `get { ... }`.
    #[must_use]
    pub fn get(
        mut self,
        body: impl Fn(&EntityObject) -> Result<Value, Thrown> + Send + Sync + 'static,
    ) -> Self {
        self.get = Some(Arc::new(body));
        self
    }

    /// `set { ... }`.
    #[must_use]
    pub fn set(
        mut self,
        body: impl Fn(&EntityObject, Value) -> Result<(), Thrown> + Send + Sync + 'static,
    ) -> Self {
        self.set = Some(Arc::new(body));
        self
    }
}

static HOOKS: RwLock<Vec<(String, String, PropertyHooks)>> = RwLock::new(Vec::new());

/// Declares the hooks of `$class::$property`, a property that the class
/// itself declares. Objects made before keep the hooks they had.
pub fn register_property_hooks(class: &str, property: &str, hooks: PropertyHooks) {
    let mut all = HOOKS.write().ignore_poison();
    all.retain(|(c, p, _)| !(c.eq_ignore_ascii_case(class) && p == property));
    all.push((class.to_owned(), property.to_owned(), hooks));
    drop(all);
    TEMPLATES.write().ignore_poison().clear();
}

/// The hooks that `$class` itself declares on `$property`.
fn property_hooks(class: &str, property: &str) -> Option<PropertyHooks> {
    HOOKS
        .read()
        .ignore_poison()
        .iter()
        .find(|(c, p, _)| c.eq_ignore_ascii_case(class) && p == property)
        .map(|(_, _, hooks)| hooks.clone())
}

/// `ReflectionProperty::isVirtual()`.
pub fn is_virtual(property: &ReflectionProperty) -> bool {
    property_hooks(property.class(), property.get_name()).is_some_and(|hooks| hooks.is_virtual)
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
    pub event: Option<&'a dyn php2rs_doctrine_event_manager::EventArgs>,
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

/// The bodies of the methods, by class. A lookup is done for each call of a
/// method, and an application has thousands of methods.
#[derive(Default)]
struct Methods {
    /// The methods of a class, by its name in lower case. Each list has the
    /// order of the registration.
    by_class: HashMap<String, Vec<(String, MethodBody)>>,
}

impl Methods {
    /// The methods that `class` itself declares.
    fn of(&self, class: &str) -> &[(String, MethodBody)] {
        // A name of a usual length takes no memory.
        let mut buffer = [0; 128];
        let methods = match buffer.get_mut(..class.len()) {
            Some(lower) => {
                lower.copy_from_slice(class.as_bytes());
                lower.make_ascii_lowercase();
                str::from_utf8(lower)
                    .ok()
                    .and_then(|lower| self.by_class.get(lower))
            }
            None => self.by_class.get(&class.to_ascii_lowercase()),
        };
        methods.map_or(&[], Vec::as_slice)
    }
}

static METHODS: LazyLock<RwLock<Methods>> = LazyLock::new(RwLock::default);

/// Declares the body of `$class::$method()`.
pub fn register_method(class: &str, method: &str, body: MethodBody) {
    let mut methods = METHODS.write().ignore_poison();
    let methods = methods
        .by_class
        .entry(class.to_ascii_lowercase())
        .or_default();
    methods.retain(|(m, _)| !m.eq_ignore_ascii_case(method));
    methods.push((method.to_owned(), body));
}

/// The body of `$class::$method()`, looked up through the parent classes
/// (class and method names are case-insensitive).
pub fn find_method(class: &str, method: &str) -> Option<MethodBody> {
    let methods = METHODS.read().ignore_poison();
    let mut current = Some(Cow::Borrowed(class));
    let mut depth = 0;
    while let Some(name) = current {
        if let Some((_, body)) = methods
            .of(&name)
            .iter()
            .find(|(m, _)| m.eq_ignore_ascii_case(method))
        {
            return Some(body.clone());
        }
        depth += 1;
        current = php_reflection::class_info(&name)
            .and_then(|info| info.parent().map(|parent| Cow::Owned(parent.to_owned())))
            .filter(|_| depth < 64);
    }
    None
}

/// The public methods of `$class` and its parents that have a registered
/// body. A method that the class table declares as protected or private is
/// left out; one that it does not declare counts as public.
fn public_methods(class: &str) -> Vec<String> {
    let methods = METHODS.read().ignore_poison();
    let mut names: Vec<String> = Vec::new();
    // Includes the hidden names, so that a parent's method cannot show
    // through an override.
    let mut seen: Vec<String> = Vec::new();
    let mut current = Some(class.to_owned());
    let mut depth = 0;
    while let Some(name) = current {
        let info = php_reflection::class_info(&name);
        for (method, _) in methods.of(&name) {
            if seen.iter().any(|s| s.eq_ignore_ascii_case(method)) {
                continue;
            }
            seen.push(method.clone());
            let is_public = info.as_ref().is_none_or(|info| {
                info.methods()
                    .iter()
                    .find(|m| m.name().eq_ignore_ascii_case(method))
                    .is_none_or(php_reflection::MethodInfo::is_public)
            });
            if is_public {
                names.push(method.clone());
            }
        }
        depth += 1;
        current = info
            .and_then(|info| info.parent().map(str::to_owned))
            .filter(|_| depth < 64);
    }
    names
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
/// object through `PhpObject::call_method()`.
///
/// An undefined method gives PHP's `Error`. But an entity with a
/// `__call()` body gets the calls to the methods that it does not have.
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
    args: &dyn php2rs_doctrine_event_manager::EventArgs,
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
    let values = entity.values.read().ignore_poison().clone();
    let proxy = entity.proxy.as_ref().map(|state| {
        let state = state.read().ignore_poison();
        RwLock::new(ProxyState {
            initialized: state.initialized,
            set_initialized_calls: 0,
        })
    });
    let clone: Arc<EntityObject> = Arc::new_cyclic(|this| EntityObject {
        template: Arc::clone(&entity.template),
        this: this.clone(),
        values: RwLock::new(values),
        proxy,
        lazy: RwLock::new(LazyProperties::default()),
        initializer: RwLock::new(None),
        initializing: AtomicBool::new(false),
    });
    clone.list();
    let clone: Object = clone;
    if let Some(body) = find_method(clone.class(), "__clone") {
        body(&clone, Call::default())?;
    }
    Ok(clone)
}

impl RawProperties for EntityObject {
    fn raw_property(&self, name: &str) -> Option<Result<Value, Thrown>> {
        let position = self.template.position(name)?;
        let value = self.values.read().ignore_poison()[position].clone();
        Some(value.ok_or_else(|| {
            Thrown::new(
                "Error",
                format!(
                    "Typed property {}::${name} must not be accessed before initialization",
                    self.template.class
                ),
                0,
            )
        }))
    }
}

impl ReflectionObject for EntityObject {
    fn set_raw_property(&self, name: &str, value: Value) -> Option<Result<(), Thrown>> {
        if let Err(error) = self.check_readonly(name, "modify") {
            return Some(Err(error));
        }
        let result = self.write(name, Some(value));
        if matches!(result, Some(Ok(()))) {
            self.lazy.write().ignore_poison().complete_property(name);
        }
        result
    }

    fn unset_raw_property(&self, name: &str) -> Option<Result<(), Thrown>> {
        if let Err(error) = self.check_readonly(name, "unset") {
            return Some(Err(error));
        }
        self.write(name, None)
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
    dyn Fn(&Object, &Object, &dyn php2rs_doctrine_event_manager::EventArgs) -> Result<(), Thrown>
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
    args: &dyn php2rs_doctrine_event_manager::EventArgs,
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
