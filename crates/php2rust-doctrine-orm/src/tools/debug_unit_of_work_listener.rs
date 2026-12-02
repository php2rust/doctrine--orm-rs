//! `DebugUnitOfWorkListener`: use this logger to dump the identity map
//! during the onFlush event. This is useful for debugging weird
//! `UnitOfWork` behavior with complex operations.
//!
//! The stream is `php://output` (or `php://stdout`, `php://stderr`) or a
//! file that `fopen($file, 'xb+')` creates, so it must not exist. The
//! object ids are the port's `spl_object_id()` (the object's address).
//! `getEntityState()` runs through `run_now()`.
//!
//! Upstream: doctrine/orm src/Tools/DebugUnitOfWorkListener.php

use std::any::Any;
use std::fs::OpenOptions;
use std::io::Write;

use php_value::{Object, Thrown, Value};
use php2rust_doctrine_collections::ReadableCollection;
use php2rust_doctrine_event_manager::{EventArgs, EventListener, ListenerError};

use crate::collection_object::CollectionRef;
use crate::entity_manager_interface::EntityManagerInterface;
use crate::event::{self, ManagerEventArgs};
use crate::events;
use crate::internal::object_id;
use crate::mapping::property_value::value_name;
use crate::run_now::run_now;
use crate::unit_of_work::{self, UnitOfWork};
use crate::utility::to_text;

/// `Doctrine\ORM\Tools\DebugUnitOfWorkListener`.
#[derive(Debug, Clone)]
pub struct DebugUnitOfWorkListener {
    file: String,
    context: String,
}

impl Default for DebugUnitOfWorkListener {
    fn default() -> Self {
        Self::new("php://output", "")
    }
}

/// `fopen($this->file, 'xb+')`; `None` for `false`.
fn open(file: &str) -> Option<Box<dyn Write>> {
    match file {
        "php://output" | "php://stdout" => Some(Box::new(std::io::stdout())),
        "php://stderr" => Some(Box::new(std::io::stderr())),
        path => OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(path)
            .ok()
            .map(|f| Box::new(f) as Box<dyn Write>),
    }
}

/// `fwrite($fh, $text)`: PHP's `fwrite()` reports a failed write with
/// `false`, which the listener does not read.
fn fwrite(fh: &mut dyn Write, text: &str) {
    if fh.write_all(text.as_bytes()).is_err() {
        // fwrite() gave false.
    }
}

/// `ReflectionObject::getShortName()`, or `gettype()`.
fn get_type(var: &Value) -> String {
    match var {
        Value::Object(object) => {
            let class = object.class();
            class.rsplit('\\').next().unwrap_or(class).to_owned()
        }
        Value::Null => "NULL".to_owned(),
        Value::Bool(_) => "boolean".to_owned(),
        Value::Int(_) => "integer".to_owned(),
        Value::Float(_) => "double".to_owned(),
        Value::String(_) => "string".to_owned(),
        Value::Array(_) => "array".to_owned(),
        _ => "unknown type".to_owned(),
    }
}

impl DebugUnitOfWorkListener {
    /// The PHP class name.
    pub const CLASS: &str = "Doctrine\\ORM\\Tools\\DebugUnitOfWorkListener";

    /// Pass a stream and context information for the debugging session.
    ///
    /// The stream can be `php://output` to print to the screen.
    pub fn new(file: impl Into<String>, context: impl Into<String>) -> Self {
        Self {
            file: file.into(),
            context: context.into(),
        }
    }

    /// `onFlush()`.
    pub fn on_flush(&self, args: &ManagerEventArgs) -> Result<(), Thrown> {
        self.dump_identity_map(args.get_object_manager().as_ref())
    }

    /// Dumps the contents of the identity map into a stream.
    pub fn dump_identity_map(&self, em: &dyn EntityManagerInterface) -> Result<(), Thrown> {
        let uow = em.get_unit_of_work();
        let identity_map = uow.get_identity_map();

        let Some(mut fh) = open(&self.file) else {
            return Err(Thrown::new(
                "TypeError",
                "fwrite(): Argument #1 ($stream) must be of type resource, bool given",
                0,
            ));
        };
        let fh = fh.as_mut();

        if identity_map.is_empty() {
            fwrite(
                fh,
                &format!("Flush Operation [{}] - Empty identity map.\n", self.context),
            );
            return Ok(());
        }

        fwrite(
            fh,
            &format!(
                "Flush Operation [{}] - Dumping identity map:\n",
                self.context
            ),
        );
        for (class_name, map) in &identity_map {
            fwrite(fh, &format!("Class: {class_name}\n"));
            for (_, entity) in map {
                fwrite(
                    fh,
                    &format!(
                        " Entity: {} {}\n",
                        Self::get_id_string(entity, uow)?,
                        object_id(entity)
                    ),
                );
                fwrite(fh, "  Associations:\n");

                let cm = em.get_class_metadata(class_name)?;
                let associations: Vec<(String, bool)> = cm
                    .read()
                    .association_mappings
                    .iter()
                    .map(|(field, assoc)| (field.to_owned(), assoc.is_to_one()))
                    .collect();
                for (field, is_to_one) in associations {
                    fwrite(fh, &format!("   {field} "));
                    let value = cm.read().get_field_value(entity, &field)?;
                    if is_to_one {
                        match &value {
                            Value::Null => fwrite(fh, " NULL\n"),
                            Value::Object(object) => {
                                if uow.is_uninitialized_object(&value) {
                                    fwrite(fh, "[PROXY] ");
                                }
                                fwrite(
                                    fh,
                                    &format!(
                                        "{} {}\n",
                                        Self::get_id_string(object, uow)?,
                                        object_id(object)
                                    ),
                                );
                            }
                            other => return Err(Self::not_an_object(other)),
                        }
                        continue;
                    }

                    if matches!(value, Value::Null) {
                        fwrite(fh, " NULL\n");
                        continue;
                    }
                    let collection = CollectionRef::of(&value);
                    let uninitialized = match &collection {
                        Some(CollectionRef::Persistent(c)) => {
                            (!c.is_initialized()).then(|| c.unwrap())
                        }
                        _ => None,
                    };
                    let elements = if let Some(elements) = uninitialized {
                        fwrite(
                            fh,
                            &format!("[PROXY] {} unknown element size\n", get_type(&value)),
                        );
                        elements
                    } else {
                        let (count, elements) = match (collection, &value) {
                            (Some(mut c), _) => (c.count()?, c.to_array()?),
                            (None, Value::Array(array)) => (array.len(), array.clone()),
                            (None, other) => {
                                return Err(Thrown::new(
                                    "TypeError",
                                    format!(
                                        "count(): Argument #1 ($value) must be of type Countable|array, {} given",
                                        value_name(other)
                                    ),
                                    0,
                                ));
                            }
                        };
                        fwrite(
                            fh,
                            &format!("[INITIALIZED] {} {count} elements\n", get_type(&value)),
                        );
                        elements
                    };
                    for obj in elements.values() {
                        let Value::Object(obj) = obj else {
                            return Err(Self::not_an_object(obj));
                        };
                        fwrite(
                            fh,
                            &format!(
                                "    {} {}\n",
                                Self::get_id_string(obj, uow)?,
                                object_id(obj)
                            ),
                        );
                    }
                }
            }
        }

        Ok(())
    }

    fn not_an_object(value: &Value) -> Thrown {
        Thrown::new(
            "TypeError",
            format!(
                "{}::getIdString(): Argument #1 ($entity) must be of type object, {} given",
                Self::CLASS,
                value_name(value)
            ),
            0,
        )
    }

    fn get_id_string(entity: &Object, uow: &UnitOfWork) -> Result<String, Thrown> {
        let mut idstring = if uow.is_in_identity_map(entity)? {
            let ids = uow.get_entity_identifier(entity)?;
            let mut idstring = String::new();
            for (k, v) in ids.iter() {
                idstring.push_str(&format!("{}={}", to_text(&k.to_value()), to_text(v)));
            }
            idstring
        } else {
            "NEWOBJECT ".to_owned()
        };

        let state = run_now(uow.get_entity_state(entity))?;
        match state {
            unit_of_work::STATE_NEW => idstring.push_str(" [NEW]"),
            unit_of_work::STATE_REMOVED => idstring.push_str(" [REMOVED]"),
            unit_of_work::STATE_MANAGED => idstring.push_str(" [MANAGED]"),
            unit_of_work::STATE_DETACHED => idstring.push_str(" [DETACHED]"),
            _ => {}
        }

        Ok(idstring)
    }
}

/// `onFlush`, as a listener of the entity manager's event manager.
impl EventListener for DebugUnitOfWorkListener {
    fn call(&self, event_name: &str, event_args: &dyn EventArgs) -> Result<(), ListenerError> {
        if event_name != events::ON_FLUSH {
            return Err(Thrown::new(
                "Error",
                format!("Call to undefined method {}::{event_name}()", Self::CLASS),
                0,
            )
            .into());
        }
        let args = (event_args as &dyn Any)
            .downcast_ref::<ManagerEventArgs>()
            .filter(|args| args.class() == event::ON_FLUSH_EVENT_ARGS)
            .ok_or_else(|| {
                Thrown::new(
                    "TypeError",
                    format!(
                        "{}::onFlush(): Argument #1 ($args) must be of type {}",
                        Self::CLASS,
                        event::ON_FLUSH_EVENT_ARGS
                    ),
                    0,
                )
            })?;
        Ok(self.on_flush(args)?)
    }
}
