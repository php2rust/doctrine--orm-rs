//! `AbstractHydrator`: what the hydrators share, the column information of
//! a result set mapping and the split of a row into per-alias data,
//! scalars and new objects.
//!
//! A result is read whole (the DBAL port fetches all rows), so the hydrators
//! take the rows instead of a statement. The `onClear` listener is not
//! registered: nothing can clear the entity manager between two rows of
//! one hydration. Enum fields of entities keep their backing values for the
//! object hydrators: the simple object hydrator checks them with
//! [`build_enum`] and the entities' enum property accessors build the
//! cases. Scalars, `NEW` arguments and the fields the array hydrator
//! gathers are built into cases here, as upstream's `gatherRowData()`
//! does.
//!
//! Upstream: doctrine/orm src/Internal/Hydration/AbstractHydrator.php src/Internal/Hydration/HydrationException.php src/Exception/MultipleSelectorsFoundException.php

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock, RwLock};

use php2rs_compatibility_tools::value as php_value;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};
use php2rs_doctrine_dbal::types::Type;

use crate::entity_manager_interface::EntityManagerInterface;
use crate::internal::type_provider_locator;
use crate::mapping::ClassMetadata;
use crate::poison::IgnorePoison;
use crate::query::ResultSetMapping;
use crate::utility::{key_text, to_text};

/// `HydrationException::class`.
pub const HYDRATION_EXCEPTION: &str = "Doctrine\\ORM\\Internal\\Hydration\\HydrationException";
/// `MultipleSelectorsFoundException::class`.
pub const MULTIPLE_SELECTORS_FOUND: &str =
    "Doctrine\\ORM\\Exception\\MultipleSelectorsFoundException";

pub(crate) fn hydration_exception(message: String) -> Thrown {
    Thrown::new(HYDRATION_EXCEPTION, message, 0)
}

/// `HydrationException::nonUniqueResult()`.
pub fn non_unique_result() -> Thrown {
    hydration_exception("The result returned by the query was not unique.".to_owned())
}

/// `HydrationException::parentObjectOfRelationNotFound()`.
pub fn parent_object_of_relation_not_found(alias: &str, parent_alias: &str) -> Thrown {
    hydration_exception(format!(
        "The parent object of entity result with alias '{alias}' was not found. The parent alias is '{parent_alias}'."
    ))
}

/// `HydrationException::emptyDiscriminatorValue()`.
pub fn empty_discriminator_value(dql_alias: &str) -> Thrown {
    hydration_exception(format!(
        "The DQL alias '{dql_alias}' contains an entity of an inheritance hierarchy with an empty discriminator value. This means that the database contains inconsistent data with an empty discriminator value in a table row."
    ))
}

/// `HydrationException::missingDiscriminatorColumn()`.
pub fn missing_discriminator_column(
    entity_name: &str,
    discr_column_name: &str,
    dql_alias: &str,
) -> Thrown {
    hydration_exception(format!(
        "The discriminator column \"{discr_column_name}\" is missing for \"{entity_name}\" using the DQL alias \"{dql_alias}\"."
    ))
}

/// `HydrationException::missingDiscriminatorMetaMappingColumn()`.
pub fn missing_discriminator_meta_mapping_column(
    entity_name: &str,
    discr_column_name: &str,
    dql_alias: &str,
) -> Thrown {
    hydration_exception(format!(
        "The meta mapping for the discriminator column \"{discr_column_name}\" is missing for \"{entity_name}\" using the DQL alias \"{dql_alias}\"."
    ))
}

/// `HydrationException::invalidDiscriminatorValue()`.
pub fn invalid_discriminator_value(discr_value: &str, discr_values: &[String]) -> Thrown {
    hydration_exception(format!(
        "The discriminator value \"{discr_value}\" is invalid. It must be one of \"{}\".",
        discr_values.join("\", \"")
    ))
}

/// `HydrationException::partialObjectHydrationDisallowed()`.
pub fn partial_object_hydration_disallowed() -> Thrown {
    hydration_exception(
        "Hydration of entity objects is not allowed when DQL PARTIAL keyword is used.".to_owned(),
    )
}

/// `MultipleSelectorsFoundException::create($selectors)`.
pub fn multiple_selectors_found(selectors: &[String]) -> Thrown {
    Thrown::new(
        MULTIPLE_SELECTORS_FOUND,
        format!(
            "Multiple selectors found: {}. Please select only one.",
            selectors.join(", ")
        ),
        0,
    )
}

/// Declares the hydration exception classes in persistence's class
/// registry.
pub(crate) fn register_classes() {
    use php2rs_doctrine_persistence::php_reflection::{ClassInfo, register_class};

    register_class(
        ClassInfo::class(HYDRATION_EXCEPTION)
            .extends("Exception")
            .implements("Doctrine\\ORM\\Exception\\ORMException"),
    );
    register_class(
        ClassInfo::class(MULTIPLE_SELECTORS_FOUND)
            .extends("LogicException")
            .implements("Doctrine\\ORM\\Exception\\ORMException"),
    );
}

/// `new $className(...$args)` for the class of a DQL `NEW` expression.
pub type NewObjectConstructor = Arc<dyn Fn(Vec<Value>) -> Result<Value, Thrown> + Send + Sync>;

fn new_object_classes() -> &'static RwLock<HashMap<String, NewObjectConstructor>> {
    static CLASSES: OnceLock<RwLock<HashMap<String, NewObjectConstructor>>> = OnceLock::new();
    CLASSES.get_or_init(Default::default)
}

/// Registers the constructor of a class a DQL `NEW` expression names: Rust
/// has no classes to instantiate by name (`ReflectionClass::newInstanceArgs()`).
pub fn register_new_object_class(class_name: &str, constructor: NewObjectConstructor) {
    let mut classes = new_object_classes().write().ignore_poison();
    classes.insert(class_name.trim_start_matches('\\').to_owned(), constructor);
}

/// `new $className(...$args)` with the arguments as PHP's
/// `ReflectionClass::newInstanceArgs($args)` gets them: a string key is a
/// named argument.
pub type NewObjectArgsConstructor = Arc<dyn Fn(&PhpArray) -> Result<Value, Thrown> + Send + Sync>;

fn new_object_args_classes() -> &'static RwLock<HashMap<String, NewObjectArgsConstructor>> {
    static CLASSES: OnceLock<RwLock<HashMap<String, NewObjectArgsConstructor>>> = OnceLock::new();
    CLASSES.get_or_init(Default::default)
}

/// Registers the constructor of a class a DQL `NEW` expression names, for
/// a constructor that takes named arguments (`NEW NAMED`): it gets the
/// arguments with their keys, positions or names.
pub fn register_new_object_class_with_arguments(
    class_name: &str,
    constructor: NewObjectArgsConstructor,
) {
    let mut classes = new_object_args_classes().write().ignore_poison();
    classes.insert(class_name.trim_start_matches('\\').to_owned(), constructor);
}

fn new_instance_args(class_name: &str, args: &PhpArray) -> Result<Value, Thrown> {
    let with_arguments = new_object_args_classes()
        .read()
        .ignore_poison()
        .get(class_name.trim_start_matches('\\'))
        .cloned();
    if let Some(constructor) = with_arguments {
        return constructor(args);
    }
    let constructor = new_object_classes()
        .read()
        .ignore_poison()
        .get(class_name.trim_start_matches('\\'))
        .cloned();
    match constructor {
        Some(constructor) => constructor(args.values().cloned().collect()),
        None => Err(Thrown::new(
            "ReflectionException",
            format!("Class \"{class_name}\" does not exist"),
            0,
        )),
    }
}

/// `buildEnum($value, $enumType)`: the case (or the cases of an array)
/// of a backed enum, `(int)` cast for an int-backed one.
pub fn build_enum(value: &Value, enum_type: &str) -> Result<Value, Thrown> {
    let class = php2rs_doctrine_persistence::php_reflection::class_info(enum_type)
        .filter(|c| c.kind() == php2rs_doctrine_persistence::php_reflection::ClassKind::Enum)
        .ok_or_else(|| {
            Thrown::new(
                "ReflectionException",
                format!("Class \"{enum_type}\" does not exist"),
                -1,
            )
        })?;
    let cases = class.cases();
    let is_int_backed = cases
        .first()
        .is_some_and(|case| matches!(case.property(b"value"), Some(Value::Int(_))));
    let from = |value: &Value| -> Result<Value, Thrown> {
        let value = if is_int_backed {
            Value::Int(php_value::ops::to_int(value))
        } else {
            value.clone()
        };
        match php_value::object::backed_enum_from(class.name(), cases, &value) {
            Some(Ok(case)) => Ok(Value::Object(case)),
            Some(Err(error)) => Err(Thrown::new(error.class(), error.message(), 0)),
            None => Err(Thrown::new(
                "Error",
                format!("Call to undefined method {}::from()", class.name()),
                0,
            )),
        }
    };
    if let Value::Array(values) = value {
        let mut cases = PhpArray::new();
        for (key, value) in values.iter() {
            cases.insert(key.clone(), from(value)?);
        }
        return Ok(Value::Array(cases));
    }
    from(value)
}

/// The kind of a result column (`hydrateColumnInfo()`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ColumnKind {
    /// A field of an entity.
    Field,
    /// An argument of a `NEW` object (also a scalar).
    NewObjectParameter,
    /// A scalar, type converted for the paginator
    /// (`FORCE_DBAL_TYPE_CONVERSION`), hydrated like a field of alias `''`.
    ForcedScalar,
    /// A scalar.
    Scalar,
    /// A meta column (a foreign key or a discriminator column).
    MetaColumn,
}

/// The cached information of a result column.
pub(crate) struct ColumnInfo {
    pub kind: ColumnKind,
    pub field_name: Key,
    pub ty: Option<Arc<dyn Type>>,
    pub dql_alias: String,
    pub is_identifier: bool,
    pub arg_index: Option<Key>,
    pub obj_index: Option<Key>,
    /// The discriminator column of the owner and the discriminator values
    /// of the declaring class and its subclasses.
    pub discriminator: Option<(String, HashSet<String>)>,
    /// `$this->rsm->enumMappings[$key] ?? null`.
    pub enum_type: Option<String>,
}

impl ColumnInfo {
    /// Whether the row's discriminator value belongs to another class than
    /// the one that declares the column.
    fn is_of_another_class(&self, row: &PhpArray) -> bool {
        self.discriminator
            .as_ref()
            .is_some_and(|(discr_column, values)| {
                row.get(&Key::from(discr_column.as_str()))
                    .is_some_and(|discr| !discr.is_null() && !values.contains(&to_text(discr)))
            })
    }
}

/// The columns of a DQL alias with their row keys.
type KeyedColumns = Vec<(Key, Arc<ColumnInfo>)>;

/// Columns of a result grouped by how they are hydrated, computed once from
/// the first row (`buildRowMapping()`).
#[derive(Default)]
struct RowMapping {
    identifiers: KeyedColumns,
    entities: Vec<(String, KeyedColumns)>,
    scalars: KeyedColumns,
    new_objects: KeyedColumns,
}

/// The identifier hashes of a row.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RowIds {
    /// `$gatheredRowId`: Dql-Alias => ID-Hash.
    pub id: HashMap<String, String>,
    /// `$gatheredNonemptyComponents`: DQL aliases with at least one non NULL
    /// identifier value.
    pub nonempty_components: HashSet<String>,
}

/// A row split into the data of each alias, the scalars and the new
/// objects (`gatherRow()`).
#[derive(Debug, Default)]
pub struct RowData {
    /// The data of each DQL alias, in the order the row names them; `None`
    /// when it is to be gathered on demand.
    pub(crate) data: Vec<(String, Option<PhpArray>)>,
    /// `$rowData['scalars']`.
    pub(crate) scalars: Option<PhpArray>,
    /// `$rowData['newObjects']`: the objects and the count of their
    /// arguments.
    pub(crate) new_objects: Vec<(Key, Value, usize)>,
}

/// The classes and the arguments of a row's new objects, by object index,
/// before the objects are built.
#[derive(Debug, Default)]
pub(crate) struct PendingNewObjects {
    classes: Vec<(Key, String)>,
    args: Vec<(Key, PhpArray)>,
}

impl PendingNewObjects {
    fn class_name(&self, obj_index: &Key) -> &str {
        self.classes
            .iter()
            .find(|(k, _)| k == obj_index)
            .map_or("", |(_, class_name)| class_name)
    }

    /// `$rowData['newObjects'][$objIndex]['args'][$argIndex] = $value`.
    fn set_argument(&mut self, obj_index: Key, arg_index: Key, value: Value) {
        if let Some((_, args)) = self.args.iter_mut().find(|(k, _)| *k == obj_index) {
            args.insert(arg_index, value);
        } else {
            let mut args = PhpArray::new();
            args.insert(arg_index, value);
            self.args.push((obj_index, args));
        }
    }
}

impl RowData {
    /// `$rowData['data'][$dqlAlias]`.
    pub fn entity_data_mut(&mut self, dql_alias: &str) -> Option<&mut PhpArray> {
        self.data
            .iter_mut()
            .find(|(alias, _)| alias == dql_alias)
            .and_then(|(_, data)| data.as_mut())
    }

    /// `$rowData['scalars']`.
    pub fn scalars_mut(&mut self) -> Option<&mut PhpArray> {
        self.scalars.as_mut()
    }
}

fn get_type(em: &dyn EntityManagerInterface, name: &str) -> Result<Arc<dyn Type>, Thrown> {
    type_provider_locator::from_connection(em.get_connection())
        .get(name)
        .map_err(|e| Thrown::new(e.class(), e.message(), 0))
}

/// The state every hydrator keeps: the entity manager, the result set
/// mapping, and the caches of column information and class metadata.
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent flags that mirror PHP's properties"
)]
pub(crate) struct Columns<'a> {
    pub em: &'a Arc<dyn EntityManagerInterface>,
    pub rsm: &'a ResultSetMapping,
    force_dbal_type_conversion: bool,
    cache: HashMap<String, Option<Arc<ColumnInfo>>>,
    row_mapping: Option<Arc<RowMapping>>,
    metadata_cache: HashMap<String, Arc<ClassMetadata>>,
    /// Whether the fields of the entities are built into enum cases (the
    /// array hydrator; the object hydrators' property accessors build
    /// them).
    build_field_enums: bool,
}

impl<'a> Columns<'a> {
    pub fn new(
        em: &'a Arc<dyn EntityManagerInterface>,
        rsm: &'a ResultSetMapping,
        force_dbal_type_conversion: bool,
    ) -> Self {
        Self {
            em,
            rsm,
            force_dbal_type_conversion,
            cache: HashMap::new(),
            row_mapping: None,
            metadata_cache: HashMap::new(),
            build_field_enums: false,
        }
    }

    /// Builds the enum fields of the entities into their cases (the array
    /// hydrator's data).
    pub fn set_build_field_enums(&mut self, build: bool) {
        self.build_field_enums = build;
    }

    /// `if ($value !== null && isset($cacheKeyInfo['enumType']))
    /// $value = $this->buildEnum($value, $cacheKeyInfo['enumType'])`.
    fn enum_value(info: &ColumnInfo, value: Value) -> Result<Value, Thrown> {
        match &info.enum_type {
            Some(enum_type) if !value.is_null() => build_enum(&value, enum_type),
            _ => Ok(value),
        }
    }

    /// `getClassMetadata($className)`.
    pub fn get_class_metadata(&mut self, class_name: &str) -> Result<Arc<ClassMetadata>, Thrown> {
        if let Some(class) = self.metadata_cache.get(class_name) {
            return Ok(class.clone());
        }
        let class = self.em.get_class_metadata(class_name)?;
        self.metadata_cache
            .insert(class_name.to_owned(), class.clone());
        Ok(class)
    }

    fn convert(&self, ty: Option<&Arc<dyn Type>>, value: &Value) -> Result<Value, Thrown> {
        match ty {
            Some(ty) => ty
                .convert_to_php_value(value, self.em.get_platform())
                .map_err(|e| crate::exception::from_conversion(&e)),
            None => Ok(value.clone()),
        }
    }

    /// `hydrateColumnInfo($key)`.
    pub fn hydrate_column_info(&mut self, key: &str) -> Result<Option<Arc<ColumnInfo>>, Thrown> {
        if let Some(info) = self.cache.get(key) {
            return Ok(info.clone());
        }
        let info = self.column_info(key)?.map(Arc::new);
        self.cache.insert(key.to_owned(), info.clone());
        Ok(info)
    }

    fn column_info(&mut self, key: &str) -> Result<Option<ColumnInfo>, Thrown> {
        let rsm = self.rsm;
        let em = self.em.as_ref();
        let type_of = |key: &str| -> Result<Option<Arc<dyn Type>>, Thrown> {
            rsm.type_mappings
                .get(key)
                .map(|t| get_type(em, t))
                .transpose()
        };
        // NOTE: Most of the times it's a field mapping, so keep it first!!!
        if let Some(field_name) = rsm.field_mappings.get(key) {
            let declaring = rsm.declaring_classes.get(key).cloned().unwrap_or_default();
            let class = self.get_class_metadata(&declaring)?;
            let owner = rsm.column_owner_map.get(key).cloned().unwrap_or_default();
            let (is_identifier, type_name, has_parents, discriminator_value, sub_classes) = {
                let info = class.read();
                let mapping = info.field_mappings.get(field_name).ok_or_else(|| {
                    Thrown::new("Error", format!("Undefined array key \"{field_name}\""), 0)
                })?;
                (
                    info.identifier.contains(field_name),
                    mapping.r#type.clone(),
                    !info.parent_classes.is_empty(),
                    to_text(&info.discriminator_value),
                    info.sub_classes.clone(),
                )
            };
            let mut column = ColumnInfo {
                kind: ColumnKind::Field,
                field_name: Key::from(field_name.as_str()),
                ty: Some(get_type(em, &type_name)?),
                dql_alias: owner.clone(),
                is_identifier,
                arg_index: None,
                obj_index: None,
                discriminator: None,
                enum_type: rsm.enum_mappings.get(key).cloned(),
            };
            // the current discriminator value must be saved in order to
            // disambiguate fields hydration, should there be field name
            // collisions
            if has_parents && let Some(discr_column) = rsm.discriminator_columns.get(&owner) {
                let mut values = HashSet::from([discriminator_value]);
                for sub_class in sub_classes {
                    let sub = self.get_class_metadata(&sub_class)?;
                    values.insert(to_text(&sub.read().discriminator_value));
                }
                column.discriminator = Some((discr_column.clone(), values));
            }
            return Ok(Some(column));
        }

        let key_k = Key::from(key);
        if let Some(Value::Array(mapping)) = rsm.new_object_mappings.get(&key_k) {
            // WARNING: A NEW object is also a scalar, so it must be
            // declared before!
            let index = |name: &str| mapping.get(&Key::from(name)).and_then(Key::from_value);
            return Ok(Some(ColumnInfo {
                kind: ColumnKind::NewObjectParameter,
                field_name: rsm.scalar_mappings.get(key).cloned().unwrap_or(Key::Int(0)),
                ty: type_of(key)?,
                dql_alias: String::new(),
                is_identifier: false,
                arg_index: index("argIndex"),
                obj_index: index("objIndex"),
                discriminator: None,
                enum_type: rsm.enum_mappings.get(key).cloned(),
            }));
        }

        if let Some(field_name) = rsm.scalar_mappings.get(key) {
            return Ok(Some(ColumnInfo {
                kind: if self.force_dbal_type_conversion {
                    ColumnKind::ForcedScalar
                } else {
                    ColumnKind::Scalar
                },
                field_name: field_name.clone(),
                ty: type_of(key)?,
                dql_alias: String::new(),
                is_identifier: false,
                arg_index: None,
                obj_index: None,
                discriminator: None,
                enum_type: rsm.enum_mappings.get(key).cloned(),
            }));
        }

        if let Some(field_name) = rsm.meta_mappings.get(key) {
            // Meta column (has meaning in relational schema only, i.e.
            // foreign keys or discriminator columns).
            let dql_alias = rsm.column_owner_map.get(key).cloned().unwrap_or_default();
            // Cache metadata fetch
            if let Some(class_name) = rsm.alias_map.get(&dql_alias) {
                self.get_class_metadata(class_name)?;
            }
            return Ok(Some(ColumnInfo {
                kind: ColumnKind::MetaColumn,
                field_name: Key::from(field_name.as_str()),
                ty: type_of(key)?,
                dql_alias: dql_alias.clone(),
                is_identifier: rsm
                    .is_identifier_column
                    .get(&dql_alias)
                    .is_some_and(|columns| columns.contains_key(key)),
                arg_index: None,
                obj_index: None,
                discriminator: None,
                enum_type: rsm.enum_mappings.get(key).cloned(),
            }));
        }

        // this column is a left over, maybe from a LIMIT query hack for
        // example in Oracle or DB2 maybe from an additional column that
        // has not been defined in a NativeQuery ResultSetMapping.
        Ok(None)
    }

    /// `gatherRow($data)` of a hydrator whose `hydrateNestedEntity()` gives
    /// the data itself.
    pub fn gather_row(
        &mut self,
        row: &PhpArray,
        id_template: &HashMap<String, String>,
    ) -> Result<(RowData, RowIds), Thrown> {
        let (row_data, pending, ids) = self.gather_row_parts(row, id_template, false)?;
        Ok((self.finish_row_data(row_data, pending, &[])?, ids))
    }

    /// `buildRowMapping($data)`: groups the columns of a result row by how
    /// they are hydrated, so that the column information is looked up once
    /// per result instead of once per row.
    fn row_mapping(&mut self, row: &PhpArray) -> Result<Arc<RowMapping>, Thrown> {
        if let Some(mapping) = &self.row_mapping {
            return Ok(mapping.clone());
        }
        let mut mapping = RowMapping::default();
        for column in row.keys() {
            let Some(info) = self.hydrate_column_info(&key_text(column))? else {
                continue;
            };
            match info.kind {
                ColumnKind::NewObjectParameter => mapping.new_objects.push((column.clone(), info)),
                ColumnKind::Scalar => mapping.scalars.push((column.clone(), info)),
                ColumnKind::Field | ColumnKind::MetaColumn | ColumnKind::ForcedScalar => {
                    if info.is_identifier {
                        mapping.identifiers.push((column.clone(), info.clone()));
                    }
                    let entry = (column.clone(), info);
                    match mapping
                        .entities
                        .iter_mut()
                        .find(|(alias, _)| *alias == entry.1.dql_alias)
                    {
                        Some((_, columns)) => columns.push(entry),
                        None => mapping
                            .entities
                            .push((entry.1.dql_alias.clone(), vec![entry])),
                    }
                }
            }
        }
        Ok(self.row_mapping.insert(Arc::new(mapping)).clone())
    }

    /// `gatherRowIdentifiers($data)`.
    fn gather_row_identifiers(
        mapping: &RowMapping,
        row: &PhpArray,
        id_template: &HashMap<String, String>,
    ) -> RowIds {
        let mut ids = RowIds {
            id: id_template.clone(),
            nonempty_components: HashSet::new(),
        };
        for (column, info) in &mapping.identifiers {
            let Some(value) = row.get(column).filter(|value| !value.is_null()) else {
                continue;
            };
            if info.is_of_another_class(row) {
                continue;
            }
            let id = ids.id.entry(info.dql_alias.clone()).or_default();
            id.push('|');
            id.push_str(&to_text(value));
            ids.nonempty_components.insert(info.dql_alias.clone());
        }
        ids
    }

    /// `gatherEntityRowData($data, $dqlAlias)`: gathers the fields (name =>
    /// value) of the given DQL alias from a row of the result set.
    pub fn gather_entity_row_data(
        &mut self,
        row: &PhpArray,
        dql_alias: &str,
    ) -> Result<PhpArray, Thrown> {
        let mapping = self.row_mapping(row)?;
        let columns = mapping
            .entities
            .iter()
            .find(|(alias, _)| alias == dql_alias)
            .map_or(&[][..], |(_, columns)| columns);
        let mut entity_data = PhpArray::with_capacity(columns.len());
        for (column, info) in columns {
            // If there are field name collisions in the child class, then
            // we need to only hydrate if we are looking at the correct
            // discriminator value
            if info.is_of_another_class(row) {
                continue;
            }

            // in an inheritance hierarchy the same field could be defined
            // several times. We overwrite this value so long we don't have
            // a non-null value, that value we keep. Per definition it
            // cannot be that a field is defined several times and has
            // several values.
            if entity_data
                .get(&info.field_name)
                .is_some_and(|v| !v.is_null())
            {
                continue;
            }

            let value = row.get(column).unwrap_or(&Value::Null);
            let mut value = self.convert(info.ty.as_ref(), value)?;
            if self.build_field_enums || info.kind == ColumnKind::ForcedScalar {
                value = Self::enum_value(info, value)?;
            }
            entity_data.insert(info.field_name.clone(), value);
        }
        Ok(entity_data)
    }

    /// The first part of `doGatherRow()`: the row split into the data of
    /// each alias (`None` for each with `lazy_entity_data`) and the scalars,
    /// and the arguments of the new objects ([`Self::finish_row_data`]
    /// builds the objects; the object hydrator hydrates the nested entities
    /// in between, asynchronously).
    pub(crate) fn gather_row_parts(
        &mut self,
        row: &PhpArray,
        id_template: &HashMap<String, String>,
        lazy_entity_data: bool,
    ) -> Result<(RowData, PendingNewObjects, RowIds), Thrown> {
        let mapping = self.row_mapping(row)?;
        let rsm = self.rsm;
        let mut row_data = RowData::default();

        // The classes of the new objects, by object index.
        let mut classes: Vec<(Key, String)> = rsm
            .new_object
            .iter()
            .map(|(k, v)| (k.clone(), to_text(v)))
            .collect();
        for mapping in rsm.new_object_mappings.values() {
            if let Value::Array(mapping) = mapping
                && let Some(obj_index) = mapping
                    .get(&Key::from("objIndex"))
                    .and_then(Key::from_value)
                && !classes.iter().any(|(k, _)| *k == obj_index)
            {
                let class_name = mapping.get(&Key::from("className")).map_or_default(to_text);
                classes.push((obj_index, class_name));
            }
        }
        let mut pending = PendingNewObjects {
            args: classes
                .iter()
                .map(|(k, _)| (k.clone(), PhpArray::new()))
                .collect(),
            classes,
        };

        let ids = Self::gather_row_identifiers(&mapping, row, id_template);

        for (column, info) in &mapping.new_objects {
            let value = row.get(column).unwrap_or(&Value::Null);
            let value = Self::enum_value(info, self.convert(info.ty.as_ref(), value)?)?;
            let obj_index = info.obj_index.clone().unwrap_or(Key::Int(0));
            let arg_index = info.arg_index.clone().unwrap_or(Key::Int(0));
            pending.set_argument(obj_index, arg_index, value);
        }

        for (column, info) in &mapping.scalars {
            let value = row.get(column).unwrap_or(&Value::Null);
            let value = Self::enum_value(info, self.convert(info.ty.as_ref(), value)?)?;
            row_data
                .scalars
                .get_or_insert_with(PhpArray::new)
                .insert(info.field_name.clone(), value);
        }

        for (dql_alias, _) in &mapping.entities {
            let data = if lazy_entity_data {
                None
            } else {
                Some(self.gather_entity_row_data(row, dql_alias)?)
            };
            row_data.data.push((dql_alias.clone(), data));
        }

        Ok((row_data, pending, ids))
    }

    /// The DQL aliases of the entities that are arguments of a `NEW`
    /// expression in this row (`$rowData['data'][$argAlias]` of
    /// `nestedNewObjectArguments`), in the order of the arguments: the
    /// data `hydrateNestedEntity()` gets.
    pub(crate) fn nested_entity_aliases(
        &self,
        row_data: &RowData,
        pending: &PendingNewObjects,
    ) -> Vec<String> {
        let mut aliases: Vec<String> = Vec::new();
        for argument in self.rsm.nested_new_object_arguments.values() {
            let Value::Array(argument) = argument else {
                continue;
            };
            let arg_alias = argument.get(&Key::from("argAlias")).map_or_default(to_text);
            let arg_alias_key = Key::from_bytes(arg_alias.as_bytes());
            if pending.args.iter().any(|(k, _)| *k == arg_alias_key) {
                continue;
            }
            if row_data.data.iter().any(|(a, _)| *a == arg_alias) && !aliases.contains(&arg_alias) {
                aliases.push(arg_alias);
            }
        }
        aliases
    }

    /// The rest of `doGatherRow()`: the nested new objects and entities
    /// of the `NEW` arguments, then the new objects. `nested_entities`
    /// holds what `hydrateNestedEntity()` gave for each DQL alias
    /// [`Self::nested_entity_aliases`] names (the data itself when it is
    /// missing, as the base hydrator gives it).
    pub(crate) fn finish_row_data(
        &self,
        mut row_data: RowData,
        mut pending: PendingNewObjects,
        nested_entities: &[(String, Value)],
    ) -> Result<RowData, Thrown> {
        let rsm = self.rsm;

        // The nested new objects and entities of the `NEW` arguments.
        let mut nested_entity_aliases: Vec<String> = Vec::new();
        for argument in rsm.nested_new_object_arguments.values() {
            let Value::Array(argument) = argument else {
                continue;
            };
            let field = |name: &str| {
                argument
                    .get(&Key::from(name))
                    .cloned()
                    .unwrap_or(Value::Null)
            };
            let owner_index = Key::from_value(&field("ownerIndex")).unwrap_or(Key::Int(0));
            let arg_index = Key::from_value(&field("argIndex")).unwrap_or(Key::Int(0));
            let arg_alias = to_text(&field("argAlias"));
            let arg_alias_key = Key::from_bytes(arg_alias.as_bytes());

            let nested_value = if let Some(position) =
                pending.args.iter().position(|(k, _)| *k == arg_alias_key)
            {
                let (_, mut args) = pending.args.remove(position);
                args.ksort();
                new_instance_args(pending.class_name(&arg_alias_key), &args)?
            } else if let Some(position) = row_data.data.iter().position(|(a, _)| *a == arg_alias) {
                if !nested_entity_aliases.contains(&arg_alias) {
                    nested_entity_aliases.push(arg_alias.clone());
                }
                nested_entities
                    .iter()
                    .find(|(alias, _)| *alias == arg_alias)
                    .map_or_else(
                        || Value::Array(row_data.data[position].1.clone().unwrap_or_default()),
                        |(_, entity)| entity.clone(),
                    )
            } else {
                return Err(Thrown::new(
                    "LogicException",
                    format!("{arg_alias} does not exist"),
                    0,
                ));
            };
            pending.set_argument(owner_index, arg_index, nested_value);
        }
        row_data
            .data
            .retain(|(alias, _)| !nested_entity_aliases.contains(alias));

        for (obj_index, mut args) in std::mem::take(&mut pending.args) {
            args.ksort();
            let count = args.len();
            let obj = new_instance_args(pending.class_name(&obj_index), &args)?;
            row_data.new_objects.push((obj_index, obj, count));
        }

        Ok(row_data)
    }

    /// `gatherScalarRow($data)`.
    pub fn gather_scalar_row(&mut self, row: &PhpArray) -> Result<PhpArray, Thrown> {
        let mut row_data = PhpArray::new();
        for (key, value) in row.iter() {
            let key = key_text(key);
            let Some(info) = self.hydrate_column_info(&key)? else {
                continue;
            };
            let mut field_name = info.field_name.clone();
            let mut value = value.clone();

            // WARNING: BC break! We know this is the desired behavior to
            // type convert values, but this erroneous behavior exists
            // since 2.0 and we're forced to keep compatibility.
            if !matches!(
                info.kind,
                ColumnKind::Scalar | ColumnKind::NewObjectParameter
            ) {
                value = self.convert(info.ty.as_ref(), &value)?;
                let name = format!("{}_{}", info.dql_alias, key_text(&field_name));
                field_name = Key::from_bytes(name.as_bytes());
            }
            row_data.insert(field_name, value);
        }
        Ok(row_data)
    }
}

/// `$row[$column]` as an array key.
pub(crate) fn row_key(row: &PhpArray, column: &str) -> Key {
    value_key(row.get(&Key::from(column)).unwrap_or(&Value::Null))
}

/// A result value as an array key (PHP's key coercion of
/// `$result[$value]`).
fn value_key(value: &Value) -> Key {
    match value {
        Value::Int(i) => Key::Int(*i),
        Value::Bool(b) => Key::Int(i64::from(*b)),
        #[allow(clippy::cast_possible_truncation, reason = "PHP truncates a float key")]
        Value::Float(f) => Key::Int(*f as i64),
        other => Key::from_bytes(to_text(other).as_bytes()),
    }
}
