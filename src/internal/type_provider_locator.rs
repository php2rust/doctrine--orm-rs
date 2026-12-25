//! `Doctrine\ORM\Internal\TypeProviderLocator`.
//!
//! Upstream: doctrine/orm src/Internal/TypeProviderLocator.php

use std::sync::Arc;

use php2rs_doctrine_dbal::Connection;
use php2rs_doctrine_dbal::types::TypeProvider;

/// Resolves the `TypeProvider` owned by a DBAL connection.
pub fn from_connection(connection: &Connection) -> Arc<dyn TypeProvider> {
    connection.get_configuration().get_type_provider()
}
