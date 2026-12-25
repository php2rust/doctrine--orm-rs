//! `EntityManagerInterface`: the entity manager as the ORM's subsystems
//! and ported applications program against it.
//!
//! The trait is object safe: the unit of work, the queries, the
//! repositories, the paginators, the listeners' event arguments and the
//! cache hold an `Arc<dyn EntityManagerInterface>` (a `Weak` for a
//! back-reference), so a decorator (see
//! [`crate::decorator::EntityManagerDecorator`]) keeps its identity and
//! its overrides run. Methods that reach the database return a
//! [`BoxFuture`].
//!
//! Upstream's interface extends persistence's `ObjectManager`. Here the
//! entity manager and every decorator implement `ObjectManager` too (its
//! synchronous methods run through [`crate::run_now::run_now`], PLAN.md
//! D1), and [`EntityManagerInterface::as_object_manager`] gives a
//! `dyn EntityManagerInterface` as a `dyn ObjectManager`. It is not a
//! supertrait: on a trait object, the methods of the trait and of all its
//! supertraits are candidates of the same rank, so `find`, `flush`,
//! `get_class_metadata` and the others both traits have would be
//! ambiguous (E0034) on every `em.find(...)`, and an inherent method of
//! `dyn EntityManagerInterface` with the same name would be ambiguous too.
//! For the same reason the parser's `QueryContext` is reached through
//! [`EntityManagerInterface::as_query_context`].
//!
//! PHP's optional parameters are separate methods: `find()` and
//! `refresh()` call `find_with_lock()` and `refresh_with_lock()`, so a
//! decorator that overrides the latter sees every call.
//!
//! Upstream: doctrine/orm src/EntityManagerInterface.php

use std::any::Any;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use php2rs_compatibility_tools::value as php_value;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_dbal::platforms::AbstractPlatform;
use php2rs_doctrine_dbal::{Connection, LockMode};
use php2rs_doctrine_event_manager::EventManagerInterface;
use php2rs_doctrine_persistence::mapping::{
    ClassMetadata as PersistenceClassMetadata,
    ClassMetadataFactory as PersistenceClassMetadataFactory,
};
use php2rs_doctrine_persistence::{ObjectManager, ObjectRepository};

use crate::configuration::Configuration;
use crate::entity_repository::EntityRepository;
use crate::mapping::{ClassMetadata, ClassMetadataFactory};
use crate::query::context::QueryContext;
use crate::unit_of_work::UnitOfWork;

/// A boxed future of the entity manager's asynchronous methods.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// The value `wrapInTransaction()`'s callable returns (`mixed`).
pub type TransactionValue = Box<dyn Any + Send>;

/// `wrapInTransaction()`'s callable: it gets the entity manager.
pub type TransactionFunc<'a> = Box<
    dyn FnOnce(Arc<dyn EntityManagerInterface>) -> BoxFuture<'a, Result<TransactionValue, Thrown>>
        + Send
        + 'a,
>;

/// `Doctrine\ORM\EntityManagerInterface`.
pub trait EntityManagerInterface: Send + Sync {
    /// The manager as persistence's `ObjectManager` (upstream's
    /// interface extends it).
    fn as_object_manager(&self) -> &dyn ObjectManager;

    /// The manager as a PHP property value (a `PersistentCollection`'s
    /// `$em`, as `(array)` and `var_dump()` show it): an object of the
    /// manager's class. The manager's own state is not shown as PHP
    /// properties.
    fn php_object(&self) -> php_value::Object {
        crate::php_view::entity_manager_object()
    }

    /// The manager as the parser and the walkers see it.
    #[doc(hidden)]
    fn as_query_context(self: Arc<Self>) -> Arc<dyn QueryContext>;

    /// The manager as the parser and the walkers see it, borrowed.
    #[doc(hidden)]
    fn query_context(&self) -> &dyn QueryContext;

    /// Gets the repository for an entity class.
    fn get_repository(&self, class_name: &str) -> Result<Arc<EntityRepository>, Thrown>;

    /// Returns the cache API for managing the second level cache regions
    /// or `None` if the cache is not enabled.
    fn get_cache(&self) -> Option<Arc<dyn crate::cache::Cache>>;

    /// Gets the database connection object used by the `EntityManager`.
    fn get_connection(&self) -> &Arc<Connection>;

    /// Gets the metadata factory used to gather the metadata of classes.
    fn get_metadata_factory(&self) -> &Arc<ClassMetadataFactory>;

    /// Gets an `ExpressionBuilder` used for object-oriented construction
    /// of query expressions.
    fn get_expression_builder(&self) -> crate::query::Expr;

    /// Starts a transaction on the underlying database connection.
    fn begin_transaction(&self) -> BoxFuture<'_, Result<(), Thrown>>;

    /// Executes a function in a transaction (the generic
    /// `wrap_in_transaction` of `dyn EntityManagerInterface` and of
    /// `EntityManager` calls it).
    fn wrap_in_transaction_boxed<'a>(
        &'a self,
        func: TransactionFunc<'a>,
    ) -> BoxFuture<'a, Result<TransactionValue, Thrown>>;

    /// Commits a transaction on the underlying database connection.
    fn commit(&self) -> BoxFuture<'_, Result<(), Thrown>>;

    /// Performs a rollback on the underlying database connection.
    fn rollback(&self) -> BoxFuture<'_, Result<(), Thrown>>;

    /// Creates a new `Query` object.
    fn create_query(&self, dql: &str) -> crate::query::Query;

    /// Creates a native SQL query.
    fn create_native_query(
        &self,
        sql: &str,
        rsm: crate::query::ResultSetMapping,
    ) -> Result<crate::native_query::NativeQuery, Thrown>;

    /// Create a `QueryBuilder` instance.
    fn create_query_builder(&self) -> crate::query_builder::QueryBuilder;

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
    ) -> BoxFuture<'a, Result<Option<Object>, Thrown>>;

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
    ) -> BoxFuture<'a, Result<(), Thrown>>;

    /// Gets a reference to the entity identified by the given type and
    /// identifier without actually loading it.
    fn get_reference<'a>(
        &'a self,
        entity_name: &'a str,
        id: Value,
    ) -> BoxFuture<'a, Result<Option<Object>, Thrown>>;

    /// Closes the `EntityManager`.
    fn close(&self);

    /// Acquire a lock on the given entity.
    fn lock<'a>(
        &'a self,
        entity: &'a Object,
        lock_mode: LockMode,
        lock_version: Option<&'a Value>,
    ) -> BoxFuture<'a, Result<(), Thrown>>;

    /// Gets the `EventManager` used by the `EntityManager`.
    fn get_event_manager(&self) -> Arc<dyn EventManagerInterface>;

    /// Gets the `Configuration` used by the `EntityManager`.
    fn get_configuration(&self) -> &Configuration;

    /// Check if the Entity manager is open or closed.
    fn is_open(&self) -> bool;

    /// Gets the `UnitOfWork` used by the `EntityManager` to coordinate
    /// operations.
    fn get_unit_of_work(&self) -> &UnitOfWork;

    /// Create a new instance for the given hydration mode.
    fn new_hydrator(
        &self,
        hydration_mode: &str,
    ) -> Result<Box<dyn crate::internal::hydration::AbstractHydrator>, Thrown>;

    /// Gets the proxy factory used by the `EntityManager` to create
    /// entity proxies.
    fn get_proxy_factory(&self) -> crate::proxy::ProxyFactory;

    /// `setProxyFactory()` of upstream's `EntityManagerMock`: the proxy
    /// factory the manager gives from now on (a test's subclass of
    /// `ProxyFactory`).
    fn set_proxy_factory(&self, proxy_factory: crate::proxy::ProxyFactory);

    /// Gets the enabled filters.
    fn get_filters(&self) -> &crate::query::FilterCollection;

    /// Checks whether the state of the filter collection is clean.
    fn is_filters_state_clean(&self) -> bool;

    /// Checks whether the Entity Manager has filters.
    fn has_filters(&self) -> bool;

    /// Returns the ORM metadata descriptor for a class.
    fn get_class_metadata(&self, class_name: &str) -> Result<Arc<ClassMetadata>, Thrown>;

    /// Opens a connection with the parameter `async` and gets its
    /// platform. The synchronous methods, such as
    /// [`Self::get_class_metadata`], [`Self::persist`] and
    /// [`Query::get_sql`](crate::query::Query::get_sql), can need them and
    /// cannot wait. The async methods do this themselves. On a blocking
    /// connection it does nothing. PHP has no such method.
    fn connect(&self) -> BoxFuture<'_, Result<(), Thrown>> {
        Box::pin(async move { self.shared_platform().connect().await })
    }

    /// `ObjectManager::persist()`. On a connection with the parameter
    /// `async` it fails for an entity whose ID comes from a sequence: use
    /// [`Self::persist_async`].
    fn persist(&self, object: &Object) -> Result<(), Thrown>;

    /// [`Self::persist`] that can wait for the next value of a sequence.
    fn persist_async<'a>(&'a self, object: &'a Object) -> BoxFuture<'a, Result<(), Thrown>>;

    /// `ObjectManager::remove()`.
    fn remove<'a>(&'a self, object: &'a Object) -> BoxFuture<'a, Result<(), Thrown>>;

    /// `ObjectManager::clear()`.
    fn clear(&self) -> Result<(), Thrown>;

    /// `ObjectManager::detach()`.
    fn detach(&self, object: &Object) -> Result<(), Thrown>;

    /// `ObjectManager::flush()`.
    fn flush(&self) -> BoxFuture<'_, Result<(), Thrown>>;

    /// `ObjectManager::initializeObject()`.
    fn initialize_object<'a>(&'a self, obj: &'a Object) -> BoxFuture<'a, Result<(), Thrown>>;

    /// `ObjectManager::isUninitializedObject()`.
    fn is_uninitialized_object(&self, value: &Value) -> bool;

    /// `ObjectManager::contains()`.
    fn contains(&self, object: &Object) -> Result<bool, Thrown>;

    /// The connection's database platform
    /// (`getConnection()->getDatabasePlatform()`).
    #[doc(hidden)]
    fn get_platform(&self) -> &(dyn AbstractPlatform + Send + Sync);

    /// The platform as the metadata factory keeps it.
    #[doc(hidden)]
    fn shared_platform(&self) -> crate::mapping::class_metadata_factory::LazyPlatform;

    /// `getMetadataFactory()->isTransient($className)`.
    #[doc(hidden)]
    fn is_transient(&self, class_name: &str) -> Result<bool, Thrown>;

    /// `ProxyFactory::getProxy()`: an uninitialized lazy ghost of the
    /// class with its identifier set.
    #[doc(hidden)]
    fn get_proxy(&self, class_name: &str, identifier: &PhpArray) -> Result<Object, Thrown>;

    /// `(new ReflectionClass($em))->isUninitializedLazyObject($em)`: whether
    /// the manager is a lazy object whose initializer has not run (an
    /// [`EntityManager`](crate::entity_manager::EntityManager) made by
    /// `new_lazy_ghost()` or `reset_as_lazy_ghost()`). Other managers,
    /// decorators included, are not lazy objects.
    fn is_uninitialized_lazy_object(&self) -> bool {
        false
    }

    /// `$em instanceof EntityManager ? $em : null`: the manager as the
    /// ORM's own `EntityManager` (not a decorator or another
    /// implementation), for its methods outside the interface
    /// (`reset_as_lazy_ghost()`, `initialize_lazy_object()`).
    fn as_entity_manager(&self) -> Option<&crate::entity_manager::EntityManager> {
        None
    }
}

impl std::fmt::Debug for dyn EntityManagerInterface + '_ {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EntityManagerInterface")
            .field("open", &self.is_open())
            .finish_non_exhaustive()
    }
}

/// The generic methods of the entity manager on the trait object.
impl dyn EntityManagerInterface + '_ {
    /// Executes a function in a transaction: the function gets the entity
    /// manager; the entity manager is flushed before the commit, and
    /// closed (and the transaction rolled back) when anything fails.
    pub async fn wrap_in_transaction<T, F, Fut>(&self, func: F) -> Result<T, Thrown>
    where
        T: Send + 'static,
        F: FnOnce(Arc<dyn EntityManagerInterface>) -> Fut + Send,
        Fut: Future<Output = Result<T, Thrown>> + Send,
    {
        wrap_in_transaction(self, func).await
    }
}

/// `wrap_in_transaction` with a typed function over the trait's boxed one.
pub(crate) async fn wrap_in_transaction<E, T, F, Fut>(em: &E, func: F) -> Result<T, Thrown>
where
    E: EntityManagerInterface + ?Sized,
    T: Send + 'static,
    F: FnOnce(Arc<dyn EntityManagerInterface>) -> Fut + Send,
    Fut: Future<Output = Result<T, Thrown>> + Send,
{
    let func: TransactionFunc<'_> = Box::new(move |em| {
        Box::pin(async move {
            func(em)
                .await
                .map(|value| Box::new(value) as TransactionValue)
        })
    });
    let value = em.wrap_in_transaction_boxed(func).await?;
    match value.downcast::<T>() {
        Ok(value) => Ok(*value),
        Err(_) => unreachable!("wrap_in_transaction() returns the function's value"),
    }
}

/// `$manager instanceof EntityManagerInterface ? $manager : null` for a
/// persistence `ObjectManager` (from a `ManagerRegistry`).
pub fn entity_manager_of(
    manager: Arc<dyn ObjectManager>,
) -> Option<Arc<dyn EntityManagerInterface>> {
    manager
        .into_any()?
        .downcast::<Arc<dyn EntityManagerInterface>>()
        .ok()
        .map(|em| *em)
}

/// An entity manager as a shared persistence `ObjectManager`, for code
/// that takes any `ObjectManager` (upstream's interface extends it):
/// [`entity_manager_of`] gives the entity manager back.
pub fn object_manager_of(em: Arc<dyn EntityManagerInterface>) -> Arc<dyn ObjectManager> {
    Arc::new(SharedObjectManager(em))
}

/// The `ObjectManager` of [`object_manager_of`].
struct SharedObjectManager(Arc<dyn EntityManagerInterface>);

impl ObjectManager for SharedObjectManager {
    fn find(&self, class_name: &str, id: &Value) -> Result<Option<Object>, Thrown> {
        self.0.as_object_manager().find(class_name, id)
    }

    fn persist(&self, object: &Object) -> Result<(), Thrown> {
        self.0.persist(object)
    }

    fn remove(&self, object: &Object) -> Result<(), Thrown> {
        self.0.as_object_manager().remove(object)
    }

    fn clear(&self) -> Result<(), Thrown> {
        self.0.clear()
    }

    fn detach(&self, object: &Object) -> Result<(), Thrown> {
        self.0.detach(object)
    }

    fn refresh(&self, object: &Object) -> Result<(), Thrown> {
        self.0.as_object_manager().refresh(object)
    }

    fn flush(&self) -> Result<(), Thrown> {
        self.0.as_object_manager().flush()
    }

    fn get_repository(&self, class_name: &str) -> Result<Arc<dyn ObjectRepository>, Thrown> {
        self.0.as_object_manager().get_repository(class_name)
    }

    fn get_class_metadata(
        &self,
        class_name: &str,
    ) -> Result<Arc<dyn PersistenceClassMetadata>, Thrown> {
        self.0.as_object_manager().get_class_metadata(class_name)
    }

    fn get_metadata_factory(&self) -> Arc<dyn PersistenceClassMetadataFactory> {
        self.0.as_object_manager().get_metadata_factory()
    }

    fn initialize_object(&self, obj: &Object) -> Result<(), Thrown> {
        self.0.as_object_manager().initialize_object(obj)
    }

    fn is_uninitialized_object(&self, value: &Value) -> bool {
        self.0.is_uninitialized_object(value)
    }

    fn contains(&self, object: &Object) -> bool {
        self.0.as_object_manager().contains(object)
    }

    fn into_any(self: Arc<Self>) -> Option<Box<dyn Any + Send + Sync>> {
        Some(Box::new(Arc::clone(&self.0)))
    }
}

/// Persistence's synchronous `ObjectManager` over the
/// `EntityManagerInterface` methods of a type: the asynchronous ones run
/// through [`crate::run_now::run_now`] (PLAN.md, D1).
#[macro_export]
#[doc(hidden)]
macro_rules! object_manager_through_interface {
    ([$($generics:tt)*] $ty:ty) => {
        impl<$($generics)*> $crate::macro_support::persistence::ObjectManager for $ty {
            fn find(
                &self,
                class_name: &str,
                id: &$crate::macro_support::value::Value,
            ) -> Result<Option<$crate::macro_support::value::Object>, $crate::macro_support::value::Thrown> {
                $crate::run_now::run_now($crate::entity_manager_interface::EntityManagerInterface::find_with_lock(
                    self,
                    class_name,
                    id.clone(),
                    Some($crate::macro_support::dbal::LockMode::None),
                    None,
                ))
            }

            fn persist(&self, object: &$crate::macro_support::value::Object) -> Result<(), $crate::macro_support::value::Thrown> {
                $crate::entity_manager_interface::EntityManagerInterface::persist(self, object)
            }

            fn remove(&self, object: &$crate::macro_support::value::Object) -> Result<(), $crate::macro_support::value::Thrown> {
                $crate::run_now::run_now(
                    $crate::entity_manager_interface::EntityManagerInterface::remove(self, object),
                )
            }

            fn clear(&self) -> Result<(), $crate::macro_support::value::Thrown> {
                $crate::entity_manager_interface::EntityManagerInterface::clear(self)
            }

            fn detach(&self, object: &$crate::macro_support::value::Object) -> Result<(), $crate::macro_support::value::Thrown> {
                $crate::entity_manager_interface::EntityManagerInterface::detach(self, object)
            }

            fn refresh(&self, object: &$crate::macro_support::value::Object) -> Result<(), $crate::macro_support::value::Thrown> {
                $crate::run_now::run_now($crate::entity_manager_interface::EntityManagerInterface::refresh_with_lock(
                    self,
                    object,
                    Some($crate::macro_support::dbal::LockMode::None),
                ))
            }

            fn flush(&self) -> Result<(), $crate::macro_support::value::Thrown> {
                $crate::run_now::run_now($crate::entity_manager_interface::EntityManagerInterface::flush(self))
            }

            fn get_repository(
                &self,
                class_name: &str,
            ) -> Result<
                ::std::sync::Arc<dyn $crate::macro_support::persistence::ObjectRepository>,
                $crate::macro_support::value::Thrown,
            > {
                $crate::entity_manager_interface::EntityManagerInterface::get_repository(self, class_name)
                    .map(|repository| repository as _)
            }

            fn get_class_metadata(
                &self,
                class_name: &str,
            ) -> Result<
                ::std::sync::Arc<dyn $crate::macro_support::persistence::mapping::ClassMetadata>,
                $crate::macro_support::value::Thrown,
            > {
                $crate::entity_manager_interface::EntityManagerInterface::get_class_metadata(self, class_name)
                    .map(|class| class as _)
            }

            fn get_metadata_factory(
                &self,
            ) -> ::std::sync::Arc<dyn $crate::macro_support::persistence::mapping::ClassMetadataFactory> {
                ::std::sync::Arc::clone(
                    $crate::entity_manager_interface::EntityManagerInterface::get_metadata_factory(self),
                ) as _
            }

            fn initialize_object(&self, obj: &$crate::macro_support::value::Object) -> Result<(), $crate::macro_support::value::Thrown> {
                $crate::run_now::run_now(
                    $crate::entity_manager_interface::EntityManagerInterface::initialize_object(self, obj),
                )
            }

            fn is_uninitialized_object(&self, value: &$crate::macro_support::value::Value) -> bool {
                $crate::entity_manager_interface::EntityManagerInterface::is_uninitialized_object(self, value)
            }

            fn contains(&self, object: &$crate::macro_support::value::Object) -> bool {
                $crate::entity_manager_interface::EntityManagerInterface::contains(self, object)
                    .unwrap_or(false)
            }

            /// `$manager instanceof EntityManagerInterface`: the manager as
            /// an `Arc<dyn EntityManagerInterface>` (see
            /// `entity_manager_of()`).
            fn into_any(
                self: ::std::sync::Arc<Self>,
            ) -> Option<Box<dyn ::std::any::Any + Send + Sync>> {
                let em: ::std::sync::Arc<dyn $crate::entity_manager_interface::EntityManagerInterface> = self;
                Some(Box::new(em))
            }
        }
    };
}
