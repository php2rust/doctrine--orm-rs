//! The ORM's exception classes in the class registry: each one's parent
//! class and interfaces as upstream declares them, and the texts of the
//! factory methods no upstream test calls. A converted `catch
//! (ORMException $e)` or `instanceof ManagerException` relies on these.
//!
//! Upstream: none (the declarations in doctrine/orm src/, see exception.rs)

use php2rs_doctrine_dbal::Exception;
use php2rs_doctrine_orm::exception::{
    self, CONFIGURATION_EXCEPTION, ENTITY_MANAGER_CLOSED, INVALID_FIND_BY_CALL,
    INVALID_HYDRATION_MODE, MANAGER_EXCEPTION, MATCHING_ASSOCIATION_FIELD_REQUIRES_OBJECT,
    NOT_SUPPORTED, ORM_EXCEPTION, ORM_INVALID_ARGUMENT_EXCEPTION, PERSISTER_EXCEPTION,
    PERSISTERS_PERSISTER_EXCEPTION, PESSIMISTIC_LOCK_EXCEPTION, REPOSITORY_EXCEPTION,
    SCHEMA_TOOL_EXCEPTION, TOOLS_NOT_SUPPORTED, UNEXPECTED_ASSOCIATION_VALUE, UNRECOGNIZED_FIELD,
};
use php2rs_doctrine_orm::mapping::register_orm_classes;
use php2rs_doctrine_persistence::php_reflection::{class_info, is_a, thrown_is_a};

#[test]
fn exception_classes_have_upstreams_parents_and_interfaces() {
    register_orm_classes();
    for (class, ancestors) in [
        (
            ENTITY_MANAGER_CLOSED,
            &["RuntimeException", MANAGER_EXCEPTION, "Throwable"][..],
        ),
        (
            INVALID_HYDRATION_MODE,
            &["LogicException", MANAGER_EXCEPTION][..],
        ),
        (
            INVALID_FIND_BY_CALL,
            &["LogicException", REPOSITORY_EXCEPTION, ORM_EXCEPTION][..],
        ),
        (
            "Doctrine\\ORM\\Exception\\InvalidEntityRepository",
            &[CONFIGURATION_EXCEPTION, ORM_EXCEPTION][..],
        ),
        (
            UNRECOGNIZED_FIELD,
            &[
                PERSISTER_EXCEPTION,
                PERSISTERS_PERSISTER_EXCEPTION,
                ORM_EXCEPTION,
                "Exception",
            ][..],
        ),
        (
            MATCHING_ASSOCIATION_FIELD_REQUIRES_OBJECT,
            &[PERSISTERS_PERSISTER_EXCEPTION, ORM_EXCEPTION][..],
        ),
        (
            PESSIMISTIC_LOCK_EXCEPTION,
            &["RuntimeException", ORM_EXCEPTION][..],
        ),
        (
            TOOLS_NOT_SUPPORTED,
            &["LogicException", SCHEMA_TOOL_EXCEPTION][..],
        ),
        (NOT_SUPPORTED, &["LogicException", ORM_EXCEPTION][..]),
        (
            UNEXPECTED_ASSOCIATION_VALUE,
            &["Doctrine\\ORM\\Cache\\CacheException", ORM_EXCEPTION][..],
        ),
        (
            ORM_INVALID_ARGUMENT_EXCEPTION,
            &["InvalidArgumentException", "LogicException"][..],
        ),
    ] {
        for ancestor in ancestors {
            assert!(is_a(class, ancestor), "{class} instanceof {ancestor}");
        }
    }
    // Not ORMException: ManagerException and SchemaToolException extend
    // Throwable only, and ORMInvalidArgumentException implements nothing.
    for (class, not) in [
        (ENTITY_MANAGER_CLOSED, ORM_EXCEPTION),
        (TOOLS_NOT_SUPPORTED, ORM_EXCEPTION),
        (ORM_INVALID_ARGUMENT_EXCEPTION, ORM_EXCEPTION),
        (
            MATCHING_ASSOCIATION_FIELD_REQUIRES_OBJECT,
            PERSISTER_EXCEPTION,
        ),
    ] {
        assert!(!is_a(class, not), "{class} is not {not}");
    }
    assert!(class_info(TOOLS_NOT_SUPPORTED).unwrap().is_final());
    assert!(!class_info(PESSIMISTIC_LOCK_EXCEPTION).unwrap().is_final());
}

#[test]
fn factory_texts() {
    register_orm_classes();
    let e = exception::pessimistic_lock_failed();
    assert_eq!(e.class, PESSIMISTIC_LOCK_EXCEPTION);
    assert_eq!(e.message.as_bytes(), b"The pessimistic lock failed.");
    assert!(thrown_is_a(&e, ORM_EXCEPTION));

    let e = exception::tools_not_supported();
    assert_eq!(e.class, TOOLS_NOT_SUPPORTED);
    assert_eq!(
        e.message.as_bytes(),
        b"This behaviour is (currently) not supported by Doctrine 2"
    );

    let e = exception::persister_matching_assocation_field_requires_object("A", "b");
    assert_eq!(e.class, PERSISTERS_PERSISTER_EXCEPTION);
    assert!(
        String::from_utf8_lossy(e.message.as_bytes())
            .starts_with("Cannot match on A::b with a non-object value.")
    );

    let e = exception::not_supported_for_dbal3("ctx");
    assert_eq!(
        e.message.as_bytes(),
        b"Context: ctx\nProblem: Feature was deprecated in doctrine/dbal 2.x and is not supported by installed doctrine/dbal:3.x\nSolution: See the doctrine/deprecations logs for new alternative approaches."
    );
    let e = exception::not_supported_for_persistence3("ctx");
    assert!(String::from_utf8_lossy(e.message.as_bytes()).contains("doctrine/persistence:3.x"));
}

/// `getSQLState()` after a DBAL exception became a `Thrown`: a
/// `DriverException` (and its subclasses) reads it from the exception of
/// the driver.
#[test]
fn sql_state_of_a_driver_exception() {
    let driver = |state: Option<&str>| {
        Exception::driver(
            Exception::ABSTRACT_DRIVER_EXCEPTION,
            "The query failed.",
            state.map(str::to_owned),
            7,
        )
    };
    let wrapped = |class: &'static str, state: Option<&str>| {
        exception::from_dbal(&Exception::driver_exception(class, driver(state), None))
    };

    for class in [
        Exception::DRIVER_EXCEPTION,
        Exception::TABLE_NOT_FOUND_EXCEPTION,
    ] {
        let e = wrapped(class, Some("22P02"));
        assert_eq!(exception::sql_state(&e).as_deref(), Some("22P02"));
        assert!(e.properties.is_empty());
    }
    let e = wrapped(Exception::DRIVER_EXCEPTION, None);
    assert_eq!(exception::sql_state(&e), None);

    let e = exception::from_dbal(&driver(Some("42P01")));
    assert_eq!(exception::sql_state(&e).as_deref(), Some("42P01"));
    assert_eq!(
        exception::sql_state(&exception::pessimistic_lock_failed()),
        None
    );
}
