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

use super::abstract_hydrator::{Columns, HYDRATION_EXCEPTION};
use super::array_hydrator::ArrayHydrator;
use super::custom_hydrator::ExtendedHydrator;
use super::object_hydrator::ObjectHydrator;
use super::{HydrationHints, hydrate_all};
use crate::entity_manager_interface::EntityManagerInterface;
use crate::events;
use crate::poison::IgnorePoison;
use crate::query::ResultSetMapping;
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

/// `cleanup()`'s part that does not wait: the listener is removed (and,
/// for the object hydrators, `hydrationComplete()` runs) also when the
/// generator is dropped before its end.
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent flags that mirror PHP's properties"
)]
struct CleanupGuard {
    em: Arc<dyn EntityManagerInterface>,
    listener: Arc<dyn EventListener>,
    hydration_complete: bool,
    done: bool,
}

impl CleanupGuard {
    fn remove_listener(&self) {
        self.em
            .get_event_manager()
            .remove_event_listener(&[events::ON_CLEAR], &self.listener);
    }
}

impl Drop for CleanupGuard {
    fn drop(&mut self) {
        if self.done {
            return;
        }
        self.remove_listener();
        if self.hydration_complete {
            // A drop cannot report what a postLoad listener throws.
            let _ = self.em.get_unit_of_work().hydration_complete();
        }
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
        let generator = generate(em, hydration_mode, rows, rsm, hints, extra, slot.clone());
        Self {
            slot,
            generator: Some(Box::pin(generator)),
            feed: None,
        }
    }

    /// The iterable of a hydrator that extends the one of
    /// `hydration_mode`. `prepare` runs before the first row.
    pub(crate) fn extended(
        prepare: impl FnOnce() -> Result<ExtendedHydrator, Thrown> + Send + 'static,
        em: Arc<dyn EntityManagerInterface>,
        hydration_mode: i64,
        rows: Vec<PhpArray>,
        rsm: ResultSetMapping,
        hints: Hints,
        extra: HydrationHints,
    ) -> Self {
        let mut iterable = Self::new(em, hydration_mode, rows, rsm, hints, extra);
        iterable.generator = iterable.generator.map(|generator| -> Generator {
            Box::pin(async move {
                let _extended = prepare()?;
                generator.await
            })
        });
        iterable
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
        let generator = generate(em, hydration_mode, rows, rsm, hints, extra, slot.clone());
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

/// The generator's body.
#[allow(
    clippy::too_many_lines,
    reason = "toIterable() with each hydrator's hydrateRowData()"
)]
async fn generate(
    em: Arc<dyn EntityManagerInterface>,
    hydration_mode: i64,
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

    // $evm->addEventListener([Events::onClear], $this)
    let on_clear = Arc::new(OnClearListener::default());
    let listener: Arc<dyn EventListener> = on_clear.clone();
    em.get_event_manager()
        .add_event_listener(&[events::ON_CLEAR], listener.clone());
    let mut guard = CleanupGuard {
        em: em.clone(),
        listener,
        hydration_complete: matches!(hydration_mode, HYDRATE_OBJECT | HYDRATE_SIMPLEOBJECT),
        done: false,
    };

    match hydration_mode {
        HYDRATE_OBJECT => {
            let mut hydrator = ObjectHydrator::new(
                &em,
                &rsm,
                &mut hints,
                extra.defer_eager_load,
                extra.collection,
            );
            if let Err(e) = hydrator.prepare() {
                // prepare() runs before the generator's try: no cleanup.
                guard.done = true;
                return Err(e);
            }
            let mut outcome = Ok(());
            loop {
                let row = match rows.next().await {
                    Ok(Some(row)) => row,
                    Ok(None) => break,
                    Err(e) => {
                        outcome = Err(e);
                        break;
                    }
                };
                if on_clear.cleared.swap(false, Ordering::SeqCst) {
                    hydrator.on_clear();
                }
                let mut result = PhpArray::new();
                if let Err(e) = hydrator.hydrate_row_data(&row, &mut result).await {
                    outcome = Err(e);
                    break;
                }
                hydrator.cleanup_after_row_iteration();
                yielder.yield_row(result).await;
            }
            // finally { $this->cleanup(); }
            guard.remove_listener();
            guard.done = true;
            let cleanup = hydrator.cleanup().await;
            outcome?;
            cleanup?;
        }
        HYDRATE_ARRAY => {
            let mut hydrator = ArrayHydrator::new(&em, &rsm, hints.force_dbal_type_conversion);
            hydrator.prepare();
            while let Some(row) = rows.next().await? {
                let mut result = PhpArray::new();
                hydrator.hydrate_row_data(&row, &mut result)?;
                yielder.yield_row(result).await;
            }
        }
        HYDRATE_SCALAR => {
            let mut columns = Columns::new(&em, &rsm, hints.force_dbal_type_conversion);
            while let Some(row) = rows.next().await? {
                let mut result = PhpArray::new();
                let _ = result.push(Value::Array(columns.gather_scalar_row_data(&row)?));
                yielder.yield_row(result).await;
            }
        }
        HYDRATE_SIMPLEOBJECT => {
            while let Some(row) = rows.next().await? {
                let entities = hydrate_all(&em, vec![row], &rsm, &mut hints, None).await?;
                let mut result = PhpArray::new();
                for entity in entities {
                    let _ = result.push(Value::Object(entity));
                }
                yielder.yield_row(result).await;
            }
        }
        _ => {
            return Err(Thrown::new(
                HYDRATION_EXCEPTION,
                "hydrateRowData() not implemented by this hydrator.",
                0,
            ));
        }
    }
    drop(guard);
    Ok(())
}
