//! `AbstractHydrator` as a base for hydrators of the application: the
//! custom hydration modes (`Configuration::addCustomHydrationMode()`) and
//! `EntityManager::newHydrator()` for them. A hydrator is an
//! [`AbstractHydrator`] implementation, registered under its class name
//! with [`register_hydrator_class`] (Rust has no classes to instantiate by
//! name). [`hydrate_all`] and [`to_iterable`] are upstream's final
//! methods: they register the hydrator as an `onClear` listener of the
//! entity manager's event manager while it hydrates, and remove it at the
//! cleanup.
//!
//! The listener calls the hydrator's `onClear()` when the hydrator next
//! resumes (in `toIterable()`, before the next row): the hydrator is
//! borrowed by its caller while it runs. The built-in hydrators are not
//! [`AbstractHydrator`] implementations: the queries hydrate with
//! `hydration::hydrate()`.
//!
//! Doctrine source copyright (c) Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/orm src/Internal/Hydration/AbstractHydrator.php

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, RwLock};

use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};
use php2rs_doctrine_dbal::Result as DbalResult;
use php2rs_doctrine_event_manager::{EventArgs, EventListener, ListenerError};

use super::abstract_hydrator::{RowData, RowIds, hydration_exception};
use crate::entity_manager_interface::EntityManagerInterface;
use crate::events;
use crate::poison::IgnorePoison;
use crate::query::ResultSetMapping;
use crate::query::context::HINT_INTERNAL_ITERATION;

/// The state of `AbstractHydrator` that a hydrator fills row by row. The
/// cleanup at the end of a hydration resets it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RowState {
    /// `$hydrationResult`: the result that `hydrateRow()` fills.
    pub hydration_result: PhpArray,
    /// `$rowIdTemplate`: the initial identifier hashes per DQL alias.
    pub row_id_template: HashMap<String, String>,
    /// `$gatheredRowId` and `$gatheredNonemptyComponents`.
    pub gathered: RowIds,
}

/// What a hydrator works on while it hydrates: `$this->em`,
/// `$this->statement()`, `$this->resultSetMapping()`, `$this->hints` and
/// the state of the rows.
pub struct HydrationContext<'s, 'c> {
    pub em: Arc<dyn EntityManagerInterface>,
    stmt: &'s mut DbalResult<'c>,
    rsm: &'s ResultSetMapping,
    pub hints: PhpArray,
    pub state: RowState,
}

impl<'s, 'c> HydrationContext<'s, 'c> {
    /// The arguments of `hydrateAll()` and `toIterable()`.
    pub fn new(
        em: &Arc<dyn EntityManagerInterface>,
        stmt: &'s mut DbalResult<'c>,
        result_set_mapping: &'s ResultSetMapping,
        hints: PhpArray,
    ) -> Self {
        Self {
            em: em.clone(),
            stmt,
            rsm: result_set_mapping,
            hints,
            state: RowState::default(),
        }
    }

    /// `takeResult()`: the hydrated `$hydrationResult`, which is reset.
    pub fn take_result(&mut self) -> PhpArray {
        std::mem::take(&mut self.state.hydration_result)
    }

    fn fetch_associative(&mut self) -> Result<Option<PhpArray>, Thrown> {
        self.stmt
            .fetch_associative()
            .map_err(|e| crate::exception::from_dbal(&e))
    }

    /// `statement()`.
    pub fn statement(&mut self) -> &mut DbalResult<'c> {
        self.stmt
    }

    /// `resultSetMapping()`.
    pub fn result_set_mapping(&self) -> &ResultSetMapping {
        self.rsm
    }
}

/// A row method that a hydrator overrides, for
/// [`AbstractHydrator::overrides`]: PHP finds them by reflection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowMethod {
    /// `gatherRow()` of a built-in hydrator
    /// ([`AbstractHydrator::gathered_row`]).
    GatherRow,
    /// The deprecated `hydrateRowData()`
    /// ([`AbstractHydrator::hydrate_row_data`], or
    /// [`AbstractHydrator::hydrated_row_data`] of a built-in hydrator).
    HydrateRowData,
    /// The deprecated `gatherRowData()` of a built-in hydrator
    /// ([`AbstractHydrator::gathered_row`]).
    GatherRowData,
    /// The deprecated `gatherScalarRowData()`
    /// ([`AbstractHydrator::gathered_scalar_row`] of a built-in hydrator).
    GatherScalarRowData,
}

/// `detectLegacyOverrides()`: reports the deprecated row methods that the
/// hydrator overrides.
fn detect_legacy_overrides(hydrator: &dyn AbstractHydrator) {
    let overrides = hydrator.overrides();
    for (method, name, replacement) in [
        (RowMethod::HydrateRowData, "hydrateRowData", "hydrateRow"),
        (RowMethod::GatherRowData, "gatherRowData", "gatherRow"),
        (
            RowMethod::GatherScalarRowData,
            "gatherScalarRowData",
            "gatherScalarRow",
        ),
    ] {
        if overrides.contains(&method) {
            crate::deprecations::trigger("https://github.com/doctrine/orm/pull/12728", || {
                format!(
                    "Overriding Doctrine\\ORM\\Internal\\Hydration\\AbstractHydrator::{name}() in {} is deprecated, override {replacement}() instead.",
                    hydrator.class()
                )
            });
        }
    }
}

/// `Doctrine\ORM\Internal\Hydration\AbstractHydrator`'s overridable part.
pub trait AbstractHydrator: Send {
    /// `$hydrator::class`.
    fn class(&self) -> &str;

    /// Executes one-time preparation tasks, once each time hydration is
    /// started through [`hydrate_all`] or [`to_iterable`].
    fn prepare(&mut self, _context: &mut HydrationContext<'_, '_>) -> Result<(), Thrown> {
        Ok(())
    }

    /// Hydrates all rows from the current statement instance at once.
    fn hydrate_all_data(&mut self, context: &mut HydrationContext<'_, '_>)
    -> Result<Value, Thrown>;

    /// The row methods that this hydrator overrides, besides
    /// [`Self::hydrate_row`] and [`Self::hydrated_row`].
    fn overrides(&self) -> &[RowMethod] {
        &[]
    }

    /// `hydrateRow($row)`: hydrates a single row from the current statement
    /// instance into `context.state.hydration_result`.
    fn hydrate_row(
        &mut self,
        _context: &mut HydrationContext<'_, '_>,
        _row: &PhpArray,
    ) -> Result<(), Thrown> {
        Err(hydration_exception(
            "hydrateRow() not implemented by this hydrator.".to_owned(),
        ))
    }

    /// `hydrateRowData($row, &$result)`: hydrates a single row from the
    /// current statement instance.
    ///
    /// Deprecated in PHP: implement [`Self::hydrate_row`] instead. A
    /// hydrator that implements this one names it in [`Self::overrides`].
    fn hydrate_row_data(
        &mut self,
        context: &mut HydrationContext<'_, '_>,
        row: &PhpArray,
        result: &mut PhpArray,
    ) -> Result<(), Thrown> {
        context.state.hydration_result = std::mem::take(result);
        let hydrated = self.hydrate_row(context, row);
        *result = context.take_result();
        hydrated
    }

    /// `hydrateAllRows()`: hydrates all remaining rows of the current
    /// statement instance into `context.state.hydration_result`.
    fn hydrate_all_rows(&mut self, context: &mut HydrationContext<'_, '_>) -> Result<(), Thrown> {
        if !self.overrides().contains(&RowMethod::HydrateRowData) {
            while let Some(row) = context.fetch_associative()? {
                self.hydrate_row(context, &row)?;
            }
            return Ok(());
        }

        let mut result = context.take_result();
        while let Some(row) = context.fetch_associative()? {
            self.hydrate_row_data(context, &row, &mut result)?;
        }
        context.state.hydration_result = result;
        Ok(())
    }

    /// What `gatherRow()` (or the deprecated `gatherRowData()`) of a class
    /// that extends a built-in hydrator does with the result of
    /// `parent::gatherRow($data)`. [`Self::overrides`] names it.
    fn gathered_row(&mut self, _data: &PhpArray, _row_data: &mut RowData) -> Result<(), Thrown> {
        Ok(())
    }

    /// What `gatherScalarRow()` (or the deprecated `gatherScalarRowData()`)
    /// of a class that extends a built-in hydrator does with the result of
    /// `parent::gatherScalarRow($data)`.
    fn gathered_scalar_row(
        &mut self,
        _data: &PhpArray,
        _row_data: &mut PhpArray,
    ) -> Result<(), Thrown> {
        Ok(())
    }

    /// What `hydrateRow()` of a class that extends a built-in hydrator does
    /// after `parent::hydrateRow($row)`.
    fn hydrated_row(
        &mut self,
        _context: &mut HydrationContext<'_, '_>,
        _row: &PhpArray,
    ) -> Result<(), Thrown> {
        Ok(())
    }

    /// What the deprecated `hydrateRowData()` of a class that extends a
    /// built-in hydrator does after `parent::hydrateRowData($row,
    /// $result)`. [`Self::overrides`] names it.
    fn hydrated_row_data(
        &mut self,
        _context: &mut HydrationContext<'_, '_>,
        _row: &PhpArray,
        _result: &mut PhpArray,
    ) -> Result<(), Thrown> {
        Ok(())
    }

    /// Executes one-time cleanup tasks at the end of a hydration that was
    /// initiated through [`hydrate_all`] or [`to_iterable`], before the
    /// cleanup of the class it extends.
    fn cleanup(&mut self, _context: &mut HydrationContext<'_, '_>) -> Result<(), Thrown> {
        Ok(())
    }

    /// Executes one-time cleanup tasks at the end of a row iteration.
    fn cleanup_after_row_iteration(&mut self) {}

    /// When executed in a `hydrate()` loop we have to clear internal state to
    /// decrease memory consumption.
    fn on_clear(&mut self) {}

    /// The hydration mode of a built-in hydrator ([`BuiltInHydrator`]), or
    /// of a class that extends one: a query hydrates its rows with
    /// `hydration::hydrate()` then, between [`Self::prepare`] and
    /// [`Self::cleanup`].
    fn built_in_mode(&self) -> Option<i64> {
        None
    }
}

/// The hydrator of a built-in hydration mode (`ObjectHydrator`, ...).
///
/// `EntityManager::newHydrator()` gives it. A query that gets it hydrates
/// with `hydration::hydrate()` and its hints. `hydrateAll()` called on it
/// directly reads all rows of the statement and hydrates them without
/// hints.
pub struct BuiltInHydrator {
    mode: i64,
}

impl BuiltInHydrator {
    /// The hydrator of `mode`, when it is a built-in mode.
    pub fn new(mode: i64) -> Option<Self> {
        Self::class_of(mode).map(|_| Self { mode })
    }

    fn class_of(mode: i64) -> Option<&'static str> {
        use crate::query::context::{
            HYDRATE_ARRAY, HYDRATE_OBJECT, HYDRATE_SCALAR, HYDRATE_SCALAR_COLUMN,
            HYDRATE_SIMPLEOBJECT, HYDRATE_SINGLE_SCALAR,
        };
        Some(match mode {
            HYDRATE_OBJECT => "Doctrine\\ORM\\Internal\\Hydration\\ObjectHydrator",
            HYDRATE_ARRAY => "Doctrine\\ORM\\Internal\\Hydration\\ArrayHydrator",
            HYDRATE_SCALAR => "Doctrine\\ORM\\Internal\\Hydration\\ScalarHydrator",
            HYDRATE_SINGLE_SCALAR => "Doctrine\\ORM\\Internal\\Hydration\\SingleScalarHydrator",
            HYDRATE_SIMPLEOBJECT => "Doctrine\\ORM\\Internal\\Hydration\\SimpleObjectHydrator",
            HYDRATE_SCALAR_COLUMN => "Doctrine\\ORM\\Internal\\Hydration\\ScalarColumnHydrator",
            _ => return None,
        })
    }
}

impl AbstractHydrator for BuiltInHydrator {
    fn class(&self) -> &str {
        Self::class_of(self.mode).unwrap_or_default()
    }

    fn built_in_mode(&self) -> Option<i64> {
        Some(self.mode)
    }

    fn hydrate_all_data(
        &mut self,
        context: &mut HydrationContext<'_, '_>,
    ) -> Result<Value, Thrown> {
        let rows = context
            .statement()
            .fetch_all_associative()
            .map_err(|e| crate::exception::from_dbal(&e))?;
        let em = context.em.clone();
        let rsm = context.result_set_mapping().clone();
        crate::run_now::run_now(super::hydrate(
            &em,
            self.mode,
            rows,
            &rsm,
            &mut crate::unit_of_work::Hints::default(),
            super::HydrationHints::default(),
        ))
    }
}

/// A statement over rows already fetched: what a hydrator of the
/// application reads when a query hydrates through it.
struct FetchedRows {
    rows: VecDeque<PhpArray>,
    column_count: usize,
}

impl php2rs_doctrine_dbal::driver::Result for FetchedRows {
    fn fetch_numeric(&mut self) -> Result<Option<PhpArray>, php2rs_doctrine_dbal::Exception> {
        Ok(self
            .rows
            .pop_front()
            .map(|row| PhpArray::list(row.values().cloned())))
    }

    fn fetch_associative(&mut self) -> Result<Option<PhpArray>, php2rs_doctrine_dbal::Exception> {
        Ok(self.rows.pop_front())
    }

    fn row_count(&self) -> Result<i64, php2rs_doctrine_dbal::Exception> {
        Ok(i64::try_from(self.rows.len()).unwrap_or(i64::MAX))
    }

    fn column_count(&self) -> Result<usize, php2rs_doctrine_dbal::Exception> {
        Ok(self.column_count)
    }

    fn free(&mut self) {
        self.rows.clear();
    }

    fn class(&self) -> &'static str {
        "Doctrine\\DBAL\\Driver\\Result"
    }
}

/// `$hydrator->hydrateAll($stmt, $rsm, $hints)` over rows a query fetched:
/// the statement gives them again.
pub(crate) fn hydrate_fetched(
    hydrator: &mut dyn AbstractHydrator,
    em: &Arc<dyn EntityManagerInterface>,
    rows: Vec<PhpArray>,
    result_set_mapping: &ResultSetMapping,
    hints: PhpArray,
) -> Result<Value, Thrown> {
    let column_count = rows.first().map_or(0, PhpArray::len);
    let connection = em.get_connection().clone();
    let mut stmt = DbalResult::new(
        Box::new(FetchedRows {
            rows: rows.into(),
            column_count,
        }),
        &connection,
    );
    hydrate_all(hydrator, em, &mut stmt, result_set_mapping, hints)
}

/// A hydrator of the application for a query that hydrates its rows with
/// `hydration::hydrate()` or an iterable: a class that extends a built-in
/// hydrator, or for an iterable any class. Its methods get a statement
/// that has no rows, because the query already read them. Its `cleanup()`
/// runs also when this is dropped before the end.
pub(crate) struct ExtendedHydrator {
    hydrator: Box<dyn AbstractHydrator>,
    em: Arc<dyn EntityManagerInterface>,
    rsm: ResultSetMapping,
    hints: PhpArray,
    state: RowState,
    is_prepared: bool,
}

impl ExtendedHydrator {
    pub(crate) fn prepare(
        hydrator: Box<dyn AbstractHydrator>,
        em: Arc<dyn EntityManagerInterface>,
        rsm: ResultSetMapping,
        hints: PhpArray,
    ) -> Result<Self, Thrown> {
        detect_legacy_overrides(&*hydrator);
        let mut extended = Self {
            hydrator,
            em,
            rsm,
            hints,
            state: RowState::default(),
            is_prepared: false,
        };
        extended.run(|hydrator, context| hydrator.prepare(context))?;
        extended.is_prepared = true;
        Ok(extended)
    }

    fn run<T>(
        &mut self,
        step: impl FnOnce(&mut dyn AbstractHydrator, &mut HydrationContext<'_, '_>) -> T,
    ) -> T {
        let connection = self.em.get_connection().clone();
        let rows = FetchedRows {
            rows: VecDeque::new(),
            column_count: 0,
        };
        let mut stmt = DbalResult::new(Box::new(rows), &connection);
        let mut context = HydrationContext {
            em: self.em.clone(),
            stmt: &mut stmt,
            rsm: &self.rsm,
            hints: std::mem::take(&mut self.hints),
            state: std::mem::take(&mut self.state),
        };
        let outcome = step(&mut *self.hydrator, &mut context);
        self.hints = context.hints;
        self.state = context.state;
        outcome
    }

    pub(crate) fn overrides(&self, method: RowMethod) -> bool {
        self.hydrator.overrides().contains(&method)
    }

    /// Whether the data of the entities is gathered before
    /// [`Self::gathered_row`] (`$customGatherRow`).
    pub(crate) fn has_custom_gather_row(&self) -> bool {
        self.overrides(RowMethod::GatherRow) || self.overrides(RowMethod::GatherRowData)
    }

    pub(crate) fn gathered_row(
        &mut self,
        row: &PhpArray,
        row_data: &mut RowData,
    ) -> Result<(), Thrown> {
        if self.has_custom_gather_row() {
            self.hydrator.gathered_row(row, row_data)?;
        }
        Ok(())
    }

    pub(crate) fn gathered_scalar_row(
        &mut self,
        row: &PhpArray,
        row_data: &mut PhpArray,
    ) -> Result<(), Thrown> {
        self.hydrator.gathered_scalar_row(row, row_data)
    }

    /// The end of `hydrateRow()`, or of the deprecated `hydrateRowData()`.
    pub(crate) fn hydrated_row(
        &mut self,
        row: &PhpArray,
        result: &mut PhpArray,
    ) -> Result<(), Thrown> {
        if self.overrides(RowMethod::HydrateRowData) {
            self.run(|hydrator, context| hydrator.hydrated_row_data(context, row, result))
        } else {
            self.run(|hydrator, context| hydrator.hydrated_row(context, row))
        }
    }

    /// The row's result of a class that does not extend a built-in hydrator,
    /// in `toIterable()`.
    pub(crate) fn hydrate_single_row(&mut self, row: &PhpArray) -> Result<PhpArray, Thrown> {
        self.run(|hydrator, context| hydrate_single_row(hydrator, context, row))
    }

    pub(crate) fn on_clear(&mut self) {
        self.hydrator.on_clear();
    }

    /// `cleanup()`, once.
    pub(crate) fn cleanup(&mut self) -> Result<(), Thrown> {
        if !std::mem::take(&mut self.is_prepared) {
            return Ok(());
        }
        let cleaned = self.run(|hydrator, context| hydrator.cleanup(context));
        self.state = RowState::default();
        cleaned
    }
}

impl Drop for ExtendedHydrator {
    fn drop(&mut self) {
        // A drop cannot report an error.
        let _ = self.cleanup();
    }
}

/// `new $class($em)` for a hydrator class.
pub type HydratorConstructor =
    Arc<dyn Fn(&Arc<dyn EntityManagerInterface>) -> Box<dyn AbstractHydrator> + Send + Sync>;

fn hydrator_classes() -> &'static RwLock<HashMap<String, HydratorConstructor>> {
    static CLASSES: OnceLock<RwLock<HashMap<String, HydratorConstructor>>> = OnceLock::new();
    CLASSES.get_or_init(Default::default)
}

/// Registers the constructor of a hydrator class, for the custom
/// hydration modes that name it.
pub fn register_hydrator_class(class_name: &str, constructor: HydratorConstructor) {
    hydrator_classes()
        .write()
        .ignore_poison()
        .insert(class_name.to_owned(), constructor);
}

/// `new $class($em)`: PHP's `Error` for a class that is not registered.
pub(crate) fn new_hydrator_of_class(
    class_name: &str,
    em: &Arc<dyn EntityManagerInterface>,
) -> Result<Box<dyn AbstractHydrator>, Thrown> {
    let constructor = hydrator_classes()
        .read()
        .ignore_poison()
        .get(class_name)
        .cloned();
    match constructor {
        Some(constructor) => Ok(constructor(em)),
        None => Err(Thrown::new(
            "Error",
            format!("Class \"{class_name}\" not found"),
            0,
        )),
    }
}

/// The hydrator as the `onClear` listener: it notes the event for the
/// hydrator.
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

fn add_listener(em: &dyn EntityManagerInterface) -> Arc<OnClearListener> {
    let listener = Arc::new(OnClearListener::default());
    let as_listener: Arc<dyn EventListener> = listener.clone();
    em.get_event_manager()
        .add_event_listener(&[events::ON_CLEAR], as_listener);
    listener
}

/// `cleanup()`: frees the statement, resets the state and removes the
/// listener.
fn cleanup(
    hydrator: &mut dyn AbstractHydrator,
    context: &mut HydrationContext<'_, '_>,
    listener: &Arc<OnClearListener>,
) -> Result<(), Thrown> {
    let cleaned = hydrator.cleanup(context);
    context.stmt.free();
    context.state = RowState::default();
    let as_listener: Arc<dyn EventListener> = listener.clone();
    context
        .em
        .get_event_manager()
        .remove_event_listener(&[events::ON_CLEAR], &as_listener);
    cleaned
}

/// `$hydrator->hydrateAll($stmt, $resultSetMapping, $hints)`: hydrates
/// all rows returned by the passed statement instance at once.
pub fn hydrate_all(
    hydrator: &mut dyn AbstractHydrator,
    em: &Arc<dyn EntityManagerInterface>,
    stmt: &mut DbalResult<'_>,
    result_set_mapping: &ResultSetMapping,
    hints: PhpArray,
) -> Result<Value, Thrown> {
    let mut context = HydrationContext::new(em, stmt, result_set_mapping, hints);
    hydrate_all_in(hydrator, &mut context)
}

/// [`hydrate_all`] in a context of the caller.
pub fn hydrate_all_in(
    hydrator: &mut dyn AbstractHydrator,
    context: &mut HydrationContext<'_, '_>,
) -> Result<Value, Thrown> {
    detect_legacy_overrides(hydrator);
    let em = context.em.clone();
    let listener = add_listener(em.as_ref());
    hydrator.prepare(context)?;

    let section = em.get_unit_of_work().hydration_section();
    let result = hydrator.hydrate_all_data(context);
    let cleaned = cleanup(hydrator, context, &listener);

    section.leave(cleaned.and(result))
}

/// One row of `toIterable()`: its `$result`.
fn hydrate_single_row(
    hydrator: &mut dyn AbstractHydrator,
    context: &mut HydrationContext<'_, '_>,
    row: &PhpArray,
) -> Result<PhpArray, Thrown> {
    let em = context.em.clone();
    let section = em.get_unit_of_work().hydration_section();
    let hydrated = if hydrator.overrides().contains(&RowMethod::HydrateRowData) {
        let mut result = PhpArray::new();
        hydrator
            .hydrate_row_data(context, row, &mut result)
            .map(|()| result)
    } else {
        hydrator
            .hydrate_row(context, row)
            .map(|()| context.take_result())
    };
    if hydrated.is_ok() {
        hydrator.cleanup_after_row_iteration();
    }
    section.leave(hydrated)
}

/// `$hydrator->toIterable($stmt, $resultSetMapping, $hints)`: initiates a
/// row-by-row hydration.
///
/// As with PHP's generator, nothing runs before the first `next()`, and a drop
/// before the end cleans up as the generator's `finally` does.
pub fn to_iterable<'h, 's, 'c>(
    hydrator: &'h mut dyn AbstractHydrator,
    em: &Arc<dyn EntityManagerInterface>,
    stmt: &'s mut DbalResult<'c>,
    result_set_mapping: &'s ResultSetMapping,
    hints: PhpArray,
) -> ToIterable<'h, 's, 'c> {
    ToIterable {
        hydrator,
        context: HydrationContext::new(em, stmt, result_set_mapping, hints),
        listener: None,
        finished: false,
        pending: VecDeque::new(),
    }
}

/// The generator of [`to_iterable`].
pub struct ToIterable<'h, 's, 'c> {
    hydrator: &'h mut dyn AbstractHydrator,
    context: HydrationContext<'s, 'c>,
    /// Set once the generator started.
    listener: Option<Arc<OnClearListener>>,
    finished: bool,
    /// `yield from $result`'s remaining values.
    pending: VecDeque<Value>,
}

impl ToIterable<'_, '_, '_> {
    /// The state of the hydrator between two values.
    pub fn state(&self) -> &RowState {
        &self.context.state
    }

    fn finish(&mut self) -> Result<(), Thrown> {
        if std::mem::replace(&mut self.finished, true) {
            return Ok(());
        }
        let Some(listener) = &self.listener else {
            return Ok(());
        };
        let em = self.context.em.clone();
        let section = em.get_unit_of_work().hydration_section();
        section.leave(cleanup(self.hydrator, &mut self.context, listener))
    }

    fn step(&mut self) -> Result<Option<Value>, Thrown> {
        if self.listener.is_none() {
            detect_legacy_overrides(self.hydrator);
            self.context
                .hints
                .insert(HINT_INTERNAL_ITERATION, Value::Bool(true));
            self.listener = Some(add_listener(&*self.context.em));
            // prepare() runs before the generator's try: no cleanup
            if let Err(e) = self.hydrator.prepare(&mut self.context) {
                self.finished = true;
                return Err(e);
            }
        }
        if let Some(listener) = &self.listener
            && listener.cleared.swap(false, Ordering::SeqCst)
        {
            self.hydrator.on_clear();
        }
        loop {
            if let Some(value) = self.pending.pop_front() {
                return Ok(Some(value));
            }
            let Some(row) = self.context.fetch_associative()? else {
                return Ok(None);
            };

            let result = hydrate_single_row(self.hydrator, &mut self.context, &row)?;

            if result.len() == 1 {
                if self.context.rsm.index_by_map.is_empty() {
                    // yield end($result)
                    return Ok(result.iter().last().map(|(_, value)| value.clone()));
                }
                // yield from $result
                self.pending
                    .extend(result.iter().map(|(_, value)| value.clone()));
            } else if matches!(result.iter().next(), Some((_, Value::Object(_)))) {
                return Ok(Some(Value::Array(result)));
            } else {
                // array_merge(...$result)
                let mut merged = PhpArray::new();
                for (_, part) in result.iter() {
                    if let Value::Array(part) = part {
                        for (key, value) in part.iter() {
                            match key {
                                Key::Int(_) => {
                                    merged.push(value.clone()).map_err(|_| {
                                        Thrown::new("Error", "Cannot add element to the array", 0)
                                    })?;
                                }
                                Key::Str(_) => {
                                    merged.insert(key.clone(), value.clone());
                                }
                            }
                        }
                    }
                }
                return Ok(Some(Value::Array(merged)));
            }
        }
    }
}

impl Iterator for ToIterable<'_, '_, '_> {
    type Item = Result<Value, Thrown>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.finished {
            return None;
        }
        match self.step() {
            Ok(Some(value)) => Some(Ok(value)),
            Ok(None) => self.finish().err().map(Err),
            Err(e) => Some(Err(self.finish().err().unwrap_or(e))),
        }
    }
}

impl Drop for ToIterable<'_, '_, '_> {
    fn drop(&mut self) {
        // A drop cannot report an error.
        let _ = self.finish();
    }
}
