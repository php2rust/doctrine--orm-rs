//! The legacy reflection properties that `LegacyReflectionFields` hands out.
//!
//! They are a readonly property that accepts a second write of the same value,
//! a property of an embedded object, reached through the property that
//! holds it, and (deprecated) an enum property that gives and takes the
//! backing values of its cases.
//!
//! A `TypeError` of a parameter type keeps PHP's message without the
//! `, called in <file> on line <n>` part.
//!
//! Upstream: doctrine/orm src/Mapping/ReflectionReadonlyProperty.php src/Mapping/ReflectionEmbeddedProperty.php src/Mapping/ReflectionEnumProperty.php

use std::sync::Arc;

use php_value::{PhpArray, PhpObject, Thrown, Value};
use php2rust_doctrine_persistence::php_reflection::{PropertyAccessor, ReflectionProperty};

use crate::mapping::mapping_exception;
use crate::mapping::property_accessors::enum_from;
use crate::mapping::property_value::value_name;
use crate::object::EntityObject;

/// `Doctrine\ORM\Mapping\ReflectionReadonlyProperty`.
#[derive(Debug, Clone)]
pub struct ReflectionReadonlyProperty {
    wrapped_property: Arc<dyn PropertyAccessor>,
}

impl ReflectionReadonlyProperty {
    pub fn new(wrapped_property: ReflectionProperty) -> Result<Self, Thrown> {
        Self::from_accessor(Arc::new(wrapped_property))
    }

    /// `new ReflectionReadonlyProperty()` of a property that the
    /// reflection service gives.
    pub fn from_accessor(wrapped_property: Arc<dyn PropertyAccessor>) -> Result<Self, Thrown> {
        if !wrapped_property.reflection().is_readonly() {
            return Err(Thrown::new(
                "InvalidArgumentException",
                "Given property is not readonly.",
                0,
            ));
        }
        Ok(Self { wrapped_property })
    }

    /// `getValue()`.
    pub fn get_value(&self, object: &dyn PhpObject) -> Result<Value, Thrown> {
        self.wrapped_property.get_value(object)
    }

    /// `setValue()`: a write to an initialized property must keep its
    /// value.
    pub fn set_value(&self, object: &dyn PhpObject, value: Value) -> Result<(), Thrown> {
        if !self.wrapped_property.is_initialized(object) {
            return self.wrapped_property.set_value(object, value);
        }

        if !self.wrapped_property.get_value(object)?.identical(&value) {
            let reflection = self.wrapped_property.reflection();
            return Err(Thrown::new(
                "LogicException",
                format!(
                    "Attempting to change readonly property {}::${}.",
                    reflection.class(),
                    reflection.get_name()
                ),
                0,
            ));
        }
        Ok(())
    }
}

impl PropertyAccessor for ReflectionReadonlyProperty {
    fn reflection(&self) -> &ReflectionProperty {
        self.wrapped_property.reflection()
    }

    fn get_value(&self, object: &dyn PhpObject) -> Result<Value, Thrown> {
        Self::get_value(self, object)
    }

    fn set_value(&self, object: &dyn PhpObject, value: Value) -> Result<(), Thrown> {
        Self::set_value(self, object, value)
    }
}

/// `Doctrine\ORM\Mapping\ReflectionEmbeddedProperty`.
#[derive(Debug, Clone)]
pub struct ReflectionEmbeddedProperty {
    parent_property: Arc<dyn PropertyAccessor>,
    child_property: Arc<dyn PropertyAccessor>,
    embedded_class: String,
}

impl ReflectionEmbeddedProperty {
    /// `$parentProperty` is the property of the class where the embedded
    /// object has to be put, `$childProperty` the property of the
    /// embedded object.
    pub fn new(
        parent_property: ReflectionProperty,
        child_property: ReflectionProperty,
        embedded_class: impl Into<String>,
    ) -> Self {
        Self::from_accessors(
            Arc::new(parent_property),
            Arc::new(child_property),
            embedded_class,
        )
    }

    /// `new ReflectionEmbeddedProperty()` of properties that are not plain
    /// reflection properties (an enum or readonly property).
    pub fn from_accessors(
        parent_property: Arc<dyn PropertyAccessor>,
        child_property: Arc<dyn PropertyAccessor>,
        embedded_class: impl Into<String>,
    ) -> Self {
        Self {
            parent_property,
            child_property,
            embedded_class: embedded_class.into(),
        }
    }

    /// `getValue()`: null while the embedded object is null.
    pub fn get_value(&self, object: &dyn PhpObject) -> Result<Value, Thrown> {
        match self.parent_property.get_value(object)? {
            Value::Object(embedded_object) => {
                self.child_property.get_value(embedded_object.as_ref())
            }
            _ => Ok(Value::Null),
        }
    }

    /// `setValue()`: instantiates the embedded object when it is null.
    pub fn set_value(&self, object: &dyn PhpObject, value: Value) -> Result<(), Thrown> {
        let embedded_object = if let Value::Object(embedded_object) =
            self.parent_property.get_value(object)?
        {
            embedded_object
        } else {
            let embedded_object = EntityObject::object(&self.embedded_class).ok_or_else(|| {
                Thrown::new(
                    "Doctrine\\Instantiator\\Exception\\InvalidArgumentException",
                    format!(
                        "The provided class \"{}\" does not exist",
                        self.embedded_class
                    ),
                    0,
                )
            })?;
            self.parent_property
                .set_value(object, Value::Object(embedded_object.clone()))?;
            embedded_object
        };

        self.child_property
            .set_value(embedded_object.as_ref(), value)
    }
}

/// `parent::__construct($childProperty->getDeclaringClass()->name,
/// $childProperty->getName())`.
impl PropertyAccessor for ReflectionEmbeddedProperty {
    fn reflection(&self) -> &ReflectionProperty {
        self.child_property.reflection()
    }

    fn get_value(&self, object: &dyn PhpObject) -> Result<Value, Thrown> {
        Self::get_value(self, object)
    }

    fn set_value(&self, object: &dyn PhpObject, value: Value) -> Result<(), Thrown> {
        Self::set_value(self, object, value)
    }
}

/// `Doctrine\ORM\Mapping\ReflectionEnumProperty` (deprecated upstream:
/// use persistence's `EnumReflectionProperty`).
#[derive(Debug, Clone)]
pub struct ReflectionEnumProperty {
    original_reflection_property: ReflectionProperty,
    enum_type: String,
}

impl ReflectionEnumProperty {
    /// The PHP class name.
    pub const CLASS: &str = "Doctrine\\ORM\\Mapping\\ReflectionEnumProperty";

    /// `$enumType` is the class of a backed enum.
    pub fn new(
        original_reflection_property: ReflectionProperty,
        enum_type: impl Into<String>,
    ) -> Self {
        Self {
            original_reflection_property,
            enum_type: enum_type.into(),
        }
    }

    /// `$class`.
    pub fn class(&self) -> &str {
        self.original_reflection_property.class()
    }

    /// `getName()`.
    pub fn get_name(&self) -> &str {
        self.original_reflection_property.get_name()
    }

    /// `getValue()`: the backing value of the case, or the backing values
    /// of a list of cases; null without an object.
    pub fn get_value(&self, object: Option<&dyn PhpObject>) -> Result<Value, Thrown> {
        let Some(object) = object else {
            return Ok(Value::Null);
        };

        match self.original_reflection_property.get_value(object)? {
            Value::Array(list) => {
                let mut values = PhpArray::new();
                for (key, item) in list.iter() {
                    // static fn (BackedEnum $item): int|string => $item->value
                    match item {
                        Value::Object(case) if case.instance_of("BackedEnum") => {
                            values.insert(key.clone(), case.property(b"value").unwrap_or_default());
                        }
                        other => {
                            return Err(Thrown::new(
                                "TypeError",
                                format!(
                                    "{}::{{closure:{}::getValue():42}}(): Argument #1 ($item) must be of type BackedEnum, {} given",
                                    Self::CLASS,
                                    Self::CLASS,
                                    value_name(other)
                                ),
                                0,
                            ));
                        }
                    }
                }
                Ok(Value::Array(values))
            }
            // $enum->value
            Value::Object(case) => Ok(case.property(b"value").unwrap_or_default()),
            _ => Ok(Value::Null),
        }
    }

    /// `setValue()`: a backing value (or a list of them) is turned into
    /// its case first.
    pub fn set_value(&self, object: &dyn PhpObject, value: Value) -> Result<(), Thrown> {
        let value = match value {
            Value::Null => Value::Null,
            Value::Array(list) => {
                let mut cases = PhpArray::new();
                for (key, item) in list.iter() {
                    // fn (int|string|BackedEnum $item): BackedEnum => ...,
                    // which array_map() calls in coercive mode.
                    let item = Self::coerce_item(item).ok_or_else(|| {
                        Thrown::new(
                            "TypeError",
                            format!(
                                "{}::{{closure:{}::setValue():58}}(): Argument #1 ($item) must be of type BackedEnum|string|int, {} given",
                                Self::CLASS,
                                Self::CLASS,
                                value_name(item)
                            ),
                            0,
                        )
                    })?;
                    cases.insert(key.clone(), self.initialize_enum_value(object, item)?);
                }
                Value::Array(cases)
            }
            single => {
                if !Self::is_enum_input(&single) {
                    return Err(Thrown::new(
                        "TypeError",
                        format!(
                            "{}::initializeEnumValue(): Argument #2 ($value) must be of type BackedEnum|string|int, {} given",
                            Self::CLASS,
                            value_name(&single)
                        ),
                        0,
                    ));
                }
                self.initialize_enum_value(object, single)?
            }
        };

        self.original_reflection_property.set_value(object, value)
    }

    /// `int|string|BackedEnum` in coercive mode: a bool or an integral
    /// float is an int, another float or a `Stringable` object a string.
    fn coerce_item(value: &Value) -> Option<Value> {
        match value {
            Value::Int(_) | Value::String(_) => Some(value.clone()),
            Value::Object(object) if object.instance_of("BackedEnum") => Some(value.clone()),
            Value::Bool(b) => Some(Value::Int(i64::from(*b))),
            #[expect(
                clippy::cast_possible_truncation,
                reason = "an integral float in the int range is that int"
            )]
            Value::Float(f)
                if f.fract().classify() == std::num::FpCategory::Zero && f.abs() < 9.2e18 =>
            {
                Some(Value::Int(*f as i64))
            }
            Value::Float(_) | Value::Object(_) => {
                value.to_php_string_or_stringable().map(Value::String)
            }
            _ => None,
        }
    }

    /// `int|string|BackedEnum` under `strict_types`.
    fn is_enum_input(value: &Value) -> bool {
        match value {
            Value::Int(_) | Value::String(_) => true,
            Value::Object(object) => object.instance_of("BackedEnum"),
            _ => false,
        }
    }

    fn initialize_enum_value(&self, object: &dyn PhpObject, value: Value) -> Result<Value, Thrown> {
        if matches!(value, Value::Object(_)) {
            return Ok(value);
        }

        enum_from(&self.enum_type, &value, true).map_err(|e| {
            if e.class != "ValueError" {
                return e;
            }
            let mut thrown = mapping_exception::invalid_enum_value(
                object.class(),
                self.original_reflection_property.get_name(),
                &crate::utility::to_text(&value),
                &self.enum_type,
            );
            thrown.previous = Some(Box::new(e));
            thrown
        })
    }
}

impl PropertyAccessor for ReflectionEnumProperty {
    fn reflection(&self) -> &ReflectionProperty {
        &self.original_reflection_property
    }

    fn get_value(&self, object: &dyn PhpObject) -> Result<Value, Thrown> {
        Self::get_value(self, Some(object))
    }

    fn set_value(&self, object: &dyn PhpObject, value: Value) -> Result<(), Thrown> {
        Self::set_value(self, object, value)
    }
}
