//! Port of `GearmanLockTest`, on `MySQL` and `PostgreSQL` (`server.rs`):
//! `SQLite` has no row locks.
//!
//! Upstream sends each job to a worker process through a Gearman server.
//! Here a job runs on a thread of its own with its own connection and
//! entity manager, as `LockAgentWorker` makes them; the jobs of a test
//! start together. The times are upstream's: a job keeps its lock for one
//! second, so a job that waits for another takes more than two.
//! `LockAgentWorker::dqlWithLock()` asserts `$query instanceof Query`
//! with a class of a wrong namespace; that assertion is left out.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Locking/GearmanLockTest.php
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Locking/LockAgentWorker.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Barrier;
use std::thread;
use std::time::{Duration, Instant};

use orm::{CMS_ARTICLE, CMS_MODELS, cms_article, get};
use php2rs_compatibility_tools::value::Value;
use php2rs_doctrine_dbal::LockMode;
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use server::ServerEm;

use crate::{orm, server};

#[derive(Clone, Copy)]
enum Job {
    FindWithLock(LockMode),
    DqlWithLock(&'static str, LockMode),
    Lock(LockMode),
}

impl Job {
    async fn run(self, em: &dyn EntityManagerInterface, article_id: i64) {
        let id = Value::Int(article_id);
        match self {
            Self::FindWithLock(lock_mode) => {
                em.find_with_lock(CMS_ARTICLE, id, Some(lock_mode), None)
                    .await
                    .unwrap();
            }
            Self::DqlWithLock(dql, lock_mode) => {
                let query = em.create_query(dql);
                query.set_lock_mode(lock_mode).unwrap();
                query.get_object_result().await.unwrap();
            }
            Self::Lock(lock_mode) => {
                let entity = em.find(CMS_ARTICLE, id).await.unwrap().unwrap();
                em.lock(&entity, lock_mode, None).await.unwrap();
            }
        }
    }
}

/// `LockAgentWorker::process()`: how long the job took.
fn process(server_em: &ServerEm, barrier: &Barrier, job: Job, article_id: i64) -> Duration {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            let em = server_em.other_entity_manager();
            // Connect before the clock starts.
            em.get_connection().get_server_version().await.unwrap();
            barrier.wait();

            let start = Instant::now();
            em.begin_transaction().await.unwrap();
            job.run(&*em, article_id).await;

            thread::sleep(Duration::from_secs(1));
            em.rollback().await.unwrap();
            em.clear().unwrap();
            em.close();
            em.get_connection().close();

            start.elapsed()
        })
}

/// `assertLockWorked($forTime)`: the longest job took more than `for_time`
/// seconds, and less than one second more.
async fn assert_run_time(test: &str, jobs: [Job; 2], for_time: u64) {
    server::on_servers(test, &CMS_MODELS, async |server_em| {
        let em = &server_em.em;
        let article = cms_article("Hello", "my article");
        em.persist(&article).unwrap();
        em.flush().await.unwrap();
        let Value::Int(article_id) = get(&article, "id") else {
            panic!("the article has no id");
        };

        let barrier = Barrier::new(jobs.len());
        let barrier = &barrier;
        let max_run_time = thread::scope(|scope| {
            jobs.map(|job| scope.spawn(move || process(server_em, barrier, job, article_id)))
                .into_iter()
                .map(|job| job.join().unwrap())
                .max()
                .unwrap()
        });

        assert!(
            max_run_time > Duration::from_secs(for_time),
            "Because of locking this tests should have run at least {for_time} seconds, but only did for {max_run_time:?}."
        );
        assert!(
            max_run_time < Duration::from_secs(for_time + 1),
            "The longest task should not run longer than {} seconds, but did for {max_run_time:?}.",
            for_time + 1
        );
    })
    .await;
}

async fn assert_lock_worked(test: &str, jobs: [Job; 2]) {
    assert_run_time(test, jobs, 2).await;
}

async fn assert_lock_does_not_block(test: &str, jobs: [Job; 2]) {
    assert_run_time(test, jobs, 1).await;
}

#[tokio::test]
async fn testFindWithLock() {
    assert_lock_worked(
        "testFindWithLock",
        [
            Job::FindWithLock(LockMode::PessimisticWrite),
            Job::FindWithLock(LockMode::PessimisticWrite),
        ],
    )
    .await;
}

#[tokio::test]
async fn testFindWithWriteThenReadLock() {
    assert_lock_worked(
        "testFindWithWriteThenReadLock",
        [
            Job::FindWithLock(LockMode::PessimisticWrite),
            Job::FindWithLock(LockMode::PessimisticRead),
        ],
    )
    .await;
}

#[tokio::test]
async fn testFindWithReadThenWriteLock() {
    assert_lock_worked(
        "testFindWithReadThenWriteLock",
        [
            Job::FindWithLock(LockMode::PessimisticRead),
            Job::FindWithLock(LockMode::PessimisticWrite),
        ],
    )
    .await;
}

#[tokio::test]
async fn testFindWithOneLock() {
    assert_lock_does_not_block(
        "testFindWithOneLock",
        [
            Job::FindWithLock(LockMode::PessimisticWrite),
            Job::FindWithLock(LockMode::None),
        ],
    )
    .await;
}

#[tokio::test]
async fn testDqlWithLock() {
    assert_lock_worked(
        "testDqlWithLock",
        [
            Job::DqlWithLock(
                "SELECT a FROM Doctrine\\Tests\\Models\\CMS\\CmsArticle a",
                LockMode::PessimisticWrite,
            ),
            Job::FindWithLock(LockMode::PessimisticWrite),
        ],
    )
    .await;
}

#[tokio::test]
async fn testLock() {
    assert_lock_worked(
        "testLock",
        [
            Job::FindWithLock(LockMode::PessimisticWrite),
            Job::Lock(LockMode::PessimisticWrite),
        ],
    )
    .await;
}

#[tokio::test]
async fn testLock2() {
    assert_lock_worked(
        "testLock2",
        [
            Job::FindWithLock(LockMode::PessimisticWrite),
            Job::Lock(LockMode::PessimisticRead),
        ],
    )
    .await;
}

#[tokio::test]
async fn testLock3() {
    assert_lock_worked(
        "testLock3",
        [
            Job::FindWithLock(LockMode::PessimisticRead),
            Job::Lock(LockMode::PessimisticWrite),
        ],
    )
    .await;
}

#[tokio::test]
async fn testLock4() {
    assert_lock_does_not_block(
        "testLock4",
        [
            Job::FindWithLock(LockMode::None),
            Job::Lock(LockMode::PessimisticWrite),
        ],
    )
    .await;
}
