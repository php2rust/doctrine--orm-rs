//! Runs an ORM call to the end where PHP code is synchronous: reading a
//! property of a lazy object loads it, as PHP does (PLAN.md, D1, option
//! a).
//!
//! The ORM's API is async because DBAL's is. On a connection that blocks
//! (the default), every ORM call is done when it is first polled, so this
//! polls once and needs no runtime. On a connection with the parameter
//! `async`, a call that needs the server is not done then. It has sent
//! nothing ([`poll_now`]) and is dropped, and the caller gets a
//! `LogicException`: the program must await the load before it.
//!
//! Upstream: none

use php2rs_compatibility_tools::value::Thrown;
use php2rs_doctrine_dbal::driver::poll_now;

/// The message of the error for a call that did not finish at once.
pub const PENDING: &str = "A synchronous call needs the database, but the connection is asynchronous. Await the load first, for example with EntityManagerInterface::initialize_object().";

/// Runs `future` to the end now, or fails with a `LogicException` when it
/// has to wait.
///
/// # Errors
///
/// The future's own error, or the `LogicException` when it has to wait.
pub fn run_now<T>(future: impl Future<Output = Result<T, Thrown>>) -> Result<T, Thrown> {
    poll_now(future).unwrap_or_else(|| Err(Thrown::new(LOGIC_EXCEPTION, PENDING, 0)))
}

/// Gives the error of [`run_now`] for a call that has to wait the text
/// `message`, and leaves each other error as it is.
pub(crate) fn describe_pending(error: Thrown, message: impl FnOnce() -> String) -> Thrown {
    if error.class == LOGIC_EXCEPTION && error.message.as_bytes() == PENDING.as_bytes() {
        return Thrown::new(LOGIC_EXCEPTION, message(), 0);
    }
    error
}

const LOGIC_EXCEPTION: &str = "LogicException";
