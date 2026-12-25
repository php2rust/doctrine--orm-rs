//! WindowPageTest.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61.
//! The `(object) ['id' => N]` items are `['id' => N]` arrays; a page's
//! iterator is its items in order.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Tools/Pagination/WindowPageTest.php

#![allow(clippy::unwrap_used, reason = "a panic is a test failure")]
#![allow(non_snake_case)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use php2rs_compatibility_tools::php_array;
use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_doctrine_orm::tools::pagination::{TotalCount, Window, WindowPage};

fn item(id: i64) -> Value {
    let mut item = PhpArray::new();
    item.insert("id", Value::Int(id));
    Value::Array(item)
}

fn window(first_result: i64, max_results: i64) -> Window {
    Window::new(first_result, max_results).unwrap()
}

#[test]
fn testGetItemsAndCount() {
    let items = [item(1), item(2)];
    let page = WindowPage::new(PhpArray::list(items.clone()), 10, window(0, 2));

    // assertSame on arrays: same length, and each element identical.
    let same = |actual: Vec<&Value>| {
        actual.len() == items.len() && items.iter().zip(actual).all(|(a, b)| a.identical(b))
    };
    assert!(same(page.get_items().values().collect()));
    assert_eq!(2, page.count());
    assert!(same(page.get_iterator().map(|(_, item)| item).collect()));
}

#[tokio::test]
async fn testGetTotalCount() {
    let page = WindowPage::new(php_array![], 42, window(0, 20));

    assert_eq!(42, page.get_total_count().await.unwrap());
}

#[tokio::test]
async fn testFirstPageHasNextButNoPreviousPage() {
    let page = WindowPage::new(php_array![item(1), item(2)], 10, window(0, 2));

    assert!(!page.has_previous_page());
    assert!(page.has_next_page().await.unwrap());
    assert!(page.has_to_paginate().await.unwrap());
}

#[tokio::test]
async fn testMiddlePageHasBothPages() {
    let page = WindowPage::new(php_array![item(3), item(4)], 10, window(2, 2));

    assert!(page.has_previous_page());
    assert!(page.has_next_page().await.unwrap());
}

#[tokio::test]
async fn testLastPageHasPreviousButNoNextPage() {
    let page = WindowPage::new(php_array![item(9), item(10)], 10, window(8, 2));

    assert!(page.has_previous_page());
    assert!(!page.has_next_page().await.unwrap());
}

#[tokio::test]
async fn testSinglePageHasNoNavigation() {
    let page = WindowPage::new(php_array![item(1)], 1, window(0, 20));

    assert!(!page.has_previous_page());
    assert!(!page.has_next_page().await.unwrap());
    assert!(!page.has_to_paginate().await.unwrap());
}

#[tokio::test]
async fn testGetNextWindow() {
    let page = WindowPage::new(php_array![item(1), item(2)], 10, window(0, 2));

    assert_eq!(2, page.get_next_window().await.unwrap().get_first_result());
}

#[test]
fn testGetPreviousWindow() {
    let page = WindowPage::new(php_array![item(3), item(4)], 10, window(2, 2));

    assert_eq!(0, page.get_previous_window().unwrap().get_first_result());
}

#[tokio::test]
async fn testGetNextWindowThrowsWhenNoNextPage() {
    let page = WindowPage::new(php_array![item(1)], 1, window(0, 20));

    assert_eq!(
        "LogicException",
        page.get_next_window().await.unwrap_err().class
    );
}

#[test]
fn testGetPreviousWindowThrowsWhenNoPreviousPage() {
    let page = WindowPage::new(php_array![item(1)], 10, window(0, 2));

    assert_eq!(
        "LogicException",
        page.get_previous_window().unwrap_err().class
    );
}

/// `assertSame($window, ...)`: the window is a value.
#[test]
fn testGetWindow() {
    let window = window(4, 2);
    let page = WindowPage::new(php_array![], 10, window);

    assert_eq!(window, page.get_window());
}

#[test]
fn testGetPageNumber() {
    let page = WindowPage::new(php_array![], 10, window(4, 2));

    assert_eq!(3, page.get_page_number());
}

#[tokio::test]
async fn testGetPageCount() {
    assert_eq!(
        5,
        WindowPage::new(php_array![], 10, window(0, 2))
            .get_page_count()
            .await
            .unwrap()
    );
    assert_eq!(
        4,
        WindowPage::new(php_array![], 10, window(0, 3))
            .get_page_count()
            .await
            .unwrap()
    );
    assert_eq!(
        1,
        WindowPage::new(php_array![], 10, window(0, 20))
            .get_page_count()
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn testGetPageCountIsAtLeastOneOnEmptyResultSet() {
    assert_eq!(
        1,
        WindowPage::new(php_array![], 0, window(0, 20))
            .get_page_count()
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn testGetLastWindow() {
    let last_window = WindowPage::new(php_array![], 10, window(0, 3))
        .get_last_window()
        .await
        .unwrap();

    assert_eq!(9, last_window.get_first_result());
    assert_eq!(3, last_window.get_max_results());
    assert_eq!(4, last_window.get_page_number());
}

#[tokio::test]
async fn testGetLastWindowOnEmptyResultSetPointsAtTheFirstPage() {
    let last_window = WindowPage::new(php_array![], 0, window(0, 20))
        .get_last_window()
        .await
        .unwrap();

    assert_eq!(0, last_window.get_first_result());
    assert_eq!(1, last_window.get_page_number());
}

#[tokio::test]
async fn testLazyTotalCountIsOnlyComputedOnDemandAndMemoized() {
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&calls);
    let page = WindowPage::new(
        PhpArray::new(),
        TotalCount::provider(move || {
            counted.fetch_add(1, Ordering::SeqCst);

            Box::pin(async { Ok(42) })
        }),
        window(0, 20),
    );

    assert_eq!(0, calls.load(Ordering::SeqCst));

    assert_eq!(42, page.get_total_count().await.unwrap());
    assert_eq!(42, page.get_total_count().await.unwrap());
    assert_eq!(3, page.get_page_count().await.unwrap());
    assert!(page.has_next_page().await.unwrap());
    assert!(page.has_to_paginate().await.unwrap());

    assert_eq!(1, calls.load(Ordering::SeqCst));
}
