//! Class, which can handle completion of hydration cycle and produce some
//! of tasks. In current implementation triggers deferred postLoad event.
//!
//! The listeners invoker and the entity manager are the arguments of the
//! calls here, not the handler's own.
//!
//! Doctrine source copyright (c) Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/orm src/Internal/HydrationCompleteHandler.php

use std::sync::{Arc, Mutex, MutexGuard};

use php2rs_compatibility_tools::value::{Object, Thrown};

use crate::entity_manager_interface::EntityManagerInterface;
use crate::event::{LifecycleEventArgs, ListenersInvoker, POST_LOAD_EVENT_ARGS};
use crate::events;
use crate::poison::IgnorePoison;

/// What the handler asks of the `ListenersInvoker`, for class metadata
/// of type `C`.
pub trait PostLoadListenersInvoker<C> {
    /// `getSubscribedSystems($class, $eventName)`.
    fn get_subscribed_systems(&self, class: &C, event_name: &str) -> i32;

    /// `invoke($class, $eventName, $entity, $event, $invoke)`.
    fn invoke(
        &self,
        class: &C,
        event_name: &str,
        entity: &Object,
        event: &LifecycleEventArgs,
        invoke: i32,
    ) -> Result<(), Thrown>;
}

/// The invocations that wait for the end of the hydration, and the depth
/// of the hydrations in progress.
#[derive(Debug)]
struct State<C> {
    deferred_post_load_invocations: Vec<(C, i32, Object)>,
    hydration_depth: i32,
}

/// `Doctrine\ORM\Internal\HydrationCompleteHandler`.
///
/// A listener can start a hydration of its own, so the methods take `&self`
/// and do not hold the state while they invoke the listeners.
#[derive(Debug)]
pub struct HydrationCompleteHandler<C> {
    state: Mutex<State<C>>,
}

impl<C> Default for HydrationCompleteHandler<C> {
    fn default() -> Self {
        Self {
            state: Mutex::new(State {
                deferred_post_load_invocations: Vec::new(),
                hydration_depth: 0,
            }),
        }
    }
}

impl<C> HydrationCompleteHandler<C> {
    pub fn new() -> Self {
        Self::default()
    }

    fn state(&self) -> MutexGuard<'_, State<C>> {
        self.state.lock().ignore_poison()
    }

    /// Marks the start of a section in which entities are being hydrated.
    /// Sections nest, for example when loading an association starts a new
    /// hydration during an outer one.
    ///
    /// Each call has to be paired with [`Self::leave_hydration`], also on an
    /// error. A section must not stay open while control is handed back to
    /// user code, so row-by-row hydration opens one per row instead of one
    /// for the whole iteration.
    pub fn enter_hydration(&self) {
        self.state().hydration_depth += 1;
    }

    /// Marks the end of a section started with [`Self::enter_hydration`].
    /// Leaving the outermost section fires the deferred postLoad events.
    pub fn leave_hydration(
        &self,
        listeners_invoker: &dyn PostLoadListenersInvoker<C>,
        em: &Arc<dyn EntityManagerInterface>,
    ) -> Result<(), Thrown> {
        self.end_section();
        self.hydration_complete(listeners_invoker, em)
    }

    /// The end of a section without its events.
    pub(crate) fn end_section(&self) {
        self.state().hydration_depth -= 1;
    }

    /// Method schedules invoking of postLoad entity to the very end of
    /// current hydration cycle.
    pub fn defer_post_load_invoking(
        &self,
        listeners_invoker: &dyn PostLoadListenersInvoker<C>,
        class: C,
        entity: Object,
    ) {
        let invoke = listeners_invoker.get_subscribed_systems(&class, events::POST_LOAD);

        if invoke == ListenersInvoker::INVOKE_NONE {
            return;
        }

        self.state()
            .deferred_post_load_invocations
            .push((class, invoke, entity));
    }

    /// This method should be called after any hydration cycle completed.
    ///
    /// Method fires all deferred invocations of postLoad events, unless a
    /// hydration is still in progress. They are then fired when its
    /// outermost section is left.
    pub fn hydration_complete(
        &self,
        listeners_invoker: &dyn PostLoadListenersInvoker<C>,
        em: &Arc<dyn EntityManagerInterface>,
    ) -> Result<(), Thrown> {
        let to_invoke = {
            let mut state = self.state();
            if state.hydration_depth > 0 {
                return Ok(());
            }
            std::mem::take(&mut state.deferred_post_load_invocations)
        };

        for (class, invoke, entity) in to_invoke {
            listeners_invoker.invoke(
                &class,
                events::POST_LOAD,
                &entity,
                &LifecycleEventArgs::new(POST_LOAD_EVENT_ARGS, entity.clone(), em.clone()),
                invoke,
            )?;
        }
        Ok(())
    }
}
