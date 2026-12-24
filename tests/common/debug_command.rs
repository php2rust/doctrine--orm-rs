//! The debug commands' test helpers: the fixture listeners and the
//! `createStub()` entity manager and manager registry.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Tools/Console/Command/Debug/Fixtures/FooListener.php tests/Tests/ORM/Tools/Console/Command/Debug/Fixtures/BarListener.php tests/Tests/ORM/Tools/Console/Command/Debug/Fixtures/BazListener.php

#![allow(dead_code, reason = "each test uses a part of the helpers")]

use std::sync::Arc;

use php2rs_compatibility_tools::value::Thrown;
use php2rs_doctrine_event_manager::{
    EventArgs, EventListener, EventManagerInterface, ListenerError, undefined_method,
};
use php2rs_doctrine_orm::decorator::{Decorated, EntityManagerDecorator};
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::mapping::ClassMetadata;
use php2rs_doctrine_persistence::php_reflection::{ClassInfo, MethodInfo, register_class};
use php2rs_doctrine_persistence::{
    Connection, ConnectionRegistry, ManagerRegistry, Managers, ObjectManager, ObjectRepository,
};

pub const FOO_LISTENER: &str =
    "Doctrine\\Tests\\ORM\\Tools\\Console\\Command\\Debug\\Fixtures\\FooListener";
pub const BAR_LISTENER: &str =
    "Doctrine\\Tests\\ORM\\Tools\\Console\\Command\\Debug\\Fixtures\\BarListener";
pub const BAZ_LISTENER: &str =
    "Doctrine\\Tests\\ORM\\Tools\\Console\\Command\\Debug\\Fixtures\\BazListener";

/// Declares the fixture classes, with their methods (a second call
/// changes nothing).
pub fn register_fixtures() {
    register_class(ClassInfo::class(FOO_LISTENER).method(MethodInfo::new("preUpdate")));
    register_class(ClassInfo::class(BAR_LISTENER).method(MethodInfo::new("__invoke")));
    register_class(ClassInfo::class(BAZ_LISTENER).method(MethodInfo::new("postPersist")));
}

/// `FooListener`: `preUpdate()`.
pub struct FooListener;

impl EventListener for FooListener {
    fn call(&self, event_name: &str, _e: &dyn EventArgs) -> Result<(), ListenerError> {
        match event_name {
            "preUpdate" => Ok(()),
            _ => Err(undefined_method(FOO_LISTENER, event_name)),
        }
    }

    fn class(&self) -> &str {
        FOO_LISTENER
    }
}

/// `BarListener`: `__invoke()`.
pub struct BarListener;

impl EventListener for BarListener {
    fn call(&self, _event_name: &str, _e: &dyn EventArgs) -> Result<(), ListenerError> {
        Ok(())
    }

    fn class(&self) -> &str {
        BAR_LISTENER
    }

    fn is_invokable(&self) -> bool {
        true
    }
}

/// `BazListener`: `postPersist()`.
pub struct BazListener;

impl EventListener for BazListener {
    fn call(&self, event_name: &str, _e: &dyn EventArgs) -> Result<(), ListenerError> {
        match event_name {
            "postPersist" => Ok(()),
            _ => Err(undefined_method(BAZ_LISTENER, event_name)),
        }
    }

    fn class(&self) -> &str {
        BAZ_LISTENER
    }
}

/// `$this->createStub(EntityManagerInterface::class)` with the stubbed
/// `getEventManager()` and `getClassMetadata()`; its configuration is the
/// wrapped manager's.
pub struct EntityManagerStub {
    pub wrapped: Arc<dyn EntityManagerInterface>,
    pub event_manager: Arc<dyn EventManagerInterface>,
    pub class_metadata: Option<Arc<ClassMetadata>>,
}

impl EntityManagerDecorator for EntityManagerStub {
    fn wrapped(&self) -> &Arc<dyn EntityManagerInterface> {
        &self.wrapped
    }

    fn get_event_manager(&self) -> Arc<dyn EventManagerInterface> {
        Arc::clone(&self.event_manager)
    }

    fn get_class_metadata(&self, class_name: &str) -> Result<Arc<ClassMetadata>, Thrown> {
        match &self.class_metadata {
            Some(class_metadata) => Ok(Arc::clone(class_metadata)),
            None => self.wrapped.get_class_metadata(class_name),
        }
    }
}

/// The stub as a persistence `ObjectManager`.
pub fn object_manager(stub: EntityManagerStub) -> Arc<dyn ObjectManager> {
    Arc::new(Decorated(stub))
}

/// `$this->createStub(ManagerRegistry::class)` with the stubbed
/// `getDefaultManagerName()`, `getManagerNames()`, `getManager()` and
/// `getManagerForClass()`.
pub struct ManagerRegistryStub {
    pub default_manager_name: String,
    pub manager_names: Vec<(String, String)>,
    pub manager: Arc<dyn ObjectManager>,
    pub manager_for_class: Option<Arc<dyn ObjectManager>>,
}

fn not_stubbed(method: &str) -> Thrown {
    Thrown::new(
        "BadMethodCallException",
        format!("ManagerRegistry::{method}() is not stubbed"),
        0,
    )
}

impl ConnectionRegistry for ManagerRegistryStub {
    fn get_default_connection_name(&self) -> String {
        String::new()
    }

    fn get_connection(&self, _name: Option<&str>) -> Result<Connection, Thrown> {
        Err(not_stubbed("getConnection"))
    }

    fn get_connections(&self) -> Result<Vec<(String, Connection)>, Thrown> {
        Ok(Vec::new())
    }

    fn get_connection_names(&self) -> Vec<(String, String)> {
        Vec::new()
    }
}

impl ManagerRegistry for ManagerRegistryStub {
    fn get_default_manager_name(&self) -> String {
        self.default_manager_name.clone()
    }

    fn get_manager(&self, _name: Option<&str>) -> Result<Arc<dyn ObjectManager>, Thrown> {
        Ok(Arc::clone(&self.manager))
    }

    fn get_managers(&self) -> Result<Managers, Thrown> {
        Ok(Vec::new())
    }

    fn reset_manager(&self, _name: Option<&str>) -> Result<Arc<dyn ObjectManager>, Thrown> {
        Err(not_stubbed("resetManager"))
    }

    fn get_manager_names(&self) -> Vec<(String, String)> {
        self.manager_names.clone()
    }

    fn get_repository(
        &self,
        _persistent_object: &str,
        _persistent_manager_name: Option<&str>,
    ) -> Result<Arc<dyn ObjectRepository>, Thrown> {
        Err(not_stubbed("getRepository"))
    }

    fn get_manager_for_class(
        &self,
        _class: &str,
    ) -> Result<Option<Arc<dyn ObjectManager>>, Thrown> {
        Ok(self.manager_for_class.clone())
    }
}
