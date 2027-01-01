//! The ORM's caches in a pool that processes share: each value is the
//! bytes that PHP writes (`tests/data/cache_entries.json`, from
//! `oracle/recorders/orm_cache_entries.php`), and a second entity manager
//! with its own pool object over the same files reads the first one's
//! metadata, parsed queries, results and entities.
//!
//! Upstream: none

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::serialize::serialize;
use php2rs_compatibility_tools::value::value::new_object;
use php2rs_compatibility_tools::value::{Key, Thrown, Value, php_array, vectors};
use php2rs_doctrine_dbal::cache::ArrayResult;
use php2rs_doctrine_orm::cache::pool::{CacheItemPool, CachedResult, PoolValue};
use php2rs_doctrine_orm::cache::{
    AssociationCacheEntry, CacheEntry, CollectionCacheEntry, CollectionCacheKey, EntityCacheEntry,
    EntityCacheKey, MODE_REFRESH, QueryCacheEntry, QueryCacheKey, SymfonyPool, TimestampCacheEntry,
    TimestampCacheKey,
};
use php2rs_doctrine_persistence::mapping::ClassMetadata;
use php2rs_doctrine_persistence::mapping::driver::MappingDriver;
use psr_cache::{CacheItemInterface, CacheItemPoolInterface};
use symfony_cache::{ArrayAdapter, DefaultMarshaller, MarshallerInterface};

use crate::orm;
use crate::pool::{file_pool, php_file_pool};

/// A pool over a directory and a namespace.
type Pool = fn(&str, &str) -> Arc<dyn CacheItemPool>;

const NS: &str = "Doctrine\\Tests\\Models\\";

fn directory() -> String {
    format!(
        "{}/shared-{}",
        env!("CARGO_TARGET_TMPDIR"),
        std::process::id()
    )
}

fn values() -> Vec<(&'static str, PoolValue)> {
    let phone = EntityCacheKey::new(
        "App\\Phone",
        &php_array!["number" => "123", "country" => 49],
    );
    let zone = DateTimeZone::new("Europe/Berlin").unwrap();
    let date = DateTimeImmutable::new("2026-01-02 03:04:05", Some(&zone)).unwrap();
    let group = AssociationCacheEntry::new("App\\Group", php_array!["id" => 7]);
    let time = 1_767_323_045.25;
    let object = |entry: CacheEntry| PoolValue::object(entry);
    vec![
        (
            "entity",
            object(CacheEntry::Entity(EntityCacheEntry::new(
                "App\\User",
                php_array![
                    "id" => 1,
                    "name" => "Ann",
                    "since" => Value::Object(new_object(date)),
                    "group" => group.clone().into_value(),
                ],
            ))),
        ),
        (
            "collection",
            object(CacheEntry::Collection(CollectionCacheEntry::new(vec![
                (Key::from("a"), phone.into()),
                (
                    Key::Int(3),
                    EntityCacheKey::new("App\\Phone", &php_array!["number" => "x"]).into(),
                ),
            ]))),
        ),
        ("association", object(CacheEntry::Association(group))),
        (
            "timestamp",
            object(CacheEntry::Timestamp(TimestampCacheEntry { time })),
        ),
        (
            "collection_keys",
            object(CacheEntry::Collection(CollectionCacheEntry::list([
                CollectionCacheKey::with_filter_hash(
                    "App\\User",
                    "phones",
                    &php_array!["id" => 1],
                    "f",
                )
                .into(),
                QueryCacheKey::with("q", 5, MODE_REFRESH, Some(TimestampCacheKey::new("t"))).into(),
                QueryCacheKey::new("r").into(),
            ]))),
        ),
        (
            "results",
            PoolValue::Results(vec![
                (
                    Key::from("k"),
                    CachedResult::ArrayResult(ArrayResult::new(
                        vec!["id".into(), "name".into()],
                        vec![php_array![1, "Ann"], php_array![2, Value::Null]],
                    )),
                ),
                (
                    Key::from("old"),
                    CachedResult::Value(Value::Array(php_array![php_array!["id" => 1]])),
                ),
            ]),
        ),
    ]
}

/// The files of a `PhpFilesAdapter` are those of PHP
/// (`tests/data/cache_php_files.json`, from
/// `oracle/recorders/orm_cache_php_files.php`).
#[test]
fn the_php_files_are_those_of_php() {
    let data: serde_json::Value =
        serde_json::from_str(include_str!("data/cache_php_files.json")).unwrap();
    for (name, value) in values() {
        let directory = format!("{}-php-{name}", directory());
        let pool = php_file_pool(&directory, "");
        assert!(pool.save(pool.get_item(name).unwrap().set(value)), "{name}");

        assert_eq!(data[name], only_file(Path::new(&directory)), "{name}");
    }
}

/// The text of the only file under `directory`.
fn only_file(directory: &Path) -> String {
    let mut path = directory.to_path_buf();
    while path.is_dir() {
        path = fs::read_dir(&path).unwrap().next().unwrap().unwrap().path();
    }
    fs::read_to_string(path).unwrap()
}

fn recorded(name: &str) -> Vec<u8> {
    let data: serde_json::Value =
        serde_json::from_str(include_str!("data/cache_entries.json")).unwrap();
    vectors::base64(data[name].as_str().unwrap()).unwrap()
}

/// Each value as PHP serializes it, in both directions.
#[test]
fn the_values_have_the_bytes_of_php() {
    let adapter = Arc::new(ArrayAdapter::new());
    let pool = SymfonyPool::new(adapter.clone());
    for (name, value) in values() {
        assert!(
            pool.save(pool.get_item(name).unwrap().set(value.clone())),
            "{name}"
        );
        let written = adapter.get_item(name.as_bytes()).unwrap().get();
        let expected = recorded(name);
        assert_eq!(
            String::from_utf8_lossy(&expected),
            serialize(&written).to_string_lossy(),
            "{name}"
        );

        let mut item = adapter.get_item(b"php").unwrap();
        item.set(DefaultMarshaller::default().unmarshall(&expected).unwrap());
        assert!(adapter.save(&item));
        let read = pool.get_item("php").unwrap();
        // Two dates are different objects: their bytes are compared above.
        if name != "entity" {
            assert_eq!(Some(&value), read.get(), "{name}");
        }
        assert!(pool.save(read));
        let again = adapter.get_item(b"php").unwrap().get();
        assert_eq!(expected, serialize(&again).as_bytes(), "{name}");
    }
}

#[test]
fn a_query_entry_has_the_bytes_of_php() {
    let adapter = Arc::new(ArrayAdapter::new());
    let pool = SymfonyPool::new(adapter.clone());
    let mut item = adapter.get_item(b"php").unwrap();
    let expected = recorded("query");
    item.set(DefaultMarshaller::default().unmarshall(&expected).unwrap());
    assert!(adapter.save(&item));
    let read = pool.get_item("php").unwrap();
    let Some(CacheEntry::Query(QueryCacheEntry { result, time })) =
        read.get().and_then(PoolValue::downcast_ref)
    else {
        panic!("not a query entry: {read:?}");
    };
    assert_eq!((1, 1_767_323_045.25), (result.len(), *time));
    assert!(pool.save(read));
    let again = adapter.get_item(b"php").unwrap().get();
    assert_eq!(expected, serialize(&again).as_bytes());
}

#[test]
fn an_object_without_a_serialized_form_is_not_saved() {
    #[derive(Debug, PartialEq)]
    struct Own;
    let pool = SymfonyPool::new(Arc::new(ArrayAdapter::new()));
    let item = pool.get_item("own").unwrap().set(PoolValue::object(Own));
    assert!(!pool.save(item));
    assert!(!pool.has_item("own").unwrap());
}

#[test]
fn an_invalid_key_throws_symfony_s_exception() {
    let pool = SymfonyPool::new(Arc::new(ArrayAdapter::new()));
    let thrown = pool.get_item("a:b").unwrap_err();
    assert_eq!(
        "Symfony\\Component\\Cache\\Exception\\InvalidArgumentException",
        thrown.class
    );
}

/// A driver that knows no class: the metadata can come only from a cache.
struct NoDriver;

impl MappingDriver for NoDriver {
    fn load_metadata_for_class(&self, class: &str, _: &dyn ClassMetadata) -> Result<(), Thrown> {
        Err(Thrown::new(
            "LogicException",
            format!("{class} is not cached"),
            0,
        ))
    }

    fn get_all_class_names(&self) -> Result<Vec<String>, Thrown> {
        Ok(Vec::new())
    }

    fn is_transient(&self, _: &str) -> Result<bool, Thrown> {
        Ok(false)
    }
}

/// Associations with an order, inheritance, a sequence, embedded classes
/// and a second-level cache.
fn a_second_process_reads_the_metadata(kind: &str, pool: Pool) {
    let classes = [
        "Cache\\City",
        "Cache\\Attraction",
        "CMS\\CmsUser",
        "CMS\\CmsAddress",
        "CMS\\CmsPhonenumber",
        "Company\\CompanyPerson",
        "Company\\CompanyManager",
        "Company\\CompanyFlexContract",
        "ECommerce\\ECommerceProduct",
        "ValueObjects\\Person",
    ]
    .map(|class| format!("{NS}{class}"));
    let first = orm::entity_manager_with(orm::connection(), |config| {
        config.set_metadata_cache(pool(&format!("{}-{kind}", directory()), "metadata"));
    });
    let mut serialized = HashMap::new();
    for class in &classes {
        if let Ok(metadata) = first.get_class_metadata(class) {
            serialized.insert(class, metadata.serialize());
        }
    }
    assert!(serialized.len() > 8, "{:?}", serialized.keys());

    let second = orm::entity_manager_with(orm::connection(), |config| {
        config.set_metadata_cache(pool(&format!("{}-{kind}", directory()), "metadata"));
        config.set_metadata_driver_impl(Arc::new(NoDriver));
    });
    for (class, expected) in serialized {
        let metadata = second.get_class_metadata(class).unwrap();
        assert_eq!(expected, metadata.serialize(), "{class}");
    }
}

/// The metadata, the parsed query and the result of the first entity
/// manager serve the second one, whose database has no tables.
async fn a_second_process_reads_the_query_and_its_result(kind: &str, pool: Pool) {
    let tag = format!("{NS}CMS\\CmsTag");
    let dql = format!("SELECT t FROM {tag} t WHERE t.name = 'Ann'");
    let configure = |config: &mut php2rs_doctrine_orm::configuration::Configuration| {
        let pool = pool(&format!("{}-{kind}", directory()), "query");
        config.set_metadata_cache(Arc::clone(&pool));
        config.set_query_cache(Arc::clone(&pool));
        config.set_result_cache(pool);
    };
    let first = orm::entity_manager_with(orm::connection(), configure);
    let classes = [
        "CMS\\CmsUser",
        "CMS\\CmsPhonenumber",
        "CMS\\CmsAddress",
        "CMS\\CmsArticle",
        "CMS\\CmsComment",
        "CMS\\CmsGroup",
        "CMS\\CmsTag",
        "CMS\\CmsEmail",
    ]
    .map(|class| format!("{NS}{class}"));
    orm::create_schema(&first, &classes.each_ref().map(String::as_str)).await;
    let ann = orm::new_object(&tag);
    orm::set(&ann, "name", Value::from("Ann"));
    first.persist(&ann).unwrap();
    first.flush().await.unwrap();
    let query = first.create_query(&dql);
    query.enable_result_cache(Some(60), Some("ann"));
    assert_eq!(
        1,
        orm::list(&query.get_object_result().await.unwrap()).len()
    );

    let second = orm::entity_manager_with(orm::connection(), |config| {
        configure(config);
        config.set_metadata_driver_impl(Arc::new(NoDriver));
    });
    let query = second.create_query(&dql);
    query.enable_result_cache(Some(60), Some("ann"));
    let tags = orm::list(&query.get_object_result().await.unwrap());
    let [Value::Object(tag)] = tags.as_slice() else {
        panic!("not one tag: {tags:?}");
    };
    assert_eq!(Value::from("Ann"), orm::get(tag, "name"));
}

#[test]
fn a_second_process_reads_the_metadata_of_files() {
    a_second_process_reads_the_metadata("files", file_pool);
}

#[test]
fn a_second_process_reads_the_metadata_of_php_files() {
    a_second_process_reads_the_metadata("php-files", php_file_pool);
}

#[tokio::test]
async fn a_second_process_reads_the_query_of_files() {
    a_second_process_reads_the_query_and_its_result("files", file_pool).await;
}

#[tokio::test]
async fn a_second_process_reads_the_query_of_php_files() {
    a_second_process_reads_the_query_and_its_result("php-files", php_file_pool).await;
}
