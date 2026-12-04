//! `Doctrine\ORM\Tools\Console`: the console commands on symfony-rs's
//! symfony/console, their entity manager providers and the metadata
//! filter.
//!
//! Upstream: none

pub mod command;
pub mod connection_from_manager_provider;
pub mod console_runner;
pub mod entity_manager_provider;
pub mod metadata_filter;

pub use entity_manager_provider::{EntityManagerProvider, SingleManagerProvider};
