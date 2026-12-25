//! `ExperimentalSchemaTool`: the schema of a set of classes, built with
//! DBAL's schema editor API (`Configuration::setUseSchemaEditorApi(true)`).
//!
//! What is the same in both schema tools is written once, in
//! [`SchemaTool`].
//!
//! Upstream: doctrine/orm src/Tools/ExperimentalSchemaTool.php

use std::collections::HashSet;
use std::sync::Arc;

use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};
use php2rs_doctrine_dbal::platforms::SQLServerPlatform;
use php2rs_doctrine_dbal::schema::{
    Column, ColumnEditor, ForeignKeyConstraint, Index, IndexEditor, IndexType, IndexedColumn,
    PrimaryKeyConstraint, Schema, SchemaConfig, Sequence, Table, TableEditor,
};

use super::schema_tool::{
    AddedFk, SchemaTool, dbal, extract_foreign_key_name, gather_column_options,
    is_index_redundant_for_unique_constraint, missing_column, sequence_option,
};
use crate::event;
use crate::internal::name_parser::{parse_optionally_qualified_name, parse_unqualified_name};
use crate::mapping::{
    AssociationMapping, ClassMetadata, ClassMetadataInfo, FieldMapping, JoinColumnMapping,
};
use crate::tools::event::{GenerateSchemaEventArgs, GenerateSchemaTableEventArgs};
use crate::tools::tool_events;
use crate::utility::{key_text, to_text};

/// The platform options that a [`ColumnEditor`] has a setter for.
const EDITOR_PLATFORM_OPTIONS: [&str; 6] = [
    "charset",
    "collation",
    "min",
    "max",
    "enumType",
    SQLServerPlatform::OPTION_DEFAULT_CONSTRAINT_NAME,
];

fn invalid_argument(message: &str) -> Thrown {
    Thrown::new("InvalidArgumentException", message, 0)
}

/// `$options[$name] ?? null`.
fn option<'o>(options: &'o PhpArray, name: &str) -> Option<&'o Value> {
    options.get(&name.into()).filter(|value| !value.is_null())
}

fn int_option(options: &PhpArray, name: &str) -> Option<i64> {
    match option(options, name)? {
        Value::Int(value) => Some(*value),
        value => to_text(value).parse().ok(),
    }
}

fn text_option(options: &PhpArray, name: &str) -> Option<String> {
    option(options, name).map(to_text)
}

fn array_option(options: &PhpArray, name: &str) -> PhpArray {
    match option(options, name) {
        Some(Value::Array(array)) => array.clone(),
        _ => PhpArray::new(),
    }
}

/// `is_numeric($indexName) ? null : $indexName`.
fn index_name(key: &Key) -> Option<String> {
    match key {
        Key::Int(_) => None,
        Key::Str(_) => Some(key_text(key)),
    }
}

/// `getTableKey($quotedTableName)`.
fn table_key(quoted_table_name: &str) -> Result<String, Thrown> {
    Ok(parse_optionally_qualified_name(quoted_table_name)?.to_string())
}

fn composite_name(table_key: &str, local_columns: &[String]) -> String {
    format!("{table_key}.{}", local_columns.concat())
}

/// The table being built.
struct TableBuilder {
    /// The quoted name of the table.
    name: String,
    editor: TableEditor,
    column_names: HashSet<String>,
    /// The unique indexes declared on the table through unique constraints.
    /// Ordinary indexes made redundant by those are not created in the first
    /// place. A join table has none.
    unique_indexes: Vec<Index>,
}

impl TableBuilder {
    fn new(name: String, schema_config: &SchemaConfig, options: PhpArray) -> Result<Self, Thrown> {
        let editor = Table::editor()
            .set_name(parse_optionally_qualified_name(&name)?)
            .set_configuration(schema_config.to_table_configuration())
            .set_options(options);
        Ok(Self {
            name,
            editor,
            column_names: HashSet::new(),
            unique_indexes: Vec::new(),
        })
    }

    fn edit(&mut self, edit: impl FnOnce(TableEditor) -> TableEditor) {
        self.editor = edit(std::mem::take(&mut self.editor));
    }

    /// Whether an index on the table being built is made redundant by one of
    /// the table's unique constraints.
    fn is_redundant_for_unique_indexes(&self, candidate: &Index) -> bool {
        self.unique_indexes
            .iter()
            .any(|unique_index| is_index_redundant_for_unique_constraint(candidate, unique_index))
    }

    fn add_index(&mut self, column_names: &[String]) -> Result<(), Thrown> {
        let candidate = simple_index("tmp", column_names, false, &PhpArray::new())?;
        if self.is_redundant_for_unique_indexes(&candidate) {
            return Ok(());
        }

        let mut index = Index::editor();
        for column_name in column_names {
            index = index.add_column(indexed_column(column_name, None)?);
        }

        self.edit(|table| table.add_index(index));
        Ok(())
    }

    fn add_unique_index(
        &mut self,
        column_names: &[String],
        name: Option<&str>,
        options: &PhpArray,
    ) -> Result<(), Thrown> {
        // A unique constraint declared on the table replaces simple unique
        // indexes on the same columns (e.g. from "unique: true" on a column).
        // Constraints themselves are added through this method too.
        if name.is_none()
            && self.is_redundant_for_unique_indexes(&simple_index(
                "tmp",
                column_names,
                true,
                options,
            )?)
        {
            return Ok(());
        }

        let mut index = Index::editor().set_type(IndexType::Unique);
        if let Some(name) = name {
            index = index.set_name(Some(parse_unqualified_name(name)?));
        }

        let lengths = array_option(options, "lengths");
        for (position, column_name) in (0_i64..).zip(column_names) {
            let length = match lengths.get(&Key::Int(position)) {
                Some(Value::Int(length)) => Some(*length),
                _ => None,
            };
            index = index.add_column(indexed_column(column_name, length)?);
        }

        if let Some(predicate) = text_option(options, "where") {
            index = index.set_predicate(Some(&predicate));
        }

        self.edit(|table| table.add_index(index));
        Ok(())
    }

    fn add_column(
        &mut self,
        name: &str,
        type_name: &str,
        options: &PhpArray,
    ) -> Result<(), Thrown> {
        let editor = Column::editor()
            .set_name(parse_unqualified_name(name)?)
            .set_type_name(type_name);
        let mut column = set_column_options(editor, options)
            .create()
            .map_err(|e| dbal(&e))?;

        for (key, value) in array_option(options, "platformOptions").iter() {
            let key = key_text(key);
            if key == "version" || EDITOR_PLATFORM_OPTIONS.contains(&key.as_str()) {
                continue;
            }
            crate::deprecations::trigger("https://github.com/doctrine/orm/pull/12733", || {
                format!(
                    "Passing the custom platform option \"{key}\" through the \"options\" of a mapping is deprecated and will not be supported with DBAL 5, which removes column platform options."
                )
            });

            // ColumnEditor has no setter for custom platform options
            column.set_platform_option(&key, value.clone());
        }

        self.edit(|table| table.add_column(column));
        Ok(())
    }

    fn modify_column(&mut self, column_name: &str, options: &PhpArray) -> Result<(), Thrown> {
        let name = parse_unqualified_name(column_name)?;
        self.edit(|table| table.modify_column(&name, |column| set_column_options(column, options)));
        Ok(())
    }

    fn add_primary_key_constraint(&mut self, column_names: &[String]) -> Result<(), Thrown> {
        let column_names = column_names
            .iter()
            .map(|column_name| parse_unqualified_name(column_name))
            .collect::<Result<_, _>>()?;
        let constraint =
            PrimaryKeyConstraint::new(None, column_names, true).map_err(|e| dbal(&e))?;
        self.edit(|table| table.add_primary_key_constraint(constraint));
        Ok(())
    }

    fn create(self) -> Result<Table, Thrown> {
        self.editor.create().map_err(|e| dbal(&e))
    }
}

/// `new Index($name, $columnNames, $isUnique, false, [], $options)`.
fn simple_index(
    name: &str,
    column_names: &[String],
    is_unique: bool,
    options: &PhpArray,
) -> Result<Index, Thrown> {
    Index::new(
        Some(name),
        column_names.to_vec(),
        is_unique,
        false,
        Vec::<String>::new(),
        options.clone(),
    )
    .map_err(|e| dbal(&e))
}

fn indexed_column(column_name: &str, length: Option<i64>) -> Result<IndexedColumn, Thrown> {
    IndexedColumn::new(parse_unqualified_name(column_name)?, length).map_err(|e| dbal(&e))
}

/// `setColumnOptions($column, $options)`.
fn set_column_options(column: ColumnEditor, options: &PhpArray) -> ColumnEditor {
    let flag = |name: &str, default: bool| option(options, name).map_or(default, Value::is_truthy);
    let mut column = column
        .set_length(int_option(options, "length"))
        .set_precision(int_option(options, "precision"))
        .set_unsigned(flag("unsigned", false))
        .set_fixed(flag("fixed", false))
        .set_not_null(flag("notnull", true))
        .set_default_value(option(options, "default").cloned().unwrap_or(Value::Null))
        .set_autoincrement(flag("autoincrement", false))
        .set_column_definition(text_option(options, "columnDefinition").as_deref());
    if let Some(scale) = int_option(options, "scale") {
        column = column.set_scale(scale);
    }
    if let Some(comment) = text_option(options, "comment") {
        column = column.set_comment(&comment);
    }
    if let Some(Value::Array(values)) = option(options, "values") {
        column = column.set_values(values.clone());
    }

    let platform_options = array_option(options, "platformOptions");
    if let Some(charset) = text_option(&platform_options, "charset") {
        column = column.set_charset(Some(&charset));
    }
    if let Some(collation) = text_option(&platform_options, "collation") {
        column = column.set_collation(Some(&collation));
    }
    if let Some(minimum_value) = option(&platform_options, "min") {
        column = column.set_minimum_value(minimum_value.clone());
    }
    if let Some(maximum_value) = option(&platform_options, "max") {
        column = column.set_maximum_value(maximum_value.clone());
    }
    if let Some(enum_type) = text_option(&platform_options, "enumType") {
        column = column.set_enum_type(Some(&enum_type));
    }
    if let Some(name) = text_option(
        &platform_options,
        SQLServerPlatform::OPTION_DEFAULT_CONSTRAINT_NAME,
    ) {
        column = column.set_default_constraint_name(Some(&name));
    }
    column
}

/// `normalizeIndexFlags((array) ($indexData['flags'] ?? []))`.
///
/// Flags are given as a list of names, e.g. `['fulltext']`, but a map of
/// `name => bool` is accepted as well.
fn normalized_index_flags(index_data: &PhpArray) -> PhpArray {
    let flags = match option(index_data, "flags") {
        None => PhpArray::new(),
        Some(Value::Array(flags)) => flags.clone(),
        Some(flag) => PhpArray::list([flag.clone()]),
    };

    let mut names = PhpArray::new();
    for (key, value) in flags.iter() {
        let (name, value) = match key {
            Key::Int(_) => (to_text(value), Value::Bool(true)),
            Key::Str(_) => (key_text(key), value.clone()),
        };
        names.insert(name.to_ascii_lowercase().as_str(), value);
    }
    names
}

/// `applyIndexFlags($indexEditor, $flags)`: applies platform-specific index
/// flags, such as 'fulltext', to the index being built.
fn apply_index_flags(mut index: IndexEditor, flags: &PhpArray) -> Result<IndexEditor, Thrown> {
    if let Some(is_clustered) = option(flags, "clustered") {
        index = index.set_is_clustered(is_clustered.is_truthy());
    }

    // fulltext and spatial are mutually exclusive index types
    if flags.contains_key(&"fulltext".into()) && flags.contains_key(&"spatial".into()) {
        return Err(invalid_argument(
            "An index cannot be both fulltext and spatial.",
        ));
    }

    if option(flags, "fulltext").is_some() {
        index = index.set_type(IndexType::Fulltext);
    }

    if option(flags, "spatial").is_some() {
        index = index.set_type(IndexType::Spatial);
    }

    Ok(index)
}

/// The foreign keys to add once all tables exist, and the conflicting ones.
#[derive(Default)]
struct ForeignKeys {
    added: Vec<AddedFk>,
    blacklisted: HashSet<String>,
}

/// `Doctrine\ORM\Tools\ExperimentalSchemaTool`.
pub(super) struct ExperimentalSchemaTool<'t> {
    pub(super) tool: &'t SchemaTool,
}

impl ExperimentalSchemaTool<'_> {
    /// Resolves fields in index mapping to column names
    fn get_index_columns(
        &self,
        class: &ClassMetadataInfo,
        index_data: &PhpArray,
    ) -> Result<Vec<String>, Thrown> {
        let columns = self.tool.get_index_columns(class, index_data)?;
        if columns.is_empty() {
            return Err(SchemaTool::invalid_index_configuration(class, index_data));
        }
        Ok(columns)
    }

    /// Creates a Schema instance from a given set of metadata classes, using
    /// the schema editor API
    pub(super) fn get_schema_from_metadata(
        &self,
        classes: &[Arc<ClassMetadata>],
        metadata_schema_config: &SchemaConfig,
    ) -> Result<Schema, Thrown> {
        // Reminder for processed classes, used for hierarchies
        let mut processed: Vec<String> = Vec::new();
        let mut schema = Schema::new(
            Vec::new(),
            Vec::new(),
            Some(metadata_schema_config.clone()),
            &[],
        )
        .map_err(|e| dbal(&e))?;
        let mut foreign_keys = ForeignKeys::default();
        let event_manager = self.tool.em.get_event_manager();

        for class_metadata in classes {
            let class = class_metadata.read().clone();
            if self.tool.processing_not_required(&class, &processed) {
                continue;
            }

            let mut join_tables_to_add = Vec::new();
            let table_name = self
                .tool
                .quote_strategy
                .get_table_name(&class, self.tool.platform());
            let table = self.create_class_table(
                &class,
                classes,
                &table_name,
                metadata_schema_config,
                &mut foreign_keys,
                &mut join_tables_to_add,
                &mut processed,
            )?;
            let original_table_name = table.get_object_name().map_err(|e| dbal(&e))?;

            processed.push(class.name.clone());

            // Add the fully populated table to the schema
            let mut schema_editor = schema.edit().add_table(table);

            // Add any join tables collected during relation processing
            // This ensures join tables appear right after their owning entity table
            for join_table in join_tables_to_add {
                schema_editor = schema_editor.add_table(join_table);
            }

            if class.is_id_generator_sequence() && class.is_root_entity() {
                let definition = class
                    .sequence_generator_definition
                    .clone()
                    .unwrap_or_default();
                let quoted_name = self.tool.quote_strategy.get_sequence_name(
                    &definition,
                    &class,
                    self.tool.platform(),
                );
                if !schema.has_sequence(&quoted_name) {
                    let sequence = Sequence::editor()
                        .set_name(parse_optionally_qualified_name(&quoted_name)?)
                        .set_allocation_size(sequence_option(&definition, "allocationSize"))
                        .set_initial_value(sequence_option(&definition, "initialValue"))
                        .create()
                        .map_err(|e| dbal(&e))?;
                    schema_editor = schema_editor.add_sequence(sequence);
                }
            }

            schema = schema_editor.create().map_err(|e| dbal(&e))?;

            let table_event_args =
                GenerateSchemaTableEventArgs::new(class_metadata.clone(), schema, &table_name);
            let dispatched = event_manager
                .dispatch_event(
                    tool_events::POST_GENERATE_SCHEMA_TABLE,
                    Some(&table_event_args),
                )
                .map_err(event::listener_error);

            // Always retrieve the schema (listener may have mutated it)
            let (new_schema, new_table) = table_event_args.into_parts();
            schema = new_schema;
            dispatched?;

            // If the listener mutated the table, we need to replace it in the schema
            if let Some(new_table) = new_table {
                schema = schema
                    .edit()
                    .drop_table(&original_table_name)
                    .add_table(new_table)
                    .create()
                    .map_err(|e| dbal(&e))?;
            }
        }

        let schema = Self::add_foreign_keys(&schema, &foreign_keys)?;

        let schema_event_args = GenerateSchemaEventArgs::new(self.tool.em.clone(), schema);
        event_manager
            .dispatch_event(tool_events::POST_GENERATE_SCHEMA, Some(&schema_event_args))
            .map_err(event::listener_error)?;

        // Always retrieve the schema (listener may have mutated it)
        Ok(schema_event_args.into_schema())
    }

    /// After all classes have been processed and all FK metadata collected,
    /// applies the non-conflicting FK constraints to their respective tables.
    fn add_foreign_keys(schema: &Schema, foreign_keys: &ForeignKeys) -> Result<Schema, Thrown> {
        let mut schema_editor = schema.edit();

        for fk in &foreign_keys.added {
            // Skip if this composite key was blacklisted due to conflicts, or
            // if the table has been dropped by a listener
            if foreign_keys.blacklisted.contains(&fk.composite_name) || !schema.has_table(&fk.table)
            {
                continue;
            }

            let constraint = ForeignKeyConstraint::new(
                fk.local_columns.clone(),
                &fk.foreign_table_name,
                fk.foreign_columns.clone(),
                fk.name.as_deref().unwrap_or_default(),
                fk.fk_options.clone(),
            )
            .map_err(|e| dbal(&e))?;
            schema_editor = schema_editor
                .modify_table(&parse_optionally_qualified_name(&fk.table)?, |table| {
                    table.add_foreign_key_constraint(constraint)
                });
        }

        schema_editor.create().map_err(|e| dbal(&e))
    }

    /// The table of a class: the body of the loop of
    /// `getSchemaFromMetadata()`, up to `$table->create()`.
    #[expect(
        clippy::too_many_arguments,
        reason = "the variables of getSchemaFromMetadata()'s loop"
    )]
    fn create_class_table(
        &self,
        class: &ClassMetadataInfo,
        classes: &[Arc<ClassMetadata>],
        table_name: &str,
        schema_config: &SchemaConfig,
        foreign_keys: &mut ForeignKeys,
        join_tables: &mut Vec<Table>,
        processed: &mut Vec<String>,
    ) -> Result<Table, Thrown> {
        let mut table = TableBuilder::new(
            table_name.to_owned(),
            schema_config,
            schema_config.get_default_table_options().clone(),
        )?;

        let unique_constraints = array_option(&class.table, "uniqueConstraints");
        for (name, index_data) in index_mappings(&unique_constraints) {
            table.unique_indexes.push(simple_index(
                &format!("tmp__{}", key_text(name)),
                &self.get_index_columns(class, index_data)?,
                true,
                &array_option(index_data, "options"),
            )?);
        }

        let has_primary_key = if class.is_inheritance_type_joined() {
            self.gather_joined_class(
                class,
                classes,
                &mut table,
                schema_config,
                foreign_keys,
                join_tables,
            )?
        } else {
            self.gather_columns(class, &mut table)?;
            self.gather_relations_sql(class, &mut table, schema_config, foreign_keys, join_tables)?;
            false
        };

        if class.is_inheritance_type_single_table() {
            // Add the discriminator column
            self.add_discriminator_column_definition(class, &mut table)?;

            // Aggregate all the information from all classes in the hierarchy
            // Parent class information is already contained in this class
            processed.extend(class.parent_classes.iter().cloned());

            for sub_class_name in &class.sub_classes {
                let sub_class = self
                    .tool
                    .em
                    .get_class_metadata(sub_class_name)?
                    .read()
                    .clone();
                self.gather_columns(&sub_class, &mut table)?;
                self.gather_relations_sql(
                    &sub_class,
                    &mut table,
                    schema_config,
                    foreign_keys,
                    join_tables,
                )?;
                processed.push(sub_class_name.clone());
            }
        }

        if !has_primary_key {
            table.add_primary_key_constraint(&self.get_primary_key_column_names(class))?;
        }

        for (name, index_data) in index_mappings(&array_option(&class.table, "indexes")) {
            let mut index = self.create_table_index_editor(class, index_data)?;

            let candidate = index
                .clone()
                .set_name(Some(parse_unqualified_name("tmp")?))
                .create()
                .map_err(|e| dbal(&e))?;
            if table.is_redundant_for_unique_indexes(&candidate) {
                continue;
            }

            if let Some(name) = index_name(name) {
                index = index.set_name(Some(parse_unqualified_name(&name)?));
            }

            table.edit(|table| table.add_index(index));
        }

        // the unique constraints themselves must not be skipped as redundant
        table.unique_indexes.clear();

        for (name, index_data) in index_mappings(&unique_constraints) {
            let flags = normalized_index_flags(index_data);
            if option(&flags, "fulltext").is_some() || option(&flags, "spatial").is_some() {
                return Err(invalid_argument(
                    "A unique index cannot be fulltext or spatial.",
                ));
            }

            table.add_unique_index(
                &self.get_index_columns(class, index_data)?,
                index_name(name).as_deref(),
                &array_option(index_data, "options"),
            )?;
        }

        if let Some(Value::Array(options)) = option(&class.table, "options") {
            table.edit(|table| table.set_options(options.clone()));
        }

        table.create()
    }

    /// The `isInheritanceTypeJoined()` branch of `getSchemaFromMetadata()`:
    /// whether it added the primary key.
    fn gather_joined_class(
        &self,
        class: &ClassMetadataInfo,
        classes: &[Arc<ClassMetadata>],
        table: &mut TableBuilder,
        schema_config: &SchemaConfig,
        foreign_keys: &mut ForeignKeys,
        join_tables: &mut Vec<Table>,
    ) -> Result<bool, Thrown> {
        let tool = self.tool;

        // Add all non-inherited fields as columns
        for mapping in class.field_mappings.values() {
            if mapping.inherited.is_none() {
                self.gather_column(class, mapping, table)?;
            }
        }

        self.gather_relations_sql(class, table, schema_config, foreign_keys, join_tables)?;

        // Add the discriminator column only to the root table
        if class.name == class.root_entity_name {
            self.add_discriminator_column_definition(class, table)?;
            return Ok(false);
        }

        // Add an ID FK column to child tables
        let mut key_columns: Vec<String> = Vec::new();

        for identifier_field in &class.identifier {
            if let Some(id_mapping) = class
                .field_mappings
                .get(identifier_field)
                .filter(|mapping| mapping.inherited.is_some())
            {
                self.gather_column(class, id_mapping, table)?;
                let column_name =
                    tool.quote_strategy
                        .get_column_name(identifier_field, class, tool.platform());
                // TODO: This seems rather hackish, can we optimize it?
                table.edit(|table| {
                    table.modify_column_by_unquoted_name(&column_name, |column| {
                        column.set_autoincrement(false)
                    })
                });

                key_columns.push(column_name);
                continue;
            }

            if let Some(id_mapping) = class
                .association_mappings
                .get(identifier_field)
                .filter(|mapping| mapping.inherited.is_some())
            {
                key_columns.extend(tool.inherited_join_column_names(class, classes, id_mapping));
            }
        }

        if key_columns.is_empty() {
            return Ok(false);
        }

        // A FK collected on the same columns (e.g. for an inherited identifier
        // association) would get the same generated name and replace the FK to
        // the root table.
        let composite_name = composite_name(&table_key(&table.name)?, &key_columns);
        foreign_keys
            .added
            .retain(|fk| fk.composite_name != composite_name);

        // Add a FK constraint on the ID column
        let root_table = tool.quote_strategy.get_table_name(
            &tool.em.get_class_metadata(&class.root_entity_name)?.read(),
            tool.platform(),
        );
        let mut fk_options = PhpArray::new();
        fk_options.insert("onDelete", Value::from("CASCADE"));
        let constraint = ForeignKeyConstraint::new(
            key_columns.clone(),
            &root_table,
            key_columns.clone(),
            "",
            fk_options,
        )
        .map_err(|e| dbal(&e))?;
        table.edit(|table| table.add_foreign_key_constraint(constraint));

        table.add_primary_key_constraint(&key_columns)?;
        Ok(true)
    }

    /// Gets a portable column definition as required by the DBAL for the
    /// discriminator column of a class.
    fn add_discriminator_column_definition(
        &self,
        class: &ClassMetadataInfo,
        table: &mut TableBuilder,
    ) -> Result<(), Thrown> {
        let (discriminator_column, options) = self.tool.discriminator_column_options(class)?;
        table.add_column(
            &discriminator_column.name,
            &discriminator_column.r#type,
            &options,
        )
    }

    /// Gathers the column definitions as required by the DBAL of all field
    /// mappings found in the given class.
    fn gather_columns(
        &self,
        class: &ClassMetadataInfo,
        table: &mut TableBuilder,
    ) -> Result<(), Thrown> {
        for mapping in class.field_mappings.values() {
            if class.is_inheritance_type_single_table() && mapping.inherited.is_some() {
                continue;
            }

            self.gather_column(class, mapping, table)?;
        }
        Ok(())
    }

    /// Creates a column definition as required by the DBAL from an ORM field
    /// mapping definition.
    fn gather_column(
        &self,
        class: &ClassMetadataInfo,
        mapping: &FieldMapping,
        table: &mut TableBuilder,
    ) -> Result<(), Thrown> {
        let column_name = self.tool.quote_strategy.get_column_name(
            &mapping.field_name,
            class,
            self.tool.platform(),
        );
        let options = self.tool.field_column_options(class, mapping);

        if table.column_names.contains(&column_name) {
            table.modify_column(&column_name, &options)?;
        } else {
            table.add_column(&column_name, &mapping.r#type, &options)?;
            table.column_names.insert(column_name.clone());
        }

        let column_names = [column_name];
        if mapping.unique == Some(true) && self.get_primary_key_column_names(class) != column_names
        {
            table.add_unique_index(&column_names, None, &PhpArray::new())?;
        }

        if mapping.index == Some(true) {
            table.add_index(&column_names)?;
        }
        Ok(())
    }

    fn create_table_index_editor(
        &self,
        class: &ClassMetadataInfo,
        index_data: &PhpArray,
    ) -> Result<IndexEditor, Thrown> {
        let mut index = Index::editor();

        for column_name in self.get_index_columns(class, index_data)? {
            index = index.add_column(indexed_column(&column_name, None)?);
        }

        index = apply_index_flags(index, &normalized_index_flags(index_data))?;

        if let Some(predicate) = text_option(&array_option(index_data, "options"), "where") {
            index = index.set_predicate(Some(&predicate));
        }

        Ok(index)
    }

    fn get_primary_key_column_names(&self, class: &ClassMetadataInfo) -> Vec<String> {
        self.tool.primary_key_column_names(class)
    }

    /// Whether the given join column of a to-one association is the whole
    /// primary key of its table, in which case a unique index on it would be
    /// redundant.
    fn is_sole_to_one_primary_key_column(
        &self,
        mapping: &AssociationMapping,
        quoted_column_name: &str,
    ) -> Result<bool, Thrown> {
        if !mapping.is_to_one_owning_side() {
            return Ok(false);
        }

        let source_class = self.tool.em.get_class_metadata(&mapping.source_entity)?;
        Ok(self.get_primary_key_column_names(&source_class.read()) == [quoted_column_name])
    }

    /// Gathers the SQL for properly setting up the relations of the given
    /// class. This includes the SQL for foreign key constraints and join
    /// tables.
    fn gather_relations_sql(
        &self,
        class: &ClassMetadataInfo,
        table: &mut TableBuilder,
        schema_config: &SchemaConfig,
        foreign_keys: &mut ForeignKeys,
        join_tables: &mut Vec<Table>,
    ) -> Result<(), Thrown> {
        for (id, mapping) in class.association_mappings.iter() {
            if mapping.inherited.is_some() && !class.identifier.iter().any(|field| field == id) {
                continue;
            }

            let foreign_class = self
                .tool
                .em
                .get_class_metadata(&mapping.target_entity)?
                .read()
                .clone();

            if mapping.is_to_one_owning_side() {
                // PK is unnecessary for this relation-type. For ToOne, FK name
                // comes from JoinColumn, not a parameter
                self.gather_relation_join_columns(
                    &mapping.join_columns,
                    table,
                    &foreign_class,
                    mapping,
                    foreign_keys,
                    None,
                )?;
            } else if mapping.is_many_to_many_owning_side()
                && let Some(join_table) = &mapping.join_table
            {
                // create join table
                let table_name = self.tool.quote_strategy.get_join_table_name(
                    mapping,
                    &foreign_class,
                    self.tool.platform(),
                );

                let mut options = join_table.options.clone();
                options.union(schema_config.get_default_table_options());
                let mut the_join_table = TableBuilder::new(table_name, schema_config, options)?;

                // Build first FK constraint (relation table => source table)
                let mut primary_key_columns = self.gather_relation_join_columns(
                    &join_table.join_columns,
                    &mut the_join_table,
                    class,
                    mapping,
                    foreign_keys,
                    join_table.foreign_key_name.as_deref(),
                )?;

                // Build second FK constraint (relation table => target table)
                primary_key_columns.extend(self.gather_relation_join_columns(
                    &join_table.inverse_join_columns,
                    &mut the_join_table,
                    &foreign_class,
                    mapping,
                    foreign_keys,
                    join_table.inverse_foreign_key_name.as_deref(),
                )?);

                the_join_table.add_primary_key_constraint(&primary_key_columns)?;
                join_tables.push(the_join_table.create()?);
            }
        }
        Ok(())
    }

    /// Gathers columns and fk constraints that are required for one part of
    /// relationship. It gives the names of the columns.
    fn gather_relation_join_columns(
        &self,
        join_columns: &[JoinColumnMapping],
        the_join_table: &mut TableBuilder,
        class: &ClassMetadataInfo,
        mapping: &AssociationMapping,
        foreign_keys: &mut ForeignKeys,
        foreign_key_name: Option<&str>,
    ) -> Result<Vec<String>, Thrown> {
        let platform = self.tool.platform();
        let quote_strategy = &self.tool.quote_strategy;
        let mut local_columns = Vec::new();
        let mut foreign_columns = Vec::new();
        let mut fk_options = PhpArray::new();
        let mut unique_columns = Vec::new();

        for join_column in join_columns {
            let Some((defining_class, referenced_field_name)) = self
                .tool
                .get_defining_class(class, &join_column.referenced_column_name)?
            else {
                return Err(missing_column(
                    &join_column.referenced_column_name,
                    &mapping.source_entity,
                    &mapping.target_entity,
                ));
            };

            let quoted_column_name =
                quote_strategy.get_join_column_name(join_column, class, platform);
            foreign_columns.push(quote_strategy.get_referenced_join_column_name(
                join_column,
                class,
                platform,
            ));

            if the_join_table
                .column_names
                .insert(quoted_column_name.clone())
            {
                // Only add the column to the table if it does not exist
                // already. It might exist already if the foreign key is mapped
                // into a regular property as well.
                let field_mapping = defining_class.get_field_mapping(&referenced_field_name)?;
                the_join_table.add_column(
                    &quoted_column_name,
                    &field_mapping.r#type,
                    &join_column_options(join_column, field_mapping),
                )?;
            }

            if join_column.unique == Some(true)
                && !self.is_sole_to_one_primary_key_column(mapping, &quoted_column_name)?
            {
                unique_columns.push(quoted_column_name.clone());
            }

            if let Some(on_delete) = &join_column.on_delete {
                fk_options.insert("onDelete", Value::from(on_delete.as_str()));
            }

            if let Some(deferrable) = join_column.deferrable {
                fk_options.insert("deferrable", Value::Bool(deferrable));
            }

            local_columns.push(quoted_column_name);
        }

        // Prefer unique constraints over implicit simple indexes created for
        // foreign keys. Also avoids index duplication.
        for column in unique_columns {
            the_join_table.add_unique_index(&[column], None, &PhpArray::new())?;
        }

        // Use parameter FK name (from JoinTable) if provided, otherwise use
        // extracted from JoinColumns
        let extracted_foreign_key_name = extract_foreign_key_name(join_columns, mapping)?;

        let table = table_key(&the_join_table.name)?;
        let fk = AddedFk {
            composite_name: composite_name(&table, &local_columns),
            table,
            foreign_table_name: quote_strategy.get_table_name(class, platform),
            foreign_columns,
            local_columns: local_columns.clone(),
            fk_options,
            name: foreign_key_name
                .map(str::to_owned)
                .or(extracted_foreign_key_name),
        };
        Self::collect_foreign_key(fk, the_join_table, foreign_keys)?;
        Ok(local_columns)
    }

    /// Checks if an FK constraint already exists for this composite key
    /// (table + columns).
    fn collect_foreign_key(
        fk: AddedFk,
        table: &mut TableBuilder,
        foreign_keys: &mut ForeignKeys,
    ) -> Result<(), Thrown> {
        let is_blacklisted = foreign_keys.blacklisted.contains(&fk.composite_name);
        let existing_fk = foreign_keys
            .added
            .iter()
            .find(|existing| existing.composite_name == fk.composite_name);

        let Some(existing_fk) = existing_fk else {
            // No existing FK and not blacklisted - store FK metadata for
            // application phase
            if !is_blacklisted {
                foreign_keys.added.push(fk);
            }
            return Ok(());
        };

        // Both associations reference the same foreign table and columns, so a
        // single foreign key can satisfy both, even if their JoinColumn
        // configuration (e.g. nullable, onDelete, deferrable) differs. The
        // association registered first keeps "winning" here.
        if existing_fk.has_same_target(&fk.foreign_table_name, &fk.foreign_columns) {
            return Ok(());
        }

        // FK exists but targets a different table/columns (conflicting FK) -
        // blacklist this composite key. No FK will be added for it, but we need
        // to ensure an index exists since FKs normally create indexes
        // automatically.
        if !is_blacklisted && !fk.local_columns.is_empty() {
            table.add_index(&fk.local_columns)?;
        }
        foreign_keys.blacklisted.insert(fk.composite_name);
        Ok(())
    }
}

/// The index mappings of `$class->table['indexes']` and
/// `$class->table['uniqueConstraints']`.
fn index_mappings(mappings: &PhpArray) -> impl Iterator<Item = (&Key, &PhpArray)> {
    mappings.iter().filter_map(|(name, index_data)| {
        let Value::Array(index_data) = index_data else {
            return None;
        };
        Some((name, index_data))
    })
}

/// The options of the column of a join column.
fn join_column_options(join_column: &JoinColumnMapping, field_mapping: &FieldMapping) -> PhpArray {
    let mut options = PhpArray::new();
    options.insert(
        "notnull",
        Value::Bool(join_column.nullable.is_some_and(|nullable| !nullable)),
    );

    if let Some(definition) = join_column
        .column_definition
        .as_ref()
        .or(field_mapping.column_definition.as_ref())
    {
        options.insert("columnDefinition", Value::from(definition.as_str()));
    }

    options.union(&gather_column_options(
        field_mapping.options.as_ref(),
        field_mapping.enum_type.as_deref(),
    ));

    if let Some(length) = field_mapping.length {
        options.insert("length", Value::Int(length));
    }

    if field_mapping.r#type == "decimal" {
        let number = |value: Option<i64>| value.map_or(Value::Null, Value::Int);
        options.insert("scale", number(field_mapping.scale));
        options.insert("precision", number(field_mapping.precision));
    }

    let mut column_options = gather_column_options(join_column.options.as_ref(), None);
    column_options.union(&options);
    column_options
}
