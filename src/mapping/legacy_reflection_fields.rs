//! `LegacyReflectionFields`: the deprecated `ClassMetadata::$reflFields`,
//! an `ArrayAccess` of the `ReflectionProperty` of each mapped property.
//!
//! PHP's object holds the metadata, and the metadata holds the object.
//! Here the metadata keeps the properties that the object gave or was
//! given (`ClassMetadataInfo::refl_fields`, which `wakeupReflection()`
//! empties), and a [`LegacyReflectionFields`] is a view of the shared
//! metadata with the reflection service.
//!
//! Upstream: doctrine/orm src/Mapping/LegacyReflectionFields.php

use std::sync::Arc;

use php2rs_compatibility_tools::value::Thrown;
use php2rs_doctrine_persistence::mapping::ReflectionService;
use php2rs_doctrine_persistence::php_reflection::PropertyAccessor;
use php2rs_doctrine_persistence::reflection::EnumReflectionProperty;

use crate::deprecations;
use crate::mapping::class_metadata::ClassMetadata;
use crate::mapping::reflection_property::{ReflectionEmbeddedProperty, ReflectionReadonlyProperty};

/// The link of the deprecation of `ClassMetadata::$reflFields`.
pub const DEPRECATION_LINK: &str = "https://github.com/doctrine/orm/pull/11659";

/// A `ReflectionProperty` of the port: a plain reflection property, or one
/// of the ORM's or persistence's subclasses.
pub type LegacyReflectionProperty = Arc<dyn PropertyAccessor>;

fn trigger_deprecation() {
    deprecations::trigger(DEPRECATION_LINK, || {
        "Access to ClassMetadata::$reflFields is deprecated and will be removed in Doctrine ORM 4.0."
            .to_owned()
    });
}

fn assertion(code: &str) -> Thrown {
    Thrown::new("AssertionError", format!("assert({code})"), 0)
}

/// `Doctrine\ORM\Mapping\LegacyReflectionFields`.
#[derive(Clone)]
pub struct LegacyReflectionFields {
    class_metadata: Arc<ClassMetadata>,
    reflection_service: Arc<dyn ReflectionService>,
}

impl LegacyReflectionFields {
    /// The PHP class name.
    pub const CLASS: &str = "Doctrine\\ORM\\Mapping\\LegacyReflectionFields";

    pub fn new(
        class_metadata: Arc<ClassMetadata>,
        reflection_service: Arc<dyn ReflectionService>,
    ) -> Self {
        Self {
            class_metadata,
            reflection_service,
        }
    }

    /// `offsetExists()` (`isset($reflFields[$offset])`).
    pub fn offset_exists(&self, offset: &str) -> bool {
        trigger_deprecation();

        self.class_metadata
            .read()
            .property_accessors
            .contains_key(offset)
    }

    /// `offsetGet()` (`$reflFields[$field]`).
    pub fn offset_get(&self, field: &str) -> Result<LegacyReflectionProperty, Thrown> {
        if let Some(Some(property)) = self.class_metadata.read().refl_fields.get(field) {
            return Ok(property.clone());
        }

        trigger_deprecation();

        let property = {
            let metadata = self.class_metadata.read();
            if !metadata.property_accessors.contains_key(field) {
                return Err(Thrown::new(
                    "OutOfBoundsException",
                    format!("Unknown field: {} ::${field}", metadata.name),
                    0,
                ));
            }

            let field_mapping = metadata.field_mappings.get(field);
            let field_name = if field.contains('.') {
                field_mapping
                    .and_then(|mapping| mapping.original_field.clone())
                    .ok_or_else(|| assertion("is_string($fieldName)"))?
            } else {
                field.to_owned()
            };
            let class_name = if let Some(class) =
                field_mapping.and_then(|mapping| mapping.original_class.clone())
            {
                class
            } else if let Some(class) = field_mapping.and_then(|mapping| mapping.declared.clone()) {
                class
            } else if let Some(class) = metadata
                .association_mappings
                .get(field)
                .and_then(|mapping| mapping.declared.clone())
            {
                class
            } else if let Some(class) = metadata
                .embedded_classes
                .get(field)
                .and_then(|embedded| embedded.declared.clone())
            {
                class
            } else {
                metadata.name.clone()
            };

            let mut property = self.get_accessible_property(&class_name, &field_name)?;

            if let Some(field_mapping) = field_mapping {
                if let Some(enum_type) = &field_mapping.enum_type {
                    property = Arc::new(EnumReflectionProperty::new(property, enum_type));
                }

                if field_mapping.original_field.is_some() {
                    let parent_field = field.replace(&format!(".{field_name}"), "");
                    let original_class = field_mapping.original_class.clone().unwrap_or_default();
                    let parent_class = if parent_field.contains('.') {
                        metadata
                            .field_mappings
                            .get(&parent_field)
                            .and_then(|mapping| mapping.original_class.clone())
                            .unwrap_or_default()
                    } else {
                        metadata.name.clone()
                    };

                    property = Arc::new(ReflectionEmbeddedProperty::from_accessors(
                        self.get_accessible_property(&parent_class, &parent_field)?,
                        property,
                        original_class,
                    ));
                }
            }
            property
        };

        self.class_metadata
            .write()
            .refl_fields
            .insert(field, Some(property.clone()));

        Ok(property)
    }

    /// `offsetSet()` (`$reflFields[$offset] = $value`).
    pub fn offset_set(&self, offset: &str, value: Option<LegacyReflectionProperty>) {
        self.class_metadata
            .write()
            .refl_fields
            .insert(offset, value);
    }

    /// `offsetUnset()` (`unset($reflFields[$offset])`).
    pub fn offset_unset(&self, offset: &str) {
        self.class_metadata.write().refl_fields.remove(offset);
    }

    fn get_accessible_property(
        &self,
        class: &str,
        field: &str,
    ) -> Result<LegacyReflectionProperty, Thrown> {
        let reflection_property = self
            .reflection_service
            .get_accessible_property(class, field)?
            .ok_or_else(|| assertion("$reflectionProperty !== null"))?;

        if !reflection_property.reflection().is_readonly() {
            return Ok(reflection_property);
        }

        let declaring_class = reflection_property.reflection().class().to_owned();
        let reflection_property = if declaring_class == class {
            reflection_property
        } else {
            self.reflection_service
                .get_accessible_property(&declaring_class, field)?
                .ok_or_else(|| assertion("$reflectionProperty !== null"))?
        };

        Ok(Arc::new(ReflectionReadonlyProperty::from_accessor(
            reflection_property,
        )?))
    }

    /// `getIterator()`: the property of each mapped property, by field.
    /// PHP's generator gets each one when the loop reaches it; this gets
    /// them all, and stops at the first that throws.
    pub fn get_iterator(&self) -> Result<Vec<(String, LegacyReflectionProperty)>, Thrown> {
        trigger_deprecation();

        // The keys first: the read lock is released before offsetGet().
        #[expect(
            clippy::needless_collect,
            reason = "offset_get() takes the metadata's write lock"
        )]
        let keys: Vec<String> = self
            .class_metadata
            .read()
            .property_accessors
            .keys()
            .map(str::to_owned)
            .collect();
        keys.into_iter()
            .map(|key| {
                let property = self.offset_get(&key)?;
                Ok((key, property))
            })
            .collect()
    }
}
