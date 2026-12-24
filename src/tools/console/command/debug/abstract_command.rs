//! Port of `Doctrine\ORM\Tools\Console\Command\Debug\AbstractCommand`: the
//! manager registry the debug commands share.
//!
//! Upstream: doctrine/orm src/Tools/Console/Command/Debug/AbstractCommand.php

use std::sync::Arc;

use php2rs_compatibility_tools::value as php_value;
use php2rs_doctrine_persistence::ManagerRegistry;
use symfony_console::exception::ConsoleError;

use crate::entity_manager_interface::{EntityManagerInterface, entity_manager_of};
use crate::tools::console::command::abstract_entity_manager_command::{exception, thrown};

/// `AbstractCommand`'s state: its manager registry.
#[derive(Clone)]
pub struct AbstractCommand {
    manager_registry: Arc<dyn ManagerRegistry>,
}

impl AbstractCommand {
    /// `new AbstractCommand($managerRegistry)`.
    pub fn new(manager_registry: Arc<dyn ManagerRegistry>) -> Self {
        Self { manager_registry }
    }

    /// `getEntityManager($name)`: an `AssertionError` when the manager is
    /// not an ORM entity manager.
    pub fn get_entity_manager(
        &self,
        name: &str,
    ) -> Result<Arc<dyn EntityManagerInterface>, ConsoleError> {
        let manager = self
            .get_manager_registry()
            .get_manager(Some(name))
            .map_err(thrown)?;

        entity_manager_of(manager).ok_or_else(|| {
            exception(
                "AssertionError",
                "assert($manager instanceof EntityManagerInterface)",
            )
        })
    }

    /// `getManagerRegistry()`.
    pub fn get_manager_registry(&self) -> &Arc<dyn ManagerRegistry> {
        &self.manager_registry
    }
}

/// The integer key PHP makes of an array key string (`"7"` but not
/// `"07"` or `"7.0"`).
fn integer_key(key: &str) -> Option<i64> {
    let value = key.parse::<i64>().ok()?;
    (value.to_string() == key).then_some(value)
}

/// `ksort($array)` of an array with these keys: integer keys compare as
/// numbers, and the event names compare as strings.
pub(crate) fn ksort<V>(entries: &mut [(String, V)]) {
    entries.sort_by(|(a, _), (b, _)| match (integer_key(a), integer_key(b)) {
        (Some(a), Some(b)) => a.cmp(&b),
        _ => a.as_bytes().cmp(b.as_bytes()),
    });
}

/// `$value ?: $default` of an option.
pub(crate) fn or_default(value: &php_value::Value, default: impl FnOnce() -> String) -> String {
    if value.is_truthy() {
        crate::tools::console::command::abstract_entity_manager_command::to_string(value)
    } else {
        default()
    }
}
