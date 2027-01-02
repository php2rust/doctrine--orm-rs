//! Upstream: doctrine/orm tests/Tests/ORM/PersistentCollectionTest.php
//!
//! The entity manager is a `SQLite` one with the `ecommerce` model set
//! (`tests/common/orm.rs`) in place of `EntityManagerMock` over a stubbed
//! connection. The tests that mock `UnitOfWork::loadCollection()` give its
//! callback's elements through the database instead: the cart that owns
//! the collection is persisted, and the elements the callback adds are
//! persisted products of the cart (managed, so the loaded elements are the
//! same objects). The test that mocks `scheduleCollectionDeletion()`
//! counts its calls (`tests/common/unit_of_work_mock.rs`).
//! `unserialize(serialize())` is
//! `PersistentCollection::unserialize(&collection.serialize(), ...)`, `$collection[3] = ...` is `set(3, ...)`, and
//! `stdClass` elements are `ECommerceProduct` objects where the collection
//! is loaded.

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::sync::Arc;

use orm::{ECOMMERCE_CART, ECOMMERCE_MODELS, ECOMMERCE_PRODUCT, ecommerce_cart, ecommerce_product};
use php2rs_compatibility_tools::value::constants::Registry;
use php2rs_compatibility_tools::value::object::{Closure, StdClass};
use php2rs_compatibility_tools::value::serialize::{Classes, Unserializer, serialize};
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, PhpObject as _, Value};
use php2rs_doctrine_collections::ArrayCollection;
use php2rs_doctrine_orm::collection_object::downcast;
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::persistent_collection::{PersistentCollection, declare_unserialize};

use crate::orm;
use crate::unit_of_work_mock::UnitOfWorkMock;

struct Test {
    em: Arc<dyn EntityManagerInterface>,
    collection: Arc<PersistentCollection>,
    /// The collection's owner (the collection holds it weakly).
    _owner: Object,
}

async fn set_up() -> Test {
    let em = orm::set_up(&ECOMMERCE_MODELS).await;
    let owner = ecommerce_cart("");
    let collection = set_up_persistent_collection(&em, &owner);
    Test {
        em,
        collection,
        _owner: owner,
    }
}

/// `setUpPersistentCollection()`, owned by `$owner`.
fn set_up_persistent_collection(
    em: &Arc<dyn EntityManagerInterface>,
    owner: &Object,
) -> Arc<PersistentCollection> {
    let class_meta_data = em.get_class_metadata(ECOMMERCE_CART).unwrap();
    let collection = PersistentCollection::new(
        Some(em),
        Some(class_meta_data.clone()),
        ArrayCollection::new(PhpArray::new()),
    );
    collection.set_initialized(false);
    let mapping = class_meta_data
        .read()
        .get_association_mapping("products")
        .unwrap()
        .clone();
    collection.set_owner(owner, &mapping);
    collection
}

fn std_object() -> Object {
    Arc::new(StdClass::default())
}

/// The objects of `toArray()`, compared by identity.
async fn assert_same_elements(expected: &[&Object], collection: &Arc<PersistentCollection>) {
    let actual = collection.to_array().await.unwrap();
    assert_eq!(expected.len(), actual.len());
    for (expected, actual) in expected.iter().zip(actual.values()) {
        assert!(orm::same_value(actual, expected), "{actual:?}");
    }
}

/// The cart of the collection, persisted with the products the mocked
/// `loadCollection()` adds, and the collection of that managed cart.
async fn persisted_cart(
    em: &Arc<dyn EntityManagerInterface>,
    products: &[&Object],
) -> (Object, Arc<PersistentCollection>) {
    let cart = ecommerce_cart("");
    for product in products {
        orm::append(&cart, "products", Value::Object((*product).clone()));
    }
    em.persist(&cart).unwrap();
    em.flush().await.unwrap();
    let collection = set_up_persistent_collection(em, &cart);
    (cart, collection)
}

#[tokio::test]
async fn testCanBePutInLazyLoadingMode() {
    let t = set_up().await;
    let class = t.em.get_class_metadata(ECOMMERCE_PRODUCT).unwrap();
    let collection = PersistentCollection::new(
        Some(&t.em),
        Some(class),
        ArrayCollection::new(PhpArray::new()),
    );
    collection.set_initialized(false);
    assert!(!collection.is_initialized());
}

/// Test that `PersistentCollection::current()` initializes the collection.
#[tokio::test]
async fn testCurrentInitializesCollection() {
    let t = set_up().await;
    t.collection.current().await.unwrap();
    assert!(t.collection.is_initialized());
}

/// Test that `PersistentCollection::key()` initializes the collection.
#[tokio::test]
async fn testKeyInitializesCollection() {
    let t = set_up().await;
    t.collection.key().await.unwrap();
    assert!(t.collection.is_initialized());
}

/// Test that `PersistentCollection::next()` initializes the collection.
#[tokio::test]
async fn testNextInitializesCollection() {
    let t = set_up().await;
    t.collection.next().await.unwrap();
    assert!(t.collection.is_initialized());
}

/// DDC-3382
#[tokio::test]
async fn testNonObjects() {
    let t = set_up().await;
    assert!(t.collection.is_empty().await.unwrap());

    t.collection.add(Value::string("dummy")).unwrap();

    assert!(!t.collection.is_empty().await.unwrap());

    let product = ecommerce_product("");

    t.collection
        .set(Key::Int(1), Value::Object(product.clone()))
        .await
        .unwrap();
    t.collection
        .set(Key::Int(2), Value::string("dummy"))
        .await
        .unwrap();
    t.collection.set(Key::Int(3), Value::Null).await.unwrap();

    assert!(orm::same_value(
        &t.collection.get(&Key::Int(1)).await.unwrap(),
        &product
    ));
    assert_eq!(
        Value::string("dummy"),
        t.collection.get(&Key::Int(2)).await.unwrap()
    );
    assert_eq!(Value::Null, t.collection.get(&Key::Int(3)).await.unwrap());
}

/// The keys of `toArray()`.
async fn keys(collection: &Arc<PersistentCollection>) -> Vec<Key> {
    collection
        .to_array()
        .await
        .unwrap()
        .keys()
        .cloned()
        .collect()
}

/// 6110
#[tokio::test]
async fn testRemovingElementsAlsoRemovesKeys() {
    let t = set_up().await;
    let dummy = Value::Object(std_object());

    t.collection.add(dummy.clone()).unwrap();
    assert_eq!(vec![Key::Int(0)], keys(&t.collection).await);

    t.collection.remove_element(&dummy).await.unwrap();
    assert_eq!(Vec::<Key>::new(), keys(&t.collection).await);
}

/// 6110
#[tokio::test]
async fn testClearWillAlsoClearKeys() {
    let t = set_up().await;
    t.collection.add(Value::Object(std_object())).unwrap();
    t.collection.clear().await.unwrap();
    assert_eq!(Vec::<Key>::new(), keys(&t.collection).await);
}

/// 6110
#[tokio::test]
async fn testClearWillAlsoResetKeyPositions() {
    let t = set_up().await;
    let dummy = Value::Object(std_object());

    t.collection.add(dummy.clone()).unwrap();
    t.collection.remove_element(&dummy).await.unwrap();
    t.collection.clear().await.unwrap();
    t.collection.add(dummy).unwrap();
    assert_eq!(vec![Key::Int(0)], keys(&t.collection).await);
}

/// 6613, 6614, 6616
#[tokio::test]
async fn testWillKeepNewItemsInDirtyCollectionAfterInitialization() {
    let t = set_up().await;

    let new_element = ecommerce_product("new");
    let persisted_element = ecommerce_product("persisted");
    let (_cart, collection) = persisted_cart(&t.em, &[&persisted_element]).await;

    collection.add(Value::Object(new_element.clone())).unwrap();

    assert!(!collection.is_initialized());
    assert!(collection.is_dirty());

    collection.initialize().await.unwrap();

    assert_same_elements(&[&persisted_element, &new_element], &collection).await;
    assert!(collection.is_initialized());
    assert!(collection.is_dirty());
}

/// 6613, 6614, 6616
#[tokio::test]
async fn testWillDeDuplicateNewItemsThatWerePreviouslyPersistedInDirtyCollectionAfterInitialization()
 {
    let t = set_up().await;

    let new_element = ecommerce_product("new");
    let new_element_that_is_also_persisted = ecommerce_product("also persisted");
    let persisted_element = ecommerce_product("persisted");
    let (_cart, collection) = persisted_cart(
        &t.em,
        &[&new_element_that_is_also_persisted, &persisted_element],
    )
    .await;

    collection
        .add(Value::Object(new_element_that_is_also_persisted.clone()))
        .unwrap();
    collection.add(Value::Object(new_element.clone())).unwrap();

    assert!(!collection.is_initialized());
    assert!(collection.is_dirty());

    collection.initialize().await.unwrap();

    assert_same_elements(
        &[
            &new_element_that_is_also_persisted,
            &persisted_element,
            &new_element,
        ],
        &collection,
    )
    .await;
    assert!(collection.is_initialized());
    assert!(collection.is_dirty());
}

/// 6613, 6614, 6616
#[tokio::test]
async fn testWillNotMarkCollectionAsDirtyAfterInitializationIfNoElementsWereAdded() {
    let t = set_up().await;

    let new_element_that_is_also_persisted = ecommerce_product("also persisted");
    let persisted_element = ecommerce_product("persisted");
    let (_cart, collection) = persisted_cart(
        &t.em,
        &[&new_element_that_is_also_persisted, &persisted_element],
    )
    .await;

    collection
        .add(Value::Object(new_element_that_is_also_persisted.clone()))
        .unwrap();

    assert!(!collection.is_initialized());
    assert!(collection.is_dirty());

    collection.initialize().await.unwrap();

    assert_same_elements(
        &[&new_element_that_is_also_persisted, &persisted_element],
        &collection,
    )
    .await;
    assert!(collection.is_initialized());
    assert!(!collection.is_dirty());
}

#[tokio::test]
async fn testModifyUOWForDeferredImplicitOwnerOnClear() {
    let t = set_up().await;
    let unit_of_work = UnitOfWorkMock::set(&t.em);

    t.collection.clear().await.unwrap();

    // expects(self::once())->method('scheduleCollectionDeletion')
    assert_eq!(
        1,
        UnitOfWorkMock::calls(&unit_of_work.schedule_collection_deletion)
    );
}

#[tokio::test]
async fn testItCanBeSerializedAndUnserializedBack() {
    let t = set_up().await;
    t.collection.add(Value::Object(std_object())).unwrap();
    let mut allowed = Classes::new();
    allowed.allow("stdClass");
    let collection =
        PersistentCollection::unserialize(&t.collection.serialize(), &allowed).unwrap();
    collection.add(Value::Object(std_object())).unwrap();
    collection
        .set(Key::Int(3), Value::Object(std_object()))
        .await
        .unwrap();
    assert_eq!(3, collection.count().await.unwrap());
}

/// `serialize()` of an object that holds the collection: only what
/// `__sleep()` names, as PHP 8.5 writes it. `unserialize()` gives a
/// collection without an entity manager. Not an upstream test.
#[tokio::test]
async fn a_collection_in_serialized_data() {
    let t = set_up().await;
    t.collection.add("two".into()).unwrap();
    t.collection.set_initialized(true);
    let data = serialize(&Value::Object(t.collection.clone()));
    let text = data.to_string().replace('\0', "~");
    assert_eq!(
        text,
        r#"O:33:"Doctrine\ORM\PersistentCollection":2:{s:13:"~*~collection";O:43:"Doctrine\Common\Collections\ArrayCollection":1:{s:53:"~Doctrine\Common\Collections\ArrayCollection~elements";a:1:{i:0;s:3:"two";}}s:14:"~*~initialized";b:1;}"#
    );

    declare_unserialize();
    let (classes, constants) = (Classes::new(), Registry::default());
    let value = Unserializer::new(&classes, &constants)
        .allow_all()
        .unserialize(data.as_bytes())
        .unwrap()
        .unwrap();
    let Value::Object(object) = value else {
        panic!("not an object");
    };
    let collection = downcast::<PersistentCollection>(&object).unwrap();
    assert!(collection.is_initialized());
    assert_eq!(collection.get(&Key::Int(0)).await.unwrap(), "two".into());
}

/// `(array) $collection`, as `var_dump()` and symfony/var-dumper read it:
/// the properties in PHP's order (the parent's protected ones first),
/// with the entity manager and the metadata as objects of their classes.
/// Not an upstream test: PHP 8.4.27 gives these keys for a collection
/// made by `setUpPersistentCollection()`.
#[tokio::test]
async fn properties_as_an_array_cast() {
    use php2rs_compatibility_tools::value::PhpObject;

    let t = set_up().await;
    let properties = t.collection.properties();
    let keys: Vec<String> = properties
        .keys()
        .map(|key| String::from_utf8_lossy(&key.bytes()).replace('\0', "|"))
        .collect();
    assert_eq!(
        keys,
        [
            "|*|collection",
            "|*|initialized",
            "|Doctrine\\ORM\\PersistentCollection|snapshot",
            "|Doctrine\\ORM\\PersistentCollection|owner",
            "|Doctrine\\ORM\\PersistentCollection|association",
            "|Doctrine\\ORM\\PersistentCollection|backRefFieldName",
            "|Doctrine\\ORM\\PersistentCollection|isDirty",
            "|Doctrine\\ORM\\PersistentCollection|em",
            "|Doctrine\\ORM\\PersistentCollection|typeClass",
        ]
    );
    let class_of = |name: &str| match properties.get(&Key::from_bytes(
        format!("\0Doctrine\\ORM\\PersistentCollection\0{name}").as_bytes(),
    )) {
        Some(Value::Object(object)) => object.class().to_owned(),
        other => format!("{other:?}"),
    };
    assert_eq!(
        [
            class_of("association"),
            class_of("em"),
            class_of("typeClass")
        ],
        [
            "Doctrine\\ORM\\Mapping\\ManyToManyOwningSideMapping",
            "Doctrine\\ORM\\EntityManager",
            "Doctrine\\ORM\\Mapping\\ClassMetadata",
        ]
    );
}

/// PHP's `count()`, `foreach` and `[]` on a collection that is not loaded
/// load it. Not an upstream test.
#[tokio::test]
async fn php_functions_and_operators_load_the_collection() {
    let em = orm::set_up(&ECOMMERCE_MODELS).await;
    let owner = ecommerce_cart("");
    let product = ecommerce_product("Shopping");
    let products = PersistentCollection::new(
        Some(&em),
        Some(em.get_class_metadata(ECOMMERCE_PRODUCT).unwrap()),
        ArrayCollection::new(PhpArray::list([Value::Object(product.clone())])),
    );
    assert_eq!(products.php_count().unwrap().unwrap(), 1);

    em.persist(&product).unwrap();
    em.persist(&owner).unwrap();
    let not_loaded = || set_up_persistent_collection(&em, &owner);
    em.flush().await.unwrap();

    // Nothing links the product to the cart: each load gives no element.
    let collection = not_loaded();
    assert_eq!(collection.php_count().unwrap().unwrap(), 0);
    assert!(collection.is_initialized());

    let collection = not_loaded();
    assert_eq!(collection.traverse().unwrap().unwrap().len(), 0);
    assert!(collection.is_initialized());

    let collection = not_loaded();
    assert!(!collection.offset_exists(&Value::Int(0)).unwrap().unwrap());
    assert!(collection.is_initialized());

    // $collection[] = $product; $collection['key'] = $product
    let object = Value::Object(product.clone());
    collection
        .offset_set(None, object.clone())
        .unwrap()
        .unwrap();
    collection
        .offset_set(Some(&Value::from("key")), object)
        .unwrap()
        .unwrap();
    assert_eq!(collection.php_count().unwrap().unwrap(), 2);
    let got = collection.offset_get(&Value::from("key")).unwrap().unwrap();
    assert!(matches!(got, Value::Object(got) if Arc::ptr_eq(&got, &product)));
    collection.offset_unset(&Value::Int(0)).unwrap().unwrap();
    let keys: Vec<Value> = collection
        .traverse()
        .unwrap()
        .unwrap()
        .into_iter()
        .map(|(key, _)| key)
        .collect();
    assert_eq!(keys, [Value::from("key")]);

    let error = collection
        .offset_get(&Value::Bool(true))
        .unwrap()
        .unwrap_err();
    assert_eq!(
        String::from_utf8_lossy(error.message.as_bytes()),
        "Doctrine\\ORM\\PersistentCollection::get(): Argument #1 ($key) must be of type string|int, true given"
    );
}

/// The methods as a template or a form calls them. Upstream: none.
#[tokio::test(flavor = "multi_thread")]
async fn call_methods_of_the_collection_by_name() {
    let t = set_up().await;
    let product = ecommerce_product("Shopping");
    t.em.persist(&product).unwrap();
    let (_, collection) = persisted_cart(&t.em, &[&product]).await;
    assert!(collection.methods().iter().any(|name| name == "isEmpty"));
    let call = |name: &str, arguments: &[Value]| collection.call_method(name, arguments).unwrap();

    assert!(
        collection
            .methods()
            .iter()
            .any(|name| name == "isInitialized")
    );
    assert_eq!(call("isInitialized", &[]).unwrap(), Value::Bool(false));
    call("initialize", &[]).unwrap();
    assert_eq!(call("isInitialized", &[]).unwrap(), Value::Bool(true));
    assert_eq!(call("isDirty", &[]).unwrap(), Value::Bool(false));
    let snapshot = call("getSnapshot", &[]).unwrap();
    assert!(matches!(snapshot, Value::Array(snapshot) if snapshot.len() == 1));
    assert_eq!(call("count", &[]).unwrap(), Value::Int(1));
    assert_eq!(call("isEmpty", &[]).unwrap(), Value::Bool(false));
    let first = call("first", &[]).unwrap();
    assert!(matches!(&first, Value::Object(first) if Arc::ptr_eq(first, &product)));
    assert_eq!(
        call("contains", std::slice::from_ref(&first)).unwrap(),
        Value::Bool(true)
    );
    assert_eq!(call("removeElement", &[first]).unwrap(), Value::Bool(true));
    assert_eq!(call("count", &[]).unwrap(), Value::Int(0));
    assert!(collection.call_method("noMethod", &[]).is_none());
    assert_eq!(
        call("get", &[Value::Array(PhpArray::new())])
            .unwrap_err()
            .class,
        "TypeError"
    );
}

/// The methods that take a closure, called by their name as an entity
/// calls them; the closure may read the collection.
#[tokio::test]
async fn a_closure_of_the_application_can_read_the_collection() {
    let test = set_up().await;
    test.collection.set_initialized(true);
    for name in ["a", "b"] {
        test.collection
            .add(Value::Object(ecommerce_product(name)))
            .unwrap();
    }
    let collection: Value = Value::Object(Arc::clone(&test.collection) as Object);
    let call = |value: &Value, name: &str, arguments: &[Value]| {
        let object = value.as_object().unwrap();
        object.call_method(name, arguments).unwrap().unwrap()
    };
    let shared = collection.clone();
    let is_first = Closure::throwing_object(move |arguments| {
        let first = call(&shared, "first", &[]);
        Ok(Value::from(first == arguments[0]))
    });

    let filtered = call(&collection, "filter", &[is_first]);

    assert_eq!(Value::from(1), call(&filtered, "count", &[]));
}
