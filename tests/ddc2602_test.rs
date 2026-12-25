//! Ticket/DDC2602Test.php at doctrine/orm 243f25157055d553da52d7c4bbe73c4623dadc61,
//! on `SQLite`. The `postLoad` listener runs its DQL query inside the
//! handler: on `SQLite` the query finishes at once (`run_now`, PLAN.md,
//! D1). `DDC2602FieldSelection` is a plain object of its two properties.
//!
//! Upstream: doctrine/orm tests/Tests/ORM/Functional/Ticket/DDC2602Test.php

#![allow(non_snake_case)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value as php_value;
use php2rs_compatibility_tools::value::object::GenericObject;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use php2rs_doctrine_collections::ReadableCollection;
use php2rs_doctrine_event_manager::{EventArgs, EventListener, ListenerError};
use php2rs_doctrine_orm::collection_object::{ArrayCollectionObject, CollectionRef};
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::event::LifecycleEventArgs;
use php2rs_doctrine_orm::events;
use php2rs_doctrine_orm::query::context::HYDRATE_OBJECT;
use php2rs_doctrine_orm::run_now::run_now;

use crate::orm::{append, get, list, obj, s, set, set_obj};
use crate::ticket;

async fn set_up() -> Arc<dyn EntityManagerInterface> {
    let em = ticket::set_up(&[
        "DDC2602User",
        "DDC2602Biography",
        "DDC2602BiographyField",
        "DDC2602BiographyFieldChoice",
    ])
    .await;
    load_fixture(&em).await;
    em
}

/// `new DDC2602BiographyField()`.
fn new_biography_field() -> php_value::Object {
    let field = ticket::new("DDC2602BiographyField");
    set(
        &field,
        "choiceList",
        ArrayCollectionObject::value(PhpArray::new()),
    );
    field
}

/// `new DDC2602BiographyFieldChoice()` of `field`, labelled `label`.
fn new_choice(field: &php_value::Object, label: &str) -> php_value::Object {
    let choice = ticket::new("DDC2602BiographyFieldChoice");
    append(field, "choiceList", Value::Object(choice.clone()));
    set_obj(&choice, "field", field);
    set(&choice, "label", s(label));
    choice
}

async fn load_fixture(em: &Arc<dyn EntityManagerInterface>) {
    let user1 = ticket::new("DDC2602User");
    let user2 = ticket::new("DDC2602User");
    let biography1 = ticket::new("DDC2602Biography");
    let biography2 = ticket::new("DDC2602Biography");
    let biography_field1 = new_biography_field();
    let biography_field2 = new_biography_field();

    set(&user1, "name", s("Gblanco"));
    set_obj(&user1, "biography", &biography1);

    set(&user2, "name", s("Beberlei"));
    set_obj(&user2, "biography", &biography2);

    set_obj(&biography1, "user", &user1);
    set(
        &biography1,
        "content",
        s(r#"[{"field": 1, "choiceList": [1,3]}, {"field": 2, "choiceList": [5]}]"#),
    );

    set_obj(&biography2, "user", &user2);
    set(
        &biography2,
        "content",
        s(r#"[{"field": 1, "choiceList": [1,2,3,4]}]"#),
    );

    set(&biography_field1, "alias", s("question_1"));
    set(&biography_field1, "label", s("Question 1"));
    for label in ["Answer 1.1", "Answer 1.2", "Answer 1.3", "Answer 1.4"] {
        new_choice(&biography_field1, label);
    }

    set(&biography_field2, "alias", s("question_2"));
    set(&biography_field2, "label", s("Question 2"));
    for label in ["Answer 2.1", "Answer 2.2"] {
        new_choice(&biography_field2, label);
    }

    em.persist(&user1).unwrap();
    em.persist(&user2).unwrap();

    em.persist(&biography_field1).unwrap();
    em.persist(&biography_field2).unwrap();

    em.flush().await.unwrap();
    em.clear().unwrap();
}

/// `DDC2602PostLoadListener`.
struct DDC2602PostLoadListener;

impl EventListener for DDC2602PostLoadListener {
    fn call(&self, event_name: &str, event_args: &dyn EventArgs) -> Result<(), ListenerError> {
        assert_eq!(events::POST_LOAD, event_name);
        let any: &dyn Any = event_args;
        let event = any.downcast_ref::<LifecycleEventArgs>().unwrap();
        let entity = event.get_object();

        if !entity.instance_of(&ticket::class("DDC2602Biography")) {
            return Ok(());
        }

        let entity_manager = event.get_object_manager();
        let query = entity_manager.create_query(
            "
            SELECT f, fc
              FROM Doctrine\\Tests\\ORM\\Functional\\Ticket\\DDC2602BiographyField f INDEX BY f.id
              JOIN f.choiceList fc INDEX BY fc.id
        ",
        );

        let result = run_now(query.get_result(HYDRATE_OBJECT))?;
        let Value::Array(result) = result else {
            panic!("an array result");
        };
        let content: serde_json::Value = serde_json::from_str(
            &php2rs_doctrine_orm::utility::to_text(&get(entity, "content")),
        )
        .unwrap();
        let mut field_list = PhpArray::new();

        for selection in content.as_array().unwrap() {
            let field = obj(result
                .get(&Key::Int(selection["field"].as_i64().unwrap()))
                .unwrap());
            let choice_list: Vec<i64> = selection["choiceList"]
                .as_array()
                .unwrap()
                .iter()
                .map(|id| id.as_i64().unwrap())
                .collect();

            // $field->choiceList->filter(fn ($choice) => in_array($choice->id, $choiceList, true))
            let mut choices = CollectionRef::of(&get(&field, "choiceList")).unwrap();
            let mut filtered = PhpArray::new();
            for (key, choice) in ReadableCollection::to_array(&mut choices)?.iter() {
                if let Value::Int(id) = get(&obj(choice), "id")
                    && choice_list.contains(&id)
                {
                    filtered.insert(key.clone(), choice.clone());
                }
            }

            let mut field_selection = PhpArray::new();
            field_selection.insert("field", Value::Object(field));
            field_selection.insert("choiceList", ArrayCollectionObject::value(filtered));
            let _ = field_list.push(Value::Object(Arc::new(GenericObject::new(
                ticket::class("DDC2602FieldSelection"),
                field_selection,
            ))));
        }

        set(
            entity,
            "fieldList",
            ArrayCollectionObject::value(field_list),
        );
        Ok(())
    }
}

#[tokio::test]
async fn testPostLoadListenerShouldBeAbleToRunQueries() {
    let em = set_up().await;
    let listener: Arc<dyn EventListener> = Arc::new(DDC2602PostLoadListener);
    em.get_event_manager()
        .add_event_listener(&[events::POST_LOAD], listener);

    let result = list(
        &em.create_query(
            "SELECT u, b FROM Doctrine\\Tests\\ORM\\Functional\\Ticket\\DDC2602User u JOIN u.biography b",
        )
        .get_result(HYDRATE_OBJECT)
        .await
        .unwrap(),
    );

    assert_eq!(2, result.len());
    let field_list_count = |user: &Value| {
        let field_list = get(&obj(&get(&obj(user), "biography")), "fieldList");
        ReadableCollection::count(&mut CollectionRef::of(&field_list).unwrap()).unwrap()
    };
    assert_eq!(2, field_list_count(&result[0]));
    assert_eq!(1, field_list_count(&result[1]));
}
