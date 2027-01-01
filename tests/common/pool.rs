//! The cache pool of the second-level cache tests.
//!
//! Upstream uses Symfony's `ArrayAdapter`, which serializes what it
//! keeps. With the `symfony-cache` feature the tests run on a pool of
//! files, so every entry goes through `serialize()`; without it on the
//! pool in memory.
//!
//! Upstream: none

use std::sync::Arc;

use php2rs_doctrine_orm::cache::pool::CacheItemPool;

#[cfg(not(feature = "symfony-cache"))]
pub fn new_pool() -> Arc<dyn CacheItemPool> {
    Arc::new(php2rs_doctrine_orm::cache::pool::ArrayAdapter::new())
}

#[cfg(feature = "symfony-cache")]
pub fn new_pool() -> Arc<dyn CacheItemPool> {
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let directory = format!(
        "{}/pools-{}",
        env!("CARGO_TARGET_TMPDIR"),
        std::process::id()
    );
    file_pool(&directory, &number.to_string())
}

/// A pool of files: two pools with the same directory and namespace share
/// their items, as two processes do.
#[cfg(feature = "symfony-cache")]
pub fn file_pool(directory: &str, namespace: &str) -> Arc<dyn CacheItemPool> {
    use php2rs_compatibility_tools::value::object::GenericObject;
    use php2rs_doctrine_orm::cache::SymfonyPool;

    // The tests' own entry class, which PHP's autoloader finds.
    const MOCK: &str = "Doctrine\\Tests\\Mocks\\CacheEntryMock";
    symfony_cache::marshaller::register_class(
        MOCK,
        Arc::new(|properties| Arc::new(GenericObject::new(MOCK, properties))),
    );
    let adapter = symfony_cache::FilesystemAdapter::create(
        namespace.as_bytes(),
        0,
        Some(directory.as_bytes()),
        None,
    )
    .unwrap();
    Arc::new(SymfonyPool::new(Arc::new(adapter)))
}

/// A pool of PHP files, as `cache.system` of a Symfony application.
#[cfg(feature = "symfony-cache")]
pub fn php_file_pool(directory: &str, namespace: &str) -> Arc<dyn CacheItemPool> {
    use php2rs_doctrine_orm::cache::SymfonyPool;

    let adapter = symfony_cache::PhpFilesAdapter::create(
        namespace.as_bytes(),
        0,
        Some(directory.as_bytes()),
        false,
    )
    .unwrap();
    Arc::new(SymfonyPool::new(Arc::new(adapter)))
}
