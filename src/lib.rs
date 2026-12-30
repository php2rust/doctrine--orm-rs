//! Port of doctrine/orm 3.8.0. See docs/port.md for the contract.
//!
//! Doctrine source copyright (c) Doctrine Project; distributed under MIT.
//!
//! Upstream: none

#![forbid(unsafe_code)]

#[cfg(doctest)]
#[doc = include_str!("../docs/port.md")]
struct ReadmeExample;

pub use query_builder::QueryBuilder;
pub use query_type::QueryType;

pub mod abstract_query;
pub mod cache;
pub mod collection_object;
pub mod configuration;
mod cycles;
pub mod decorator;
pub mod default_proxy_class_name_resolver;
pub mod deprecations;
pub mod entity_manager;
pub mod entity_manager_interface;
pub mod entity_repository;
pub mod event;
pub mod events;
pub mod exception;
pub mod id;
pub mod internal;
pub mod lazy_criteria_collection;
pub mod mapping;
pub mod native_query;
pub mod object;
pub mod orm_setup;
pub mod persistent_collection;
pub mod persisters;
pub mod php_view;
mod poison;
pub mod proxy;
pub mod query;
pub mod query_builder;
pub mod query_type;
pub mod repository;
pub mod run_now;
mod sync_collection;
pub mod tools;
pub mod unit_of_work;
pub mod utility;

/// The crates that the exported macros name, so that a crate that uses the
/// macros needs no dependency on them.
#[doc(hidden)]
pub mod macro_support {
    pub use php2rs_compatibility_tools::value;
    pub use php2rs_doctrine_dbal as dbal;
    pub use php2rs_doctrine_persistence as persistence;
}
