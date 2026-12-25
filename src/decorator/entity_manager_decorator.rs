//! Base class for `EntityManager` decorators.
//!
//! A decorator implements [`EntityManagerDecorator`]: it names the
//! manager it wraps, and every method forwards to that manager unless the
//! decorator overrides it, as a PHP subclass of `EntityManagerDecorator`
//! does. [`Decorated`] makes the decorator an
//! [`EntityManagerInterface`] (and persistence's `ObjectManager`), so it
//! can be passed wherever a manager is expected, and its overrides run
//! there. (A blanket implementation for every decorator is not possible:
//! `ObjectManager` is a foreign trait.)
//!
//! Upstream: doctrine/orm src/Decorator/EntityManagerDecorator.php

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_dbal::platforms::AbstractPlatform;
use php2rs_doctrine_dbal::types::TypeProvider;
use php2rs_doctrine_dbal::{Connection, LockMode};
use php2rs_doctrine_event_manager::EventManagerInterface;

use crate::configuration::Configuration;
use crate::entity_manager_interface::{
    BoxFuture, EntityManagerInterface, TransactionFunc, TransactionValue,
};
use crate::entity_repository::EntityRepository;
use crate::internal::type_provider_locator;
use crate::mapping::association_mapping::AssociationMapping;
use crate::mapping::quote_strategy::QuoteStrategy;
use crate::mapping::{ClassMetadata, ClassMetadataFactory};
use crate::query::context::{FunctionFactory, QueryContext, SqlFilterConstraint};
use crate::unit_of_work::UnitOfWork;

/// `Doctrine\ORM\Decorator\EntityManagerDecorator`: every method forwards
/// to [`Self::wrapped`] unless the decorator overrides it.
pub trait EntityManagerDecorator: Send + Sync + 'static {
    /// `$this->wrapped`: the manager this decorator wraps.
    fn wrapped(&self) -> &Arc<dyn EntityManagerInterface>;

    /// The decorator as a PHP property value: an object of the decorator's
    /// class (`EntityManagerDecorator` unless the decorator names its own).
    fn php_object(&self) -> Object {
        crate::php_view::entity_manager_decorator_object()
    }

    /// Gets the repository for an entity class.
    fn get_repository(&self, class_name: &str) -> Result<Arc<EntityRepository>, Thrown> {
        self.wrapped().get_repository(class_name)
    }

    /// Returns the cache API for managing the second level cache regions
    /// or `None` if the cache is not enabled.
    fn get_cache(&self) -> Option<Arc<dyn crate::cache::Cache>> {
        self.wrapped().get_cache()
    }

    /// Gets the database connection object used by the `EntityManager`.
    fn get_connection(&self) -> &Arc<Connection> {
        self.wrapped().get_connection()
    }

    /// Gets the metadata factory used to gather the metadata of classes.
    fn get_metadata_factory(&self) -> &Arc<ClassMetadataFactory> {
        self.wrapped().get_metadata_factory()
    }

    /// Gets an `ExpressionBuilder` used for object-oriented construction
    /// of query expressions.
    fn get_expression_builder(&self) -> crate::query::Expr {
        self.wrapped().get_expression_builder()
    }

    /// Starts a transaction on the underlying database connection.
    fn begin_transaction(&self) -> BoxFuture<'_, Result<(), Thrown>> {
        self.wrapped().begin_transaction()
    }

    /// Executes a function in a transaction (the generic
    /// `wrap_in_transaction` of `dyn EntityManagerInterface` and of
    /// `EntityManager` calls it).
    fn wrap_in_transaction_boxed<'a>(
        &'a self,
        func: TransactionFunc<'a>,
    ) -> BoxFuture<'a, Result<TransactionValue, Thrown>> {
        self.wrapped().wrap_in_transaction_boxed(func)
    }

    /// Commits a transaction on the underlying database connection.
    fn commit(&self) -> BoxFuture<'_, Result<(), Thrown>> {
        self.wrapped().commit()
    }

    /// Performs a rollback on the underlying database connection.
    fn rollback(&self) -> BoxFuture<'_, Result<(), Thrown>> {
        self.wrapped().rollback()
    }

    /// Creates a new `Query` object.
    fn create_query(&self, dql: &str) -> crate::query::Query {
        self.wrapped().create_query(dql)
    }

    /// Creates a native SQL query.
    fn create_native_query(
        &self,
        sql: &str,
        rsm: crate::query::ResultSetMapping,
    ) -> Result<crate::native_query::NativeQuery, Thrown> {
        self.wrapped().create_native_query(sql, rsm)
    }

    /// Create a `QueryBuilder` instance.
    fn create_query_builder(&self) -> crate::query_builder::QueryBuilder {
        self.wrapped().create_query_builder()
    }

    /// Finds an Entity by its identifier (`LockMode::NONE`).
    fn find<'a>(
        &'a self,
        class_name: &'a str,
        id: Value,
    ) -> BoxFuture<'a, Result<Option<Object>, Thrown>> {
        self.find_with_lock(class_name, id, Some(LockMode::None), None)
    }

    /// Finds an Entity by its identifier with a lock mode and the version
    /// for an optimistic lock; `lock_mode` `None` is PHP's deprecated
    /// `null`.
    fn find_with_lock<'a>(
        &'a self,
        class_name: &'a str,
        id: Value,
        lock_mode: Option<LockMode>,
        lock_version: Option<Value>,
    ) -> BoxFuture<'a, Result<Option<Object>, Thrown>> {
        self.wrapped()
            .find_with_lock(class_name, id, lock_mode, lock_version)
    }

    /// Refreshes the persistent state of an object from the database
    /// (`LockMode::NONE`).
    fn refresh<'a>(&'a self, object: &'a Object) -> BoxFuture<'a, Result<(), Thrown>> {
        self.refresh_with_lock(object, Some(LockMode::None))
    }

    /// `refresh($object, $lockMode)`; `None` is PHP's deprecated `null`.
    fn refresh_with_lock<'a>(
        &'a self,
        object: &'a Object,
        lock_mode: Option<LockMode>,
    ) -> BoxFuture<'a, Result<(), Thrown>> {
        self.wrapped().refresh_with_lock(object, lock_mode)
    }

    /// Gets a reference to the entity identified by the given type and
    /// identifier without actually loading it.
    fn get_reference<'a>(
        &'a self,
        entity_name: &'a str,
        id: Value,
    ) -> BoxFuture<'a, Result<Option<Object>, Thrown>> {
        self.wrapped().get_reference(entity_name, id)
    }

    /// Closes the `EntityManager`.
    fn close(&self) {
        self.wrapped().close();
    }

    /// Acquire a lock on the given entity.
    fn lock<'a>(
        &'a self,
        entity: &'a Object,
        lock_mode: LockMode,
        lock_version: Option<&'a Value>,
    ) -> BoxFuture<'a, Result<(), Thrown>> {
        self.wrapped().lock(entity, lock_mode, lock_version)
    }

    /// Gets the `EventManager` used by the `EntityManager`.
    fn get_event_manager(&self) -> Arc<dyn EventManagerInterface> {
        self.wrapped().get_event_manager()
    }

    /// Gets the `Configuration` used by the `EntityManager`.
    fn get_configuration(&self) -> &Configuration {
        self.wrapped().get_configuration()
    }

    /// Check if the Entity manager is open or closed.
    fn is_open(&self) -> bool {
        self.wrapped().is_open()
    }

    /// Gets the `UnitOfWork` used by the `EntityManager` to coordinate
    /// operations.
    fn get_unit_of_work(&self) -> &UnitOfWork {
        self.wrapped().get_unit_of_work()
    }

    /// Create a new instance for the given hydration mode.
    fn new_hydrator(
        &self,
        hydration_mode: &str,
    ) -> Result<Box<dyn crate::internal::hydration::AbstractHydrator>, Thrown> {
        self.wrapped().new_hydrator(hydration_mode)
    }

    /// Gets the proxy factory used by the `EntityManager` to create
    /// entity proxies.
    fn get_proxy_factory(&self) -> crate::proxy::ProxyFactory {
        self.wrapped().get_proxy_factory()
    }

    /// Sets the proxy factory of the wrapped manager.
    fn set_proxy_factory(&self, proxy_factory: crate::proxy::ProxyFactory) {
        self.wrapped().set_proxy_factory(proxy_factory);
    }

    /// Gets the enabled filters.
    fn get_filters(&self) -> &crate::query::FilterCollection {
        self.wrapped().get_filters()
    }

    /// Checks whether the state of the filter collection is clean.
    fn is_filters_state_clean(&self) -> bool {
        self.wrapped().is_filters_state_clean()
    }

    /// Checks whether the Entity Manager has filters.
    fn has_filters(&self) -> bool {
        self.wrapped().has_filters()
    }

    /// Returns the ORM metadata descriptor for a class.
    fn get_class_metadata(&self, class_name: &str) -> Result<Arc<ClassMetadata>, Thrown> {
        self.wrapped().get_class_metadata(class_name)
    }

    /// `ObjectManager::persist()`.
    fn persist(&self, object: &Object) -> Result<(), Thrown> {
        self.wrapped().persist(object)
    }

    /// `ObjectManager::persist()` that can wait for the database.
    fn persist_async<'a>(&'a self, object: &'a Object) -> BoxFuture<'a, Result<(), Thrown>> {
        self.wrapped().persist_async(object)
    }

    /// `ObjectManager::remove()`.
    fn remove<'a>(&'a self, object: &'a Object) -> BoxFuture<'a, Result<(), Thrown>> {
        self.wrapped().remove(object)
    }

    /// `ObjectManager::clear()`.
    fn clear(&self) -> Result<(), Thrown> {
        self.wrapped().clear()
    }

    /// `ObjectManager::detach()`.
    fn detach(&self, object: &Object) -> Result<(), Thrown> {
        self.wrapped().detach(object)
    }

    /// `ObjectManager::flush()`.
    fn flush(&self) -> BoxFuture<'_, Result<(), Thrown>> {
        self.wrapped().flush()
    }

    /// `ObjectManager::initializeObject()`.
    fn initialize_object<'a>(&'a self, obj: &'a Object) -> BoxFuture<'a, Result<(), Thrown>> {
        self.wrapped().initialize_object(obj)
    }

    /// `ObjectManager::isUninitializedObject()`.
    fn is_uninitialized_object(&self, value: &Value) -> bool {
        self.wrapped().is_uninitialized_object(value)
    }

    /// `ObjectManager::contains()`.
    fn contains(&self, object: &Object) -> Result<bool, Thrown> {
        self.wrapped().contains(object)
    }

    /// The connection's database platform
    /// (`getConnection()->getDatabasePlatform()`).
    #[doc(hidden)]
    fn get_platform(&self) -> &(dyn AbstractPlatform + Send + Sync) {
        self.wrapped().get_platform()
    }

    /// The platform as the metadata factory keeps it.
    #[doc(hidden)]
    fn shared_platform(&self) -> crate::mapping::class_metadata_factory::LazyPlatform {
        self.wrapped().shared_platform()
    }

    /// `getMetadataFactory()->isTransient($className)`.
    #[doc(hidden)]
    fn is_transient(&self, class_name: &str) -> Result<bool, Thrown> {
        self.wrapped().is_transient(class_name)
    }

    /// `ProxyFactory::getProxy()`: an uninitialized lazy ghost of the
    /// class with its identifier set.
    #[doc(hidden)]
    fn get_proxy(&self, class_name: &str, identifier: &PhpArray) -> Result<Object, Thrown> {
        self.wrapped().get_proxy(class_name, identifier)
    }
}

/// A decorator as an entity manager (`new class ($em) extends
/// EntityManagerDecorator { ... }`): the methods run the decorator's
/// overrides and forward the rest to the wrapped manager.
#[derive(Debug, Default, Clone)]
pub struct Decorated<T>(pub T);

impl<T> std::ops::Deref for Decorated<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T: EntityManagerDecorator> EntityManagerInterface for Decorated<T> {
    fn as_object_manager(&self) -> &dyn php2rs_doctrine_persistence::ObjectManager {
        self
    }

    fn as_query_context(self: Arc<Self>) -> Arc<dyn QueryContext> {
        self
    }

    fn query_context(&self) -> &dyn QueryContext {
        self
    }

    fn php_object(&self) -> Object {
        EntityManagerDecorator::php_object(&self.0)
    }

    fn get_repository(&self, class_name: &str) -> Result<Arc<EntityRepository>, Thrown> {
        EntityManagerDecorator::get_repository(&self.0, class_name)
    }

    fn get_cache(&self) -> Option<Arc<dyn crate::cache::Cache>> {
        EntityManagerDecorator::get_cache(&self.0)
    }

    fn get_connection(&self) -> &Arc<Connection> {
        EntityManagerDecorator::get_connection(&self.0)
    }

    fn get_metadata_factory(&self) -> &Arc<ClassMetadataFactory> {
        EntityManagerDecorator::get_metadata_factory(&self.0)
    }

    fn get_expression_builder(&self) -> crate::query::Expr {
        EntityManagerDecorator::get_expression_builder(&self.0)
    }

    fn begin_transaction(&self) -> BoxFuture<'_, Result<(), Thrown>> {
        EntityManagerDecorator::begin_transaction(&self.0)
    }

    fn wrap_in_transaction_boxed<'a>(
        &'a self,
        func: TransactionFunc<'a>,
    ) -> BoxFuture<'a, Result<TransactionValue, Thrown>> {
        EntityManagerDecorator::wrap_in_transaction_boxed(&self.0, func)
    }

    fn commit(&self) -> BoxFuture<'_, Result<(), Thrown>> {
        EntityManagerDecorator::commit(&self.0)
    }

    fn rollback(&self) -> BoxFuture<'_, Result<(), Thrown>> {
        EntityManagerDecorator::rollback(&self.0)
    }

    fn create_query(&self, dql: &str) -> crate::query::Query {
        EntityManagerDecorator::create_query(&self.0, dql)
    }

    fn create_native_query(
        &self,
        sql: &str,
        rsm: crate::query::ResultSetMapping,
    ) -> Result<crate::native_query::NativeQuery, Thrown> {
        EntityManagerDecorator::create_native_query(&self.0, sql, rsm)
    }

    fn create_query_builder(&self) -> crate::query_builder::QueryBuilder {
        EntityManagerDecorator::create_query_builder(&self.0)
    }

    fn find<'a>(
        &'a self,
        class_name: &'a str,
        id: Value,
    ) -> BoxFuture<'a, Result<Option<Object>, Thrown>> {
        EntityManagerDecorator::find(&self.0, class_name, id)
    }

    fn find_with_lock<'a>(
        &'a self,
        class_name: &'a str,
        id: Value,
        lock_mode: Option<LockMode>,
        lock_version: Option<Value>,
    ) -> BoxFuture<'a, Result<Option<Object>, Thrown>> {
        EntityManagerDecorator::find_with_lock(&self.0, class_name, id, lock_mode, lock_version)
    }

    fn refresh<'a>(&'a self, object: &'a Object) -> BoxFuture<'a, Result<(), Thrown>> {
        EntityManagerDecorator::refresh(&self.0, object)
    }

    fn refresh_with_lock<'a>(
        &'a self,
        object: &'a Object,
        lock_mode: Option<LockMode>,
    ) -> BoxFuture<'a, Result<(), Thrown>> {
        EntityManagerDecorator::refresh_with_lock(&self.0, object, lock_mode)
    }

    fn get_reference<'a>(
        &'a self,
        entity_name: &'a str,
        id: Value,
    ) -> BoxFuture<'a, Result<Option<Object>, Thrown>> {
        EntityManagerDecorator::get_reference(&self.0, entity_name, id)
    }

    fn close(&self) {
        EntityManagerDecorator::close(&self.0);
    }

    fn lock<'a>(
        &'a self,
        entity: &'a Object,
        lock_mode: LockMode,
        lock_version: Option<&'a Value>,
    ) -> BoxFuture<'a, Result<(), Thrown>> {
        EntityManagerDecorator::lock(&self.0, entity, lock_mode, lock_version)
    }

    fn get_event_manager(&self) -> Arc<dyn EventManagerInterface> {
        EntityManagerDecorator::get_event_manager(&self.0)
    }

    fn get_configuration(&self) -> &Configuration {
        EntityManagerDecorator::get_configuration(&self.0)
    }

    fn is_open(&self) -> bool {
        EntityManagerDecorator::is_open(&self.0)
    }

    fn get_unit_of_work(&self) -> &UnitOfWork {
        EntityManagerDecorator::get_unit_of_work(&self.0)
    }

    fn new_hydrator(
        &self,
        hydration_mode: &str,
    ) -> Result<Box<dyn crate::internal::hydration::AbstractHydrator>, Thrown> {
        EntityManagerDecorator::new_hydrator(&self.0, hydration_mode)
    }

    fn get_proxy_factory(&self) -> crate::proxy::ProxyFactory {
        EntityManagerDecorator::get_proxy_factory(&self.0)
    }

    fn set_proxy_factory(&self, proxy_factory: crate::proxy::ProxyFactory) {
        EntityManagerDecorator::set_proxy_factory(&self.0, proxy_factory);
    }

    fn get_filters(&self) -> &crate::query::FilterCollection {
        EntityManagerDecorator::get_filters(&self.0)
    }

    fn is_filters_state_clean(&self) -> bool {
        EntityManagerDecorator::is_filters_state_clean(&self.0)
    }

    fn has_filters(&self) -> bool {
        EntityManagerDecorator::has_filters(&self.0)
    }

    fn get_class_metadata(&self, class_name: &str) -> Result<Arc<ClassMetadata>, Thrown> {
        EntityManagerDecorator::get_class_metadata(&self.0, class_name)
    }

    fn persist(&self, object: &Object) -> Result<(), Thrown> {
        EntityManagerDecorator::persist(&self.0, object)
    }

    fn persist_async<'a>(&'a self, object: &'a Object) -> BoxFuture<'a, Result<(), Thrown>> {
        EntityManagerDecorator::persist_async(&self.0, object)
    }

    fn remove<'a>(&'a self, object: &'a Object) -> BoxFuture<'a, Result<(), Thrown>> {
        EntityManagerDecorator::remove(&self.0, object)
    }

    fn clear(&self) -> Result<(), Thrown> {
        EntityManagerDecorator::clear(&self.0)
    }

    fn detach(&self, object: &Object) -> Result<(), Thrown> {
        EntityManagerDecorator::detach(&self.0, object)
    }

    fn flush(&self) -> BoxFuture<'_, Result<(), Thrown>> {
        EntityManagerDecorator::flush(&self.0)
    }

    fn initialize_object<'a>(&'a self, obj: &'a Object) -> BoxFuture<'a, Result<(), Thrown>> {
        EntityManagerDecorator::initialize_object(&self.0, obj)
    }

    fn is_uninitialized_object(&self, value: &Value) -> bool {
        EntityManagerDecorator::is_uninitialized_object(&self.0, value)
    }

    fn contains(&self, object: &Object) -> Result<bool, Thrown> {
        EntityManagerDecorator::contains(&self.0, object)
    }

    fn get_platform(&self) -> &(dyn AbstractPlatform + Send + Sync) {
        EntityManagerDecorator::get_platform(&self.0)
    }

    fn shared_platform(&self) -> crate::mapping::class_metadata_factory::LazyPlatform {
        EntityManagerDecorator::shared_platform(&self.0)
    }

    fn is_transient(&self, class_name: &str) -> Result<bool, Thrown> {
        EntityManagerDecorator::is_transient(&self.0, class_name)
    }

    fn get_proxy(&self, class_name: &str, identifier: &PhpArray) -> Result<Object, Thrown> {
        EntityManagerDecorator::get_proxy(&self.0, class_name, identifier)
    }
}

crate::object_manager_through_interface!([T: EntityManagerDecorator] Decorated<T>);

/// The parser and the walkers see the decorator: the metadata comes from
/// its (possibly overridden) `getClassMetadata()`, the rest from the
/// wrapped manager.
impl<T: EntityManagerDecorator> QueryContext for Decorated<T> {
    fn get_class_metadata(&self, class_name: &str) -> Result<Arc<ClassMetadata>, Thrown> {
        EntityManagerDecorator::get_class_metadata(&self.0, class_name)
    }

    fn get_owning_side(&self, assoc: &AssociationMapping) -> Result<AssociationMapping, Thrown> {
        self.0.get_metadata_factory().get_owning_side(assoc)
    }

    fn get_database_platform(&self) -> &dyn AbstractPlatform {
        self.0.get_platform()
    }

    fn get_type_provider(&self) -> Arc<dyn TypeProvider> {
        type_provider_locator::from_connection(self.0.get_connection())
    }

    fn quote(&self, value: &str) -> Result<String, Thrown> {
        Arc::clone(self.0.wrapped()).as_query_context().quote(value)
    }

    fn get_quote_strategy(&self) -> Arc<dyn QuoteStrategy> {
        self.0.get_configuration().get_quote_strategy()
    }

    fn get_custom_string_function(&self, name: &str) -> Option<FunctionFactory> {
        Arc::clone(self.0.wrapped())
            .as_query_context()
            .get_custom_string_function(name)
    }

    fn get_custom_numeric_function(&self, name: &str) -> Option<FunctionFactory> {
        Arc::clone(self.0.wrapped())
            .as_query_context()
            .get_custom_numeric_function(name)
    }

    fn get_custom_datetime_function(&self, name: &str) -> Option<FunctionFactory> {
        Arc::clone(self.0.wrapped())
            .as_query_context()
            .get_custom_datetime_function(name)
    }

    fn has_filters(&self) -> bool {
        EntityManagerDecorator::has_filters(&self.0)
    }

    fn as_entity_manager(self: Arc<Self>) -> Option<Arc<dyn EntityManagerInterface>> {
        Some(self)
    }

    fn get_enabled_filters(&self) -> Vec<Arc<dyn SqlFilterConstraint>> {
        Arc::clone(self.0.wrapped())
            .as_query_context()
            .get_enabled_filters()
    }
}
