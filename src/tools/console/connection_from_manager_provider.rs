//! Port of `Doctrine\ORM\Tools\Console\EntityManagerProvider\ConnectionFromManagerProvider`:
//! DBAL's `ConnectionProvider` over an `EntityManagerProvider`.
//!
//! Each call reads the manager again, and what the
//! `EntityManagerProvider` throws passes through.
//!
//! Upstream: doctrine/orm src/Tools/Console/EntityManagerProvider/ConnectionFromManagerProvider.php

use std::sync::Arc;

use php2rs_compatibility_tools::value::Thrown;
use php2rs_doctrine_dbal::Connection;
use php2rs_doctrine_dbal::tools::console::ConnectionProvider;

use crate::tools::console::entity_manager_provider::EntityManagerProvider;

/// `ConnectionFromManagerProvider`.
pub struct ConnectionFromManagerProvider {
    entity_manager_provider: Arc<dyn EntityManagerProvider>,
}

impl ConnectionFromManagerProvider {
    /// `new ConnectionFromManagerProvider($entityManagerProvider)`.
    pub fn new(entity_manager_provider: Arc<dyn EntityManagerProvider>) -> Self {
        Self {
            entity_manager_provider,
        }
    }
}

impl ConnectionProvider for ConnectionFromManagerProvider {
    fn get_default_connection(&self) -> Result<Arc<Connection>, Thrown> {
        self.entity_manager_provider
            .get_default_manager()
            .map(|manager| Arc::clone(manager.get_connection()))
    }

    fn get_connection(&self, name: &str) -> Result<Arc<Connection>, Thrown> {
        self.entity_manager_provider
            .get_manager(name)
            .map(|manager| Arc::clone(manager.get_connection()))
    }
}
