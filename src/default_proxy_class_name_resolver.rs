//! Class-related functionality for objects that might or not be proxy
//! objects at the moment.
//!
//! Upstream deprecates the class on PHP 8.4 ("Use native lazy objects
//! instead"): each call from outside the ORM triggers that deprecation,
//! as the port's target is PHP 8.4. The ORM's own callers use
//! [`resolve`], which does not.
//!
//! Upstream: doctrine/orm src/Proxy/DefaultProxyClassNameResolver.php

use php2rs_compatibility_tools::value::Object;
use php2rs_doctrine_persistence::mapping::ProxyClassNameResolver;
use php2rs_doctrine_persistence::proxy::{MARKER, MARKER_LENGTH};

use crate::deprecations;

/// The link of the deprecation of this class.
pub const DEPRECATION_LINK: &str = "https://github.com/doctrine/orm/pull/12005";

/// `Doctrine\ORM\Proxy\DefaultProxyClassNameResolver`.
#[derive(Debug, Default, Clone, Copy)]
pub struct DefaultProxyClassNameResolver;

impl DefaultProxyClassNameResolver {
    /// The PHP class name.
    pub const CLASS: &str = "Doctrine\\ORM\\Proxy\\DefaultProxyClassNameResolver";

    /// `DefaultProxyClassNameResolver::getClass($object)`.
    pub fn get_class(object: &Object) -> String {
        trigger();
        resolve(object.class())
    }
}

impl ProxyClassNameResolver for DefaultProxyClassNameResolver {
    fn resolve_class_name(&self, class_name: &str) -> String {
        trigger();
        resolve(class_name)
    }
}

fn trigger() {
    deprecations::trigger(DEPRECATION_LINK, || {
        format!(
            "Class \"{}\" is deprecated. Use native lazy objects instead.",
            DefaultProxyClassNameResolver::CLASS
        )
    });
}

/// `resolveClassName()` without the deprecation: the part of the class
/// name after the last `\__CG__\`, or the name itself.
pub fn resolve(class_name: &str) -> String {
    let needle = format!("\\{MARKER}\\");
    class_name.rfind(&needle).map_or_else(
        || class_name.to_owned(),
        |pos| class_name[pos + MARKER_LENGTH + 2..].to_owned(),
    )
}
