//! `AbstractQuery`: what DQL and native queries share, the parameters, the
//! hints, the hydration mode and the result set mapping, and the result
//! functions (`getResult()`, `getSingleResult()`, ...).
//!
//! The state is behind a lock, so a query's setters take `&self` (PHP's
//! fluent `$this`) and its futures are `Send`. A result is a [`Value`]:
//! the array of a hydration, the scalar of `HYDRATE_SINGLE_SCALAR`, or
//! the affected row count of a DQL UPDATE or DELETE. A cacheable query
//! of an em with the second-level cache goes through its query cache
//! (`executeUsingQueryCache()`). The result cache is DBAL's: the query's
//! [`QueryCacheProfile`] goes to `Connection::executeQuery()`. The
//! hydration cache keeps the hydrated result in the profile's pool under
//! the real key of its profile; a hit gives the same values (entities
//! included) that were saved, where PHP's serializing `ArrayAdapter`
//! gives copies. A custom hydration mode is a hydrator registered for its
//! class name (`custom_hydrator.rs`); `toIterable()` hydrates row by row
//! but reads the rows whole.
//!
//! Upstream: doctrine/orm src/AbstractQuery.php src/NoResultException.php src/NonUniqueResultException.php src/UnexpectedResultException.php

use std::sync::{Arc, Mutex, MutexGuard};

use php2rs_compatibility_tools::value as php_value;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};
use php2rs_doctrine_dbal::WrapperParameterType;
use php2rs_doctrine_dbal::cache::{CacheItemPool, PoolValue, QueryCacheProfile};

use crate::collection_object::ArrayCollectionObject;
use crate::entity_manager_interface::EntityManagerInterface;
use crate::internal::hydration::{self, HydrationHints, Iterable};
use crate::lazy_criteria_collection::LazyCriteriaCollection;
use crate::persistent_collection::PersistentCollection;
use crate::poison::IgnorePoison;
use crate::query::context::{
    FORCE_DBAL_TYPE_CONVERSION, HINT_INTERNAL_ITERATION, HINT_READ_ONLY, HINT_REFRESH,
    HINT_REFRESH_ENTITY, Hint,
};
pub use crate::query::context::{
    HYDRATE_ARRAY, HYDRATE_OBJECT, HYDRATE_SCALAR, HYDRATE_SCALAR_COLUMN, HYDRATE_SIMPLEOBJECT,
    HYDRATE_SINGLE_SCALAR,
};
use crate::query::{Parameter, ParameterName, ResultSetMapping, hydration_mode_name};
use crate::run_now::run_now;
use crate::unit_of_work::{HINT_DEFEREAGERLOAD, Hints};
use crate::utility::{key_text, to_text};

/// `NoResultException::class`.
pub const NO_RESULT_EXCEPTION: &str = "Doctrine\\ORM\\NoResultException";
/// `NonUniqueResultException::class`.
pub const NON_UNIQUE_RESULT_EXCEPTION: &str = "Doctrine\\ORM\\NonUniqueResultException";
/// `UnexpectedResultException::class`.
pub const UNEXPECTED_RESULT_EXCEPTION: &str = "Doctrine\\ORM\\UnexpectedResultException";
/// `NonUniqueResultException::DEFAULT_MESSAGE`.
pub const NON_UNIQUE_RESULT_DEFAULT_MESSAGE: &str =
    "More than one result was found for query although one row or none was expected.";

/// `new NoResultException()`.
pub fn no_result() -> Thrown {
    Thrown::new(
        NO_RESULT_EXCEPTION,
        "No result was found for query although at least one row was expected.",
        0,
    )
}

/// `new NonUniqueResultException($message)`.
pub fn non_unique_result(message: Option<&str>) -> Thrown {
    Thrown::new(
        NON_UNIQUE_RESULT_EXCEPTION,
        message.unwrap_or(NON_UNIQUE_RESULT_DEFAULT_MESSAGE),
        0,
    )
}

/// Declares the query result exception classes in persistence's class
/// registry.
pub(crate) fn register_classes() {
    use php2rs_doctrine_persistence::php_reflection::{ClassInfo, register_class};

    register_class(
        ClassInfo::class(UNEXPECTED_RESULT_EXCEPTION)
            .extends("RuntimeException")
            .implements("Doctrine\\ORM\\Exception\\ORMException"),
    );
    for class in [NO_RESULT_EXCEPTION, NON_UNIQUE_RESULT_EXCEPTION] {
        register_class(ClassInfo::class(class).extends(UNEXPECTED_RESULT_EXCEPTION));
    }
    hydration::register_classes();
}

/// The hydration cache's answer for an execution.
pub enum HydrationCacheLookup {
    /// No hydration cache profile.
    None,
    /// The cached result.
    Hit(Value),
    /// `$setCacheEntry`: saves `$result + [$realCacheKey => $data]`.
    Miss {
        cache: Arc<dyn CacheItemPool>,
        item: php2rs_doctrine_dbal::cache::CacheItem,
        result: PhpArray,
        real_cache_key: Key,
    },
}

impl HydrationCacheLookup {
    /// `$setCacheEntry($data)`.
    pub fn set_cache_entry(self, data: &Value) {
        if let Self::Miss {
            cache,
            item,
            mut result,
            real_cache_key,
        } = self
        {
            // `$result + [$realCacheKey => $data]`.
            if !result.contains_key(&real_cache_key) {
                result.insert(real_cache_key, data.clone());
            }
            cache.save(item.set(PoolValue::Value(Value::Array(result))));
        }
    }
}

/// What `_doExecute()` gives: the rows of a SELECT, or the affected row
/// count of an UPDATE or DELETE.
#[derive(Debug, Clone)]
pub enum Executed {
    Rows(Vec<PhpArray>),
    Count(i64),
}

#[derive(Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent flags that mirror PHP's properties"
)]
struct Inner {
    parameters: Vec<Parameter>,
    hints: Vec<(String, Hint)>,
    hydration_mode: i64,
    /// Bumped by `setHint()` and `setHydrationMode()`, which make a DQL
    /// query dirty (`Query::setHint()`, `Query::setHydrationMode()`).
    changes: u64,
    result_set_mapping: Option<ResultSetMapping>,
    // The second-level cache options.
    cacheable: bool,
    lifetime: i64,
    cache_region: Option<String>,
    cache_mode: Option<i64>,
    // The result and hydration caches.
    /// The user-specified `ResultCacheProfile` (the result cache).
    query_cache_profile: Option<QueryCacheProfile>,
    /// Whether or not caching of the result set is to be expired.
    expire_result_cache: bool,
    hydration_cache_profile: Option<QueryCacheProfile>,
}

/// The state of an `AbstractQuery`.
pub struct QueryState {
    em: Arc<dyn EntityManagerInterface>,
    inner: Mutex<Inner>,
}

impl std::fmt::Debug for QueryState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("QueryState").finish_non_exhaustive()
    }
}

/// The hints that the built-in hydrators read.
pub(crate) fn hydration_hints(hints: &PhpArray) -> (Hints, HydrationHints) {
    let get = |name: &str| hints.get(&name.into());
    let isset = |value: Option<&Value>| value.is_some_and(|value| !value.is_null());
    let is_true = |value: Option<&Value>| matches!(value, Some(Value::Bool(true)));
    let mut fetch_mode = Vec::new();
    if let Some(Value::Array(modes)) = get("fetchMode") {
        for (class, assocs) in modes.iter() {
            if let Value::Array(assocs) = assocs {
                for (assoc, mode) in assocs.iter() {
                    let mode = match mode {
                        Value::Int(i) => Some(*i),
                        Value::Null => None,
                        other => to_text(other).parse().ok(),
                    };
                    fetch_mode.push((key_text(class), key_text(assoc), mode));
                }
            }
        }
    }
    let refresh_entity = match get(HINT_REFRESH_ENTITY) {
        Some(Value::Object(entity)) => Some(entity.clone()),
        _ => None,
    };
    let defer = get(HINT_DEFEREAGERLOAD);
    let hints = Hints {
        refresh: isset(get(HINT_REFRESH)),
        refresh_entity,
        read_only: is_true(get(HINT_READ_ONLY)),
        defer_eager_load: isset(defer),
        fetch_mode,
        force_dbal_type_conversion: isset(get(FORCE_DBAL_TYPE_CONVERSION)),
        internal_iteration: get(HINT_INTERNAL_ITERATION).is_some_and(Value::is_truthy),
        ..Hints::default()
    };
    let extra = HydrationHints {
        defer_eager_load: isset(defer).then(|| is_true(defer)),
        collection: None,
    };
    (hints, extra)
}

/// `$hint !== null` for `isset($hints[$name])`.
fn isset(hint: Option<&Hint>) -> bool {
    match hint {
        None | Some(Hint::Value(Value::Null)) => false,
        Some(_) => true,
    }
}

fn default_hints(em: &dyn EntityManagerInterface) -> Vec<(String, Hint)> {
    em.get_configuration()
        .get_default_query_hints()
        .iter()
        .map(|(k, v)| (key_text(k), Hint::Value(v.clone())))
        .collect()
}

impl QueryState {
    /// `new AbstractQuery($em)`.
    pub fn new(em: &Arc<dyn EntityManagerInterface>) -> Self {
        Self {
            em: em.clone(),
            inner: Mutex::new(Inner {
                hints: default_hints(em.as_ref()),
                hydration_mode: crate::query::context::HYDRATE_OBJECT,
                ..Inner::default()
            }),
        }
    }

    fn st(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().ignore_poison()
    }

    /// `__clone()`: the clone has no parameters and the default hints.
    #[must_use]
    pub fn clone_state(&self) -> Self {
        let st = self.st();
        Self {
            em: self.em.clone(),
            inner: Mutex::new(Inner {
                parameters: Vec::new(),
                hints: default_hints(&*self.em),
                hydration_mode: st.hydration_mode,
                changes: 0,
                result_set_mapping: st.result_set_mapping.clone(),
                cacheable: st.cacheable,
                lifetime: st.lifetime,
                cache_region: st.cache_region.clone(),
                cache_mode: st.cache_mode,
                query_cache_profile: st.query_cache_profile.clone(),
                expire_result_cache: st.expire_result_cache,
                hydration_cache_profile: st.hydration_cache_profile.clone(),
            }),
        }
    }

    /// Retrieves the associated `EntityManager` of this query instance.
    pub fn get_entity_manager(&self) -> &Arc<dyn EntityManagerInterface> {
        &self.em
    }

    /// Frees the resources used by the query object (the parameters).
    pub fn free(&self) {
        self.st().parameters.clear();
    }

    /// Get all defined parameters.
    pub fn get_parameters(&self) -> Vec<Parameter> {
        self.st().parameters.clone()
    }

    /// Gets a query parameter.
    pub fn get_parameter(&self, key: impl Into<ParameterName>) -> Option<Parameter> {
        let key = Parameter::normalize_name(key);
        self.st()
            .parameters
            .iter()
            .find(|p| p.get_name() == key)
            .cloned()
    }

    /// Sets a collection of query parameters.
    pub fn set_parameters(&self, parameters: Vec<Parameter>) {
        self.st().parameters = parameters;
    }

    /// Sets the query parameters of an array (`new Parameter($key, $value)`
    /// for each entry).
    pub fn set_parameters_array(&self, parameters: &PhpArray) {
        let parameters = parameters
            .iter()
            .map(|(k, v)| {
                let name = match k {
                    Key::Int(i) => ParameterName::Int(*i),
                    Key::Str(_) => ParameterName::String(key_text(k)),
                };
                Parameter::new(name, v.clone(), None)
            })
            .collect();
        self.set_parameters(parameters);
    }

    /// Sets a query parameter.
    pub fn set_parameter(
        &self,
        key: impl Into<ParameterName>,
        value: impl Into<Value>,
        type_: Option<WrapperParameterType>,
    ) {
        let key = key.into();
        let name = Parameter::normalize_name(key.clone());
        let mut st = self.st();
        if let Some(existing) = st.parameters.iter_mut().find(|p| p.get_name() == name) {
            existing.set_value(value, type_);
            return;
        }
        st.parameters.push(Parameter::new(key, value, type_));
    }

    /// Loads the lazy collections that are parameters of the query, so that
    /// [`Self::process_parameter_value`] finds them loaded with every
    /// driver. The value of a parameter with a type is not processed, so
    /// its collection is not loaded. Opens an async connection first, which
    /// the SQL of the query needs.
    pub async fn load_collection_parameters(&self) -> Result<(), Thrown> {
        self.em.connect().await?;
        for parameter in self.get_parameters() {
            if parameter.type_was_specified() {
                continue;
            }
            let value = parameter.get_value();
            if let Some(collection) = PersistentCollection::from_value(value) {
                collection.initialize().await?;
            } else if let Value::Object(object) = value
                && let Some(collection) = object.downcast_ref::<LazyCriteriaCollection>()
            {
                collection.initialize().await?;
            }
        }
        Ok(())
    }

    /// Processes an individual parameter value. A lazy collection that is
    /// not loaded yet is loaded here on a synchronous driver (see
    /// [`run_now`]).
    pub fn process_parameter_value(&self, value: &Value) -> Result<Value, Thrown> {
        match value {
            Value::Null
            | Value::Bool(_)
            | Value::Int(_)
            | Value::Float(_)
            | Value::String(_)
            | Value::Resource(_) => Ok(value.clone()),
            Value::Array(array) => Ok(Value::Array(self.process_array_parameter_value(array)?)),
            Value::Object(object) => {
                if let Some(collection) = ArrayCollectionObject::from_value(value) {
                    let elements = collection.lock().to_array();
                    return Ok(Value::Array(self.process_array_parameter_value(&elements)?));
                }
                if let Some(collection) = PersistentCollection::from_value(value) {
                    // `iterator_to_array($value)` loads the collection.
                    let elements = run_now(collection.to_array())?;
                    return Ok(Value::Array(self.process_array_parameter_value(&elements)?));
                }
                if let Some(backing) = object
                    .downcast_ref::<php_value::object::EnumCase>()
                    .and_then(php_value::object::EnumCase::value)
                {
                    return Ok(backing.clone());
                }
                if let Some(metadata) =
                    crate::collection_object::downcast::<crate::mapping::ClassMetadata>(object)
                {
                    return Ok(Value::from(metadata.read().name.as_str()));
                }
                // Silence any mapping exceptions. These can occur if the
                // object in question is not a mapped entity, in which case
                // we just don't do any preparation on the value.
                let class = object.class().to_owned();
                if self.em.is_transient(&class).unwrap_or(true) {
                    return self.potentially_process_iterable(value);
                }
                let id = self
                    .em
                    .get_unit_of_work()
                    .get_single_identifier_value(object)?;
                if id.is_null() {
                    return Err(crate::exception::invalid_identifier_binding_entity(&class));
                }
                Ok(id)
            }
        }
    }

    /// `potentiallyProcessIterable()`: a `Traversable` object (such as a
    /// generator) becomes `iterator_to_array($value)`, processed as an
    /// array; any other value is returned as it is.
    fn potentially_process_iterable(&self, value: &Value) -> Result<Value, Thrown> {
        let Value::Object(object) = value else {
            return Ok(value.clone());
        };
        let Some(pairs) = object.traverse() else {
            return Ok(value.clone());
        };
        let mut array = PhpArray::new();
        for (key, element) in pairs? {
            let key = Key::from_value(&key)
                .ok_or_else(|| Thrown::new("TypeError", "Illegal offset type", 0))?;
            array.insert(key, element);
        }
        Ok(Value::Array(self.process_array_parameter_value(&array)?))
    }

    /// Process a parameter value which was previously identified as an
    /// array.
    fn process_array_parameter_value(&self, value: &PhpArray) -> Result<PhpArray, Thrown> {
        let mut processed = PhpArray::new();
        for (key, param_value) in value.iter() {
            let param_value = self.process_parameter_value(param_value)?;
            let param_value = match param_value {
                // reset($paramValue)
                Value::Array(array) => array.values().next().cloned().unwrap_or(Value::Bool(false)),
                other => other,
            };
            processed.insert(key.clone(), param_value);
        }
        Ok(processed)
    }

    /// Sets the `ResultSetMapping` that should be used for hydration.
    pub fn set_result_set_mapping(&self, mut rsm: ResultSetMapping) -> Result<(), Thrown> {
        // translateNamespaces()
        for (_, class_name) in rsm.alias_map.iter_mut() {
            let class = self.em.get_class_metadata(class_name)?;
            class_name.clone_from(&class.read().name);
        }
        for (_, class_name) in rsm.declaring_classes.iter_mut() {
            let class = self.em.get_class_metadata(class_name)?;
            class_name.clone_from(&class.read().name);
        }
        self.st().result_set_mapping = Some(rsm);
        Ok(())
    }

    /// Gets the `ResultSetMapping` used for hydration.
    pub fn get_result_set_mapping(&self) -> Option<ResultSetMapping> {
        self.st().result_set_mapping.clone()
    }

    /// The mapping, set from the parser's when none is set yet.
    pub(crate) fn result_set_mapping_or(&self, rsm: impl FnOnce() -> ResultSetMapping) {
        let mut st = self.st();
        if st.result_set_mapping.is_none() {
            st.result_set_mapping = Some(rsm());
        }
    }

    /// Change the default fetch mode of an association for this query.
    pub fn set_fetch_mode(&self, class: &str, assoc_name: &str, fetch_mode: i64) {
        let mut st = self.st();
        let position = st.hints.iter().position(|(n, _)| n == "fetchMode");
        let mut modes = match position.map(|p| &st.hints[p].1) {
            Some(Hint::Value(Value::Array(modes))) => modes.clone(),
            _ => PhpArray::new(),
        };
        let class_key = Key::from(class);
        let mut class_modes = match modes.get(&class_key) {
            Some(Value::Array(class_modes)) => class_modes.clone(),
            _ => PhpArray::new(),
        };
        class_modes.insert(assoc_name, Value::Int(fetch_mode));
        modes.insert(class_key, Value::Array(class_modes));
        let hint = Hint::Value(Value::Array(modes));
        match position {
            Some(p) => st.hints[p].1 = hint,
            None => st.hints.push(("fetchMode".to_owned(), hint)),
        }
    }

    /// Defines the processing mode to be used during hydration /
    /// result set transformation.
    pub fn set_hydration_mode(&self, hydration_mode: i64) {
        let mut st = self.st();
        st.hydration_mode = hydration_mode;
        st.changes += 1;
    }

    /// How many times a hint or the hydration mode was set: a DQL query
    /// is dirty when this changed since it was parsed.
    pub fn changes(&self) -> u64 {
        self.st().changes
    }

    /// Gets the hydration mode currently used by the query.
    pub fn get_hydration_mode(&self) -> i64 {
        self.st().hydration_mode
    }

    /// Sets a query hint. If the hint name is not recognized, it is
    /// silently ignored.
    pub fn set_hint(&self, name: &str, value: Hint) {
        let mut st = self.st();
        st.changes += 1;
        match st.hints.iter_mut().find(|(n, _)| n == name) {
            Some((_, hint)) => *hint = value,
            None => st.hints.push((name.to_owned(), value)),
        }
    }

    /// Gets the value of a query hint. If the hint name is not
    /// recognized, FALSE is returned.
    pub fn get_hint(&self, name: &str) -> Hint {
        self.st()
            .hints
            .iter()
            .find(|(n, _)| n == name)
            .map_or(Hint::Value(Value::Bool(false)), |(_, h)| h.clone())
    }

    pub fn has_hint(&self, name: &str) -> bool {
        isset(
            self.st()
                .hints
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, h)| h),
        )
    }

    /// Return the key value map of query hints that are currently set.
    pub fn get_hints(&self) -> Vec<(String, Hint)> {
        self.st().hints.clone()
    }

    /// Enable/disable second level query (result) caching for this query.
    pub fn set_cacheable(&self, cacheable: bool) {
        self.st().cacheable = cacheable;
    }

    pub fn is_cacheable(&self) -> bool {
        self.st().cacheable
    }

    pub fn set_cache_region(&self, cache_region: &str) {
        self.st().cache_region = Some(cache_region.to_owned());
    }

    /// Obtain the name of the second level query cache region in which
    /// query results will be stored.
    pub fn get_cache_region(&self) -> Option<String> {
        self.st().cache_region.clone()
    }

    /// Sets the life-time for this query into second level cache.
    pub fn set_lifetime(&self, lifetime: i64) {
        self.st().lifetime = lifetime;
    }

    pub fn get_lifetime(&self) -> i64 {
        self.st().lifetime
    }

    pub fn get_cache_mode(&self) -> Option<i64> {
        self.st().cache_mode
    }

    pub fn set_cache_mode(&self, cache_mode: Option<i64>) {
        self.st().cache_mode = cache_mode;
    }

    /// `$this->hasCache`: whether the em has the second-level cache.
    pub fn has_cache(&self) -> bool {
        self.em.get_configuration().is_second_level_cache_enabled()
    }

    /// `$this->cacheLogger`.
    pub(crate) fn cache_logger(&self) -> Option<Arc<dyn crate::cache::logging::CacheLogger>> {
        if !self.has_cache() {
            return None;
        }
        self.em
            .get_configuration()
            .get_second_level_cache_configuration()
            .and_then(|config| config.get_cache_logger())
    }

    /// Set a cache profile for hydration caching. If no result cache
    /// driver is set in the `QueryCacheProfile`, the default hydration
    /// cache of the configuration is used.
    pub fn set_hydration_cache_profile(&self, profile: Option<QueryCacheProfile>) {
        let Some(mut profile) = profile else {
            self.st().hydration_cache_profile = None;
            return;
        };

        if profile.get_result_cache().is_none()
            && let Some(default_hydration_cache_impl) =
                self.em.get_configuration().get_hydration_cache()
        {
            profile = profile.set_result_cache(default_hydration_cache_impl);
        }

        self.st().hydration_cache_profile = Some(profile);
    }

    pub fn get_hydration_cache_profile(&self) -> Option<QueryCacheProfile> {
        self.st().hydration_cache_profile.clone()
    }

    /// Set a cache profile for the result cache. If no result cache
    /// driver is set in the `QueryCacheProfile`, the default result cache
    /// driver is used from the configuration.
    pub fn set_result_cache_profile(&self, profile: Option<QueryCacheProfile>) {
        let Some(mut profile) = profile else {
            self.st().query_cache_profile = None;
            return;
        };

        if profile.get_result_cache().is_none()
            && let Some(default_result_cache) = self.em.get_configuration().get_result_cache()
        {
            profile = profile.set_result_cache(default_result_cache);
        }

        self.st().query_cache_profile = Some(profile);
    }

    /// Defines a cache driver to be used for caching result sets and
    /// implicitly enables caching. `None` keeps the profile's lifetime and
    /// key (`getCacheKey()` throws `NoCacheKey` when it has none).
    pub fn set_result_cache(
        &self,
        result_cache: Option<Arc<dyn CacheItemPool>>,
    ) -> Result<(), Thrown> {
        let mut st = self.st();
        let Some(result_cache) = result_cache else {
            if let Some(profile) = &st.query_cache_profile {
                let cache_key = profile
                    .get_cache_key()
                    .map_err(|e| crate::exception::from_dbal(&e))?
                    .to_owned();
                st.query_cache_profile = Some(QueryCacheProfile::new(
                    profile.get_lifetime(),
                    Some(cache_key),
                    None,
                ));
            }
            return Ok(());
        };

        st.query_cache_profile = Some(match &st.query_cache_profile {
            Some(profile) => profile.set_result_cache(result_cache),
            None => QueryCacheProfile::new(0, None, Some(result_cache)),
        });
        Ok(())
    }

    /// Enables caching of the results of this query, for given or default
    /// amount of seconds and optionally specifies which ID to use for the
    /// cache entry.
    pub fn enable_result_cache(&self, lifetime: Option<i64>, result_cache_id: Option<&str>) {
        self.set_result_cache_lifetime(lifetime);
        self.set_result_cache_id(result_cache_id);
    }

    /// Disables caching of the results of this query.
    pub fn disable_result_cache(&self) {
        self.st().query_cache_profile = None;
    }

    /// Defines how long the result cache will be active before expire.
    pub fn set_result_cache_lifetime(&self, lifetime: Option<i64>) {
        let lifetime = lifetime.unwrap_or(0);

        let current = self.st().query_cache_profile.clone();
        if let Some(profile) = current {
            self.st().query_cache_profile = Some(profile.set_lifetime(lifetime));
            return;
        }

        let mut profile = QueryCacheProfile::new(lifetime, None, None);

        if let Some(cache) = self.em.get_configuration().get_result_cache() {
            profile = profile.set_result_cache(cache);
        }

        self.st().query_cache_profile = Some(profile);
    }

    /// Defines if the result cache is active or not.
    pub fn expire_result_cache(&self, expire: bool) {
        self.st().expire_result_cache = expire;
    }

    /// Retrieves if the resultset cache is active or not.
    pub fn get_expire_result_cache(&self) -> bool {
        self.st().expire_result_cache
    }

    pub fn get_query_cache_profile(&self) -> Option<QueryCacheProfile> {
        self.st().query_cache_profile.clone()
    }

    /// Set the result cache id to use to store the result set cache
    /// entry. If this is not explicitly set by the developer then a hash
    /// is automatically generated for you.
    pub fn set_result_cache_id(&self, id: Option<&str>) {
        let profile = self.st().query_cache_profile.clone();
        match profile {
            None => self.set_result_cache_profile(Some(QueryCacheProfile::new(
                0,
                id.map(str::to_owned),
                None,
            ))),
            Some(profile) => {
                self.st().query_cache_profile = Some(profile.set_cache_key(id.map(str::to_owned)));
            }
        }
    }

    /// `getHydrationCacheId()`: `[$key, $hash]` of the hydration cache
    /// entry for the query's SQL (`None` without a hydration cache
    /// profile).
    pub(crate) fn get_hydration_cache_id(
        &self,
        sql: &str,
    ) -> Result<Option<(String, php_value::PhpString)>, Thrown> {
        let mut parameters = PhpArray::new();
        let mut types = php2rs_doctrine_dbal::ParameterTypes::new();

        for parameter in self.get_parameters() {
            let name = Key::from_bytes(parameter.get_name().as_bytes());
            parameters.insert(
                name.clone(),
                self.process_parameter_value(parameter.get_value())?,
            );
            types.insert(name, parameter.get_type().clone());
        }

        let Some(query_cache_profile) = self.get_hydration_cache_profile() else {
            return Ok(None);
        };
        let mut hints = self.hints_array();
        // The key can be that of a cache on the disk, so it has the name.
        let mode = self.get_hydration_mode();
        let name = hydration_mode_name(mode);
        let is_number = name.parse() == Ok(mode);
        let mode = if is_number {
            Value::Int(mode)
        } else {
            name.as_str().into()
        };
        hints.insert("hydrationMode", mode);

        hints.ksort();

        Ok(Some(query_cache_profile.generate_cache_keys(
            sql,
            &parameters,
            &types,
            &hints,
        )))
    }

    /// The hydration cache's pool and the entry for the query's SQL: the
    /// cached result on a hit, or what a miss saves the result with.
    pub fn hydration_cache_lookup(&self, sql: &str) -> Result<HydrationCacheLookup, Thrown> {
        let Some((cache_key, real_cache_key)) = self.get_hydration_cache_id(sql)? else {
            return Ok(HydrationCacheLookup::None);
        };
        let Some(cache) = self
            .get_hydration_cache_profile()
            .and_then(|profile| profile.get_result_cache().cloned())
        else {
            return Ok(HydrationCacheLookup::None);
        };
        let cache_item = cache.get_item(&cache_key)?;
        let real_cache_key = Key::from(real_cache_key);
        let result = match cache_item.get() {
            Some(PoolValue::Value(Value::Array(result))) if cache_item.is_hit() => result.clone(),
            _ => PhpArray::new(),
        };

        // `isset($result[$realCacheKey])`.
        if let Some(cached) = result.get(&real_cache_key)
            && !matches!(cached, Value::Null)
        {
            return Ok(HydrationCacheLookup::Hit(cached.clone()));
        }

        Ok(HydrationCacheLookup::Miss {
            cache,
            item: cache_item,
            result,
            real_cache_key,
        })
    }

    /// `$this->hints` as a PHP array: a lock mode is its integer, the
    /// walkers are their class names.
    pub fn hints_array(&self) -> PhpArray {
        let mut array = PhpArray::new();
        for (name, hint) in &self.st().hints {
            let value = match hint {
                Hint::Value(value) => value.clone(),
                Hint::LockMode(mode) => Value::Int(match mode {
                    php2rs_doctrine_dbal::LockMode::None => 0,
                    php2rs_doctrine_dbal::LockMode::Optimistic => 1,
                    php2rs_doctrine_dbal::LockMode::PessimisticRead => 2,
                    php2rs_doctrine_dbal::LockMode::PessimisticWrite => 4,
                }),
                Hint::TreeWalkers(walkers) => Value::Array(PhpArray::list(
                    walkers.iter().map(|w| Value::string(w.name)),
                )),
                Hint::OutputWalker(walker) => Value::string(walker.name),
            };
            array.insert(Key::from(name.as_str()), value);
        }
        array
    }

    /// `AbstractQuery::getHash()` of a query's SQL: `sha1($query . '-' .
    /// serialize($params) . '-' . serialize($hints))`, the hints sorted
    /// by name.
    pub fn get_hash(&self, query: &str) -> Result<String, Thrown> {
        let mut params = Vec::new();
        for parameter in self.get_parameters() {
            let value = parameter.get_value();
            // Small optimization
            // Does not invoke processParameterValue for scalar value
            params.push(match value {
                Value::Bool(_) | Value::Int(_) | Value::Float(_) | Value::String(_) => {
                    value.clone()
                }
                _ => self.process_parameter_value(value)?,
            });
        }
        let mut hints = self.hints_array();
        hints.ksort();
        let mut data = format!("{query}-").into_bytes();
        data.extend_from_slice(
            php_value::serialize::serialize(&Value::Array(PhpArray::list(params))).as_bytes(),
        );
        data.push(b'-');
        data.extend_from_slice(php_value::serialize::serialize(&Value::Array(hints)).as_bytes());
        Ok(crate::cache::sha1_hex(&data))
    }

    /// `getTimestampKey()`: the key of the first alias's root entity.
    pub(crate) fn get_timestamp_key(
        &self,
        rsm: &ResultSetMapping,
    ) -> Result<Option<crate::cache::TimestampCacheKey>, Thrown> {
        let Some((_, entity_name)) = rsm.alias_map.iter().next() else {
            return Ok(None);
        };
        if entity_name.is_empty() {
            return Ok(None);
        }
        let metadata = self.em.get_class_metadata(entity_name)?;
        let root = metadata.read().root_entity_name.clone();
        Ok(Some(crate::cache::TimestampCacheKey::new(root)))
    }

    /// `executeUsingQueryCache()` around the query's execution
    /// (`executeIgnoreQueryCache()`), with its mapping and hash.
    pub async fn execute_using_query_cache<F>(
        &self,
        rsm: ResultSetMapping,
        hash: String,
        execute: F,
    ) -> Result<Value, Thrown>
    where
        F: std::future::Future<Output = Result<Value, Thrown>>,
    {
        let cache = self.em.get_cache().ok_or_else(|| {
            Thrown::new(
                "LogicException",
                "The second level cache is not enabled.",
                0,
            )
        })?;
        let (cache_region, lifetime, cache_mode) = {
            let st = self.st();
            (st.cache_region.clone(), st.lifetime, st.cache_mode)
        };
        let query_cache = cache.get_query_cache(cache_region.as_deref())?;
        let query_key = crate::cache::QueryCacheKey::with(
            hash,
            lifetime,
            cache_mode
                .filter(|mode| *mode != 0)
                .unwrap_or(crate::cache::MODE_NORMAL),
            self.get_timestamp_key(&rsm)?,
        );
        let cache_logger = self.cache_logger();

        let hints = self.hints_array();
        let result = query_cache.get(&query_key, &rsm, &hints).await?;

        if let Some(result) = result {
            if let Some(logger) = &cache_logger {
                logger.query_cache_hit(&query_cache.get_region().get_name(), &query_key);
            }
            return Ok(Value::Array(result));
        }

        let result = execute.await?;
        let hints = self.hints_array();
        let array = match &result {
            Value::Array(array) => array.clone(),
            _ => PhpArray::new(),
        };
        let cached = query_cache.put(&query_key, &rsm, &array, &hints).await?;

        if let Some(logger) = &cache_logger {
            logger.query_cache_miss(&query_cache.get_region().get_name(), &query_key);
            if cached {
                logger.query_cache_put(&query_cache.get_region().get_name(), &query_key);
            }
        }

        Ok(result)
    }

    /// The query hints as the unit of work and the hydrators read them.
    pub(crate) fn hydration_hints(&self) -> (Hints, HydrationHints) {
        hydration_hints(&self.hints_array())
    }

    /// `$this->em->newHydrator($this->hydrationMode)->hydrateAll($stmt,
    /// $rsm, $this->hints)`.
    pub async fn hydrate(&self, rows: Vec<PhpArray>) -> Result<Value, Thrown> {
        let rsm = self
            .get_result_set_mapping()
            .ok_or_else(|| Thrown::new("LogicException", "Uninitialized result set mapping.", 0))?;
        let mode = self.get_hydration_mode();
        let hydrator = self.em.new_hydrator(&hydration_mode_name(mode))?;
        let (mut hints, extra) = self.hydration_hints();
        if hydrator.built_in_mode() == Some(mode) {
            return hydration::hydrate(&self.em, mode, rows, &rsm, &mut hints, extra).await;
        }
        let hints_array = self.hints_array();
        hydration::hydrate_with(
            hydrator,
            &self.em,
            rows,
            &rsm,
            hints_array,
            &mut hints,
            extra,
        )
        .await
    }

    /// `$this->em->newHydrator($this->hydrationMode)->toIterable($stmt,
    /// $rsm, $this->hints)`: the generator, which hydrates as it is
    /// iterated.
    pub fn hydrate_iterable(&self, rows: Vec<PhpArray>) -> Result<Iterable, Thrown> {
        let rsm = self
            .get_result_set_mapping()
            .ok_or_else(|| Thrown::new("LogicException", "Uninitialized result set mapping.", 0))?;
        let (hints, extra) = self.hydration_hints();
        let mode = self.get_hydration_mode();
        let hydrator = self.em.new_hydrator(&hydration_mode_name(mode))?;
        let em = self.em.clone();
        if hydrator.built_in_mode() == Some(mode) {
            return Ok(Iterable::new(em, mode, rows, rsm, hints, extra));
        }
        Ok(Iterable::with_hydrator(
            hydrator,
            em,
            rows,
            rsm,
            self.hints_array(),
            hints,
            extra,
        ))
    }

    /// The iterable of an executed query in `toIterable()`.
    pub(crate) fn iterate(&self, executed: Executed) -> Result<Iterable, Thrown> {
        match executed {
            Executed::Rows(rows) => self.hydrate_iterable(rows),
            Executed::Count(count) => Ok(Iterable::of(vec![(Key::Int(0), Value::Int(count))])),
        }
    }

    /// `getSingleResult()` of an executed result.
    pub fn single_result(&self, result: Value) -> Result<Value, Thrown> {
        if self.get_hydration_mode() != HYDRATE_SINGLE_SCALAR && !result.is_truthy() {
            return Err(no_result());
        }
        let Value::Array(result) = result else {
            return Ok(result);
        };
        if result.len() > 1 {
            return Err(non_unique_result(None));
        }
        Ok(result.values().next().cloned().unwrap_or(Value::Null))
    }

    /// `getOneOrNullResult()` of an executed result (`NoResultException`
    /// gives `null`).
    pub fn one_or_null_result(&self, result: Result<Value, Thrown>) -> Result<Value, Thrown> {
        let result = match result {
            Err(e) if e.class == NO_RESULT_EXCEPTION => return Ok(Value::Null),
            other => other?,
        };
        if self.get_hydration_mode() != HYDRATE_SINGLE_SCALAR && !result.is_truthy() {
            return Ok(Value::Null);
        }
        let Value::Array(result) = result else {
            return Ok(result);
        };
        if result.len() > 1 {
            return Err(non_unique_result(None));
        }
        Ok(result.values().next().cloned().unwrap_or(Value::Null))
    }
}

/// The `AbstractQuery` methods of a query type with a `state()` (its
/// [`QueryState`]) and an `async fn do_execute()` (`_doExecute()`).
///
/// A type that holds a [`QueryState`] and expands this macro in its
/// `impl` is `class X extends AbstractQuery`; it also defines
/// `get_sql()`, `get_hash()` and `get_result_set_mapping()`.
#[macro_export]
macro_rules! abstract_query_methods {
    () => {
        /// Retrieves the associated `EntityManager` of this query instance.
        pub fn get_entity_manager(
            &self,
        ) -> &std::sync::Arc<dyn $crate::entity_manager_interface::EntityManagerInterface> {
            self.state().get_entity_manager()
        }

        /// Get all defined parameters.
        pub fn get_parameters(&self) -> Vec<$crate::query::Parameter> {
            self.state().get_parameters()
        }

        /// Gets a query parameter.
        pub fn get_parameter(
            &self,
            key: impl Into<$crate::query::ParameterName>,
        ) -> Option<$crate::query::Parameter> {
            self.state().get_parameter(key)
        }

        /// Sets a collection of query parameters.
        pub fn set_parameters(&self, parameters: Vec<$crate::query::Parameter>) -> &Self {
            self.state().set_parameters(parameters);
            self
        }

        /// Sets the query parameters of an array.
        pub fn set_parameters_array(
            &self,
            parameters: &php2rs_compatibility_tools::value::PhpArray,
        ) -> &Self {
            self.state().set_parameters_array(parameters);
            self
        }

        /// Sets a query parameter.
        pub fn set_parameter(
            &self,
            key: impl Into<$crate::query::ParameterName>,
            value: impl Into<php2rs_compatibility_tools::value::Value>,
            type_: Option<php2rs_doctrine_dbal::WrapperParameterType>,
        ) -> &Self {
            self.state().set_parameter(key, value, type_);
            self
        }

        /// Processes an individual parameter value.
        pub fn process_parameter_value(
            &self,
            value: &php2rs_compatibility_tools::value::Value,
        ) -> Result<
            php2rs_compatibility_tools::value::Value,
            php2rs_compatibility_tools::value::Thrown,
        > {
            self.state().process_parameter_value(value)
        }

        /// Sets the `ResultSetMapping` that should be used for hydration.
        pub fn set_result_set_mapping(
            &self,
            rsm: $crate::query::ResultSetMapping,
        ) -> Result<&Self, php2rs_compatibility_tools::value::Thrown> {
            self.state().set_result_set_mapping(rsm)?;
            Ok(self)
        }

        /// Change the default fetch mode of an association for this query.
        pub fn set_fetch_mode(&self, class: &str, assoc_name: &str, fetch_mode: i64) -> &Self {
            self.state().set_fetch_mode(class, assoc_name, fetch_mode);
            self
        }

        /// Defines the processing mode to be used during hydration.
        pub fn set_hydration_mode(&self, hydration_mode: i64) -> &Self {
            self.state().set_hydration_mode(hydration_mode);
            self
        }

        /// Sets a query hint.
        pub fn set_hint(&self, name: &str, value: $crate::query::context::Hint) -> &Self {
            self.state().set_hint(name, value);
            self
        }

        /// Gets the hydration mode currently used by the query.
        pub fn get_hydration_mode(&self) -> i64 {
            self.state().get_hydration_mode()
        }

        /// Gets the value of a query hint (`false` when not set).
        pub fn get_hint(&self, name: &str) -> $crate::query::context::Hint {
            self.state().get_hint(name)
        }

        pub fn has_hint(&self, name: &str) -> bool {
            self.state().has_hint(name)
        }

        /// The query hints that are currently set.
        pub fn get_hints(&self) -> Vec<(String, $crate::query::context::Hint)> {
            self.state().get_hints()
        }

        /// Enable/disable second level query (result) caching for this query.
        pub fn set_cacheable(&self, cacheable: bool) -> &Self {
            self.state().set_cacheable(cacheable);
            self
        }

        pub fn is_cacheable(&self) -> bool {
            self.state().is_cacheable()
        }

        pub fn set_cache_region(&self, cache_region: &str) -> &Self {
            self.state().set_cache_region(cache_region);
            self
        }

        pub fn get_cache_region(&self) -> Option<String> {
            self.state().get_cache_region()
        }

        pub fn set_lifetime(&self, lifetime: i64) -> &Self {
            self.state().set_lifetime(lifetime);
            self
        }

        pub fn get_lifetime(&self) -> i64 {
            self.state().get_lifetime()
        }

        pub fn get_cache_mode(&self) -> Option<i64> {
            self.state().get_cache_mode()
        }

        pub fn set_cache_mode(&self, cache_mode: Option<i64>) -> &Self {
            self.state().set_cache_mode(cache_mode);
            self
        }

        /// Executes the query.
        pub async fn execute(
            &self,
            parameters: Option<&php2rs_compatibility_tools::value::PhpArray>,
            hydration_mode: Option<i64>,
        ) -> Result<
            php2rs_compatibility_tools::value::Value,
            php2rs_compatibility_tools::value::Thrown,
        > {
            if self.state().is_cacheable() && self.state().has_cache() {
                self.state().load_collection_parameters().await?;
                let rsm = self.get_result_set_mapping()?;
                let hash = self.get_hash()?;
                return self
                    .state()
                    .execute_using_query_cache(
                        rsm,
                        hash,
                        self.execute_ignore_query_cache(parameters, hydration_mode),
                    )
                    .await;
            }
            self.execute_ignore_query_cache(parameters, hydration_mode)
                .await
        }

        /// Execute query ignoring second level cache.
        async fn execute_ignore_query_cache(
            &self,
            parameters: Option<&php2rs_compatibility_tools::value::PhpArray>,
            hydration_mode: Option<i64>,
        ) -> Result<
            php2rs_compatibility_tools::value::Value,
            php2rs_compatibility_tools::value::Thrown,
        > {
            if let Some(mode) = hydration_mode {
                self.set_hydration_mode(mode);
            }
            if let Some(parameters) = parameters.filter(|p| !p.is_empty()) {
                self.state().set_parameters_array(parameters);
            }
            self.state().load_collection_parameters().await?;

            let set_cache_entry = if self.state().get_hydration_cache_profile().is_some() {
                let sql = self.hydration_cache_sql()?;
                match self.state().hydration_cache_lookup(&sql)? {
                    $crate::abstract_query::HydrationCacheLookup::Hit(result) => return Ok(result),
                    lookup => lookup,
                }
            } else {
                $crate::abstract_query::HydrationCacheLookup::None
            };

            let data = match self.do_execute().await? {
                $crate::abstract_query::Executed::Count(count) => {
                    php2rs_compatibility_tools::value::Value::Int(count)
                }
                $crate::abstract_query::Executed::Rows(rows) => self.state().hydrate(rows).await?,
            };

            set_cache_entry.set_cache_entry(&data);

            Ok(data)
        }

        /// Set a cache profile for hydration caching (the configuration's
        /// hydration cache when the profile has no pool).
        pub fn set_hydration_cache_profile(
            &self,
            profile: Option<php2rs_doctrine_dbal::cache::QueryCacheProfile>,
        ) -> &Self {
            self.state().set_hydration_cache_profile(profile);
            self
        }

        pub fn get_hydration_cache_profile(
            &self,
        ) -> Option<php2rs_doctrine_dbal::cache::QueryCacheProfile> {
            self.state().get_hydration_cache_profile()
        }

        /// Set a cache profile for the result cache (the configuration's
        /// result cache when the profile has no pool).
        pub fn set_result_cache_profile(
            &self,
            profile: Option<php2rs_doctrine_dbal::cache::QueryCacheProfile>,
        ) -> &Self {
            self.state().set_result_cache_profile(profile);
            self
        }

        /// Defines a cache driver to be used for caching result sets and
        /// implicitly enables caching.
        pub fn set_result_cache(
            &self,
            result_cache: Option<std::sync::Arc<dyn php2rs_doctrine_dbal::cache::CacheItemPool>>,
        ) -> Result<&Self, php2rs_compatibility_tools::value::Thrown> {
            self.state().set_result_cache(result_cache)?;
            Ok(self)
        }

        /// Enables caching of the results of this query.
        pub fn enable_result_cache(
            &self,
            lifetime: Option<i64>,
            result_cache_id: Option<&str>,
        ) -> &Self {
            self.state().enable_result_cache(lifetime, result_cache_id);
            self
        }

        /// Disables caching of the results of this query.
        pub fn disable_result_cache(&self) -> &Self {
            self.state().disable_result_cache();
            self
        }

        /// Defines how long the result cache will be active before expire.
        pub fn set_result_cache_lifetime(&self, lifetime: Option<i64>) -> &Self {
            self.state().set_result_cache_lifetime(lifetime);
            self
        }

        /// Defines if the result cache is active or not.
        pub fn expire_result_cache(&self, expire: bool) -> &Self {
            self.state().expire_result_cache(expire);
            self
        }

        /// Retrieves if the resultset cache is active or not.
        pub fn get_expire_result_cache(&self) -> bool {
            self.state().get_expire_result_cache()
        }

        pub fn get_query_cache_profile(
            &self,
        ) -> Option<php2rs_doctrine_dbal::cache::QueryCacheProfile> {
            self.state().get_query_cache_profile()
        }

        /// Set the result cache id to use to store the result set cache
        /// entry.
        pub fn set_result_cache_id(&self, id: Option<&str>) -> &Self {
            self.state().set_result_cache_id(id);
            self
        }

        /// Gets the list of results for the query.
        pub async fn get_result(
            &self,
            hydration_mode: i64,
        ) -> Result<
            php2rs_compatibility_tools::value::Value,
            php2rs_compatibility_tools::value::Thrown,
        > {
            self.execute(None, Some(hydration_mode)).await
        }

        /// `getResult()`: the result in `HYDRATE_OBJECT` mode.
        pub async fn get_object_result(
            &self,
        ) -> Result<
            php2rs_compatibility_tools::value::Value,
            php2rs_compatibility_tools::value::Thrown,
        > {
            self.execute(None, Some($crate::query::context::HYDRATE_OBJECT))
                .await
        }

        /// Gets the array of results for the query.
        pub async fn get_array_result(
            &self,
        ) -> Result<
            php2rs_compatibility_tools::value::Value,
            php2rs_compatibility_tools::value::Thrown,
        > {
            self.execute(None, Some($crate::query::context::HYDRATE_ARRAY))
                .await
        }

        /// Gets one-dimensional array of results for the query.
        pub async fn get_single_column_result(
            &self,
        ) -> Result<
            php2rs_compatibility_tools::value::Value,
            php2rs_compatibility_tools::value::Thrown,
        > {
            self.execute(None, Some($crate::query::context::HYDRATE_SCALAR_COLUMN))
                .await
        }

        /// Gets the scalar results for the query.
        pub async fn get_scalar_result(
            &self,
        ) -> Result<
            php2rs_compatibility_tools::value::Value,
            php2rs_compatibility_tools::value::Thrown,
        > {
            self.execute(None, Some($crate::query::context::HYDRATE_SCALAR))
                .await
        }

        /// Get exactly one result or null.
        pub async fn get_one_or_null_result(
            &self,
            hydration_mode: Option<i64>,
        ) -> Result<
            php2rs_compatibility_tools::value::Value,
            php2rs_compatibility_tools::value::Thrown,
        > {
            let result = self.execute(None, hydration_mode).await;
            self.state().one_or_null_result(result)
        }

        /// Gets the single result of the query.
        pub async fn get_single_result(
            &self,
            hydration_mode: Option<i64>,
        ) -> Result<
            php2rs_compatibility_tools::value::Value,
            php2rs_compatibility_tools::value::Thrown,
        > {
            let result = self.execute(None, hydration_mode).await?;
            self.state().single_result(result)
        }

        /// Gets the single scalar result of the query.
        pub async fn get_single_scalar_result(
            &self,
        ) -> Result<
            php2rs_compatibility_tools::value::Value,
            php2rs_compatibility_tools::value::Thrown,
        > {
            self.get_single_result(Some($crate::query::context::HYDRATE_SINGLE_SCALAR))
                .await
        }
    };
}

pub use abstract_query_methods;
