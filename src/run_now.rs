//! Runs an ORM call to the end where PHP code is synchronous: reading a
//! property of a lazy object loads it, as PHP does (PLAN.md, D1, option
//! a).
//!
//! The ORM's API is async because DBAL's is. A driver whose calls are done
//! when their futures are first polled (DBAL's `pdo_sqlite`, on rusqlite)
//! makes every ORM call on it done at its first poll too, so it needs no
//! runtime and does not block one: this polls once. A call that is not
//! done then waits on a driver that is asynchronous; it is dropped, and
//! the caller gets a `LogicException`.
//!
//! Upstream: none

use std::pin::pin;
use std::task::{Context, Poll, Waker};

use php2rs_compatibility_tools::value::Thrown;

/// The message of the error for a call that did not finish at once.
pub const PENDING: &str = "A lazy object can only be loaded where it is read with a synchronous database driver (pdo_sqlite); this driver suspended the load.";

/// Runs `future` to the end now, or fails with a `LogicException` when it
/// suspends.
///
/// # Errors
///
/// The future's own error, or the `LogicException` when it suspended.
pub fn run_now<T>(future: impl Future<Output = Result<T, Thrown>>) -> Result<T, Thrown> {
    let mut future = pin!(future);
    match future
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
    {
        Poll::Ready(result) => result,
        Poll::Pending => Err(Thrown::new("LogicException", PENDING, 0)),
    }
}
