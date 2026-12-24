//! Property values for ORM services that are not PHP objects here.
//!
//! In PHP, a `PersistentCollection`'s `$em` and `$typeClass` properties
//! hold the entity manager and the target class's `ClassMetadata`, and
//! `$association` holds an `AssociationMapping` object. In this port those
//! are Rust values, not PHP objects. When the collection's properties are
//! read as an array (`(array)` cast, `var_dump()`, symfony/var-dumper), each
//! one is shown as a [`ClassView`]: an object of the PHP class, with the
//! classes and interfaces it is an instance of, and no properties of its
//! own unless the view is made with some.
//!
//! Upstream: none

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Object, PhpArray, PhpObject};

/// `Doctrine\ORM\EntityManager`.
pub const ENTITY_MANAGER: &str = "Doctrine\\ORM\\EntityManager";
/// `Doctrine\ORM\Decorator\EntityManagerDecorator`.
pub const ENTITY_MANAGER_DECORATOR: &str = "Doctrine\\ORM\\Decorator\\EntityManagerDecorator";
/// `Doctrine\ORM\Mapping\ClassMetadata`.
pub const CLASS_METADATA: &str = "Doctrine\\ORM\\Mapping\\ClassMetadata";

/// The interfaces an entity manager object is an instance of.
pub const ENTITY_MANAGER_INTERFACES: &[&str] = &[
    "Doctrine\\ORM\\EntityManagerInterface",
    "Doctrine\\Persistence\\ObjectManager",
];

/// A PHP object that stands for a Rust value of the port.
#[derive(Debug, Clone)]
pub struct ClassView {
    class: String,
    instance_of: Vec<String>,
    properties: PhpArray,
}

impl ClassView {
    /// A view of class `class` that is also an instance of `instance_of`.
    pub fn new(class: &str, instance_of: &[&str]) -> Self {
        Self {
            class: class.to_owned(),
            instance_of: instance_of.iter().map(|c| (*c).to_owned()).collect(),
            properties: PhpArray::new(),
        }
    }

    /// The view with these properties (mangled names, as `(array)` gives
    /// them).
    #[must_use]
    pub fn with_properties(mut self, properties: PhpArray) -> Self {
        self.properties = properties;
        self
    }

    /// The view as a shared object.
    pub fn object(self) -> Object {
        Arc::new(self)
    }
}

impl PhpObject for ClassView {
    fn class(&self) -> &str {
        &self.class
    }

    fn properties(&self) -> PhpArray {
        self.properties.clone()
    }

    fn instance_of(&self, class: &str) -> bool {
        self.class.eq_ignore_ascii_case(class)
            || self
                .instance_of
                .iter()
                .any(|known| known.eq_ignore_ascii_case(class))
    }
}

/// A `ClassMetadata` object as a property value.
pub fn class_metadata_object() -> Object {
    ClassView::new(
        CLASS_METADATA,
        &[
            "Doctrine\\Persistence\\Mapping\\ClassMetadata",
            "Stringable",
        ],
    )
    .object()
}

/// An `AssociationMapping` object (of class `class`, such as
/// `Doctrine\ORM\Mapping\OneToManyAssociationMapping`) as a property value.
pub fn association_mapping_object(class: &str) -> Object {
    ClassView::new(
        class,
        &["Doctrine\\ORM\\Mapping\\AssociationMapping", "ArrayAccess"],
    )
    .object()
}

/// An entity manager object as a property value: `Doctrine\ORM\EntityManager`.
pub fn entity_manager_object() -> Object {
    ClassView::new(ENTITY_MANAGER, ENTITY_MANAGER_INTERFACES).object()
}

/// An `EntityManagerDecorator` object as a property value.
pub fn entity_manager_decorator_object() -> Object {
    let mut instance_of = vec!["Doctrine\\Persistence\\ObjectManagerDecorator"];
    instance_of.extend_from_slice(ENTITY_MANAGER_INTERFACES);
    ClassView::new(ENTITY_MANAGER_DECORATOR, &instance_of).object()
}
