//! A hydrator that extends a built-in one with closures (the anonymous
//! and named hydrator classes of the tests), and
//! `VerifyDeprecations::expectDeprecationWithIdentifier()`.
//!
//! Upstream: none

#![allow(dead_code, reason = "each test uses a part of the helpers")]

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::deprecations;
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::internal::hydration::{
    self, AbstractHydrator, HydrationContext, HydrationHints, Iterable, RowData, RowMethod,
};
use php2rs_doctrine_orm::query::ResultSetMapping;
use php2rs_doctrine_orm::unit_of_work::Hints;
use php2rs_doctrine_orm::utility::to_text;

use crate::php_test::{list_of, rows_of};

/// The deprecation of the overrides of by-reference methods.
pub const LEGACY_OVERRIDE: &str = "https://github.com/doctrine/orm/pull/12728";

type OnResult = Box<dyn FnMut(&mut PhpArray) -> Result<(), Thrown> + Send>;

/// A class that extends the built-in hydrator of a mode.
pub struct HydratorDouble {
    mode: i64,
    overrides: &'static [RowMethod],
    gathered_row: Box<dyn FnMut(&mut RowData) + Send>,
    gathered_scalar_row: Box<dyn FnMut(&mut PhpArray) + Send>,
    hydrated_row: OnResult,
    cleanup: Box<dyn FnMut() -> Result<(), Thrown> + Send>,
}

impl HydratorDouble {
    pub fn new(mode: i64) -> Self {
        Self {
            mode,
            overrides: &[],
            gathered_row: Box::new(|_| ()),
            gathered_scalar_row: Box::new(|_| ()),
            hydrated_row: Box::new(|_| Ok(())),
            cleanup: Box::new(|| Ok(())),
        }
    }

    pub fn overriding(mut self, overrides: &'static [RowMethod]) -> Self {
        self.overrides = overrides;
        self
    }

    pub fn on_gathered_row(mut self, gathered: impl FnMut(&mut RowData) + Send + 'static) -> Self {
        self.gathered_row = Box::new(gathered);
        self
    }

    pub fn on_gathered_scalar_row(
        mut self,
        gathered: impl FnMut(&mut PhpArray) + Send + 'static,
    ) -> Self {
        self.gathered_scalar_row = Box::new(gathered);
        self
    }

    /// Runs after `parent::hydrateRow()` or `parent::hydrateRowData()`.
    pub fn on_hydrated_row(
        mut self,
        hydrated: impl FnMut(&mut PhpArray) -> Result<(), Thrown> + Send + 'static,
    ) -> Self {
        self.hydrated_row = Box::new(hydrated);
        self
    }

    /// Runs before `parent::cleanup()`.
    pub fn on_cleanup(
        mut self,
        cleanup: impl FnMut() -> Result<(), Thrown> + Send + 'static,
    ) -> Self {
        self.cleanup = Box::new(cleanup);
        self
    }
}

impl AbstractHydrator for HydratorDouble {
    fn class(&self) -> &'static str {
        "Doctrine\\Tests\\ORM\\Hydration\\HydratorDouble"
    }

    fn built_in_mode(&self) -> Option<i64> {
        Some(self.mode)
    }

    fn overrides(&self) -> &[RowMethod] {
        self.overrides
    }

    fn hydrate_all_data(
        &mut self,
        _context: &mut HydrationContext<'_, '_>,
    ) -> Result<Value, Thrown> {
        unreachable!("the built-in hydrator hydrates")
    }

    fn gathered_row(&mut self, _data: &PhpArray, row_data: &mut RowData) -> Result<(), Thrown> {
        (self.gathered_row)(row_data);
        Ok(())
    }

    fn gathered_scalar_row(
        &mut self,
        _data: &PhpArray,
        row_data: &mut PhpArray,
    ) -> Result<(), Thrown> {
        (self.gathered_scalar_row)(row_data);
        Ok(())
    }

    fn hydrated_row(
        &mut self,
        context: &mut HydrationContext<'_, '_>,
        _row: &PhpArray,
    ) -> Result<(), Thrown> {
        (self.hydrated_row)(&mut context.state.hydration_result)
    }

    fn hydrated_row_data(
        &mut self,
        _context: &mut HydrationContext<'_, '_>,
        _row: &PhpArray,
        result: &mut PhpArray,
    ) -> Result<(), Thrown> {
        (self.hydrated_row)(result)
    }

    fn cleanup(&mut self, _context: &mut HydrationContext<'_, '_>) -> Result<(), Thrown> {
        (self.cleanup)()
    }
}

/// `strtoupper($data[$name])`.
pub fn upper(data: &mut PhpArray, name: &str) {
    let text = data.get(&Key::from(name)).map_or_default(to_text);
    data.insert(name, Value::string(text.to_ascii_uppercase()));
}

/// `$hydrator->hydrateAll($stmt, $rsm)`.
pub async fn php_hydrate_all_with(
    hydrator: HydratorDouble,
    em: &Arc<dyn EntityManagerInterface>,
    result_set: &Value,
    rsm: &ResultSetMapping,
) -> Result<Value, Thrown> {
    hydration::hydrate_with(
        Box::new(hydrator),
        em,
        rows_of(result_set),
        rsm,
        PhpArray::new(),
        &mut Hints::default(),
        HydrationHints::default(),
    )
    .await
}

/// `iterator_to_array($hydrator->toIterable($stmt, $rsm), false)`.
pub async fn php_to_iterable_with(
    hydrator: HydratorDouble,
    em: &Arc<dyn EntityManagerInterface>,
    result_set: &Value,
    rsm: &ResultSetMapping,
) -> Result<Value, Thrown> {
    let mut iterable = Iterable::with_hydrator(
        Box::new(hydrator),
        em.clone(),
        rows_of(result_set),
        rsm.clone(),
        PhpArray::new(),
        Hints::default(),
        HydrationHints::default(),
    );
    let mut values = Vec::new();
    while let Some(value) = iterable.next().await {
        values.push(value?);
    }
    Ok(list_of(values))
}

/// `$this->expectDeprecationWithIdentifier($identifier)`.
pub async fn expect_deprecation<T>(identifier: &str, run: impl AsyncFnOnce() -> T) -> T {
    deprecations::enable_tracking_deprecations();
    let before = deprecations::count(identifier);
    let outcome = run().await;
    assert!(
        deprecations::count(identifier) > before,
        "Expected deprecation with identifier '{identifier}'"
    );
    outcome
}
