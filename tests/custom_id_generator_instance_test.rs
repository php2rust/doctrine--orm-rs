//! Custom identifier generators as objects (`AbstractIdGenerator`
//! instances): a generator that holds a service, as a container builds
//! Symfony's `UlidGenerator` with its `UlidFactory` and `DoctrineBundle`'s
//! `ClassMetadataFactory` sets it with `setIdGenerator()`; `new $class()`
//! once per class; a custom post-insert generator; and
//! `EntityRepository::count()` from synchronous code.
//!
//! Upstream: none (the behaviour of doctrine/orm src/Id/AbstractIdGenerator.php,
//! src/UnitOfWork.php, src/Persisters/Entity/BasicEntityPersister.php and
//! src/EntityRepository.php)

#![allow(
    clippy::unwrap_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};

use php2rs_compatibility_tools::value as php_value;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::id::{self, AbstractIdGenerator, IdGenerator};
use php2rs_doctrine_orm::mapping::class_metadata as cm;

use crate::orm::{CMS_MODELS, CMS_USER, cms_user_with, get, set_up};

/// A service the generator is built with (Symfony's `UlidFactory`).
#[derive(Debug, Default)]
struct Sequence(AtomicI64);

impl Sequence {
    fn next(&self) -> i64 {
        self.0.fetch_add(1, Ordering::SeqCst) + 1000
    }
}

/// A generator class whose constructor takes the service.
struct ServiceGenerator {
    sequence: Arc<Sequence>,
}

impl AbstractIdGenerator for ServiceGenerator {
    fn generate_id(
        &self,
        _em: &dyn EntityManagerInterface,
        _entity: Option<&Object>,
    ) -> Result<Value, Thrown> {
        Ok(Value::Int(self.sequence.next()))
    }
}

#[tokio::test]
async fn a_generator_instance_with_a_service_generates_the_identifiers() {
    let em = set_up(&CMS_MODELS).await;
    let sequence = Arc::new(Sequence::default());
    {
        // DoctrineBundle's ClassMetadataFactory::doLoadMetadata().
        let class = em.get_class_metadata(CMS_USER).unwrap();
        let mut class = class.write();
        class.set_id_generator_type(cm::GENERATOR_TYPE_CUSTOM);
        class.set_id_generator(IdGenerator::custom(
            "App\\Doctrine\\ServiceGenerator",
            Arc::new(ServiceGenerator {
                sequence: Arc::clone(&sequence),
            }),
        ));
    }

    let first = cms_user_with("Roman", "romanb", "dev");
    let second = cms_user_with("Benjamin", "beberlei", "dev");
    em.persist(&first).unwrap();
    em.persist(&second).unwrap();
    assert_eq!(get(&first, "id"), Value::Int(1000));
    assert_eq!(get(&second, "id"), Value::Int(1001));
    em.flush().await.unwrap();
    em.clear().unwrap();

    let found = em.find(CMS_USER, Value::Int(1001)).await.unwrap().unwrap();
    assert_eq!(get(&found, "username"), Value::string("beberlei"));
}

/// A post-insert generator: it reads the row's id after the insert.
struct PostInsertGenerator {
    calls: Arc<AtomicUsize>,
}

impl AbstractIdGenerator for PostInsertGenerator {
    fn generate_id(
        &self,
        em: &dyn EntityManagerInterface,
        _entity: Option<&Object>,
    ) -> Result<Value, Thrown> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let id = php2rs_doctrine_orm::run_now::run_now(async {
            em.get_connection()
                .last_insert_id()
                .await
                .map_err(|e| php2rs_doctrine_orm::exception::from_dbal(&e))
        })?;
        Ok(Value::Int(php_value::ops::to_int(&id)))
    }

    fn is_post_insert_generator(&self) -> bool {
        true
    }
}

#[tokio::test]
async fn a_custom_post_insert_generator_runs_after_the_insert() {
    let em = set_up(&CMS_MODELS).await;
    let calls = Arc::new(AtomicUsize::new(0));
    em.get_class_metadata(CMS_USER)
        .unwrap()
        .write()
        .set_id_generator(IdGenerator::custom(
            "App\\Doctrine\\PostInsertGenerator",
            Arc::new(PostInsertGenerator {
                calls: Arc::clone(&calls),
            }),
        ));

    let user = cms_user_with("Roman", "romanb", "dev");
    em.persist(&user).unwrap();
    assert_eq!(get(&user, "id"), Value::Null);
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    em.flush().await.unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(get(&user, "id"), Value::Int(1));
}

#[test]
fn new_class_builds_one_generator_per_call() {
    let built = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&built);
    let sequence = Arc::new(Sequence::default());
    id::register_custom_generator_class("App\\Doctrine\\PerClassGenerator", move || {
        counter.fetch_add(1, Ordering::SeqCst);
        Arc::new(ServiceGenerator {
            sequence: Arc::clone(&sequence),
        })
    });

    let parent = IdGenerator::new_custom("\\App\\Doctrine\\PerClassGenerator");
    let other = IdGenerator::new_custom("App\\Doctrine\\perclassgenerator");
    assert_eq!(built.load(Ordering::SeqCst), 2);
    // Two `new` objects are not the same object; an inherited one is.
    assert_ne!(parent, other);
    assert_eq!(parent.clone(), parent);
    assert_eq!(parent.class_name(), "\\App\\Doctrine\\PerClassGenerator");
    assert!(!parent.is_post_insert_generator());

    let unknown = IdGenerator::new_custom("App\\Doctrine\\NotRegistered");
    assert!(unknown.custom_instance().is_none());
}

#[tokio::test]
async fn count_runs_at_once_where_php_code_is_synchronous() {
    let em = set_up(&CMS_MODELS).await;
    for (name, username, status) in [
        ("Roman", "romanb", "freak"),
        ("Guilherme", "gblanco", "dev"),
        ("Alexander", "asm89", "dev"),
    ] {
        em.persist(&cms_user_with(name, username, status)).unwrap();
    }
    em.flush().await.unwrap();

    let repository = em.get_repository(CMS_USER).unwrap();
    assert_eq!(repository.count_now(&PhpArray::new()).unwrap(), 3);
    let mut criteria = PhpArray::new();
    criteria.insert("status", Value::string("dev"));
    assert_eq!(repository.count_now(&criteria).unwrap(), 2);
}

#[test]
fn a_generator_service_is_an_abstract_id_generator_object() {
    let generator: Arc<dyn AbstractIdGenerator> = Arc::new(ServiceGenerator {
        sequence: Arc::new(Sequence::default()),
    });
    let service = id::IdGeneratorObject::value("App\\Doctrine\\ServiceGenerator", generator);
    let object = service.as_object().unwrap();
    assert_eq!(object.class(), "App\\Doctrine\\ServiceGenerator");
    assert!(object.instance_of("Doctrine\\ORM\\Id\\AbstractIdGenerator"));
    assert_eq!(
        object
            .call_method("isPostInsertGenerator", &[])
            .unwrap()
            .unwrap(),
        Value::Bool(false)
    );

    let from_service = IdGenerator::from_service(&service).unwrap();
    assert_eq!(from_service.class_name(), "App\\Doctrine\\ServiceGenerator");
    assert_eq!(from_service, IdGenerator::from_service(&service).unwrap());
    assert!(IdGenerator::from_service(&Value::Null).is_none());
}

/// A restore of an entity with its old identifier changes the generator for
/// one flush: `$old = $metadata->idGenerator`, then
/// `$metadata->setIdGenerator($old)`.
#[test]
fn metadata_keeps_the_instance_of_its_former_generator() {
    let former = IdGenerator::custom(
        "App\\Doctrine\\ServiceGenerator",
        Arc::new(ServiceGenerator {
            sequence: Arc::new(Sequence::default()),
        }),
    );
    let mut class = cm::ClassMetadataInfo::new("Tree", None, None);
    class.set_id_generator(former.clone());
    let object = class.property_value("idGenerator").unwrap();

    class
        .set_property_value("idGenerator", &IdGenerator::Assigned.to_object())
        .unwrap();
    assert_eq!(class.id_generator, Some(IdGenerator::Assigned));
    class.set_property_value("idGenerator", &object).unwrap();

    assert_eq!(class.id_generator, Some(former));
}

#[test]
fn metadata_takes_a_generator_service() {
    let service = id::IdGeneratorObject::value(
        "App\\Doctrine\\ServiceGenerator",
        Arc::new(ServiceGenerator {
            sequence: Arc::new(Sequence::default()),
        }),
    );
    let mut class = cm::ClassMetadataInfo::new("Tree", None, None);

    class.set_property_value("idGenerator", &service).unwrap();

    assert_eq!(class.id_generator, IdGenerator::from_service(&service));
}
