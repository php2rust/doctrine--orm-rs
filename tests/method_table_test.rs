//! The table of the method bodies: names have no case, and a child finds the
//! methods of its parent.
//!
//! Upstream: none

use std::sync::Once;

use php2rs_compatibility_tools::value::Value;
use php2rs_doctrine_orm::object::{Call, construct, invoke, method, register_method};
use php2rs_doctrine_persistence::php_reflection::{ClassInfo, register_class};

const PARENT: &str = "MethodTable\\Parent_";
const CHILD: &str = "MethodTable\\Child";

static DECLARED: Once = Once::new();

fn declare() {
    register_class(ClassInfo::class(PARENT));
    register_class(ClassInfo::class(CHILD).extends(PARENT));
    for (class, name, text) in [
        (PARENT, "getName", "first"),
        (PARENT, "getName", "parent"),
        (PARENT, "getCode", "parent"),
        (CHILD, "getCode", "child"),
    ] {
        register_method(class, name, method(move |_, _| Ok(text.into())));
    }
}

/// What the method `name` of a child object gives.
fn result(name: &str) -> Value {
    DECLARED.call_once(declare);
    let object = construct(CHILD, &[]).unwrap();
    invoke(&object, name, Call::default()).unwrap()
}

#[test]
fn the_last_body_of_the_parent_is_found() {
    assert_eq!(Value::from("parent"), result("getName"));
}

#[test]
fn the_body_of_the_child_is_first() {
    assert_eq!(Value::from("child"), result("getCode"));
}

#[test]
fn a_name_has_no_case() {
    assert_eq!(Value::from("child"), result("GETCODE"));
}
