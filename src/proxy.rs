//! `Doctrine\ORM\Proxy\ProxyFactory`.
//!
//! The port only has native lazy objects (PHP 8.4), so a proxy is a lazy ghost
//! of the entity (`EntityManager::get_proxy()`) and no proxy class is
//! generated. `Autoloader::resolveFile()` is ported; `Autoloader::register()`
//! (`spl_autoload_register()` of a callback that `require`s the proxy file) is
//! not, as no PHP class is loaded.
//!
//! Upstream: doctrine/orm src/Proxy/ProxyFactory.php src/Proxy/Autoloader.php src/Proxy/NotAProxyClass.php

use std::sync::{Arc, Weak};

use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_persistence::php_reflection;

use crate::configuration::proxy_factory::{AUTOGENERATE_ALWAYS, AUTOGENERATE_NEVER};
use crate::entity_manager_interface::EntityManagerInterface;
use crate::mapping::ClassMetadata;
use crate::object::EntityObject;
use crate::run_now::run_now;

/// `https://github.com/doctrine/orm/pull/12005`.
const PROXY_DEPRECATION: &str = "https://github.com/doctrine/orm/pull/12005";

/// The highest `AUTOGENERATE_*` mode (`AUTOGENERATE_FILE_NOT_EXISTS_OR_CHANGED`).
const AUTOGENERATE_MAX: i64 = 4;

/// The methods of `ProxyFactory` that a subclass replaces (a test's spy
/// on `getProxy()`). Each gives `None` by default: the factory then runs
/// its own body.
pub trait ProxyFactoryOverrides: std::fmt::Debug + Send + Sync {
    /// `getProxy($className, $identifier)`; `parent::getProxy()` is
    /// [`ProxyFactory::parent_get_proxy`].
    fn get_proxy(
        &self,
        _factory: &ProxyFactory,
        _class_name: &str,
        _identifier: &PhpArray,
    ) -> Option<Result<Object, Thrown>> {
        None
    }
}

/// This factory is used to create proxy objects for entities at runtime.
#[derive(Debug, Clone)]
pub struct ProxyFactory {
    em: Weak<dyn EntityManagerInterface>,
    proxy_dir: String,
    proxy_ns: String,
    auto_generate: i64,
    /// The methods a subclass replaces ([`ProxyFactory::with_overrides`]).
    overrides: Option<Arc<dyn ProxyFactoryOverrides>>,
}

/// The checks of `new ProxyFactory()` for a configuration without
/// native lazy objects: the port has no `LazyGhost` proxies, as
/// `ProxyHelper::generateLazyGhost()` is missing with
/// symfony/var-exporter 8 (the version PHP 8.4 installs).
pub(crate) fn check_lazy_objects(
    config: &crate::configuration::Configuration,
) -> Result<(), Thrown> {
    if !config.is_native_lazy_objects_enabled() {
        crate::deprecations::trigger(PROXY_DEPRECATION, || {
            "Not enabling native lazy objects is deprecated and will be impossible in Doctrine ORM 4.0.".to_owned()
        });

        return Err(crate::exception::lazy_ghost_unavailable());
    }
    Ok(())
}

impl ProxyFactory {
    /// `new ProxyFactory($em)`.
    pub fn new(em: &Arc<dyn EntityManagerInterface>) -> Self {
        Self {
            em: Arc::downgrade(em),
            proxy_dir: String::new(),
            proxy_ns: String::new(),
            auto_generate: AUTOGENERATE_NEVER,
            overrides: None,
        }
    }

    /// `new class (...) extends ProxyFactory`: this factory with the
    /// subclass's methods, which it asks first.
    #[must_use]
    pub fn with_overrides(mut self, overrides: Arc<dyn ProxyFactoryOverrides>) -> Self {
        self.overrides = Some(overrides);
        self
    }

    /// `new ProxyFactory($em, $proxyDir, $proxyNs, $autoGenerate)`: more
    /// than just the entity manager, which PHP 8.4 deprecates.
    pub fn with_proxy_args(
        em: &Arc<dyn EntityManagerInterface>,
        proxy_dir: Option<&str>,
        proxy_ns: Option<&str>,
        auto_generate: i64,
    ) -> Result<Self, Thrown> {
        // Without native lazy objects the port has no LazyGhost proxies.
        check_lazy_objects(em.get_configuration())?;
        crate::deprecations::trigger(PROXY_DEPRECATION, || {
            "Passing more than just the EntityManager to the Doctrine\\ORM\\Proxy\\ProxyFactory::__construct is deprecated and will not be possible in Doctrine ORM 4.0.".to_owned()
        });
        if !(AUTOGENERATE_NEVER..=AUTOGENERATE_MAX).contains(&auto_generate) {
            return Err(crate::exception::invalid_auto_generate_mode(auto_generate));
        }
        Ok(Self {
            em: Arc::downgrade(em),
            proxy_dir: proxy_dir.unwrap_or_default().to_owned(),
            proxy_ns: proxy_ns.unwrap_or_default().to_owned(),
            auto_generate,
            overrides: None,
        })
    }

    fn em(&self) -> Result<Arc<dyn EntityManagerInterface>, Thrown> {
        self.em.upgrade().ok_or_else(|| {
            Thrown::new(
                "Error",
                "Call to a member function getClassMetadata() on null",
                0,
            )
        })
    }

    /// The proxy directory (`''` with native lazy objects).
    pub fn proxy_dir(&self) -> &str {
        &self.proxy_dir
    }

    /// The proxy namespace (`''` with native lazy objects).
    pub fn proxy_ns(&self) -> &str {
        &self.proxy_ns
    }

    /// Whether proxy classes are generated in every request.
    pub fn is_auto_generate_always(&self) -> bool {
        self.auto_generate == AUTOGENERATE_ALWAYS
    }

    /// `getEmbeddableProxy($className, $parentEntity, $entityIdentifier)`:
    /// an uninitialized lazy ghost of the embeddable class whose
    /// initializer loads the parent entity (`loadById()`), unless the
    /// parent is initialized already.
    pub fn get_embeddable_proxy(
        &self,
        class_name: &str,
        parent_entity: &Object,
        entity_identifier: &PhpArray,
    ) -> Result<Object, Thrown> {
        let em = self.em()?;
        if !em.get_configuration().is_native_lazy_objects_enabled() {
            return Err(Thrown::new(
                "RuntimeException",
                "Embeddable proxies are only supported with native lazy objects.",
                0,
            ));
        }

        let name = em.get_class_metadata(class_name)?.read().name.clone();
        let weak_em = self.em.clone();
        let parent = Arc::downgrade(parent_entity);
        let identifier = entity_identifier.clone();
        let class = name.clone();
        EntityObject::new_lazy_ghost(&name, move |_object| {
            let (Some(em), Some(parent)) = (weak_em.upgrade(), parent.upgrade()) else {
                return Ok(());
            };
            let uow = em.get_unit_of_work();
            // If the parent entity was already fully initialized (e.g.
            // because another of its properties was accessed first), all
            // embedded fields were already written onto this ghost during
            // that hydration pass, so no SELECT is needed.
            if !uow.is_uninitialized_object(&Value::Object(parent.clone())) {
                return Ok(());
            }
            let persister = uow.get_entity_persister_interface(parent.class())?;
            let original = run_now(persister.load_by_id(&identifier, Some(&parent)))?;
            if original.is_none() {
                return Err(
                    crate::exception::entity_not_found_from_class_name_and_identifier(
                        &class,
                        &crate::utility::string_pairs(&identifier),
                    ),
                );
            }
            Ok(())
        })
        .ok_or_else(|| php_reflection::class_does_not_exist(&name))
    }

    /// `getProxy($className, $identifier)`: an uninitialized lazy ghost of
    /// the class with its identifier set; initializing it loads the entity
    /// through the class's persister (`loadById()`), or throws
    /// `EntityNotFoundException` and leaves it uninitialized.
    pub fn get_proxy(&self, class_name: &str, identifier: &PhpArray) -> Result<Object, Thrown> {
        if let Some(overridden) = self
            .overrides
            .as_ref()
            .and_then(|o| o.get_proxy(self, class_name, identifier))
        {
            return overridden;
        }
        self.parent_get_proxy(class_name, identifier)
    }

    /// `ProxyFactory::getProxy()`'s own body, for a subclass's
    /// `parent::getProxy()`.
    pub fn parent_get_proxy(
        &self,
        class_name: &str,
        identifier: &PhpArray,
    ) -> Result<Object, Thrown> {
        self.em()?.get_proxy(class_name, identifier)
    }

    /// Generates proxy classes for all given classes: none with native lazy
    /// objects.
    #[expect(
        clippy::unused_self,
        reason = "an instance method in PHP; callers keep its call shape"
    )]
    pub fn generate_proxy_classes(
        &self,
        _classes: &[Arc<ClassMetadata>],
        _proxy_dir: Option<&str>,
    ) -> usize {
        0
    }
}

/// `Doctrine\ORM\Proxy\NotAProxyClass`.
pub const NOT_A_PROXY_CLASS: &str = "Doctrine\\ORM\\Proxy\\NotAProxyClass";

/// `Doctrine\ORM\Proxy\Autoloader`.
#[derive(Debug, Clone, Copy)]
pub struct Autoloader;

impl Autoloader {
    /// Resolves proxy class name to a filename based on the following
    /// pattern.
    ///
    /// 1. Remove Proxy namespace from class name.
    /// 2. Remove namespace separators from remaining class name.
    /// 3. Return PHP filename from proxy-dir with the result from 2.
    pub fn resolve_file(
        proxy_dir: &str,
        proxy_namespace: &str,
        class_name: &str,
    ) -> Result<String, Thrown> {
        crate::deprecations::trigger(PROXY_DEPRECATION, || {
            "Class \"Doctrine\\ORM\\Proxy\\Autoloader\" is deprecated. Use native lazy objects instead.".to_owned()
        });

        let Some(class_name_relative_to_proxy_namespace) = class_name.strip_prefix(proxy_namespace)
        else {
            return Err(Thrown::new(
                NOT_A_PROXY_CLASS,
                format!(
                    "The class \"{class_name}\" is not part of the proxy namespace \"{proxy_namespace}\""
                ),
                0,
            ));
        };

        // remove namespace separators from remaining class name
        let file_name = class_name_relative_to_proxy_namespace.replace('\\', "");

        Ok(format!(
            "{proxy_dir}{}{file_name}.php",
            std::path::MAIN_SEPARATOR
        ))
    }
}
