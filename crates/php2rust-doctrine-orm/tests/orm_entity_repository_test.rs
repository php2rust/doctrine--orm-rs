//! Port of `ORM\EntityRepositoryTest` (the functional `EntityRepositoryTest`
//! is `entity_repository_test.rs`). The entity manager is a real one, not
//! a stub; `Expr` has no state, so `assertSame()` compares the two
//! builders' values.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/EntityRepositoryTest.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use php2rust_doctrine_orm::decorator::{Decorated, EntityManagerDecorator};
use php2rust_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rust_doctrine_orm::entity_repository::EntityRepository;
use php2rust_doctrine_orm::mapping::ClassMetadata;
use php2rust_doctrine_orm::query::Expr;

use crate::orm;

/// `createStub(EntityManagerInterface::class)` whose
/// `getExpressionBuilder()` hands out the stubbed builder. `Expr` is a
/// unit value with no identity, so the stub counts the calls instead:
/// `expr()` must take the builder from the manager.
struct ExprStub {
    wrapped: Arc<dyn EntityManagerInterface>,
    calls: AtomicUsize,
}

impl EntityManagerDecorator for ExprStub {
    fn wrapped(&self) -> &Arc<dyn EntityManagerInterface> {
        &self.wrapped
    }

    fn get_expression_builder(&self) -> Expr {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Expr
    }
}

#[test]
fn testExpr() {
    let stub = Arc::new(Decorated(ExprStub {
        wrapped: orm::entity_manager(orm::connection(), None),
        calls: AtomicUsize::new(0),
    }));
    let em: Arc<dyn EntityManagerInterface> = stub.clone();

    let metadata = Arc::new(ClassMetadata::new("foo", None, None));

    let repository = EntityRepository::new(&em, metadata);

    let expr = repository.expr().unwrap();
    assert_eq!(format!("{:?}", Expr), format!("{expr:?}"));
    assert_eq!(1, stub.calls.load(Ordering::SeqCst));
}
