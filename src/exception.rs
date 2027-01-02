//! The ORM's exceptions the entity manager, the unit of work and the
//! persisters throw, as `php_value::Thrown` (class and message), with
//! upstream's message texts.
//!
//! `objToStr()` gives `get_debug_type($obj) . '@' . spl_object_id($obj)`:
//! the object id here is the object's address, not PHP's small integer.
//!
//! Upstream: doctrine/orm src/ORMInvalidArgumentException.php src/EntityNotFoundException.php
//! Upstream: doctrine/orm src/Exception/EntityManagerClosed.php src/Exception/MissingIdentifierField.php
//! Upstream: doctrine/orm src/Exception/UnrecognizedIdentifierFields.php src/Exception/EntityIdentityCollisionException.php
//! Upstream: doctrine/orm src/Exception/MissingMappingDriverImplementation.php src/Exception/UnexpectedAssociationValue.php
//! Upstream: doctrine/orm src/Exception/InvalidEntityRepository.php src/Exception/EntityMissingAssignedId.php
//! Upstream: doctrine/orm src/Exception/NotSupported.php src/Exception/ORMException.php
//! Upstream: doctrine/orm src/Persisters/Exception/CantUseInOperatorOnCompositeKeys.php
//! Upstream: doctrine/orm src/Persisters/Exception/InvalidOrientation.php src/Persisters/Exception/UnrecognizedField.php
//! Upstream: doctrine/orm src/Repository/Exception/InvalidFindByCall.php src/OptimisticLockException.php
//! Upstream: doctrine/orm src/TransactionRequiredException.php
//! Upstream: doctrine/orm src/Repository/Exception/InvalidMagicMethodCall.php src/Persisters/MatchingAssociationFieldRequiresObject.php
//! Upstream: doctrine/orm src/Exception/PersisterException.php src/Persisters/PersisterException.php
//! Upstream: doctrine/orm src/Exception/InvalidHydrationMode.php src/PessimisticLockException.php
//! Upstream: doctrine/orm src/Tools/Exception/NotSupported.php src/Exception/ManagerException.php
//! Upstream: doctrine/orm src/Exception/ConfigurationException.php src/Exception/RepositoryException.php
//! Upstream: doctrine/orm src/Exception/SchemaToolException.php

use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_persistence::php_reflection::thrown_is_a;

use crate::internal::object_id;
use crate::mapping::AssociationMapping;

pub const ORM_INVALID_ARGUMENT_EXCEPTION: &str = "Doctrine\\ORM\\ORMInvalidArgumentException";
pub const ENTITY_NOT_FOUND_EXCEPTION: &str = "Doctrine\\ORM\\EntityNotFoundException";
pub const ENTITY_MANAGER_CLOSED: &str = "Doctrine\\ORM\\Exception\\EntityManagerClosed";
pub const MISSING_IDENTIFIER_FIELD: &str = "Doctrine\\ORM\\Exception\\MissingIdentifierField";
pub const UNRECOGNIZED_IDENTIFIER_FIELDS: &str =
    "Doctrine\\ORM\\Exception\\UnrecognizedIdentifierFields";
pub const ENTITY_IDENTITY_COLLISION_EXCEPTION: &str =
    "Doctrine\\ORM\\Exception\\EntityIdentityCollisionException";
pub const MISSING_MAPPING_DRIVER_IMPLEMENTATION: &str =
    "Doctrine\\ORM\\Exception\\MissingMappingDriverImplementation";
pub const UNEXPECTED_ASSOCIATION_VALUE: &str =
    "Doctrine\\ORM\\Exception\\UnexpectedAssociationValue";
pub const INVALID_ENTITY_REPOSITORY: &str = "Doctrine\\ORM\\Exception\\InvalidEntityRepository";
pub const ENTITY_MISSING_ASSIGNED_ID: &str = "Doctrine\\ORM\\Exception\\EntityMissingAssignedId";
pub const NOT_SUPPORTED: &str = "Doctrine\\ORM\\Exception\\NotSupported";
pub const CANT_USE_IN_OPERATOR_ON_COMPOSITE_KEYS: &str =
    "Doctrine\\ORM\\Persisters\\Exception\\CantUseInOperatorOnCompositeKeys";
pub const INVALID_ORIENTATION: &str = "Doctrine\\ORM\\Persisters\\Exception\\InvalidOrientation";
pub const UNRECOGNIZED_FIELD: &str = "Doctrine\\ORM\\Persisters\\Exception\\UnrecognizedField";
pub const MATCHING_ASSOCIATION_FIELD_REQUIRES_OBJECT: &str =
    "Doctrine\\ORM\\Persisters\\MatchingAssociationFieldRequiresObject";
pub const INVALID_FIND_BY_CALL: &str = "Doctrine\\ORM\\Repository\\Exception\\InvalidFindByCall";
pub const OPTIMISTIC_LOCK_EXCEPTION: &str = "Doctrine\\ORM\\OptimisticLockException";
pub const TRANSACTION_REQUIRED_EXCEPTION: &str = "Doctrine\\ORM\\TransactionRequiredException";
pub const INVALID_MAGIC_METHOD_CALL: &str =
    "Doctrine\\ORM\\Repository\\Exception\\InvalidMagicMethodCall";

fn new(class: &str, message: String) -> Thrown {
    Thrown::new(class, message, 0)
}

/// `get_debug_type($obj) . '@' . spl_object_id($obj)` (or `(string) $obj`
/// for a `Stringable` object).
pub fn obj_to_str(obj: &Object) -> String {
    match obj.to_php_string() {
        Some(s) => s.to_string_lossy().into_owned(),
        None => format!("{}@{}", obj.class(), object_id(obj)),
    }
}

// ORMInvalidArgumentException

/// `ORMInvalidArgumentException::lazyGhostUnavailable()`.
pub fn lazy_ghost_unavailable() -> Thrown {
    new(
        ORM_INVALID_ARGUMENT_EXCEPTION,
        "Symfony LazyGhost is not available. Please install the \"symfony/var-exporter\" package version 6.4 or 7 to use this feature or enable PHP 8.4 native lazy objects.".to_owned(),
    )
}

/// `ORMInvalidArgumentException::proxyDirectoryRequired()`: thrown by the
/// proxy factory without native lazy objects.
pub fn proxy_directory_required() -> Thrown {
    new(
        ORM_INVALID_ARGUMENT_EXCEPTION,
        "You must configure a proxy directory. See docs for details".to_owned(),
    )
}

/// `ORMInvalidArgumentException::proxyNamespaceRequired()`: thrown by the
/// proxy factory without native lazy objects.
pub fn proxy_namespace_required() -> Thrown {
    new(
        ORM_INVALID_ARGUMENT_EXCEPTION,
        "You must configure a proxy namespace".to_owned(),
    )
}

/// `ORMInvalidArgumentException::proxyDirectoryNotWritable()`: thrown by
/// the proxy factory without native lazy objects.
pub fn proxy_directory_not_writable(proxy_directory: &str) -> Thrown {
    new(
        ORM_INVALID_ARGUMENT_EXCEPTION,
        format!("Your proxy directory \"{proxy_directory}\" must be writable"),
    )
}

pub fn invalid_auto_generate_mode(value: i64) -> Thrown {
    new(
        ORM_INVALID_ARGUMENT_EXCEPTION,
        format!("Invalid auto generate mode \"{value}\" given."),
    )
}

pub fn schedule_insert_for_managed_entity(entity: &Object) -> Thrown {
    new(
        ORM_INVALID_ARGUMENT_EXCEPTION,
        format!(
            "A managed+dirty entity {} can not be scheduled for insertion.",
            obj_to_str(entity)
        ),
    )
}

pub fn schedule_insert_for_removed_entity(entity: &Object) -> Thrown {
    new(
        ORM_INVALID_ARGUMENT_EXCEPTION,
        format!(
            "Removed entity {} can not be scheduled for insertion.",
            obj_to_str(entity)
        ),
    )
}

pub fn schedule_insert_twice(entity: &Object) -> Thrown {
    new(
        ORM_INVALID_ARGUMENT_EXCEPTION,
        format!(
            "Entity {} can not be scheduled for insertion twice.",
            obj_to_str(entity)
        ),
    )
}

pub fn entity_without_identity(class_name: &str, entity: &Object) -> Thrown {
    new(
        ORM_INVALID_ARGUMENT_EXCEPTION,
        format!(
            "The given entity of type '{class_name}' ({}) has no identity/no id values set. It cannot be added to the identity map.",
            obj_to_str(entity)
        ),
    )
}

pub fn read_only_requires_managed_entity(entity: &Object) -> Thrown {
    new(
        ORM_INVALID_ARGUMENT_EXCEPTION,
        format!(
            "Only managed entities can be marked or checked as read only. But {} is not",
            obj_to_str(entity)
        ),
    )
}

fn new_entity_found_through_relationship_message(
    association: &AssociationMapping,
    entity: &Object,
) -> String {
    let mut message = format!(
        "A new entity was found through the relationship '{}#{}' that was not configured to cascade persist operations for entity: {}. To solve this issue: Either explicitly call EntityManager#persist() on this unknown entity or configure cascade persist this association in the mapping for example #[ORM\\ManyToOne(..., cascade: ['persist'])].",
        association.source_entity,
        association.field_name,
        obj_to_str(entity)
    );
    if !entity.is_stringable() {
        message.push_str(" If you cannot find out which entity causes the problem implement '");
        message.push_str(&association.target_entity);
        message.push_str("#__toString()' to get a clue.");
    }
    message
}

pub fn new_entities_found_through_relationships(
    entities: &[(AssociationMapping, Object)],
) -> Thrown {
    let messages: Vec<String> = entities
        .iter()
        .map(|(assoc, entity)| new_entity_found_through_relationship_message(assoc, entity))
        .collect();
    if messages.len() == 1 {
        return new(ORM_INVALID_ARGUMENT_EXCEPTION, messages[0].clone());
    }
    new(
        ORM_INVALID_ARGUMENT_EXCEPTION,
        format!(
            "Multiple non-persisted new entities were found through the given association graph:\n\n * {}",
            messages.join("\n * ")
        ),
    )
}

pub fn new_entity_found_through_relationship(
    association: &AssociationMapping,
    entry: &Object,
) -> Thrown {
    new(
        ORM_INVALID_ARGUMENT_EXCEPTION,
        new_entity_found_through_relationship_message(association, entry),
    )
}

pub fn detached_entity_found_through_relationship(
    assoc: &AssociationMapping,
    entry: &Object,
) -> Thrown {
    new(
        ORM_INVALID_ARGUMENT_EXCEPTION,
        format!(
            "A detached entity of type {} ({})  was found through the relationship '{}#{}' during cascading a persist operation.",
            assoc.target_entity,
            obj_to_str(entry),
            assoc.source_entity,
            assoc.field_name
        ),
    )
}

pub fn entity_not_managed(entity: &Object) -> Thrown {
    new(
        ORM_INVALID_ARGUMENT_EXCEPTION,
        format!(
            "Entity {} is not managed. An entity is managed if its fetched from the database or registered as new through EntityManager#persist",
            obj_to_str(entity)
        ),
    )
}

pub fn entity_has_no_identity(entity: &Object, operation: &str) -> Thrown {
    new(
        ORM_INVALID_ARGUMENT_EXCEPTION,
        format!(
            "Entity has no identity, therefore {operation} cannot be performed. {}",
            obj_to_str(entity)
        ),
    )
}

pub fn entity_is_removed(entity: &Object, operation: &str) -> Thrown {
    new(
        ORM_INVALID_ARGUMENT_EXCEPTION,
        format!(
            "Entity is removed, therefore {operation} cannot be performed. {}",
            obj_to_str(entity)
        ),
    )
}

pub fn detached_entity_cannot(entity: &Object, operation: &str) -> Thrown {
    new(
        ORM_INVALID_ARGUMENT_EXCEPTION,
        format!(
            "Detached entity {} cannot be {operation}",
            obj_to_str(entity)
        ),
    )
}

/// `invalidObject($context, $given, $parameterIndex)`; PHP's default
/// parameter index is 1.
pub fn invalid_object(context: &str, given: &Value, parameter_index: i64) -> Thrown {
    new(
        ORM_INVALID_ARGUMENT_EXCEPTION,
        format!(
            "{context} expects parameter {parameter_index} to be an entity object, {} given.",
            given.gettype()
        ),
    )
}

pub fn invalid_composite_identifier() -> Thrown {
    new(
        ORM_INVALID_ARGUMENT_EXCEPTION,
        "Binding an entity with a composite primary key to a query is not supported. You should split the parameter into the explicit fields and bind them separately.".to_owned(),
    )
}

pub fn invalid_identifier_binding_entity(class: &str) -> Thrown {
    new(
        ORM_INVALID_ARGUMENT_EXCEPTION,
        format!(
            "Binding entities to query parameters only allowed for entities that have an identifier.\nClass \"{class}\" does not have an identifier."
        ),
    )
}

/// `invalidAssociation()`: `debug_type` is `get_debug_type($actualValue)`.
pub fn invalid_association(
    target_class_name: &str,
    assoc: &AssociationMapping,
    debug_type: &str,
) -> Thrown {
    new(
        ORM_INVALID_ARGUMENT_EXCEPTION,
        format!(
            "Expected value of type \"{target_class_name}\" for association field \"{}#${}\", got \"{debug_type}\" instead.",
            assoc.source_entity, assoc.field_name
        ),
    )
}

pub fn missing_primary_key_value(class_name: &str, id_field: &str) -> Thrown {
    new(
        ORM_INVALID_ARGUMENT_EXCEPTION,
        format!("Missing value for primary key {id_field} on {class_name}"),
    )
}

// EntityNotFoundException

pub fn entity_not_found_from_class_name_and_identifier(
    class_name: &str,
    id: &[(String, String)],
) -> Thrown {
    let ids: Vec<String> = id.iter().map(|(k, v)| format!("{k}({v})")).collect();
    let suffix = if ids.is_empty() {
        String::new()
    } else {
        format!(" for IDs {}", ids.join(", "))
    };
    new(
        ENTITY_NOT_FOUND_EXCEPTION,
        format!("Entity of type '{class_name}'{suffix} was not found"),
    )
}

pub fn no_identifier_found(class_name: &str) -> Thrown {
    new(
        ENTITY_NOT_FOUND_EXCEPTION,
        format!("Unable to find \"{class_name}\" entity identifier associated with the UnitOfWork"),
    )
}

// Exception/*

pub fn entity_manager_closed() -> Thrown {
    new(
        ENTITY_MANAGER_CLOSED,
        "The EntityManager is closed.".to_owned(),
    )
}

pub fn missing_identifier_field(field_name: &str, class_name: &str) -> Thrown {
    new(
        MISSING_IDENTIFIER_FIELD,
        format!("The identifier {field_name} is missing for a query of {class_name}"),
    )
}

pub fn unrecognized_identifier_fields(class_name: &str, field_names: &[String]) -> Thrown {
    new(
        UNRECOGNIZED_IDENTIFIER_FIELDS,
        format!(
            "Unrecognized identifier fields: \"{}\" are not present on class \"{class_name}\".",
            field_names.join("', '")
        ),
    )
}

pub fn entity_identity_collision(existing: &Object, new_entity: &Object, id_hash: &str) -> Thrown {
    new(
        ENTITY_IDENTITY_COLLISION_EXCEPTION,
        format!(
            "While adding an entity of class {} with an ID hash of \"{id_hash}\" to the identity map,\nanother object of class {} was already present for the same ID. This exception\nis a safeguard against an internal inconsistency - IDs should uniquely map to\nentity object instances. This problem may occur if:\n\n- you use application-provided IDs and reuse ID values;\n- database-provided IDs are reassigned after truncating the database without\nclearing the EntityManager;\n- you might have been using EntityManager#getReference() to create a reference\nfor a nonexistent ID that was subsequently (by the RDBMS) assigned to another\nentity.\n\nOtherwise, it might be an ORM-internal inconsistency, please report it.",
            new_entity.class(),
            existing.class()
        ),
    )
}

pub fn missing_mapping_driver_implementation() -> Thrown {
    new(
        MISSING_MAPPING_DRIVER_IMPLEMENTATION,
        "It's a requirement to specify a Metadata Driver and pass it to Doctrine\\ORM\\Configuration::setMetadataDriverImpl().".to_owned(),
    )
}

pub fn unexpected_association_value(
    class: &str,
    association: &str,
    given: &str,
    expected: &str,
) -> Thrown {
    new(
        UNEXPECTED_ASSOCIATION_VALUE,
        format!(
            "Found entity of type {given} on association {class}#{association}, but expecting {expected}"
        ),
    )
}

pub fn invalid_entity_repository(class_name: &str) -> Thrown {
    new(
        INVALID_ENTITY_REPOSITORY,
        format!(
            "Invalid repository class '{class_name}'. It must be a Doctrine\\ORM\\EntityRepository."
        ),
    )
}

pub fn entity_missing_assigned_id(entity: &Object, field: &str) -> Thrown {
    new(
        ENTITY_MISSING_ASSIGNED_ID,
        format!(
            "Entity of type {} is missing an assigned ID for field  '{field}'. The identifier generation strategy for this entity requires the ID field to be populated before EntityManager#persist() is called. If you want automatically generated identifiers instead you need to adjust the metadata mapping accordingly.",
            entity.class()
        ),
    )
}

pub fn not_supported() -> Thrown {
    new(
        NOT_SUPPORTED,
        "This behaviour is (currently) not supported by Doctrine 2".to_owned(),
    )
}

// Persisters\Exception

pub fn cant_use_in_operator_on_composite_keys() -> Thrown {
    new(
        CANT_USE_IN_OPERATOR_ON_COMPOSITE_KEYS,
        "Can't use IN operator on entities that have composite keys.".to_owned(),
    )
}

pub fn invalid_orientation(class_name: &str, field: &str) -> Thrown {
    new(
        INVALID_ORIENTATION,
        format!("Invalid order by orientation specified for {class_name}#{field}"),
    )
}

/// `UnrecognizedField::byName()`, which upstream deprecates in favour of
/// `byFullyQualifiedName()` ([`unrecognized_field`]).
pub fn unrecognized_field_by_name(field: &str) -> Thrown {
    new(UNRECOGNIZED_FIELD, format!("Unrecognized field: {field}"))
}

pub fn unrecognized_field(class_name: &str, field: &str) -> Thrown {
    new(
        UNRECOGNIZED_FIELD,
        format!("Unrecognized field: {class_name}::${field}"),
    )
}

// Persisters\MatchingAssociationFieldRequiresObject

pub fn matching_association_field_requires_object(class: &str, association_name: &str) -> Thrown {
    new(
        MATCHING_ASSOCIATION_FIELD_REQUIRES_OBJECT,
        format!(
            "Cannot match on {class}::{association_name} with a non-object value. Matching objects by id is not compatible with matching on an in-memory collection, which compares objects by reference."
        ),
    )
}

// Repository\Exception\InvalidFindByCall

pub fn invalid_find_by_call_from_inverse_side_usage(
    entity_name: &str,
    association: &str,
) -> Thrown {
    new(
        INVALID_FIND_BY_CALL,
        format!(
            "You cannot search for the association field '{entity_name}#{association}', because it is the inverse side of an association. Find methods only work on owning side associations."
        ),
    )
}

// OptimisticLockException

/// The `entity` property of an `OptimisticLockException`, which
/// `getEntity()` returns.
const ENTITY: &str = "entity";

pub fn optimistic_lock_failed(entity: &Object) -> Thrown {
    new(
        OPTIMISTIC_LOCK_EXCEPTION,
        "The optimistic lock on an entity failed.".to_owned(),
    )
    .with_property(ENTITY, Value::Object(entity.clone()))
}

pub fn lock_failed_version_mismatch(entity: &Object, expected: &str, actual: &str) -> Thrown {
    new(
        OPTIMISTIC_LOCK_EXCEPTION,
        format!(
            "The optimistic lock failed, version {expected} was expected, but is actually {actual}"
        ),
    )
    .with_property(ENTITY, Value::Object(entity.clone()))
}

/// `OptimisticLockException::getEntity()`: the entity that caused the
/// exception, or `null`.
pub fn optimistic_lock_entity(exception: &Thrown) -> Value {
    exception.property(ENTITY).cloned().unwrap_or(Value::Null)
}

pub fn optimistic_lock_commit_failed() -> Thrown {
    new(OPTIMISTIC_LOCK_EXCEPTION, "Commit failed".to_owned())
}

pub fn not_versioned(entity_name: &str) -> Thrown {
    new(
        OPTIMISTIC_LOCK_EXCEPTION,
        format!("Cannot obtain optimistic lock on unversioned entity {entity_name}"),
    )
}

pub fn transaction_required() -> Thrown {
    new(
        TRANSACTION_REQUIRED_EXCEPTION,
        "An open transaction is required for this operation.".to_owned(),
    )
}

pub fn because_field_not_found_in(entity_name: &str, field_name: &str, method: &str) -> Thrown {
    new(
        INVALID_MAGIC_METHOD_CALL,
        format!(
            "Entity '{entity_name}' has no field '{field_name}'. You can therefore not call '{method}' on the entities' repository."
        ),
    )
}

pub fn on_missing_parameter(method_name: &str) -> Thrown {
    new(
        INVALID_MAGIC_METHOD_CALL,
        format!("You need to pass a parameter to '{method_name}'"),
    )
}

/// A DBAL exception as a `Thrown`: its class, message, code and previous
/// exceptions. The class is declared with the classes and interfaces DBAL
/// gives it, so `instanceof` answers on it as in PHP.
pub fn from_dbal(e: &php2rs_doctrine_dbal::Exception) -> Thrown {
    declare_dbal_class(e.class());
    let mut thrown = Thrown::new(e.class(), e.message().clone(), e.code());
    thrown.previous = e.previous().map(|previous| Box::new(from_dbal(previous)));
    // a `DriverException` reads the state from the exception it wraps
    if !e.is_instance_of(DRIVER_EXCEPTION)
        && let Some(state) = e.sql_state()
    {
        thrown
            .properties
            .insert(SQL_STATE_PROPERTY, Value::from(state));
    }
    thrown
}

const DRIVER_EXCEPTION: &str = php2rs_doctrine_dbal::Exception::DRIVER_EXCEPTION;

/// `Driver\AbstractException::$sqlState`.
const SQL_STATE_PROPERTY: &str = "sqlState";

/// `getSQLState()` of a DBAL `DriverException` (or of the driver's own
/// exception) that [`from_dbal()`] gave.
///
/// It is the `SQLSTATE` the driver was in at the time of the error: `None`
/// for every other exception, and when the driver gave no state.
pub fn sql_state(thrown: &Thrown) -> Option<String> {
    let source = if thrown_is_a(thrown, DRIVER_EXCEPTION) {
        thrown.previous.as_deref()?
    } else {
        thrown
    };
    match source.properties.get(&SQL_STATE_PROPERTY.into())? {
        Value::String(state) => Some(state.to_string_lossy().into_owned()),
        _ => None,
    }
}

/// Declares a DBAL exception class (once) as implementing all of its
/// ancestors: enough for `is_a()`, which walks parents and interfaces alike.
fn declare_dbal_class(class: &str) {
    use php2rs_doctrine_persistence::php_reflection::{ClassInfo, class_info, register_class};

    if class_info(class).is_none() {
        let info = php2rs_doctrine_dbal::exception::ancestors(class)
            .into_iter()
            .fold(ClassInfo::class(class), ClassInfo::implements);
        register_class(info);
    }
}

/// A DBAL type conversion error as a `Thrown`.
pub fn from_conversion(e: &php2rs_doctrine_dbal::types::ConversionError) -> Thrown {
    match e {
        php2rs_doctrine_dbal::types::ConversionError::Thrown(t) => t.clone(),
        other => Thrown::new(
            other
                .class()
                .unwrap_or("Doctrine\\DBAL\\Types\\ConversionException"),
            other.to_string(),
            0,
        ),
    }
}

/// `InvalidHydrationMode::class`.
pub const INVALID_HYDRATION_MODE: &str = "Doctrine\\ORM\\Exception\\InvalidHydrationMode";

/// `InvalidHydrationMode::fromMode($mode)`.
pub fn invalid_hydration_mode(mode: &str) -> Thrown {
    new(
        INVALID_HYDRATION_MODE,
        format!("\"{mode}\" is an invalid hydration mode."),
    )
}

/// `ORMException::class`, the interface every ORM exception implements.
pub const ORM_EXCEPTION: &str = "Doctrine\\ORM\\Exception\\ORMException";
/// `ManagerException::class`.
pub const MANAGER_EXCEPTION: &str = "Doctrine\\ORM\\Exception\\ManagerException";
/// `ConfigurationException::class`.
pub const CONFIGURATION_EXCEPTION: &str = "Doctrine\\ORM\\Exception\\ConfigurationException";
/// `RepositoryException::class`.
pub const REPOSITORY_EXCEPTION: &str = "Doctrine\\ORM\\Exception\\RepositoryException";
/// `SchemaToolException::class`.
pub const SCHEMA_TOOL_EXCEPTION: &str = "Doctrine\\ORM\\Exception\\SchemaToolException";
/// `Doctrine\ORM\Persisters\PersisterException::class`.
pub const PERSISTERS_PERSISTER_EXCEPTION: &str = "Doctrine\\ORM\\Persisters\\PersisterException";
/// `Doctrine\ORM\Exception\PersisterException::class`.
pub const PERSISTER_EXCEPTION: &str = "Doctrine\\ORM\\Exception\\PersisterException";
/// `PessimisticLockException::class`.
pub const PESSIMISTIC_LOCK_EXCEPTION: &str = "Doctrine\\ORM\\PessimisticLockException";
/// `Doctrine\ORM\Tools\Exception\NotSupported::class`.
pub const TOOLS_NOT_SUPPORTED: &str = "Doctrine\\ORM\\Tools\\Exception\\NotSupported";

/// `PessimisticLockException::lockFailed()`.
pub fn pessimistic_lock_failed() -> Thrown {
    new(
        PESSIMISTIC_LOCK_EXCEPTION,
        "The pessimistic lock failed.".to_owned(),
    )
}

/// `Persisters\PersisterException::matchingAssocationFieldRequiresObject()`.
///
/// The method name is upstream's spelling. Upstream throws
/// `MatchingAssociationFieldRequiresObject` instead
/// ([`matching_association_field_requires_object`]); this one stays for
/// callers of the old method.
pub fn persister_matching_assocation_field_requires_object(
    class: &str,
    association_name: &str,
) -> Thrown {
    new(
        PERSISTERS_PERSISTER_EXCEPTION,
        format!(
            "Cannot match on {class}::{association_name} with a non-object value. Matching objects by id is not compatible with matching on an in-memory collection, which compares objects by reference."
        ),
    )
}

/// `Doctrine\ORM\Tools\Exception\NotSupported::create()`.
pub fn tools_not_supported() -> Thrown {
    new(
        TOOLS_NOT_SUPPORTED,
        "This behaviour is (currently) not supported by Doctrine 2".to_owned(),
    )
}

/// `Doctrine\ORM\Exception\NotSupported::createForDbal3($context)`.
pub fn not_supported_for_dbal3(context: &str) -> Thrown {
    new(
        NOT_SUPPORTED,
        format!(
            "Context: {context}\nProblem: Feature was deprecated in doctrine/dbal 2.x and is not supported by installed doctrine/dbal:3.x\nSolution: See the doctrine/deprecations logs for new alternative approaches."
        ),
    )
}

/// `Doctrine\ORM\Exception\NotSupported::createForDbal5($context)`.
pub fn not_supported_for_dbal5(context: &str) -> Thrown {
    new(
        NOT_SUPPORTED,
        format!(
            "Context: {context}\nProblem: Feature was deprecated in doctrine/dbal 4.x and is not supported by installed doctrine/dbal:5.x\nSolution: See the doctrine/deprecations logs for new alternative approaches."
        ),
    )
}

/// `Doctrine\\ORM\\Exception\\NotSupported::createForPersistence3($context)`.
pub fn not_supported_for_persistence3(context: &str) -> Thrown {
    new(
        NOT_SUPPORTED,
        format!(
            "Context: {context}\nProblem: Feature was deprecated in doctrine/persistence 2.x and is not supported by installed doctrine/persistence:3.x\nSolution: See the doctrine/deprecations logs for new alternative approaches."
        ),
    )
}

/// The exception classes: class, parent, interface, `final`.
const CLASSES: [(&str, &str, Option<&str>, bool); 22] = [
    (
        ORM_INVALID_ARGUMENT_EXCEPTION,
        "InvalidArgumentException",
        None,
        false,
    ),
    (
        ENTITY_NOT_FOUND_EXCEPTION,
        "RuntimeException",
        Some(ORM_EXCEPTION),
        false,
    ),
    (
        ENTITY_MANAGER_CLOSED,
        "RuntimeException",
        Some(MANAGER_EXCEPTION),
        true,
    ),
    (
        MISSING_IDENTIFIER_FIELD,
        "LogicException",
        Some(MANAGER_EXCEPTION),
        true,
    ),
    (
        UNRECOGNIZED_IDENTIFIER_FIELDS,
        "LogicException",
        Some(MANAGER_EXCEPTION),
        true,
    ),
    (
        ENTITY_IDENTITY_COLLISION_EXCEPTION,
        "Exception",
        Some(ORM_EXCEPTION),
        true,
    ),
    (
        MISSING_MAPPING_DRIVER_IMPLEMENTATION,
        "LogicException",
        Some(MANAGER_EXCEPTION),
        true,
    ),
    (
        INVALID_ENTITY_REPOSITORY,
        "LogicException",
        Some(CONFIGURATION_EXCEPTION),
        true,
    ),
    (
        ENTITY_MISSING_ASSIGNED_ID,
        "LogicException",
        Some(ORM_EXCEPTION),
        true,
    ),
    (NOT_SUPPORTED, "LogicException", Some(ORM_EXCEPTION), true),
    (
        INVALID_HYDRATION_MODE,
        "LogicException",
        Some(MANAGER_EXCEPTION),
        true,
    ),
    (
        PERSISTERS_PERSISTER_EXCEPTION,
        "Exception",
        Some(ORM_EXCEPTION),
        false,
    ),
    (
        PERSISTER_EXCEPTION,
        PERSISTERS_PERSISTER_EXCEPTION,
        None,
        false,
    ),
    (
        CANT_USE_IN_OPERATOR_ON_COMPOSITE_KEYS,
        PERSISTER_EXCEPTION,
        None,
        false,
    ),
    (INVALID_ORIENTATION, PERSISTER_EXCEPTION, None, false),
    (UNRECOGNIZED_FIELD, PERSISTER_EXCEPTION, None, true),
    (
        MATCHING_ASSOCIATION_FIELD_REQUIRES_OBJECT,
        PERSISTERS_PERSISTER_EXCEPTION,
        None,
        true,
    ),
    (
        INVALID_FIND_BY_CALL,
        "LogicException",
        Some(REPOSITORY_EXCEPTION),
        true,
    ),
    (
        INVALID_MAGIC_METHOD_CALL,
        "LogicException",
        Some(REPOSITORY_EXCEPTION),
        true,
    ),
    (
        OPTIMISTIC_LOCK_EXCEPTION,
        "Exception",
        Some(ORM_EXCEPTION),
        false,
    ),
    (
        TRANSACTION_REQUIRED_EXCEPTION,
        "LogicException",
        Some(ORM_EXCEPTION),
        false,
    ),
    (
        PESSIMISTIC_LOCK_EXCEPTION,
        "RuntimeException",
        Some(ORM_EXCEPTION),
        false,
    ),
];

/// Declares the exception classes of this module in persistence's class
/// registry, with upstream's parents and interfaces, so `instanceof`
/// (`php_reflection::thrown_is_a`) answers as in PHP.
pub(crate) fn register_classes() {
    use php2rs_doctrine_persistence::php_reflection::{ClassInfo, register_class};

    register_class(ClassInfo::interface(ORM_EXCEPTION).implements("Throwable"));
    register_class(ClassInfo::interface(MANAGER_EXCEPTION).implements("Throwable"));
    register_class(ClassInfo::interface(SCHEMA_TOOL_EXCEPTION).implements("Throwable"));
    register_class(ClassInfo::interface(CONFIGURATION_EXCEPTION).implements(ORM_EXCEPTION));
    register_class(ClassInfo::interface(REPOSITORY_EXCEPTION).implements(ORM_EXCEPTION));

    for (class, parent, interface, is_final) in CLASSES {
        let mut info = ClassInfo::class(class).extends(parent);
        if let Some(interface) = interface {
            info = info.implements(interface);
        }
        if is_final {
            info = info.final_class();
        }
        register_class(info);
    }
    register_class(
        ClassInfo::class(TOOLS_NOT_SUPPORTED)
            .extends("LogicException")
            .implements(SCHEMA_TOOL_EXCEPTION)
            .final_class(),
    );
    register_class(
        ClassInfo::class(UNEXPECTED_ASSOCIATION_VALUE)
            .extends(crate::cache::exception::CACHE_EXCEPTION)
            .final_class(),
    );
}
