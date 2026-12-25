//! The `EntityManager` is the central access point to ORM functionality.
//!
//! It is a facade to all different ORM subsystems such as `UnitOfWork`,
//! Query Language and Repository API. The entity manager is shared
//! (`Arc`): [`EntityManager::create`] gives it, and the unit of work, the
//! persisters and the repositories hold it weakly.
//!
//! The DBAL is async, so the methods that reach the database are `async`.
//! The platform is the connection's (`getDatabasePlatform()`), which the
//! entity manager asks for the first time it needs it.
//!
//! Upstream: doctrine/orm src/EntityManager.php src/Proxy/ProxyFactory.php

use std::sync::{Arc, RwLock, Weak};

use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value};
use php2rs_doctrine_dbal::platforms::AbstractPlatform;
use php2rs_doctrine_dbal::{Connection, LockMode};
use php2rs_doctrine_event_manager::{EventManager, EventManagerInterface};
use php2rs_doctrine_persistence::mapping::AbstractClassMetadataFactory;

use crate::collection_object::downcast;
use crate::configuration::Configuration;
use crate::entity_manager_interface::{
    BoxFuture, EntityManagerInterface, TransactionFunc, TransactionValue,
};
use crate::entity_repository::EntityRepository;
use crate::exception;
use crate::mapping::class_metadata_factory::{FactoryConfiguration, LazyPlatform};
use crate::mapping::{ClassMetadata, ClassMetadataFactory};
use crate::object::EntityObject;
use crate::poison::IgnorePoison;
use crate::repository::RepositoryFactory;
use crate::unit_of_work::{Hints, UnitOfWork};

/// `Doctrine\ORM\EntityManager`.
pub struct EntityManager {
    conn: Arc<Connection>,
    config: Configuration,
    metadata_factory: Arc<ClassMetadataFactory>,
    repository_factory: Arc<dyn RepositoryFactory>,
    unit_of_work: UnitOfWork,
    event_manager: Arc<dyn EventManagerInterface>,
    platform: LazyPlatform,
    closed: RwLock<bool>,
    /// The collection of query filters (`$filterCollection`).
    filter_collection: crate::query::FilterCollection,
    /// Whether `getFilters()` created the collection (`$filterCollection
    /// !== null`).
    filters_used: std::sync::atomic::AtomicBool,
    /// The second level cache regions API.
    cache: std::sync::OnceLock<Arc<dyn crate::cache::Cache>>,
    /// The proxy factory a test set (`setProxyFactory()`), if any.
    proxy_factory: RwLock<Option<crate::proxy::ProxyFactory>>,
    /// The initializer of the entity manager while it is an uninitialized
    /// lazy ghost (`newLazyGhost()`, `resetAsLazyGhost()`).
    lazy_initializer: RwLock<Option<EntityManagerInitializer>>,
    /// The entity manager itself (`$this`), for the objects it creates.
    this: Weak<Self>,
}

/// The initializer of an entity manager that is a lazy ghost: it gets the
/// entity manager, as PHP's closure gets the object.
pub type EntityManagerInitializer = Arc<dyn Fn(&EntityManager) -> Result<(), Thrown> + Send + Sync>;

impl std::fmt::Debug for EntityManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EntityManager")
            .field("closed", &self.is_closed())
            .finish_non_exhaustive()
    }
}

impl EntityManager {
    /// Creates a new `EntityManager` that operates on the given database
    /// connection and uses the given Configuration and `EventManager`
    /// implementations.
    pub fn create(
        conn: Arc<Connection>,
        config: Configuration,
        event_manager: Option<Arc<dyn EventManagerInterface>>,
    ) -> Result<Arc<Self>, Thrown> {
        let Some(driver) = config.get_metadata_driver_impl() else {
            return Err(exception::missing_mapping_driver_implementation());
        };
        // `new $metadataFactoryClassName()`.
        let metadata_factory = Arc::new(ClassMetadataFactory::new_of_class(
            &config.get_class_metadata_factory_name(),
        )?);
        // `$this->proxyFactory = new ProxyFactory($this, ...)`.
        crate::proxy::check_lazy_objects(&config)?;
        // `$conn->getDatabasePlatform()`, asked the first time it is
        // needed.
        let platform = LazyPlatform::of_connection(conn.clone());
        let factory_config =
            FactoryConfiguration::from_configuration(&config, driver, platform.clone());
        metadata_factory.set_entity_manager(factory_config);
        if let Some(cache) = config.get_metadata_cache() {
            metadata_factory.set_cache(Arc::new(crate::cache::pool::PersistencePool(cache)));
        }
        let repository_factory = config.get_repository_factory();
        let entity_listener_resolver = config.get_entity_listener_resolver();
        let em = Arc::new_cyclic(|weak: &Weak<Self>| Self {
            conn,
            config,
            metadata_factory,
            repository_factory,
            unit_of_work: UnitOfWork::new(weak.clone(), entity_listener_resolver),
            event_manager: event_manager.unwrap_or_else(|| Arc::new(EventManager::new())),
            platform,
            closed: RwLock::new(false),
            filter_collection: crate::query::FilterCollection::new(weak.clone()),
            filters_used: std::sync::atomic::AtomicBool::new(false),
            cache: std::sync::OnceLock::new(),
            proxy_factory: RwLock::new(None),
            lazy_initializer: RwLock::new(None),
            this: weak.clone(),
        });
        em.metadata_factory
            .set_entity_manager_reference(&(em.clone() as Arc<dyn EntityManagerInterface>));
        if em.config.is_second_level_cache_enabled() {
            let cache_factory = em
                .config
                .get_second_level_cache_configuration()
                .and_then(|cache_config| cache_config.get_cache_factory())
                .ok_or_else(|| {
                    Thrown::new(
                        "Error",
                        "Call to a member function createCache() on null",
                        0,
                    )
                })?;
            let cache =
                cache_factory.create_cache(&(em.clone() as Arc<dyn EntityManagerInterface>))?;
            let _ = em.cache.set(cache);
        }
        Ok(em)
    }

    /// `getCache()`: the second level cache regions API, when the second
    /// level cache is enabled.
    pub fn get_cache(&self) -> Option<Arc<dyn crate::cache::Cache>> {
        self.initialize_lazy();
        self.cache.get().cloned()
    }

    /// Creates a new `Query` object.
    /// `$this` as the trait object the subsystems hold.
    #[expect(
        clippy::expect_used,
        reason = "the entity manager is alive while a method borrows it"
    )]
    fn this(&self) -> Arc<dyn EntityManagerInterface> {
        self.this
            .upgrade()
            .expect("the entity manager is borrowed, so it is alive")
    }

    pub fn create_query(&self, dql: &str) -> crate::query::Query {
        self.initialize_lazy();
        let query = crate::query::Query::new(&self.this());
        // `! empty($dql)`: "0" is empty too.
        if !dql.is_empty() && dql != "0" {
            query.set_dql(dql);
        }
        query
    }

    /// Creates a `NativeQuery` from some native SQL.
    pub fn create_native_query(
        &self,
        sql: &str,
        rsm: crate::query::ResultSetMapping,
    ) -> Result<crate::native_query::NativeQuery, Thrown> {
        self.try_initialize_lazy()?;
        let query = crate::native_query::NativeQuery::new(&self.this());
        query.set_sql(sql);
        query.set_result_set_mapping(rsm)?;
        Ok(query)
    }

    /// Gets the enabled filters.
    pub fn get_filters(&self) -> &crate::query::FilterCollection {
        self.initialize_lazy();
        self.filters_used
            .store(true, std::sync::atomic::Ordering::Relaxed);
        &self.filter_collection
    }

    /// Checks whether the state of the filter collection is clean.
    pub fn is_filters_state_clean(&self) -> bool {
        self.initialize_lazy();
        !self.has_filters() || self.filter_collection.is_clean()
    }

    /// Checks whether the Entity Manager has filters.
    pub fn has_filters(&self) -> bool {
        self.initialize_lazy();
        self.filters_used.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Gets the database connection object used by the `EntityManager`.
    pub fn get_connection(&self) -> &Arc<Connection> {
        self.initialize_lazy();
        &self.conn
    }

    /// The connection's database platform (`getConnection()->getDatabasePlatform()`).
    ///
    /// When the connection cannot give its platform (it cannot connect),
    /// this is the `SQLite` platform; the next database call throws the
    /// connection's error.
    pub fn get_platform(&self) -> &(dyn AbstractPlatform + Send + Sync) {
        self.initialize_lazy();
        self.platform.get_or_sqlite()
    }

    /// Gets the metadata factory used to gather the metadata of classes.
    /// Create a new instance for the given hydration mode: a built-in
    /// mode's [`BuiltInHydrator`](crate::internal::hydration::BuiltInHydrator)
    /// (the mode as a decimal string), or the hydrator of a custom mode.
    pub fn new_hydrator(
        &self,
        hydration_mode: &str,
    ) -> Result<Box<dyn crate::internal::hydration::AbstractHydrator>, Thrown> {
        self.try_initialize_lazy()?;
        if let Some(hydrator) = hydration_mode
            .parse::<i64>()
            .ok()
            .and_then(crate::internal::hydration::BuiltInHydrator::new)
        {
            return Ok(Box::new(hydrator));
        }
        self.create_custom_hydrator(hydration_mode)
    }

    fn create_custom_hydrator(
        &self,
        hydration_mode: &str,
    ) -> Result<Box<dyn crate::internal::hydration::AbstractHydrator>, Thrown> {
        if let Some(class) = self.config.get_custom_hydration_mode(hydration_mode) {
            return crate::internal::hydration::new_hydrator_of_class(&class, &self.this());
        }

        Err(exception::invalid_hydration_mode(hydration_mode))
    }

    /// The platform as the metadata factory keeps it.
    pub fn shared_platform(&self) -> LazyPlatform {
        self.initialize_lazy();
        self.platform.clone()
    }

    pub fn get_metadata_factory(&self) -> &Arc<ClassMetadataFactory> {
        self.initialize_lazy();
        &self.metadata_factory
    }

    /// Starts a transaction on the underlying database connection.
    pub async fn begin_transaction(&self) -> Result<(), Thrown> {
        self.try_initialize_lazy()?;
        self.conn
            .begin_transaction()
            .await
            .map_err(|e| exception::from_dbal(&e))
    }

    /// Executes a function in a transaction: the function gets the entity
    /// manager; the entity manager is flushed before the commit, and
    /// closed (and the transaction rolled back) when anything fails.
    pub async fn wrap_in_transaction<T, F, Fut>(&self, func: F) -> Result<T, Thrown>
    where
        T: Send + 'static,
        F: FnOnce(Arc<dyn EntityManagerInterface>) -> Fut + Send,
        Fut: Future<Output = Result<T, Thrown>> + Send,
    {
        crate::entity_manager_interface::wrap_in_transaction(self, func).await
    }

    async fn wrap_in_transaction_boxed(
        &self,
        func: TransactionFunc<'_>,
    ) -> Result<TransactionValue, Thrown> {
        self.begin_transaction().await?;
        let outcome = async {
            let value = func(self.this()).await?;
            self.flush().await?;
            self.commit().await?;
            Ok(value)
        }
        .await;
        match outcome {
            Ok(value) => Ok(value),
            Err(original) => {
                self.close();
                if self.conn.is_transaction_active()
                    && let Err(rollback) = self.rollback().await
                {
                    return Err(rollback.append_previous(original));
                }
                Err(original)
            }
        }
    }

    /// Commits a transaction on the underlying database connection.
    pub async fn commit(&self) -> Result<(), Thrown> {
        self.try_initialize_lazy()?;
        self.conn
            .commit()
            .await
            .map_err(|e| exception::from_dbal(&e))
    }

    /// Performs a rollback on the underlying database connection.
    pub async fn rollback(&self) -> Result<(), Thrown> {
        self.try_initialize_lazy()?;
        self.conn
            .roll_back()
            .await
            .map_err(|e| exception::from_dbal(&e))
    }

    /// Returns the ORM metadata descriptor for a class.
    pub fn get_class_metadata(&self, class_name: &str) -> Result<Arc<ClassMetadata>, Thrown> {
        self.try_initialize_lazy()?;
        self.metadata_factory.get_metadata_for(class_name)
    }

    /// `$em->getMetadataFactory()->isTransient($className)`.
    pub fn is_transient(&self, class_name: &str) -> Result<bool, Thrown> {
        self.try_initialize_lazy()?;
        self.metadata_factory.is_transient(class_name)
    }

    /// Flushes all changes to objects that have been queued up to now to
    /// the database.
    pub async fn flush(&self) -> Result<(), Thrown> {
        self.try_initialize_lazy()?;
        self.platform.connect().await?;
        self.error_if_closed()?;
        self.unit_of_work.commit().await
    }

    /// Finds an Entity by its identifier (`LockMode::NONE`).
    ///
    /// An uninitialized proxy of the identity map is returned as it is; it
    /// loads when a property is read.
    pub async fn find(&self, class_name: &str, id: Value) -> Result<Option<Object>, Thrown> {
        self.find_with_lock(class_name, id, LockMode::None, None)
            .await
    }

    /// Finds an Entity by its identifier, with a lock mode and the
    /// version for an optimistic lock.
    #[allow(clippy::too_many_lines, reason = "find(), in its order")]
    pub async fn find_with_lock(
        &self,
        class_name: &str,
        id: Value,
        lock_mode: impl Into<Option<LockMode>>,
        lock_version: Option<Value>,
    ) -> Result<Option<Object>, Thrown> {
        self.try_initialize_lazy()?;
        self.platform.connect().await?;
        let lock_mode = Self::lock_mode_or_none(lock_mode.into(), "find");
        let class = self
            .metadata_factory
            .get_metadata_for(class_name.trim_start_matches('\\'))?;
        self.check_lock_requirements(lock_mode, &class)?;
        let (identifier, is_composite, name, root) = {
            let info = class.read();
            (
                info.identifier.clone(),
                info.is_identifier_composite,
                info.name.clone(),
                info.root_entity_name.clone(),
            )
        };

        let mut id = match id {
            Value::Array(id) => id,
            other => {
                if is_composite {
                    return Err(exception::invalid_composite_identifier());
                }
                let mut array = PhpArray::new();
                array.insert(
                    identifier.first().cloned().unwrap_or_default().as_str(),
                    other,
                );
                array
            }
        };

        let keys: Vec<Key> = id.keys().cloned().collect();
        for key in keys {
            let Some(Value::Object(value)) = id.get(&key).cloned() else {
                continue;
            };
            let value_class = value.class().to_owned();
            if self.metadata_factory.has_metadata_for(&value_class) {
                let single = self.unit_of_work.get_single_identifier_value(&value)?;
                if single.is_null() {
                    return Err(exception::invalid_identifier_binding_entity(&value_class));
                }
                id.insert(key, single);
            }
        }

        let mut sorted_id = PhpArray::new();
        for field in &identifier {
            let key = Key::from(field.as_str());
            match id.get(&key) {
                Some(value) if !value.is_null() => {
                    let value = crate::utility::identifier_flattener_backed(value.clone());
                    sorted_id.insert(field.as_str(), value);
                }
                _ => return Err(exception::missing_identifier_field(field, &name)),
            }
            id.remove(&key);
        }
        if !id.is_empty() {
            let fields: Vec<String> = id.keys().map(crate::utility::key_text).collect();
            return Err(exception::unrecognized_identifier_fields(&name, &fields));
        }

        // Check identity map first
        if let Some(entity) = self.unit_of_work.try_get_by_id(&sorted_id, &root) {
            if !entity.instance_of(&name) {
                return Ok(None);
            }
            match lock_mode {
                LockMode::Optimistic => {
                    self.lock(&entity, lock_mode, lock_version.as_ref()).await?;
                }
                LockMode::PessimisticRead | LockMode::PessimisticWrite => {
                    self.unit_of_work
                        .get_entity_persister_interface(&name)?
                        .refresh(&sorted_id, &entity, Some(lock_mode))
                        .await?;
                }
                LockMode::None => {}
            }
            return Ok(Some(entity)); // Hit!
        }

        let persister = self.unit_of_work.get_entity_persister_interface(&name)?;
        match lock_mode {
            LockMode::Optimistic => {
                let entity = persister
                    .load(
                        &sorted_id,
                        None,
                        None,
                        Hints::default(),
                        Some(lock_mode),
                        None,
                        None,
                    )
                    .await?;
                if let Some(entity) = &entity {
                    self.unit_of_work
                        .lock(entity, lock_mode, lock_version.as_ref())
                        .await?;
                }
                Ok(entity)
            }
            LockMode::PessimisticRead | LockMode::PessimisticWrite => {
                persister
                    .load(
                        &sorted_id,
                        None,
                        None,
                        Hints::default(),
                        Some(lock_mode),
                        None,
                        None,
                    )
                    .await
            }
            LockMode::None => persister.load_by_id(&sorted_id, None).await,
        }
    }

    /// Acquire a lock on the given entity.
    pub async fn lock(
        &self,
        entity: &Object,
        lock_mode: LockMode,
        lock_version: Option<&Value>,
    ) -> Result<(), Thrown> {
        self.try_initialize_lazy()?;
        self.unit_of_work
            .lock(entity, lock_mode, lock_version)
            .await
    }

    fn check_lock_requirements(
        &self,
        lock_mode: LockMode,
        class: &ClassMetadata,
    ) -> Result<(), Thrown> {
        match lock_mode {
            LockMode::Optimistic => {
                let info = class.read();
                if !info.is_versioned {
                    return Err(exception::not_versioned(&info.name));
                }
            }
            LockMode::PessimisticRead | LockMode::PessimisticWrite => {
                if !self.get_connection().is_transaction_active() {
                    return Err(exception::transaction_required());
                }
            }
            LockMode::None => {}
        }
        Ok(())
    }

    /// Gets a reference to the entity identified by the given type and
    /// identifier without actually loading it, if the entity is not yet
    /// loaded.
    pub async fn get_reference(
        &self,
        entity_name: &str,
        id: Value,
    ) -> Result<Option<Object>, Thrown> {
        self.try_initialize_lazy()?;
        self.platform.connect().await?;
        let class = self
            .metadata_factory
            .get_metadata_for(entity_name.trim_start_matches('\\'))?;
        let (identifier, name, root, has_subclasses) = {
            let info = class.read();
            (
                info.identifier.clone(),
                info.name.clone(),
                info.root_entity_name.clone(),
                !info.sub_classes.is_empty(),
            )
        };
        let mut id = match id {
            Value::Array(id) => id,
            other => {
                let mut array = PhpArray::new();
                array.insert(
                    identifier.first().cloned().unwrap_or_default().as_str(),
                    other,
                );
                array
            }
        };
        let mut sorted_id = PhpArray::new();
        for field in &identifier {
            let key = Key::from(field.as_str());
            match id.get(&key) {
                Some(value) if !value.is_null() => {
                    sorted_id.insert(field.as_str(), value.clone());
                }
                _ => return Err(exception::missing_identifier_field(field, &name)),
            }
            id.remove(&key);
        }
        if !id.is_empty() {
            let fields: Vec<String> = id.keys().map(crate::utility::key_text).collect();
            return Err(exception::unrecognized_identifier_fields(&name, &fields));
        }

        // Check identity map first, if its already in there just return it.
        if let Some(entity) = self.unit_of_work.try_get_by_id(&sorted_id, &root) {
            return Ok(entity.instance_of(&name).then_some(entity));
        }

        if has_subclasses {
            return self.find(entity_name, Value::Array(sorted_id)).await;
        }

        let entity = self.get_proxy_factory().get_proxy(&name, &sorted_id)?;
        self.unit_of_work
            .register_managed_proxy(&entity, sorted_id)?;
        Ok(Some(entity))
    }

    /// Gets the proxy factory used by the `EntityManager` to create entity
    /// proxies.
    pub fn get_proxy_factory(&self) -> crate::proxy::ProxyFactory {
        self.initialize_lazy();
        let stored = self.proxy_factory.read().ignore_poison().clone();
        if let Some(proxy_factory) = stored {
            return proxy_factory;
        }
        crate::proxy::ProxyFactory::new(&self.this())
    }

    /// `EntityManagerMock::setProxyFactory()` of upstream's tests: the
    /// proxy factory the manager gives from now on.
    pub fn set_proxy_factory(&self, proxy_factory: crate::proxy::ProxyFactory) {
        self.initialize_lazy();
        *self.proxy_factory.write().ignore_poison() = Some(proxy_factory);
    }

    /// `ProxyFactory::getProxy()`: an uninitialized lazy ghost of the class
    /// with its identifier set.
    pub fn get_proxy(&self, class_name: &str, identifier: &PhpArray) -> Result<Object, Thrown> {
        self.try_initialize_lazy()?;
        let class = self.get_class_metadata(class_name)?;
        let info = class.read();
        let proxy = info.new_instance()?;
        info.set_identifier_values(&proxy, identifier)?;
        if let Some(ghost) = downcast::<EntityObject>(&proxy) {
            ghost.set_lazy(true);
            for field in &info.identifier {
                // An embedded identifier is held by the entity's own property.
                let property = field.split_once('.').map_or(field.as_str(), |(own, _)| own);
                ghost.skip_lazy_property(property);
            }
            // The proxy factory's initializer: the entity manager loads
            // the ghost where code reads it (PLAN.md, D1).
            let em = self.this.clone();
            let object = Arc::downgrade(&proxy);
            ghost.set_initializer(Arc::new(move || {
                let (Some(em), Some(object)) = (em.upgrade(), object.upgrade()) else {
                    return Ok(());
                };
                crate::run_now::run_now(em.initialize_object(&object))
            }));
        }
        Ok(proxy)
    }

    /// Clears the `EntityManager`. All entities that are currently managed
    /// by this `EntityManager` become detached.
    pub fn clear(&self) -> Result<(), Thrown> {
        self.try_initialize_lazy()?;
        self.unit_of_work.clear()
    }

    /// Closes the `EntityManager`. All entities that are currently managed
    /// by this `EntityManager` become detached. The `EntityManager` may no
    /// longer be used after it is closed.
    pub fn close(&self) {
        self.initialize_lazy();
        let _ = self.clear();
        *self.closed.write().ignore_poison() = true;
    }

    fn is_closed(&self) -> bool {
        self.initialize_lazy();
        *self.closed.read().ignore_poison()
    }

    /// `(new ReflectionClass(EntityManager::class))->newLazyGhost($initializer)`:
    /// an entity manager that runs `initializer` the first time it is used.
    /// Rust has no object without its parts, so the ghost is built over
    /// `conn`, `config` and `event_manager` as `create()` builds it.
    ///
    /// # Errors
    ///
    /// What `create()` throws.
    pub fn new_lazy_ghost(
        conn: Arc<Connection>,
        config: Configuration,
        event_manager: Option<Arc<dyn EventManagerInterface>>,
        initializer: EntityManagerInitializer,
    ) -> Result<Arc<Self>, Thrown> {
        let em = Self::create(conn, config, event_manager)?;
        *em.lazy_initializer.write().ignore_poison() = Some(initializer);
        Ok(em)
    }

    /// `ReflectionClass::resetAsLazyGhost($em, $initializer)`: the entity
    /// manager's state goes back to a new one's (open, with an empty unit
    /// of work), and `initializer` runs the next time it is used.
    pub fn reset_as_lazy_ghost(&self, initializer: EntityManagerInitializer) {
        *self.closed.write().ignore_poison() = false;
        self.unit_of_work.reset();
        *self.lazy_initializer.write().ignore_poison() = Some(initializer);
    }

    /// `ReflectionClass::isUninitializedLazyObject($em)`.
    pub fn is_uninitialized_lazy_object(&self) -> bool {
        self.lazy_initializer.read().ignore_poison().is_some()
    }

    /// `ReflectionClass::initializeLazyObject($em)`: runs the lazy
    /// ghost's initializer, if it has not run.
    ///
    /// # Errors
    ///
    /// What the initializer throws; the entity manager stays lazy.
    pub fn initialize_lazy_object(&self) -> Result<(), Thrown> {
        self.try_initialize_lazy()
    }

    /// Runs the lazy ghost's initializer once, on first use, as PHP does
    /// on the first access to the ghost's state. A method that cannot
    /// throw ignores the initializer's error.
    fn initialize_lazy(&self) {
        let _ = self.try_initialize_lazy();
    }

    /// Runs the lazy ghost's initializer once, on first use. A failed
    /// initializer leaves the entity manager lazy, as PHP leaves it, and
    /// its error is the method's.
    fn try_initialize_lazy(&self) -> Result<(), Thrown> {
        if self.lazy_initializer.read().ignore_poison().is_none() {
            return Ok(());
        }
        let initializer = self.lazy_initializer.write().ignore_poison().take();
        if let Some(initializer) = initializer
            && let Err(error) = initializer(self)
        {
            *self.lazy_initializer.write().ignore_poison() = Some(initializer);
            return Err(error);
        }
        Ok(())
    }

    /// Tells the `EntityManager` to make an instance managed and persistent.
    pub fn persist(&self, object: &Object) -> Result<(), Thrown> {
        self.try_initialize_lazy()?;
        self.error_if_closed()?;
        self.unit_of_work.persist(object)
    }

    /// [`Self::persist`] that can wait for the next value of a sequence.
    pub async fn persist_async(&self, object: &Object) -> Result<(), Thrown> {
        self.try_initialize_lazy()?;
        self.platform.connect().await?;
        self.error_if_closed()?;
        self.unit_of_work.persist_async(object).await
    }

    /// Removes an entity instance.
    pub async fn remove(&self, object: &Object) -> Result<(), Thrown> {
        self.try_initialize_lazy()?;
        self.platform.connect().await?;
        self.error_if_closed()?;
        self.unit_of_work.remove(object).await
    }

    /// Refreshes the persistent state of an entity from the database,
    /// overriding any local changes that have not yet been persisted.
    pub async fn refresh(&self, object: &Object) -> Result<(), Thrown> {
        self.refresh_with_lock(object, LockMode::None).await
    }

    /// `refresh($object, $lockMode)`: refreshes the entity with a lock
    /// mode; `None` is PHP's deprecated `null`.
    pub async fn refresh_with_lock(
        &self,
        object: &Object,
        lock_mode: impl Into<Option<LockMode>>,
    ) -> Result<(), Thrown> {
        self.try_initialize_lazy()?;
        self.platform.connect().await?;
        let lock_mode = Self::lock_mode_or_none(lock_mode.into(), "refresh");

        self.error_if_closed()?;

        self.unit_of_work.refresh(object, Some(lock_mode)).await
    }

    /// `if ($lockMode === null) { Deprecation::trigger(...); $lockMode =
    /// LockMode::NONE; }` of `find()` and `refresh()`.
    fn lock_mode_or_none(lock_mode: Option<LockMode>, method: &str) -> LockMode {
        lock_mode.unwrap_or_else(|| {
            crate::deprecations::trigger("https://github.com/doctrine/orm/pull/12548", || {
                format!(
                    "Passing null as lock mode to Doctrine\\ORM\\EntityManager::{method}() is deprecated and will not be possible in Doctrine ORM 4.0, pass LockMode::NONE instead."
                )
            });
            LockMode::None
        })
    }

    /// Detaches an entity from the `EntityManager`, causing a managed entity
    /// to become detached.
    pub fn detach(&self, object: &Object) -> Result<(), Thrown> {
        self.try_initialize_lazy()?;
        self.unit_of_work.detach(object)
    }

    /// Gets the repository for an entity class.
    pub fn get_repository(&self, class_name: &str) -> Result<Arc<EntityRepository>, Thrown> {
        self.try_initialize_lazy()?;
        self.repository_factory
            .get_repository(&self.this(), class_name)
    }

    /// Determines whether an entity instance is managed in this
    /// `EntityManager`.
    pub fn contains(&self, object: &Object) -> Result<bool, Thrown> {
        self.try_initialize_lazy()?;
        Ok(self.unit_of_work.is_scheduled_for_insert(object)
            || self.unit_of_work.is_in_identity_map(object)?
                && !self.unit_of_work.is_scheduled_for_delete(object))
    }

    /// The event manager, which the connection and other entity managers may
    /// share.
    pub fn get_event_manager(&self) -> Arc<dyn EventManagerInterface> {
        self.initialize_lazy();
        Arc::clone(&self.event_manager)
    }

    pub fn get_configuration(&self) -> &Configuration {
        self.initialize_lazy();
        &self.config
    }

    fn error_if_closed(&self) -> Result<(), Thrown> {
        if self.is_closed() {
            return Err(exception::entity_manager_closed());
        }
        Ok(())
    }

    pub fn is_open(&self) -> bool {
        !self.is_closed()
    }

    pub fn get_unit_of_work(&self) -> &UnitOfWork {
        self.initialize_lazy();
        &self.unit_of_work
    }

    /// Helper method to initialize a lazy loading proxy or persistent
    /// collection.
    pub async fn initialize_object(&self, obj: &Object) -> Result<(), Thrown> {
        self.try_initialize_lazy()?;
        self.platform.connect().await?;
        self.unit_of_work.initialize_object(obj).await
    }

    /// Helper method to check whether a lazy loading proxy or persistent
    /// collection has been initialized.
    pub fn is_uninitialized_object(&self, value: &Value) -> bool {
        self.initialize_lazy();
        self.unit_of_work.is_uninitialized_object(value)
    }
}

/// The DQL builders of the entity manager.
impl EntityManager {
    /// Gets an `ExpressionBuilder` used for object-oriented construction of query expressions.
    ///
    /// Upstream keeps one `Expr` per entity manager; `Expr` has no state,
    /// so this is a new one.
    pub fn get_expression_builder(&self) -> crate::query::Expr {
        self.initialize_lazy();
        crate::query::Expr::new()
    }

    /// Create a `QueryBuilder` instance
    pub fn create_query_builder(&self) -> crate::query_builder::QueryBuilder {
        self.initialize_lazy();
        crate::query_builder::QueryBuilder::new(self.this().as_query_context())
    }
}

impl EntityManagerInterface for EntityManager {
    fn is_uninitialized_lazy_object(&self) -> bool {
        Self::is_uninitialized_lazy_object(self)
    }

    fn as_entity_manager(&self) -> Option<&EntityManager> {
        Some(self)
    }

    fn as_object_manager(&self) -> &dyn php2rs_doctrine_persistence::ObjectManager {
        self
    }

    fn as_query_context(self: Arc<Self>) -> Arc<dyn crate::query::context::QueryContext> {
        self
    }

    fn query_context(&self) -> &dyn crate::query::context::QueryContext {
        self
    }

    fn get_repository(&self, class_name: &str) -> Result<Arc<EntityRepository>, Thrown> {
        Self::get_repository(self, class_name)
    }

    fn get_cache(&self) -> Option<Arc<dyn crate::cache::Cache>> {
        Self::get_cache(self)
    }

    fn get_connection(&self) -> &Arc<Connection> {
        Self::get_connection(self)
    }

    fn get_metadata_factory(&self) -> &Arc<ClassMetadataFactory> {
        Self::get_metadata_factory(self)
    }

    fn get_expression_builder(&self) -> crate::query::Expr {
        Self::get_expression_builder(self)
    }

    fn begin_transaction(&self) -> BoxFuture<'_, Result<(), Thrown>> {
        Box::pin(Self::begin_transaction(self))
    }

    fn wrap_in_transaction_boxed<'a>(
        &'a self,
        func: TransactionFunc<'a>,
    ) -> BoxFuture<'a, Result<TransactionValue, Thrown>> {
        Box::pin(self.wrap_in_transaction_boxed(func))
    }

    fn commit(&self) -> BoxFuture<'_, Result<(), Thrown>> {
        Box::pin(Self::commit(self))
    }

    fn rollback(&self) -> BoxFuture<'_, Result<(), Thrown>> {
        Box::pin(Self::rollback(self))
    }

    fn create_query(&self, dql: &str) -> crate::query::Query {
        Self::create_query(self, dql)
    }

    fn create_native_query(
        &self,
        sql: &str,
        rsm: crate::query::ResultSetMapping,
    ) -> Result<crate::native_query::NativeQuery, Thrown> {
        Self::create_native_query(self, sql, rsm)
    }

    fn create_query_builder(&self) -> crate::query_builder::QueryBuilder {
        Self::create_query_builder(self)
    }

    fn find_with_lock<'a>(
        &'a self,
        class_name: &'a str,
        id: Value,
        lock_mode: Option<LockMode>,
        lock_version: Option<Value>,
    ) -> BoxFuture<'a, Result<Option<Object>, Thrown>> {
        Box::pin(Self::find_with_lock(
            self,
            class_name,
            id,
            lock_mode,
            lock_version,
        ))
    }

    fn refresh_with_lock<'a>(
        &'a self,
        object: &'a Object,
        lock_mode: Option<LockMode>,
    ) -> BoxFuture<'a, Result<(), Thrown>> {
        Box::pin(Self::refresh_with_lock(self, object, lock_mode))
    }

    fn get_reference<'a>(
        &'a self,
        entity_name: &'a str,
        id: Value,
    ) -> BoxFuture<'a, Result<Option<Object>, Thrown>> {
        Box::pin(Self::get_reference(self, entity_name, id))
    }

    fn close(&self) {
        Self::close(self);
    }

    fn lock<'a>(
        &'a self,
        entity: &'a Object,
        lock_mode: LockMode,
        lock_version: Option<&'a Value>,
    ) -> BoxFuture<'a, Result<(), Thrown>> {
        Box::pin(Self::lock(self, entity, lock_mode, lock_version))
    }

    fn get_event_manager(&self) -> Arc<dyn EventManagerInterface> {
        Self::get_event_manager(self)
    }

    fn get_configuration(&self) -> &Configuration {
        Self::get_configuration(self)
    }

    fn is_open(&self) -> bool {
        Self::is_open(self)
    }

    fn get_unit_of_work(&self) -> &UnitOfWork {
        Self::get_unit_of_work(self)
    }

    fn new_hydrator(
        &self,
        hydration_mode: &str,
    ) -> Result<Box<dyn crate::internal::hydration::AbstractHydrator>, Thrown> {
        Self::new_hydrator(self, hydration_mode)
    }

    fn get_proxy_factory(&self) -> crate::proxy::ProxyFactory {
        Self::get_proxy_factory(self)
    }

    fn set_proxy_factory(&self, proxy_factory: crate::proxy::ProxyFactory) {
        Self::set_proxy_factory(self, proxy_factory);
    }

    fn get_filters(&self) -> &crate::query::FilterCollection {
        Self::get_filters(self)
    }

    fn is_filters_state_clean(&self) -> bool {
        Self::is_filters_state_clean(self)
    }

    fn has_filters(&self) -> bool {
        Self::has_filters(self)
    }

    fn get_class_metadata(&self, class_name: &str) -> Result<Arc<ClassMetadata>, Thrown> {
        Self::get_class_metadata(self, class_name)
    }

    fn persist(&self, object: &Object) -> Result<(), Thrown> {
        Self::persist(self, object)
    }

    fn persist_async<'a>(&'a self, object: &'a Object) -> BoxFuture<'a, Result<(), Thrown>> {
        Box::pin(Self::persist_async(self, object))
    }

    fn remove<'a>(&'a self, object: &'a Object) -> BoxFuture<'a, Result<(), Thrown>> {
        Box::pin(Self::remove(self, object))
    }

    fn clear(&self) -> Result<(), Thrown> {
        Self::clear(self)
    }

    fn detach(&self, object: &Object) -> Result<(), Thrown> {
        Self::detach(self, object)
    }

    fn flush(&self) -> BoxFuture<'_, Result<(), Thrown>> {
        Box::pin(Self::flush(self))
    }

    fn initialize_object<'a>(&'a self, obj: &'a Object) -> BoxFuture<'a, Result<(), Thrown>> {
        Box::pin(Self::initialize_object(self, obj))
    }

    fn is_uninitialized_object(&self, value: &Value) -> bool {
        Self::is_uninitialized_object(self, value)
    }

    fn contains(&self, object: &Object) -> Result<bool, Thrown> {
        Self::contains(self, object)
    }

    fn get_platform(&self) -> &(dyn AbstractPlatform + Send + Sync) {
        Self::get_platform(self)
    }

    fn shared_platform(&self) -> LazyPlatform {
        Self::shared_platform(self)
    }

    fn is_transient(&self, class_name: &str) -> Result<bool, Thrown> {
        Self::is_transient(self, class_name)
    }

    fn get_proxy(&self, class_name: &str, identifier: &PhpArray) -> Result<Object, Thrown> {
        Self::get_proxy(self, class_name, identifier)
    }
}

crate::object_manager_through_interface!([] EntityManager);
