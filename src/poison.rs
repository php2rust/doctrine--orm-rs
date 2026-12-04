//! Lock guards that ignore poisoning.
//!
//! PHP has no locks, so a panic while one of the port's locks is held
//! must not make every later call fail: the ORM keeps using the state as
//! it was left, as before. This is the one place that reaches inside a
//! poisoned lock.
//!
//! Upstream: none

use std::sync::{LockResult, PoisonError};

/// `lock()`, `read()`, `write()`, `get_mut()` or `into_inner()` on a
/// `Mutex` or `RwLock`, keeping the value when the lock is poisoned.
pub(crate) trait IgnorePoison<T> {
    /// The guard or value, poisoned or not.
    fn ignore_poison(self) -> T;
}

impl<T> IgnorePoison<T> for LockResult<T> {
    #[expect(
        clippy::disallowed_methods,
        reason = "keeps the state of a lock poisoned by a panic elsewhere, as before: PHP has no locks to poison"
    )]
    fn ignore_poison(self) -> T {
        self.unwrap_or_else(PoisonError::into_inner)
    }
}
