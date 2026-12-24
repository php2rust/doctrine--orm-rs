//! `Symfony\Component\Cache\Adapter\ApcuAdapter`, as far as the ORM uses
//! it.
//!
//! `APCu` keeps its values in the memory of the PHP server, where every
//! request finds them again. A Rust program is one process, so its shared
//! memory is a table of the process: every adapter with the same namespace
//! uses the same items, and they live as long as the process.
//!
//! `ORMSetup` picks this adapter outside dev mode when the `apcu` cargo
//! feature is on, as upstream does when the extension is loaded.
//!
//! Upstream: none

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use php2rs_compatibility_tools::value::Thrown;

use super::pool::{ArrayAdapter, CacheItem, CacheItemPool, validate_key};
use crate::poison::IgnorePoison;

static SHARED: LazyLock<Mutex<HashMap<String, Arc<ArrayAdapter>>>> = LazyLock::new(Mutex::default);

/// `Symfony\Component\Cache\Adapter\ApcuAdapter`.
#[derive(Debug, Clone)]
pub struct ApcuAdapter {
    namespace: String,
    items: Arc<ArrayAdapter>,
}

impl ApcuAdapter {
    /// `new ApcuAdapter($namespace)`.
    ///
    /// # Errors
    ///
    /// The `InvalidArgumentException` of a namespace with reserved
    /// characters.
    pub fn new(namespace: &str) -> Result<Self, Thrown> {
        let namespace = if namespace.is_empty() {
            String::new()
        } else {
            validate_key(namespace)?;
            format!("{namespace}:")
        };
        let items = Arc::clone(
            SHARED
                .lock()
                .ignore_poison()
                .entry(namespace.clone())
                .or_default(),
        );
        Ok(Self { namespace, items })
    }

    /// `AbstractAdapter::$namespace`: the prefix of the adapter's keys.
    pub fn namespace(&self) -> &str {
        &self.namespace
    }
}

impl CacheItemPool for ApcuAdapter {
    fn get_item(&self, key: &str) -> Result<CacheItem, Thrown> {
        self.items.get_item(key)
    }

    fn get_items(&self, keys: &[String]) -> Result<Vec<CacheItem>, Thrown> {
        self.items.get_items(keys)
    }

    fn has_item(&self, key: &str) -> Result<bool, Thrown> {
        self.items.has_item(key)
    }

    fn clear(&self, prefix: &str) -> bool {
        self.items.clear(prefix)
    }

    fn delete_item(&self, key: &str) -> Result<bool, Thrown> {
        self.items.delete_item(key)
    }

    fn save(&self, item: CacheItem) -> bool {
        self.items.save(item)
    }
}
