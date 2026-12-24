//! Collections' synchronous `Collection` interface over a lazy
//! `PersistentCollection` (PLAN.md D1, option a): the method that needs
//! the elements loads them, on SQLite, as PHP does when code calls
//! `$type->getPhrases()->count()`.
//!
//! Upstream: none (the behaviour of doctrine/orm src/PersistentCollection.php
//! and doctrine/collections `AbstractLazyCollection`)

use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use php2rs_doctrine_collections::{Collection, ReadableCollection};
use php2rs_doctrine_orm::collection_object::{ArrayCollectionObject, CollectionRef};
use php2rs_doctrine_orm::persistent_collection::PersistentCollection;

use crate::orm::{self, get, new_object, s, set};

const NS: &str = "Doctrine\\Tests\\ORM\\Functional\\";

fn class(short: &str) -> String {
    format!("{NS}{short}")
}

#[tokio::test]
async fn a_lazy_collection_loads_when_a_synchronous_method_needs_it() {
    let classes = ["Phrase", "PhraseType", "Definition", "Lemma", "Type"].map(class);
    let classes: Vec<&str> = classes.iter().map(String::as_str).collect();
    let em = orm::set_up(&classes).await;

    let r#type = new_object(&class("PhraseType"));
    set(&r#type, "type", s("nonsense"));
    set(&r#type, "abbreviation", s("non"));
    set(
        &r#type,
        "phrases",
        ArrayCollectionObject::value(PhpArray::new()),
    );
    em.persist(&r#type).unwrap();
    for text in ["one", "two"] {
        let phrase = new_object(&class("Phrase"));
        set(&phrase, "phrase", s(text));
        set(
            &phrase,
            "definitions",
            ArrayCollectionObject::value(PhpArray::new()),
        );
        set(&phrase, "type", Value::Object(r#type.clone()));
        em.persist(&phrase).unwrap();
    }
    em.flush().await.unwrap();
    em.clear().unwrap();

    let found = em
        .find(&class("PhraseType"), get(&r#type, "id"))
        .await
        .unwrap()
        .unwrap();
    let phrases = get(&found, "phrases");
    let persistent = PersistentCollection::from_value(&phrases).unwrap();
    assert!(!persistent.is_initialized());

    let mut collection = CollectionRef::of(&phrases).unwrap();
    assert_eq!(ReadableCollection::count(&mut collection).unwrap(), 2);
    assert!(persistent.is_initialized());
    assert!(collection.contains_key(&Key::Int(1)).unwrap());
    assert!(collection.exists(&mut |_: &Key, _: &Value| true).unwrap());

    let first = ReadableCollection::first(&mut collection).unwrap();
    assert!(Collection::remove_element(&mut collection, &first).unwrap());
    assert!(persistent.is_dirty());
    assert_eq!(ReadableCollection::count(&mut collection).unwrap(), 1);
}
