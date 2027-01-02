//! The hydration modes that an application gives a name.
//!
//! PHP takes `string|int $hydrationMode`. Here, each name has its own number,
//! so that all functions take one type.
//!
//! Upstream: doctrine/orm src/AbstractQuery.php

use std::sync::Mutex;

use crate::poison::IgnorePoison;

/// The numbers of the names start here, far from those of an application.
const FIRST: i64 = i64::MIN;

static NAMES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The number of the hydration mode `name`, for a mode that
/// [`Configuration::add_custom_hydration_mode`] gave a name that is no number.
///
/// [`Configuration::add_custom_hydration_mode`]: crate::configuration::Configuration::add_custom_hydration_mode
pub fn hydration_mode(name: &str) -> i64 {
    if let Ok(mode) = name.parse() {
        return mode;
    }
    let mut names = NAMES.lock().ignore_poison();
    let known = names.iter().position(|known| known == name);
    let index = known.unwrap_or_else(|| {
        names.push(name.to_owned());
        names.len() - 1
    });
    drop(names);
    FIRST.saturating_add_unsigned(index as u64)
}

/// The name of a hydration mode: the one that the application gave it, or its
/// number.
pub fn hydration_mode_name(mode: i64) -> String {
    let names = NAMES.lock().ignore_poison();
    let index = usize::try_from(mode.wrapping_sub(FIRST)).ok();
    let name = index.and_then(|index| names.get(index)).cloned();
    name.unwrap_or_else(|| mode.to_string())
}
