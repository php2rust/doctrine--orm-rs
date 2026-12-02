//! `Type::addType()` for the tests, with PHP's rule that a class has one
//! definition. All the tests share one process, and the DBAL type
//! registry is process-wide, so a second Rust type for one type name or
//! PHP class would make a test pass or fail by the order the tests run.
//!
//! Upstream: none

#![allow(dead_code, reason = "each test binary uses a part of the helpers")]

use std::any::TypeId;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use php2rust_doctrine_dbal::types::{Type, TypeArgument, add_type, has_type, override_type};

use crate::poison::IgnorePoison;

/// The Rust type behind each registered type name and PHP class.
static DEFINITIONS: Mutex<Option<HashMap<String, TypeId>>> = Mutex::new(None);

/// `Type::hasType($name) ? Type::overrideType(...) : Type::addType(...)`,
/// as the upstream tests' `setUp()` does.
///
/// # Panics
///
/// When `name`, or the PHP class of `type_`, was registered with a
/// different Rust type: one PHP class, one definition (`tests/common/`).
#[allow(
    clippy::needless_pass_by_value,
    reason = "`Type::addType()` takes the type"
)]
pub fn register<T: Type + 'static>(name: &str, type_: Arc<T>) {
    let id = TypeId::of::<T>();
    let mut guard = DEFINITIONS.lock().ignore_poison();
    let definitions = guard.get_or_insert_with(HashMap::new);
    for key in [
        format!("type name {name}"),
        format!("class {}", type_.class().to_ascii_lowercase()),
    ] {
        let first = *definitions.entry(key.clone()).or_insert(id);
        assert!(
            first == id,
            "{key} has two definitions; define it once in tests/common/ and use that one"
        );
    }
    // Still holding the lock: no other test adds the type in between.
    let argument = TypeArgument::Instance(type_);
    if has_type(name) {
        override_type(name, argument).unwrap_or_else(|e| panic!("overrideType({name}): {e:?}"));
    } else {
        add_type(name, argument).unwrap_or_else(|e| panic!("addType({name}): {e:?}"));
    }
}
