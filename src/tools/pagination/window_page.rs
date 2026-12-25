//! `Page` and `WindowPage`: the immutable result of a pagination.
//!
//! Upstream: doctrine/orm src/Tools/Pagination/Page.php src/Tools/Pagination/WindowPage.php

use std::fmt;
use std::sync::OnceLock;

use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};

use super::Window;
use crate::entity_manager_interface::BoxFuture;

/// Immutable result of a single pagination.
///
/// A page is the return value of PaginatorInterface::paginate(). It is
/// iterable and countable, and carries no temporal coupling: every accessor is
/// safe to call in any order, and paginating again never affects a page you
/// already hold.
///
/// Navigating to another page is deliberately left out of this interface: the
/// position types are strategy specific (WindowPage::getNextWindow()
/// returns a Window, CursorPage::getNextCursor() a Cursor).
#[allow(async_fn_in_trait, reason = "a cursor page runs on one task")]
pub trait Page {
    /// Returns the raw entities on this page.
    ///
    /// The keys are implementation specific: CursorPage returns a list,
    /// while WindowPage preserves the result keys (e.g. DQL `INDEX BY`).
    fn get_items(&self) -> PhpArray;

    /// Returns the number of items on this page.
    fn count(&self) -> usize;

    /// Returns the total number of matching root entities, ignoring the
    /// pagination position.
    async fn get_total_count(&self) -> Result<i64, Thrown>;

    /// Returns whether there is a previous page.
    fn has_previous_page(&self) -> bool;

    /// Returns whether there is a next page.
    async fn has_next_page(&self) -> Result<bool, Thrown>;

    /// Returns whether the result set spans more than one page.
    async fn has_to_paginate(&self) -> Result<bool, Thrown>;
}

/// `Closure(): int`: runs the COUNT query on demand.
type TotalCountProvider = Box<dyn Fn() -> BoxFuture<'static, Result<i64, Thrown>> + Send + Sync>;

/// `int|Closure(): int`: the total number of matching root entities, or a
/// closure running the COUNT query on demand.
pub enum TotalCount {
    Count(i64),
    Provider(TotalCountProvider),
}

impl TotalCount {
    /// A total count that is computed on demand.
    pub fn provider(
        provider: impl Fn() -> BoxFuture<'static, Result<i64, Thrown>> + Send + Sync + 'static,
    ) -> Self {
        Self::Provider(Box::new(provider))
    }
}

impl From<i64> for TotalCount {
    fn from(total_count: i64) -> Self {
        Self::Count(total_count)
    }
}

impl fmt::Debug for TotalCount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Count(total_count) => f.debug_tuple("Count").field(total_count).finish(),
            Self::Provider(_) => f.write_str("Provider(..)"),
        }
    }
}

/// Immutable result of a single offset pagination.
///
/// It is returned by OffsetPaginator::paginate() instead of the paginator
/// itself, so the result is not stateful and there is no temporal coupling
/// between method calls: every accessor is safe to call in any order.
///
/// On top of Page, a window page exposes what only offset pagination can
/// know: the total number of pages and the position of the last one.
///
/// The result keys are preserved, so a query using DQL `INDEX BY` keeps its
/// keys: get_items() and the iteration both carry them.
///
/// The methods that rely on the total count are `async`, because the first of
/// them runs the COUNT query.
#[derive(Debug)]
pub struct WindowPage {
    items: PhpArray,
    total_count: TotalCount,
    window: Window,
    /// Memoizes the total count when it is provided lazily.
    resolved_total_count: OnceLock<i64>,
}

impl WindowPage {
    pub const CLASS: &'static str = "Doctrine\\ORM\\Tools\\Pagination\\WindowPage";

    /// `new WindowPage($items, $totalCount, $window)`.
    pub fn new(items: PhpArray, total_count: impl Into<TotalCount>, window: Window) -> Self {
        Self {
            items,
            total_count: total_count.into(),
            window,
            resolved_total_count: OnceLock::new(),
        }
    }

    /// Returns the raw entities on this page, under the result's keys.
    pub fn get_items(&self) -> &PhpArray {
        &self.items
    }

    /// `getIterator()`: the items with their keys, in order.
    pub fn get_iterator(&self) -> impl Iterator<Item = (&Key, &Value)> {
        self.items.iter()
    }

    /// Returns the number of items on this page.
    pub fn count(&self) -> usize {
        self.items.len()
    }

    fn item_count(&self) -> i64 {
        i64::try_from(self.items.len()).unwrap_or(i64::MAX)
    }

    /// Returns the total number of matching root entities, ignoring the
    /// window.
    ///
    /// When the page was built with a lazy total count, as OffsetPaginator
    /// does, this runs the COUNT query on the first call and memoizes its
    /// result.
    pub async fn get_total_count(&self) -> Result<i64, Thrown> {
        let provider = match &self.total_count {
            TotalCount::Count(total_count) => return Ok(*total_count),
            TotalCount::Provider(provider) => provider,
        };
        if let Some(total_count) = self.resolved_total_count.get() {
            return Ok(*total_count);
        }
        let total_count = provider().await?;
        Ok(*self.resolved_total_count.get_or_init(|| total_count))
    }

    /// Returns the window that produced this page.
    pub fn get_window(&self) -> Window {
        self.window
    }

    /// Returns the 1-based number of this page.
    pub fn get_page_number(&self) -> i64 {
        self.window.get_page_number()
    }

    /// Returns the total number of pages, at least 1 even for an empty result
    /// set. Relies on get_total_count().
    pub async fn get_page_count(&self) -> Result<i64, Thrown> {
        let max_results = self.window.get_max_results();

        Ok(1.max((self.get_total_count().await? + max_results - 1) / max_results))
    }

    /// Returns whether there is a previous page.
    pub fn has_previous_page(&self) -> bool {
        self.window.get_first_result() > 0
    }

    /// Returns whether there is a next page. Relies on get_total_count().
    pub async fn has_next_page(&self) -> Result<bool, Thrown> {
        Ok(self.window.get_first_result() + self.item_count() < self.get_total_count().await?)
    }

    /// Returns whether the result set spans more than one page. Relies on
    /// get_total_count().
    pub async fn has_to_paginate(&self) -> Result<bool, Thrown> {
        Ok(self.get_total_count().await? > self.item_count())
    }

    /// Returns the window for the next page (a `LogicException` if there is
    /// no next page). Check has_next_page() first.
    pub async fn get_next_window(&self) -> Result<Window, Thrown> {
        if !self.has_next_page().await? {
            return Err(Thrown::new(
                "LogicException",
                "There is no next page. Call hasNextPage() before getNextWindow().",
                0,
            ));
        }

        self.window.next()
    }

    /// Returns the window for the previous page (a `LogicException` if there
    /// is no previous page). Check has_previous_page() first.
    pub fn get_previous_window(&self) -> Result<Window, Thrown> {
        if !self.has_previous_page() {
            return Err(Thrown::new(
                "LogicException",
                "There is no previous page. Call hasPreviousPage() before getPreviousWindow().",
                0,
            ));
        }

        self.window.previous()
    }

    /// Returns the window of the last page, keeping the same page size.
    ///
    /// Unlike get_next_window() and get_previous_window(), this never
    /// throws: an empty result set has a single, empty first page.
    pub async fn get_last_window(&self) -> Result<Window, Thrown> {
        Window::from_page_number_and_size(
            self.get_page_count().await?,
            self.window.get_max_results(),
        )
    }
}

impl Page for WindowPage {
    fn get_items(&self) -> PhpArray {
        self.items.clone()
    }

    fn count(&self) -> usize {
        Self::count(self)
    }

    async fn get_total_count(&self) -> Result<i64, Thrown> {
        Self::get_total_count(self).await
    }

    fn has_previous_page(&self) -> bool {
        Self::has_previous_page(self)
    }

    async fn has_next_page(&self) -> Result<bool, Thrown> {
        Self::has_next_page(self).await
    }

    async fn has_to_paginate(&self) -> Result<bool, Thrown> {
        Self::has_to_paginate(self).await
    }
}
