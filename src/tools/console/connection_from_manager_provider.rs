//! Port of `Doctrine\ORM\Tools\Console\EntityManagerProvider\ConnectionFromManagerProvider`:
//! DBAL's `ConnectionProvider` over an `EntityManagerProvider`.
//!
//! DBAL's `getDefaultConnection()` cannot fail in the port, so the default
//! manager's connection is read when the provider is made; an
//! `EntityManagerProvider` whose `getDefaultManager()` throws throws from
//! [`ConnectionFromManagerProvider::new`]. `getConnection($name)` reads
//! the named manager on each call; what it throws reaches DBAL as a
//! `ConnectionNotFound` with the same message.
//!
//! Upstream: doctrine/orm src/Tools/Console/EntityManagerProvider/ConnectionFromManagerProvider.php

use std::sync::Arc;

use php_value::Thrown;
use php2rust_doctrine_dbal::Connection;
use php2rust_doctrine_dbal::tools::console::{ConnectionNotFound, ConnectionProvider};

use crate::tools::console::entity_manager_provider::EntityManagerProvider;

/// `ConnectionFromManagerProvider`.
pub struct ConnectionFromManagerProvider {
    entity_manager_provider: Arc<dyn EntityManagerProvider>,
    default_connection: Arc<Connection>,
}

impl ConnectionFromManagerProvider {
    /// `new ConnectionFromManagerProvider($entityManagerProvider)`.
    pub fn new(entity_manager_provider: Arc<dyn EntityManagerProvider>) -> Result<Self, Thrown> {
        let default_connection = Arc::clone(
            entity_manager_provider
                .get_default_manager()?
                .get_connection(),
        );
        Ok(Self {
            entity_manager_provider,
            default_connection,
        })
    }
}

impl ConnectionProvider for ConnectionFromManagerProvider {
    fn get_default_connection(&self) -> Arc<Connection> {
        Arc::clone(&self.default_connection)
    }

    fn get_connection(&self, name: &str) -> Result<Arc<Connection>, ConnectionNotFound> {
        self.entity_manager_provider
            .get_manager(name)
            .map(|manager| Arc::clone(manager.get_connection()))
            .map_err(|e| ConnectionNotFound::new(e.message.to_string_lossy()))
    }
}
