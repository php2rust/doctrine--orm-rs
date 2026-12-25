//! Ticket/GH5839Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite`. The data provider's rows run in one test, labelled.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/GH5839Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;

use orm::*;
use php2rs_compatibility_tools::value::{PhpArray, PhpString, Value};
use php2rs_doctrine_dbal::platforms::AbstractPlatform;
use php2rs_doctrine_dbal::types::Type;
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::query::context::HYDRATE_ARRAY;
use php2rs_doctrine_orm::tools::pagination::{OffsetPaginator, Window};

use crate::{orm, type_registry};

const ZONE: &str = "Doctrine\\Tests\\ORM\\Functional\\Ticket\\GH5839Zone";

/// `GH5839TrimmedStringType extends StringType`.
#[derive(Debug)]
struct Gh5839TrimmedStringType;

impl Type for Gh5839TrimmedStringType {
    fn class(&self) -> &'static str {
        "Doctrine\\Tests\\ORM\\Functional\\Ticket\\GH5839TrimmedStringType"
    }

    fn get_sql_declaration(
        &self,
        column: &PhpArray,
        platform: &dyn AbstractPlatform,
    ) -> Result<PhpString, php2rs_doctrine_dbal::Exception> {
        platform.get_string_type_declaration_sql(column)
    }

    fn convert_to_php_value_sql(
        &self,
        sql_expr: &[u8],
        _platform: &dyn AbstractPlatform,
    ) -> PhpString {
        PhpString::from([b"TRIM(", sql_expr, b")"].concat())
    }
}

async fn set_up() -> Arc<dyn EntityManagerInterface> {
    type_registry::register("gh5839_trimmed_string", Arc::new(Gh5839TrimmedStringType));

    let em = orm::set_up(&[ZONE]).await;

    for (boundary, label) in [("   c", "C"), ("bb", "B"), ("  a", "A")] {
        let zone = new_object(ZONE);
        set(&zone, "boundary", s(boundary));
        set(&zone, "label", s(label));
        em.persist(&zone).unwrap();
    }

    em.flush().await.unwrap();
    em.clear().unwrap();
    em
}

#[tokio::test]
async fn testOrderOnConvertedColumn() {
    let em = set_up().await;
    let query = em.create_query(&format!(
        "SELECT z FROM {ZONE} z ORDER BY LENGTH(z.boundary) ASC"
    ));

    let page = OffsetPaginator::default()
        .paginate_window((&query).into(), Window::new(0, 2).unwrap())
        .await
        .unwrap();

    let labels: Vec<Value> = page
        .get_items()
        .values()
        .map(|zone| get(&obj(zone), "label"))
        .collect();
    assert_eq!(vec![s("B"), s("A")], labels);
}

#[tokio::test]
async fn testOrderOnComputedScalarAlias() {
    for use_output_walkers in [true, false] {
        let em = set_up().await;
        let query = em.create_query(&format!(
            "SELECT z, LENGTH(z.boundary) AS distance FROM {ZONE} z ORDER BY distance ASC"
        ));
        query.set_hydration_mode(HYDRATE_ARRAY);

        let page = OffsetPaginator::new(true, Some(use_output_walkers))
            .paginate_window((&query).into(), Window::new(0, 2).unwrap())
            .await
            .unwrap();

        let labels: Vec<Value> = page
            .get_items()
            .values()
            .map(|row| at(&at(row, 0), "label"))
            .collect();
        assert_eq!(vec![s("B"), s("A")], labels, "{use_output_walkers}");
    }
}
