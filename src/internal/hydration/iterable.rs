//! `AbstractHydrator::toIterable()`: PHP's generator as a lazy iterable.
//! Nothing runs before the first `next()`: then the hydrator registers
//! itself as an `onClear` listener of the event manager and prepares; each
//! `next()` hydrates the rows up to the next yielded value; the end of the
//! rows runs the cleanup. Dropping the iterable before its end runs the
//! cleanup as the generator's `finally` does, without the deferred eager
//! loads of the object hydrators' cleanup (they would wait on the
//! database, which a drop cannot do).
//!
//! The generator is an async block that parks itself at each `yield`; the
//! value goes through a slot the iterable reads. It reads its rows from
//! the rows a query fetched, or from a DBAL statement
//! ([`Iterable::from_statement`]): then it parks itself when it needs the
//! next row, and [`Iterable::next_from`] fetches that row from the
//! statement it is given.
//!
//! Doctrine source copyright (c) Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/orm src/Internal/Hydration/AbstractHydrator.php

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};
use php2rs_doctrine_dbal::Result as DbalResult;
use php2rs_doctrine_event_manager::{EventArgs, EventListener, ListenerError};

use super::abstract_hydrator::HYDRATION_EXCEPTION;
use super::array_hydrator::ArrayHydrator;
use super::custom_hydrator::ExtendedHydrator;
use super::object_hydrator::ObjectHydrator;
use super::{AbstractHydrator, HydrationHints, ScalarHydrator, SimpleObjectHydrator};
use crate::entity_manager_interface::EntityManagerInterface;
use crate::events;
use crate::poison::IgnorePoison;
use crate::query::ResultSetMapping;
use crate::query::context::HINT_INTERNAL_ITERATION;
use crate::unit_of_work::Hints;

/// The generator body: runs the hydration up to its end.
type Generator = Pin<Box<dyn Future<Output = Result<(), Thrown>> + Send>>;

type Slot = Arc<Mutex<Option<(Key, Value)>>>;

/// The next row of a statement, which the iterable fetches when the
/// generator asks for it.
#[derive(Default)]
struct Feed {
    wanted: bool,
    row: Option<Result<Option<PhpArray>, Thrown>>,
}

/// Where the generator reads its rows: `$this->statement()`.
enum Rows {
    /// The rows a query already fetched.
    Fetched(std::vec::IntoIter<PhpArray>),
    /// A statement that the iterable fetches from, row by row.
    Fed(Arc<Mutex<Feed>>),
}

impl Rows {
    /// `$this->statement()->fetchAssociative()`.
    async fn next(&mut self) -> Result<Option<PhpArray>, Thrown> {
        match self {
            Self::Fetched(rows) => Ok(rows.next()),
            Self::Fed(feed) => loop {
                let row = {
                    let mut feed = feed.lock().ignore_poison();
                    let row = feed.row.take();
                    if row.is_none() {
                        feed.wanted = true;
                    }
                    row
                };
                match row {
                    Some(row) => return row,
                    None => Yield(false).await,
                }
            },
        }
    }
}

/// The hydrator as the `onClear` listener: it notes the event for the
/// hydrator, which resets its state before the next row.
#[derive(Default)]
struct OnClearListener {
    cleared: AtomicBool,
}

impl EventListener for OnClearListener {
    fn call(&self, event_name: &str, _event_args: &dyn EventArgs) -> Result<(), ListenerError> {
        if event_name == events::ON_CLEAR {
            self.cleared.store(true, Ordering::SeqCst);
        }
        Ok(())
    }
}

/// `cleanup()`'s part that does not wait: the listener is removed, also
/// when the generator is dropped before its end.
struct CleanupGuard {
    em: Arc<dyn EntityManagerInterface>,
    listener: Arc<dyn EventListener>,
}

impl Drop for CleanupGuard {
    fn drop(&mut self) {
        self.em
            .get_event_manager()
            .remove_event_listener(&[events::ON_CLEAR], &self.listener);
    }
}

/// The future of a `yield`: pending once, ready when resumed.
struct Yield(bool);

impl Future for Yield {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<()> {
        if self.0 {
            Poll::Ready(())
        } else {
            self.0 = true;
            Poll::Pending
        }
    }
}

/// The generator's `yield`s: the keys of `yield from $result`, the
/// generator's own integer keys (from 0) for the others.
struct Yielder {
    slot: Slot,
    index_by: bool,
    auto_key: i64,
}

impl Yielder {
    async fn emit(&self, key: Key, value: Value) {
        *self.slot.lock().ignore_poison() = Some((key, value));
        Yield(false).await;
    }

    fn next_key(&mut self) -> Key {
        let key = Key::Int(self.auto_key);
        self.auto_key += 1;
        key
    }

    /// The `yield`s of a row's `$result`.
    async fn yield_row(&mut self, result: PhpArray) {
        if result.len() == 1 {
            if self.index_by {
                // yield from $result
                for (key, value) in result.iter() {
                    self.emit(key.clone(), value.clone()).await;
                }
            } else if let Some((_, last)) = result.last() {
                // yield end($result)
                let key = self.next_key();
                self.emit(key, last.clone()).await;
            }
        } else if matches!(result.values().next(), Some(Value::Object(_))) {
            let key = self.next_key();
            self.emit(key, Value::Array(result)).await;
        } else {
            // array_merge(...$result)
            let mut merged = PhpArray::new();
            for value in result.values() {
                if let Value::Array(row) = value {
                    for (k, v) in row.iter() {
                        match k {
                            Key::Int(_) => {
                                let _ = merged.push(v.clone());
                            }
                            Key::Str(_) => merged.insert(k.clone(), v.clone()),
                        }
                    }
                }
            }
            let key = self.next_key();
            self.emit(key, Value::Array(merged)).await;
        }
    }
}

/// The generator `toIterable()` returns.
pub struct Iterable {
    slot: Slot,
    generator: Option<Generator>,
    /// Set when the rows come from a statement.
    feed: Option<Arc<Mutex<Feed>>>,
}

impl std::fmt::Debug for Iterable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Iterable")
            .field("finished", &self.generator.is_none())
            .finish_non_exhaustive()
    }
}

impl Iterable {
    /// An iterable that yields `values` (a `COUNT` statement's result).
    pub(crate) fn of(values: Vec<(Key, Value)>) -> Self {
        let slot: Slot = Arc::default();
        let yielder = slot.clone();
        Self {
            slot,
            generator: Some(Box::pin(async move {
                let yielder = Yielder {
                    slot: yielder,
                    index_by: false,
                    auto_key: 0,
                };
                for (key, value) in values {
                    yielder.emit(key, value).await;
                }
                Ok(())
            })),
            feed: None,
        }
    }

    /// `$em->newHydrator($hydrationMode)->toIterable($stmt, $rsm,
    /// $hints)` over the statement's rows.
    pub(crate) fn new(
        em: Arc<dyn EntityManagerInterface>,
        hydration_mode: i64,
        rows: Vec<PhpArray>,
        rsm: ResultSetMapping,
        hints: Hints,
        extra: HydrationHints,
    ) -> Self {
        let slot: Slot = Arc::default();
        let rows = Rows::Fetched(rows.into_iter());
        let generator = generate(
            em,
            Hydrator::BuiltIn(hydration_mode),
            rows,
            rsm,
            hints,
            extra,
            slot.clone(),
        );
        Self {
            slot,
            generator: Some(Box::pin(generator)),
            feed: None,
        }
    }

    /// `$hydrator->toIterable($stmt, $rsm, $hints)` over the rows that a
    /// query fetched, for a hydrator that
    /// `EntityManagerInterface::newHydrator()` gave: `hints_array` are the
    /// hints as the hydrator gets them. Its `hydrateRow()` (or that of the
    /// built-in hydrator it extends) hydrates the rows.
    pub fn with_hydrator(
        hydrator: Box<dyn AbstractHydrator>,
        em: Arc<dyn EntityManagerInterface>,
        rows: Vec<PhpArray>,
        rsm: ResultSetMapping,
        mut hints_array: PhpArray,
        hints: Hints,
        extra: HydrationHints,
    ) -> Self {
        let built_in_mode = hydrator.built_in_mode();
        hints_array.insert(HINT_INTERNAL_ITERATION, Value::Bool(true));
        // It runs before the first row.
        let prepare = {
            let (em, rsm) = (em.clone(), rsm.clone());
            move || ExtendedHydrator::prepare(hydrator, em, rsm, hints_array)
        };
        let slot: Slot = Arc::default();
        let rows = Rows::Fetched(rows.into_iter());
        let hydrator = Hydrator::Extended(Box::new(prepare), built_in_mode);
        let generator = generate(em, hydrator, rows, rsm, hints, extra, slot.clone());
        Self {
            slot,
            generator: Some(Box::pin(generator)),
            feed: None,
        }
    }

    /// `$em->newHydrator($hydrationMode)->toIterable($stmt, $rsm, $hints)`
    /// over a statement: [`Iterable::next_from`] fetches each row from it
    /// when the hydrator needs it.
    pub fn from_statement(
        em: Arc<dyn EntityManagerInterface>,
        hydration_mode: i64,
        rsm: ResultSetMapping,
        hints: Hints,
        extra: HydrationHints,
    ) -> Self {
        let slot: Slot = Arc::default();
        let feed: Arc<Mutex<Feed>> = Arc::default();
        let rows = Rows::Fed(feed.clone());
        let generator = generate(
            em,
            Hydrator::BuiltIn(hydration_mode),
            rows,
            rsm,
            hints,
            extra,
            slot.clone(),
        );
        Self {
            slot,
            generator: Some(Box::pin(generator)),
            feed: Some(feed),
        }
    }

    /// The next yielded value of an iterable over a statement
    /// ([`Iterable::from_statement`]), which gives the rows; `None` at the
    /// end, where the statement is freed (`cleanup()`).
    pub async fn next_from(&mut self, stmt: &mut DbalResult<'_>) -> Option<Result<Value, Thrown>> {
        let next = std::future::poll_fn(|cx| {
            loop {
                let Some(generator) = self.generator.as_mut() else {
                    return Poll::Ready(None);
                };
                match generator.as_mut().poll(cx) {
                    Poll::Ready(Ok(())) => {
                        self.generator = None;
                        return Poll::Ready(None);
                    }
                    Poll::Ready(Err(e)) => {
                        self.generator = None;
                        return Poll::Ready(Some(Err(e)));
                    }
                    Poll::Pending => {
                        let yielded = self.slot.lock().ignore_poison().take();
                        if let Some((_, value)) = yielded {
                            return Poll::Ready(Some(Ok(value)));
                        }
                        let Some(feed) = &self.feed else {
                            return Poll::Pending;
                        };
                        let mut feed = feed.lock().ignore_poison();
                        if !std::mem::take(&mut feed.wanted) {
                            return Poll::Pending;
                        }
                        feed.row = Some(
                            stmt.fetch_associative()
                                .map_err(|e| crate::exception::from_dbal(&e)),
                        );
                    }
                }
            }
        })
        .await;
        if !matches!(next, Some(Ok(_))) {
            stmt.free();
        }
        next
    }

    /// The next yielded value with its key; `None` at the end.
    pub async fn next_with_key(&mut self) -> Option<Result<(Key, Value), Thrown>> {
        std::future::poll_fn(|cx| {
            let Some(generator) = self.generator.as_mut() else {
                return Poll::Ready(None);
            };
            match generator.as_mut().poll(cx) {
                Poll::Ready(Ok(())) => {
                    self.generator = None;
                    Poll::Ready(None)
                }
                Poll::Ready(Err(e)) => {
                    self.generator = None;
                    Poll::Ready(Some(Err(e)))
                }
                Poll::Pending => {
                    let yielded = self.slot.lock().ignore_poison().take();
                    match yielded {
                        Some(yielded) => Poll::Ready(Some(Ok(yielded))),
                        None => Poll::Pending,
                    }
                }
            }
        })
        .await
    }

    /// The next yielded value; `None` at the end.
    #[allow(
        clippy::should_implement_trait,
        reason = "an async next(), as a generator's"
    )]
    pub async fn next(&mut self) -> Option<Result<Value, Thrown>> {
        self.next_with_key()
            .await
            .map(|yielded| yielded.map(|(_, value)| value))
    }

    /// `iterator_to_array($iterable, false)`.
    pub async fn into_vec(mut self) -> Result<Vec<Value>, Thrown> {
        let mut values = Vec::new();
        while let Some(value) = self.next().await {
            values.push(value?);
        }
        Ok(values)
    }

    /// The yielded values with their keys, to the end.
    pub async fn into_vec_with_keys(mut self) -> Result<Vec<(Key, Value)>, Thrown> {
        let mut values = Vec::new();
        while let Some(value) = self.next_with_key().await {
            values.push(value?);
        }
        Ok(values)
    }

    /// `iterator_to_array($iterable, true)`.
    pub async fn into_array(self) -> Result<PhpArray, Thrown> {
        let mut array = PhpArray::new();
        for (key, value) in self.into_vec_with_keys().await? {
            array.insert(key, value);
        }
        Ok(array)
    }
}

/// The hydrator of an iterable.
enum Hydrator {
    BuiltIn(i64),
    /// A hydrator of the application, with the mode of the built-in one that
    /// it extends.
    Extended(
        Box<dyn FnOnce() -> Result<ExtendedHydrator, Thrown> + Send>,
        Option<i64>,
    ),
}

/// The generator's body: the loop of `toIterable()` for a hydrator. `$row`
/// is each row, `$hydrated` its result, in a section of its own. The value
/// is the outcome of the loop.
macro_rules! iterate {
    ($em:ident, $rows:ident, $yielder:ident, | $row:ident | $hydrated:expr) => {{
        let mut outcome = Ok(());
        loop {
            let $row = match $rows.next().await {
                Ok(Some(row)) => row,
                Ok(None) => break,
                Err(e) => {
                    outcome = Err(e);
                    break;
                }
            };
            let section = $em.get_unit_of_work().hydration_section();
            let hydrated: Result<PhpArray, Thrown> = $hydrated;
            match section.leave(hydrated) {
                Ok(result) => $yielder.yield_row(result).await,
                Err(e) => {
                    outcome = Err(e);
                    break;
                }
            }
        }
        outcome
    }};
}

/// `toIterable()`.
#[allow(clippy::too_many_lines, reason = "toIterable() with each hydrator")]
async fn generate(
    em: Arc<dyn EntityManagerInterface>,
    hydrator: Hydrator,
    mut rows: Rows,
    rsm: ResultSetMapping,
    mut hints: Hints,
    extra: HydrationHints,
    slot: Slot,
) -> Result<(), Thrown> {
    use crate::query::context::{
        HYDRATE_ARRAY, HYDRATE_OBJECT, HYDRATE_SCALAR, HYDRATE_SIMPLEOBJECT,
    };

    let mut yielder = Yielder {
        slot,
        index_by: !rsm.index_by_map.is_empty(),
        auto_key: 0,
    };
    hints.internal_iteration = true;

    // $evm->addEventListener([Events::onClear], $this)
    let on_clear = Arc::new(OnClearListener::default());
    let listener: Arc<dyn EventListener> = on_clear.clone();
    em.get_event_manager()
        .add_event_listener(&[events::ON_CLEAR], listener.clone());
    let guard = CleanupGuard {
        em: em.clone(),
        listener,
    };
    let is_cleared = || on_clear.cleared.swap(false, Ordering::SeqCst);

    let (mut extended, built_in_mode) = match hydrator {
        Hydrator::BuiltIn(mode) => (None, Some(mode)),
        Hydrator::Extended(prepare, mode) => (Some(prepare()?), mode),
    };
    let force = hints.force_dbal_type_conversion;

    match (built_in_mode, &mut extended) {
        (Some(HYDRATE_OBJECT), extended) => {
            let mut hydrator = ObjectHydrator::new(
                &em,
                &rsm,
                &mut hints,
                extra.defer_eager_load,
                extra.collection,
                extended.as_mut(),
            );
            // prepare() runs before the generator's try: no cleanup.
            hydrator.prepare()?;
            let outcome = iterate!(em, rows, yielder, |row| {
                if is_cleared() {
                    hydrator.on_clear();
                }
                let mut result = PhpArray::new();
                let hydrated = hydrator.hydrate_row(&row, &mut result).await;
                hydrated.map(|()| {
                    hydrator.cleanup_after_row_iteration();
                    result
                })
            });
            // finally { $this->cleanup(); }
            drop(guard);
            let section = em.get_unit_of_work().hydration_section();
            let cleaned = hydrator.cleanup().await;
            section.leave(cleaned)?;
            outcome
        }
        (Some(HYDRATE_SIMPLEOBJECT), extended) => {
            let mut hydrator =
                SimpleObjectHydrator::prepare(&em, &rsm, &mut hints, None, extended.as_mut())?;
            let outcome = iterate!(em, rows, yielder, |row| {
                let entity = hydrator.hydrate_row(row).await;
                entity.map(|entity| PhpArray::list([Value::Object(entity)]))
            });
            drop(guard);
            let section = em.get_unit_of_work().hydration_section();
            let cleaned = hydrator.cleanup().await;
            section.leave(cleaned)?;
            outcome
        }
        (mode, extended) => {
            let outcome = match (mode, extended.as_mut()) {
                (Some(HYDRATE_ARRAY), extended) => {
                    let mut hydrator = ArrayHydrator::new(&em, &rsm, force, extended);
                    hydrator.prepare(true);
                    iterate!(em, rows, yielder, |row| {
                        hydrator.hydrate_row(&row).map(|()| hydrator.take_result())
                    })
                }
                (Some(HYDRATE_SCALAR), extended) => {
                    let mut hydrator = ScalarHydrator::new(&em, &rsm, force, extended);
                    iterate!(em, rows, yielder, |row| {
                        let mut result = PhpArray::new();
                        hydrator.hydrate_row(&row, &mut result).map(|()| result)
                    })
                }
                (None, Some(extended)) => iterate!(em, rows, yielder, |row| {
                    if is_cleared() {
                        extended.on_clear();
                    }
                    extended.hydrate_single_row(&row)
                }),
                _ => iterate!(em, rows, yielder, |_row| {
                    Err(Thrown::new(
                        HYDRATION_EXCEPTION,
                        "hydrateRow() not implemented by this hydrator.",
                        0,
                    ))
                }),
            };
            drop(guard);
            let section = em.get_unit_of_work().hydration_section();
            let cleaned = extended.as_mut().map_or(Ok(()), ExtendedHydrator::cleanup);
            section.leave(cleaned)?;
            outcome
        }
    }
}
