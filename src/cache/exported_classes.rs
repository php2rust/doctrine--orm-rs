//! The classes of the cached objects for symfony/var-exporter, which
//! writes the files of `PhpFilesAdapter` and `PhpArrayAdapter` (the pool
//! `cache.system` of a Symfony application): PHP reads their properties
//! by reflection, here the exporter gets them from the objects.
//!
//! Upstream: none

use std::sync::Arc;

use php2rs_compatibility_tools::value::object::GenericObject;
use php2rs_compatibility_tools::value::value::new_object;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Value};
use php2rs_doctrine_dbal::cache::ArrayResult;
use symfony_var_exporter::Error;
use symfony_var_exporter::deep_clone::{self, Property, Restored, State};

use super::serialization;
use crate::query::SortDirection;

/// The scope of a public property that is not `readonly`.
const PUBLIC: &str = "stdClass";
const CACHE_NAMESPACE: &str = "Doctrine\\ORM\\Cache\\";
/// The class that declares the `readonly` property `$hash`.
const CACHE_KEY: &str = "Doctrine\\ORM\\Cache\\CacheKey";
/// The class that declares the protected properties of an executor.
const SQL_EXECUTOR: &str = "Doctrine\\ORM\\Query\\Exec\\AbstractSqlExecutor";
const SEQUENCE_GENERATOR: &str = "Doctrine\\ORM\\Id\\SequenceGenerator";

/// Declares a class whose objects come back with their class and properties.
pub(super) fn register_class(class: &str) {
    let (described, built) = (class.to_owned(), class.to_owned());
    deep_clone::register_class(
        class,
        Arc::new(move |object: &Object| {
            let is_refused = object.serialize_exception().is_some();
            (!is_refused).then(|| state(&described, &object.properties()))
        }),
        Arc::new(move |restored: Restored| {
            let properties = properties(restored)?;
            Ok(Arc::new(GenericObject::new(built.as_str(), properties)))
        }),
    );
}

/// Declares the classes and the enum of the cached objects.
pub(super) fn register() {
    for class in serialization::classes() {
        register_class(class);
    }
    let class = serialization::ASSOCIATION_ENTRY;
    deep_clone::register_class(
        class,
        Arc::new(move |object: &Object| Some(state(class, &object.properties()))),
        Arc::new(|restored: Restored| {
            let properties = properties(restored)?;
            Ok(new_object(serialization::association_entry(&properties)))
        }),
    );
    deep_clone::register_enum(
        SortDirection::CLASS,
        Arc::new(|name| {
            let case = SortDirection::enum_cases()
                .into_iter()
                .find(|case| case.name() == name)?;
            Some(Value::new_object(case))
        }),
    );
}

/// What the exporter writes of an object of `class` with the mangled
/// `properties` of `serialize()`.
fn state(class: &str, properties: &PhpArray) -> State {
    // The classes with `__serialize()` and `__unserialize()`.
    if [ArrayResult::CLASS, SEQUENCE_GENERATOR].contains(&class) {
        return State::Unserialize(properties.clone());
    }
    State::Properties {
        properties: properties
            .iter()
            .map(|(key, value)| property(class, key, value.clone()))
            .collect(),
        wakeup: false,
    }
}

fn property(class: &str, key: &Key, value: Value) -> Property {
    let name = key.to_value().to_php_string().unwrap_or_default();
    let name = name.to_string_lossy();
    let mangled = name
        .strip_prefix('\0')
        .and_then(|name| name.split_once('\0'));
    let (scope, name) = match mangled {
        Some(("*", name)) => (SQL_EXECUTOR, name),
        Some((scope, name)) => (scope, name),
        None if name == "hash" && class.starts_with(CACHE_NAMESPACE) => (CACHE_KEY, &*name),
        None if class.starts_with(CACHE_NAMESPACE) => (class, &*name),
        None => (PUBLIC, &*name),
    };
    Property::new(scope, name, value)
}

/// The mangled properties that [`state`] had.
fn properties(restored: Restored) -> Result<PhpArray, Error> {
    let properties = match restored {
        Restored::Unserialize(data) => return Ok(data),
        Restored::Properties(properties) => properties,
    };
    properties
        .into_iter()
        .map(|property| {
            let name = property
                .name
                .to_value()
                .to_php_string()
                .ok_or_else(|| Error("A property without a name.".to_owned()))?;
            let name = name.to_string_lossy();
            let scope = property.scope;
            let key = if scope == PUBLIC || scope.starts_with(CACHE_NAMESPACE) {
                Key::from(&*name)
            } else if scope == SQL_EXECUTOR {
                Key::from(format!("\0*\0{name}"))
            } else {
                Key::from(format!("\0{scope}\0{name}"))
            };
            Ok((key, property.value))
        })
        .collect()
}
