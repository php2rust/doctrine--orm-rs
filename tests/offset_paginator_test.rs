//! OffsetPaginatorTest.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61.
//! The connection mock records `executeQuery()`'s parameters, and the
//! entity manager's `newHydrator()` gives the hydrator stub
//! (`tests/common/hydrator_mock.rs`).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Tools/Pagination/OffsetPaginatorTest.php

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]
#![allow(non_snake_case)]

use hydrator_mock::{Mocks, assert_received, list, params};
use php2rs_compatibility_tools::value::{Thrown, Value};
use php2rs_doctrine_orm::query::Query;
use php2rs_doctrine_orm::tools::pagination::{OffsetPaginator, Window, WindowPage};

use crate::hydrator_mock;

#[tokio::test]
async fn testExtraParametersAreStrippedWhenWalkerRemovingOriginalSelectElementsIsUsed() {
    let t = hydrator_mock::set_up();
    let param_in_where = 1;
    let param_in_sub_select = 2;
    let returned_ids = list([Value::Int(10)]);

    t.hydrator.will_return(list([returned_ids.clone()]));

    let query = Query::new(&t.em);
    query.set_dql(
        "SELECT u,
                (
                    SELECT MAX(a.version)
                    FROM Doctrine\\Tests\\Models\\CMS\\CmsArticle a
                    WHERE a.user = u AND 1 = :paramInSubSelect
                ) AS HIDDEN max_version
            FROM Doctrine\\Tests\\Models\\CMS\\CmsUser u
            WHERE u.id = :paramInWhere",
    );
    query.set_parameters_array(&params(&[
        ("paramInWhere", param_in_where),
        ("paramInSubSelect", param_in_sub_select),
    ]));

    OffsetPaginator::new(true, Some(false))
        .paginate_window((&query).into(), Window::new(0, 1).unwrap())
        .await
        .unwrap()
        .get_total_count()
        .await
        .unwrap();

    assert_received(
        &[
            list([Value::Int(param_in_where)]),
            list([
                Value::Int(param_in_sub_select),
                Value::Int(param_in_where),
                returned_ids,
            ]),
            list([Value::Int(param_in_where)]),
        ],
        &t,
    );
}

#[tokio::test]
async fn testPaginatingDoesNotCareAboutExtraParametersWithoutOutputWalkersWhenResultIsEmpty() {
    let t = hydrator_mock::set_up();

    let page = paginate_with_extra_parameters_without_output_walkers(&t, list([]))
        .await
        .unwrap();

    assert_eq!(0, page.count());
    assert_eq!(0, page.get_total_count().await.unwrap());
    // expects(self::exactly(2)) with(self::anything(), [])
    assert_received(&[list([]), list([])], &t);
}

#[tokio::test]
async fn testPaginatingDoesCareAboutExtraParametersWithoutOutputWalkersWhenResultIsNotEmpty() {
    let t = hydrator_mock::set_up();

    let e =
        paginate_with_extra_parameters_without_output_walkers(&t, list([list([Value::Int(10)])]))
            .await
            .unwrap_err();

    assert_eq!("Doctrine\\ORM\\Query\\QueryException", e.class);
    assert_eq!(
        "Too many parameters: the query defines 1 parameters and you bound 2",
        e.message.to_string_lossy()
    );
    // expects(self::exactly(1)) with(self::anything(), [])
    assert_received(&[list([])], &t);
}

async fn paginate_with_extra_parameters_without_output_walkers(
    t: &Mocks,
    will_return_rows: Value,
) -> Result<WindowPage, Thrown> {
    t.hydrator.will_return(will_return_rows);

    let query = Query::new(&t.em);
    query.set_dql("SELECT u FROM Doctrine\\Tests\\Models\\CMS\\CmsUser u");
    query.set_parameters_array(&params(&[("paramInWhere", 1)]));

    OffsetPaginator::new(true, Some(false))
        .paginate_window((&query).into(), Window::new(0, 1).unwrap())
        .await
}

#[tokio::test]
async fn testCountQueryIsOnlyExecutedWhenTheTotalCountIsRequested() {
    let t = hydrator_mock::set_up();
    t.hydrator.will_return(list([]));

    let query = Query::new(&t.em);
    query.set_dql("SELECT u FROM Doctrine\\Tests\\Models\\CMS\\CmsUser u");

    let page = OffsetPaginator::new(true, Some(false))
        .paginate_window((&query).into(), Window::new(0, 1).unwrap())
        .await
        .unwrap();

    assert_eq!(
        1,
        t.connection.call_count(),
        "Only the identifier query has been executed."
    );

    assert_eq!(0, page.get_total_count().await.unwrap());
    assert_eq!(
        2,
        t.connection.call_count(),
        "The COUNT query has been executed on demand."
    );

    assert_eq!(0, page.get_total_count().await.unwrap());
    assert_eq!(
        2,
        t.connection.call_count(),
        "The COUNT query result is memoized."
    );
}

#[tokio::test]
async fn testGetTotalCountOnlyExecutesTheCountQuery() {
    let t = hydrator_mock::set_up();
    t.hydrator.will_return(list([list([Value::Int(3)])]));

    let query = Query::new(&t.em);
    query.set_dql("SELECT u FROM Doctrine\\Tests\\Models\\CMS\\CmsUser u");

    assert_eq!(
        3,
        OffsetPaginator::new(true, Some(false))
            .get_total_count((&query).into())
            .await
            .unwrap()
    );
    let calls = t.connection.calls.lock().unwrap();
    assert_eq!(1, calls.len(), "Only the COUNT query has been executed.");
    assert!(calls[0].0.starts_with("SELECT count(DISTINCT"));
}
