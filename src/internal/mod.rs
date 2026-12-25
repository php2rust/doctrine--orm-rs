//! `Doctrine\ORM\Internal`: the commit order graphs and the hydration.
//!
//! Upstream: none

pub mod hydration;
mod hydration_complete_handler;
pub mod name_parser;
mod strongly_connected_components;
mod topological_sort;
pub mod type_provider_locator;
pub mod unit_of_work;

pub use hydration_complete_handler::{HydrationCompleteHandler, PostLoadListenersInvoker};
use php2rs_compatibility_tools::value::Object;
pub use strongly_connected_components::StronglyConnectedComponents;
pub use topological_sort::{CycleDetectedException, TopologicalSort};

/// `spl_object_id($object)`: the identity of a shared object.
pub fn object_id(object: &Object) -> usize {
    std::sync::Arc::as_ptr(object).cast::<()>() as usize
}
