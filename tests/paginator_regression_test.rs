//! Functional/PaginatorRegressionTest.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite` (`tests/common/orm.rs`). The test models declared next to
//! the test are recorded in `tests/data/models.json`. The data provider's
//! rows run in one test, labelled.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/PaginatorRegressionTest.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;

use orm::*;
use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::tools::pagination::{OffsetPaginator, Window};

use crate::orm;

const ROOT: &str = "Doctrine\\Tests\\ORM\\Functional\\PaginatorRegressionRoot";
const LEFT: &str = "Doctrine\\Tests\\ORM\\Functional\\PaginatorRegressionLeft";
const RIGHT: &str = "Doctrine\\Tests\\ORM\\Functional\\PaginatorRegressionRight";
const CATEGORY: &str = "Doctrine\\Tests\\ORM\\Functional\\PaginatorRegressionCategory";
const USER: &str = "Doctrine\\Tests\\ORM\\Functional\\PaginatorRegressionUser";
const ORGANIZATION: &str = "Doctrine\\Tests\\ORM\\Functional\\PaginatorRegressionOrganization";

/// `[[true], [false]]`.
const USE_OUTPUT_WALKERS: [bool; 2] = [true, false];

async fn set_up() -> Arc<dyn EntityManagerInterface> {
    let em = orm::set_up(&[ROOT, LEFT, RIGHT, CATEGORY, USER, ORGANIZATION]).await;
    populate(&em).await;
    em
}

async fn populate(em: &Arc<dyn EntityManagerInterface>) {
    // Insert the roots out of position order, so a lost ORDER BY cannot
    // produce the expected pages from the primary key order by accident.
    for i in [2, 0, 4, 1, 3] {
        let category = new_object(CATEGORY);
        set(&category, "position", 4 - i);
        em.persist(&category).unwrap();

        let root = new_object(ROOT);
        set(&root, "position", i);
        set(&root, "name", s(&format!("root{i}")));
        set_obj(&root, "category", &category);
        em.persist(&root).unwrap();

        for j in 0..2 {
            for (class, prefix) in [(LEFT, "L"), (RIGHT, "R")] {
                let item = new_object(class);
                set_obj(&item, "root", &root);
                set(&item, "label", s(&format!("{prefix}{i}-{j}")));
                em.persist(&item).unwrap();
            }
        }
    }

    let organization = new_object(ORGANIZATION);
    set(&organization, "name", s("org"));
    em.persist(&organization).unwrap();

    for i in 0..4 {
        let user = new_object(USER);
        set(&user, "username", s(&format!("user{i}")));
        set(&user, "usernameCanonical", s(&format!("user{i}")));
        set_obj(&user, "organization", &organization);
        em.persist(&user).unwrap();
    }

    em.flush().await.unwrap();
    em.clear().unwrap();
}

fn window(first_result: i64, max_results: i64) -> Window {
    Window::new(first_result, max_results).unwrap()
}

/// The property of each item.
fn column(items: &PhpArray, property: &str) -> Vec<Value> {
    items
        .values()
        .map(|item| get(&obj(item), property))
        .collect()
}

fn ints(values: &[i64]) -> Vec<Value> {
    values.iter().copied().map(Value::Int).collect()
}

#[tokio::test]
async fn testOrderIsKeptWithFetchJoinCollection() {
    for use_output_walkers in USE_OUTPUT_WALKERS {
        let em = set_up().await;
        let query = em.create_query(&format!(
            "SELECT r, l FROM {ROOT} r JOIN r.lefts l ORDER BY r.position ASC"
        ));

        let paginator = OffsetPaginator::new(true, Some(use_output_walkers));
        let mut ids = Vec::new();

        for (first_result, expected_count) in [(0, 2), (2, 2), (4, 1)] {
            let page = paginator
                .paginate_window((&query).into(), window(first_result, 2))
                .await
                .unwrap();

            assert_eq!(
                expected_count,
                page.count(),
                "The page at {first_result} must hold {expected_count} roots"
            );

            for root in page.get_items().values() {
                let root = obj(root);
                ids.push(get(&root, "position"));

                assert_eq!(2, count_of(&root, "lefts").await);
            }
        }

        assert_eq!(ints(&[0, 1, 2, 3, 4]), ids, "{use_output_walkers}");
    }
}

#[tokio::test]
async fn testOrderByJoinedColumnIsKept() {
    for use_output_walkers in USE_OUTPUT_WALKERS {
        let em = set_up().await;
        let query = em.create_query(&format!(
            "SELECT r FROM {ROOT} r JOIN r.category c ORDER BY c.position ASC"
        ));

        let paginator = OffsetPaginator::new(true, Some(use_output_walkers));

        for (first_result, expected) in [(0, [4, 3]), (2, [2, 1])] {
            let page = paginator
                .paginate_window((&query).into(), window(first_result, 2))
                .await
                .unwrap();
            assert_eq!(
                ints(&expected),
                column(page.get_items(), "position"),
                "{use_output_walkers}"
            );
        }
    }
}

#[tokio::test]
async fn testOrderByCollectionFieldDoesNotLoseItems() {
    for use_output_walkers in USE_OUTPUT_WALKERS {
        let em = set_up().await;
        let query = em.create_query(&format!(
            "SELECT r, l, rt FROM {ROOT} r JOIN r.lefts l JOIN r.rights rt ORDER BY l.label ASC"
        ));
        let paginator = OffsetPaginator::new(true, Some(use_output_walkers));

        if !use_output_walkers {
            let e = paginator
                .paginate_window((&query).into(), window(0, 3))
                .await
                .unwrap_err();
            assert_eq!("RuntimeException", e.class);
            assert_eq!(
                "Cannot select distinct identifiers from query with LIMIT and ORDER BY on a column from a fetch joined to-many association. Use output walkers.",
                message(&e)
            );

            continue;
        }

        let mut positions = Vec::new();
        let mut page_number = 0;
        let mut sizes = Vec::new();

        loop {
            let page = paginator
                .paginate_window((&query).into(), window(page_number * 3, 3))
                .await
                .unwrap();

            sizes.push(page.count());
            positions.extend(column(page.get_items(), "position").iter().map(|position| {
                match position {
                    Value::Int(position) => *position,
                    other => panic!("not an int: {other:?}"),
                }
            }));

            page_number += 1;
            if !page.has_next_page().await.unwrap() || page_number >= 10 {
                break;
            }
        }

        assert_eq!(
            [3, 2],
            *sizes,
            "Every page must hold the expected number of distinct roots"
        );

        positions.sort_unstable();
        assert_eq!(
            [0, 1, 2, 3, 4],
            *positions,
            "Every root must appear exactly once across the pages"
        );
    }
}

#[tokio::test]
async fn testOrderByFieldWithEagerAssociationAndCustomColumnNames() {
    for use_output_walkers in USE_OUTPUT_WALKERS {
        let em = set_up().await;
        let query = em.create_query(&format!(
            "SELECT u FROM {USER} u ORDER BY u.username DESC, u.usernameCanonical ASC"
        ));

        let page = OffsetPaginator::new(true, Some(use_output_walkers))
            .paginate_window((&query).into(), window(0, 2))
            .await
            .unwrap();

        assert_eq!(2, page.count());
        assert_eq!(
            vec![s("user3"), s("user2")],
            column(page.get_items(), "username"),
            "{use_output_walkers}"
        );
    }
}
