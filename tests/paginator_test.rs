//! PaginatorTest.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61.
//! The connection mock records `executeQuery()`'s parameters, and the
//! entity manager's `newHydrator()` gives the hydrator stub
//! (`tests/common/hydrator_mock.rs`).
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Tools/Pagination/PaginatorTest.php

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]
#![allow(non_snake_case)]

use hydrator_mock::{Mocks, assert_received, list, params};
use php2rs_compatibility_tools::value::Value;
use php2rs_doctrine_orm::query::Query;
use php2rs_doctrine_orm::tools::pagination::Paginator;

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
    query.set_max_results(Some(1));
    let mut paginator = Paginator::new(query, true);
    paginator.set_use_output_walkers(Some(false));

    paginator.count().await.unwrap();
    paginator.get_iterator().await.unwrap();

    assert_received(
        &[
            list([Value::Int(param_in_where)]),
            list([Value::Int(param_in_where)]),
            list([
                Value::Int(param_in_sub_select),
                Value::Int(param_in_where),
                returned_ids,
            ]),
        ],
        &t,
    );
}

#[tokio::test]
async fn testPaginatorNotCaringAboutExtraParametersWithoutOutputWalkers() {
    let t = hydrator_mock::set_up();

    create_paginator_with_extra_parameters_without_output_walkers(&t, list([]))
        .count()
        .await
        .unwrap();
    create_paginator_with_extra_parameters_without_output_walkers(
        &t,
        list([list([Value::Int(10)])]),
    )
    .count()
    .await
    .unwrap();
    create_paginator_with_extra_parameters_without_output_walkers(&t, list([]))
        .get_iterator()
        .await
        .unwrap();

    // expects(self::exactly(3)) with(self::anything(), [])
    assert_received(&[list([]), list([]), list([])], &t);
}

#[tokio::test]
async fn testgetIteratorDoesCareAboutExtraParametersWithoutOutputWalkersWhenResultIsNotEmpty() {
    let t = hydrator_mock::set_up();

    let e = create_paginator_with_extra_parameters_without_output_walkers(
        &t,
        list([list([Value::Int(10)])]),
    )
    .get_iterator()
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

fn create_paginator_with_extra_parameters_without_output_walkers(
    t: &Mocks,
    will_return_rows: Value,
) -> Paginator {
    t.hydrator.will_return(will_return_rows);

    let query = Query::new(&t.em);
    query.set_dql("SELECT u FROM Doctrine\\Tests\\Models\\CMS\\CmsUser u");
    query.set_parameters_array(&params(&[("paramInWhere", 1)]));
    query.set_max_results(Some(1));

    let mut paginator = Paginator::new(query, true);
    paginator.set_use_output_walkers(Some(false));
    paginator
}
