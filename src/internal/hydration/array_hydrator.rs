//! `ArrayHydrator`: hydrates the result as nested arrays. An element that
//! other DQL aliases are joined to is a node: its parent holds the id of
//! the node until the result is complete.
//!
//! The deprecated `hydrateRowData()`, for a class that still overrides it,
//! hydrates each row into the nested result itself. PHP keeps references
//! into the result tree there (`$this->legacyResultPointers`); here a
//! pointer is the path of keys from the result's root.
//!
//! Upstream: doctrine/orm src/Internal/Hydration/ArrayHydrator.php

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};

use super::abstract_hydrator::{Columns, RowData, RowIds, row_key};
use super::custom_hydrator::{ExtendedHydrator, RowMethod};
use super::object_hydrator::{push, set_in_row};
use crate::entity_manager_interface::EntityManagerInterface;
use crate::mapping::AssociationMapping;
use crate::query::ResultSetMapping;

/// A result pointer: `None` is the initial `[]` of `prepare()`.
type Pointer = Option<Vec<Key>>;

/// `ArrayHydrator`.
#[expect(clippy::struct_excessive_bools, reason = "upstream's properties")]
pub(crate) struct ArrayHydrator<'a> {
    columns: Columns<'a>,
    extended: Option<&'a mut ExtendedHydrator>,
    is_simple_query: bool,
    root_identifier_map: HashMap<String, HashMap<String, Key>>,
    identifier_map: HashMap<String, HashMap<String, HashMap<String, Key>>>,
    /// The node of the last seen element per DQL alias.
    result_pointers: HashMap<String, usize>,
    id_template: HashMap<String, String>,
    result_counter: i64,
    /// `$legacyRootAliases`.
    legacy_root_aliases: HashSet<String>,
    /// `$legacyResultPointers`: the pointers in their PHP array order.
    legacy_result_pointers: Vec<(String, Pointer)>,
    /// DQL aliases that other aliases are joined to and whose elements are
    /// stored as nodes.
    node_aliases: HashSet<String>,
    /// Relation aliases per DQL alias that hold node ids.
    node_relations: HashMap<String, Vec<String>>,
    /// The nodes and their DQL aliases.
    nodes: Vec<(String, PhpArray)>,
    /// The result key and, in a mixed result, the entity key of each root
    /// node.
    root_nodes: Vec<(Key, Option<Key>, usize)>,
    /// Whether each row is hydrated on its own.
    iterating: bool,
    hydration_result: PhpArray,
}

/// The value of a node id in its parent.
fn node_value(node: usize) -> Value {
    Value::Int(i64::try_from(node).unwrap_or(i64::MAX))
}

/// The node id that a parent holds.
fn node_of(value: Option<&Value>) -> Option<usize> {
    match value {
        Some(Value::Int(node)) => usize::try_from(*node).ok(),
        _ => None,
    }
}

/// `isset($array[$key])`.
fn is_set(array: &PhpArray, key: &Key) -> bool {
    array.get(key).is_some_and(|value| !value.is_null())
}

/// `$resultSetMapping->entityMappings[$dqlAlias] ?: 0`.
pub(super) fn entity_key(rsm: &ResultSetMapping, dql_alias: &str) -> Key {
    match rsm.entity_mappings.get(dql_alias) {
        Some(Some(key)) if !key.is_empty() && key != "0" => Key::from_bytes(key.as_bytes()),
        _ => Key::Int(0),
    }
}

/// `$isMixed ? [$entityKey => $element] : $element`.
pub(super) fn root_element(rsm: &ResultSetMapping, dql_alias: &str, element: Value) -> Value {
    if !rsm.is_mixed {
        return element;
    }
    let mut mixed = PhpArray::new();
    mixed.insert(entity_key(rsm, dql_alias), element);
    Value::Array(mixed)
}

/// The value at a path of the result tree.
fn at<'r>(root: &'r PhpArray, path: &[Key]) -> Option<&'r Value> {
    let (first, rest) = path.split_first()?;
    let mut value = root.get(first)?;
    for key in rest {
        match value {
            Value::Array(array) => value = array.get(key)?,
            _ => return None,
        }
    }
    Some(value)
}

/// The array at a path of the result tree (the root for an empty path),
/// made an array when it is `null` or missing (PHP's auto-vivification).
fn array_at<'r>(root: &'r mut PhpArray, path: &[Key]) -> Option<&'r mut PhpArray> {
    let mut current = root;
    for key in path {
        if !matches!(current.get(key), Some(Value::Array(_))) {
            if current.get(key).is_some_and(|v| !v.is_null()) {
                return None;
            }
            current.insert(key.clone(), Value::Array(PhpArray::new()));
        }
        match current.get_mut(key) {
            Some(Value::Array(array)) => current = array,
            _ => return None,
        }
    }
    Some(current)
}

impl<'a> ArrayHydrator<'a> {
    pub fn new(
        em: &'a Arc<dyn EntityManagerInterface>,
        rsm: &'a ResultSetMapping,
        force_dbal_type_conversion: bool,
        extended: Option<&'a mut ExtendedHydrator>,
    ) -> Self {
        let mut columns = Columns::new(em, rsm, force_dbal_type_conversion);
        // The array result holds the enum cases.
        columns.set_build_field_enums(true);
        Self {
            columns,
            extended,
            is_simple_query: false,
            root_identifier_map: HashMap::new(),
            identifier_map: HashMap::new(),
            result_pointers: HashMap::new(),
            id_template: HashMap::new(),
            result_counter: 0,
            legacy_root_aliases: HashSet::new(),
            legacy_result_pointers: Vec::new(),
            node_aliases: HashSet::new(),
            node_relations: HashMap::new(),
            nodes: Vec::new(),
            root_nodes: Vec::new(),
            iterating: false,
            hydration_result: PhpArray::new(),
        }
    }

    /// `prepare()`. With `iterating`, each row is hydrated on its own.
    pub fn prepare(&mut self, iterating: bool) {
        self.iterating = iterating;
        let rsm = self.columns.rsm;
        self.is_simple_query = rsm.alias_map.len() <= 1;
        for (dql_alias, _) in rsm.alias_map.iter() {
            self.legacy_result_pointers
                .push((dql_alias.to_owned(), None));
            self.id_template.insert(dql_alias.to_owned(), String::new());
        }

        for parent in rsm.parent_alias_map.values() {
            self.node_aliases.insert(parent.clone());
        }

        let relation = |dql_alias: &str| rsm.relation_map.get(dql_alias).cloned();
        for (dql_alias, parent) in rsm.parent_alias_map.iter() {
            if self.node_aliases.contains(dql_alias)
                && let Some(relation) = relation(dql_alias)
            {
                let relations = self.node_relations.entry(parent.clone()).or_default();
                if !relations.contains(&relation) {
                    relations.push(relation);
                }
            }
        }

        // All DQL aliases that are joined into a relation holding node ids
        // must be stored as nodes as well.
        for (dql_alias, parent) in rsm.parent_alias_map.iter() {
            if let Some(relations) = self.node_relations.get(parent)
                && relation(dql_alias).is_some_and(|relation| relations.contains(&relation))
            {
                self.node_aliases.insert(dql_alias.to_owned());
            }
        }
    }

    fn pointer(&self, alias: &str) -> Option<&Pointer> {
        self.legacy_result_pointers
            .iter()
            .find(|(a, _)| a == alias)
            .map(|(_, p)| p)
    }

    fn set_pointer(&mut self, alias: &str, path: Vec<Key>) {
        if let Some((_, pointer)) = self
            .legacy_result_pointers
            .iter_mut()
            .find(|(a, _)| a == alias)
        {
            *pointer = Some(path);
        } else {
            self.legacy_result_pointers
                .push((alias.to_owned(), Some(path)));
        }
    }

    fn unset_pointer(&mut self, alias: &str) {
        self.legacy_result_pointers.retain(|(a, _)| a != alias);
    }

    /// `hydrateAllData()`.
    pub fn hydrate_all_data(&mut self, rows: &[PhpArray]) -> Result<PhpArray, Thrown> {
        for row in rows {
            self.hydrate_row(row)?;
        }
        Ok(self.take_result())
    }

    /// `takeResult()`.
    pub fn take_result(&mut self) -> PhpArray {
        if !self.nodes.is_empty() {
            self.materialize_nodes();
        }
        std::mem::take(&mut self.hydration_result)
    }

    /// `hydrateRow($row)`, or the deprecated `hydrateRowData()` that a class
    /// overrides, with the rest of that class' method.
    pub fn hydrate_row(&mut self, row: &PhpArray) -> Result<(), Thrown> {
        let is_legacy = self
            .extended
            .as_ref()
            .is_some_and(|extended| extended.overrides(RowMethod::HydrateRowData));
        let mut result = std::mem::take(&mut self.hydration_result);
        let hydrated = if is_legacy {
            self.hydrate_row_data(row, &mut result)
        } else {
            self.do_hydrate_row(row, &mut result)
        };
        let hydrated = hydrated.and_then(|()| match self.extended.as_deref_mut() {
            Some(extended) => extended.hydrated_row(row, &mut result),
            None => Ok(()),
        });
        self.hydration_result = result;
        hydrated
    }

    /// `gatherRow($row)`.
    fn gather_row(&mut self, row: &PhpArray) -> Result<(RowData, RowIds), Thrown> {
        let (mut row_data, ids) = self.columns.gather_row(row, &self.id_template)?;
        if let Some(extended) = self.extended.as_deref_mut() {
            extended.gathered_row(row, &mut row_data)?;
        }
        Ok((row_data, ids))
    }

    fn is_to_one(&mut self, parent: &str, relation_alias: &str) -> Result<bool, Thrown> {
        let rsm = self.columns.rsm;
        let parent_class = self
            .columns
            .get_class_metadata(rsm.alias_map.get(parent).map_or("", String::as_str))?;
        let class = parent_class.read();
        class
            .association_mappings
            .get(relation_alias)
            .map(AssociationMapping::is_to_one)
            .ok_or_else(|| {
                Thrown::new(
                    "Error",
                    format!("Undefined array key \"{relation_alias}\""),
                    0,
                )
            })
    }

    /// `createNode($data, $dqlAlias)`.
    fn create_node(&mut self, data: PhpArray, dql_alias: &str) -> usize {
        self.nodes.push((dql_alias.to_owned(), data));
        self.nodes.len() - 1
    }

    /// The element of an alias in its parent: its node, or its data when no
    /// other alias is joined to it.
    fn element(&mut self, data: PhpArray, dql_alias: &str) -> Value {
        if self.node_aliases.contains(dql_alias) {
            node_value(self.create_node(data, dql_alias))
        } else {
            Value::Array(data)
        }
    }

    /// `hydrateRow($row)`.
    fn do_hydrate_row(&mut self, row: &PhpArray, result: &mut PhpArray) -> Result<(), Thrown> {
        let (mut row_data, ids) = self.gather_row(row)?;
        let data = std::mem::take(&mut row_data.data);

        let result_key = if self.iterating {
            self.hydrate_iterated_row_entities(row, data, &ids, result)?
        } else {
            let mut result_key = None;
            for (dql_alias, data) in data {
                let data = data.unwrap_or_default();
                if self.columns.rsm.parent_alias_map.contains_key(&dql_alias) {
                    self.hydrate_joined_element(row, &dql_alias, data, &ids)?;
                } else {
                    result_key =
                        Some(self.hydrate_root_element(row, &dql_alias, data, &ids, result)?);
                }
            }
            result_key
        };

        self.append_scalars_and_objects(row, row_data, result_key, result);
        Ok(())
    }

    /// The part of `hydrateRow()` for a joined result.
    fn hydrate_joined_element(
        &mut self,
        row: &PhpArray,
        dql_alias: &str,
        data: PhpArray,
        ids: &RowIds,
    ) -> Result<(), Thrown> {
        let rsm = self.columns.rsm;
        let parent = rsm
            .parent_alias_map
            .get(dql_alias)
            .cloned()
            .unwrap_or_default();

        // missing parent data, skipping as RIGHT JOIN hydration is not
        // supported.
        if !ids.nonempty_components.contains(&parent) {
            return Ok(());
        }

        let Some(&base_node) = self.result_pointers.get(&parent) else {
            self.result_pointers.remove(dql_alias); // Ticket #1228
            return Ok(());
        };

        let relation_alias = rsm.relation_map.get(dql_alias).cloned().unwrap_or_default();
        let relation_key = Key::from(relation_alias.as_str());
        let is_nonempty = ids.nonempty_components.contains(dql_alias);

        // Check the type of the relation (many or single-valued)
        if self.is_to_one(&parent, &relation_alias)? {
            if !is_set(&self.nodes[base_node].1, &relation_key) {
                let element = if is_nonempty {
                    self.element(data, dql_alias)
                } else {
                    Value::Null
                };
                self.nodes[base_node]
                    .1
                    .insert(relation_key.clone(), element);
            }
            if self.node_aliases.contains(dql_alias)
                && let Some(node) = node_of(self.nodes[base_node].1.get(&relation_key))
            {
                self.result_pointers.insert(dql_alias.to_owned(), node);
            }
            return Ok(());
        }

        let mut collection = match self.nodes[base_node].1.get_mut(&relation_key) {
            Some(Value::Array(collection)) => std::mem::take(collection),
            _ => PhpArray::new(),
        };
        let mut index = None;
        if is_nonempty {
            let id_of = |alias: &str| ids.id.get(alias).cloned().unwrap_or_default();
            let known = self
                .identifier_map
                .entry(format!("{parent}.{dql_alias}"))
                .or_default()
                .entry(id_of(&parent))
                .or_default()
                .get(&id_of(dql_alias))
                .cloned();
            index = known.filter(|index| is_set(&collection, index));

            if index.is_none() {
                let element = self.element(data, dql_alias);
                if let Some(index_by) = rsm.index_by_map.get(dql_alias) {
                    collection.insert(row_key(row, index_by), element);
                } else {
                    push(&mut collection, element)?;
                }
                let last = collection.last().map_or(Key::Int(0), |(k, _)| k.clone());
                self.identifier_map
                    .entry(format!("{parent}.{dql_alias}"))
                    .or_default()
                    .entry(id_of(&parent))
                    .or_default()
                    .insert(id_of(dql_alias), last.clone());
                index = Some(last);
            }
        }

        if self.node_aliases.contains(dql_alias) {
            let element = match &index {
                Some(index) => collection.get(index),
                None => collection.last().map(|(_, element)| element),
            };
            if let Some(node) = node_of(element) {
                self.result_pointers.insert(dql_alias.to_owned(), node);
            }
        }
        self.nodes[base_node]
            .1
            .insert(relation_key, Value::Array(collection));
        Ok(())
    }

    /// The part of `hydrateRow()` for a root result element: its result key.
    fn hydrate_root_element(
        &mut self,
        row: &PhpArray,
        dql_alias: &str,
        data: PhpArray,
        ids: &RowIds,
        result: &mut PhpArray,
    ) -> Result<Key, Thrown> {
        let rsm = self.columns.rsm;
        // if this row has a NULL value for the root result id then make it a
        // null result.
        if !ids.nonempty_components.contains(dql_alias) {
            push(result, root_element(rsm, dql_alias, Value::Null))?;
            let result_key = Key::Int(self.result_counter);
            self.result_counter += 1;
            return Ok(result_key);
        }

        let own_id = ids.id.get(dql_alias).cloned().unwrap_or_default();
        // Check for an existing element
        let existing = self
            .root_identifier_map
            .get(dql_alias)
            .and_then(|map| map.get(&own_id))
            .filter(|_| !self.is_simple_query)
            .cloned();
        if let Some(result_key) = existing {
            if self.node_aliases.contains(dql_alias) {
                let element = match result.get(&result_key) {
                    Some(Value::Array(element)) if rsm.is_mixed => {
                        element.get(&entity_key(rsm, dql_alias))
                    }
                    element => element,
                };
                if let Some(node) = node_of(element) {
                    self.result_pointers.insert(dql_alias.to_owned(), node);
                }
            }
            return Ok(result_key);
        }

        let element = self.element(data, dql_alias);
        let node = node_of(Some(&element));
        let element = root_element(rsm, dql_alias, element);
        let result_key = if let Some(index_by) = rsm.index_by_map.get(dql_alias) {
            let result_key = row_key(row, index_by);
            result.insert(result_key.clone(), element);
            result_key
        } else {
            let result_key = Key::Int(self.result_counter);
            push(result, element)?;
            self.result_counter += 1;
            result_key
        };

        self.root_identifier_map
            .entry(dql_alias.to_owned())
            .or_default()
            .insert(own_id, result_key.clone());

        if let Some(node) = node {
            self.result_pointers.insert(dql_alias.to_owned(), node);
            self.root_nodes.push((
                result_key.clone(),
                rsm.is_mixed.then(|| entity_key(rsm, dql_alias)),
                node,
            ));
        }
        Ok(result_key)
    }

    /// `hydrateIteratedRowEntities($row, $data, $nonemptyComponents)`:
    /// hydrates the entities of a row on their own, as used by
    /// `toIterable()`.
    ///
    /// A single row holds at most one element per DQL alias, and joined DQL
    /// aliases come after their parent, so the elements are first collected
    /// in row order, with an empty relation in their parent, and then
    /// attached to their parent in reverse row order, which completes each
    /// element before it is attached.
    fn hydrate_iterated_row_entities(
        &mut self,
        row: &PhpArray,
        data: Vec<(String, Option<PhpArray>)>,
        ids: &RowIds,
        result: &mut PhpArray,
    ) -> Result<Option<Key>, Thrown> {
        let rsm = self.columns.rsm;
        let mut elements: HashMap<String, PhpArray> = HashMap::new();
        let mut joined_aliases = Vec::new();
        let mut root_aliases = Vec::new();

        for (dql_alias, element_data) in data {
            let is_nonempty = ids.nonempty_components.contains(&dql_alias);
            let element_data = element_data.unwrap_or_default();
            let Some(parent) = rsm.parent_alias_map.get(&dql_alias) else {
                if is_nonempty {
                    elements.insert(dql_alias.clone(), element_data);
                }
                root_aliases.push(dql_alias);
                continue;
            };

            // missing parent data, skipping as RIGHT JOIN hydration is not
            // supported.
            if !elements.contains_key(parent) {
                continue;
            }

            let relation_alias = rsm
                .relation_map
                .get(&dql_alias)
                .cloned()
                .unwrap_or_default();
            let relation_key = Key::from(relation_alias.as_str());
            let is_to_one = self.is_to_one(parent, &relation_alias)?;
            if let Some(parent) = elements.get_mut(parent)
                && !is_set(parent, &relation_key)
            {
                let empty = if is_to_one {
                    Value::Null
                } else {
                    Value::Array(PhpArray::new())
                };
                parent.insert(relation_key.clone(), empty);
            }

            if is_nonempty {
                elements.insert(dql_alias.clone(), element_data);
                joined_aliases.push((dql_alias, parent.clone(), relation_key, is_to_one));
            }
        }

        for (dql_alias, parent, relation_key, is_to_one) in joined_aliases.into_iter().rev() {
            let element = Value::Array(elements.get(&dql_alias).cloned().unwrap_or_default());
            let Some(parent) = elements.get_mut(&parent) else {
                continue;
            };
            if is_to_one {
                parent.insert(relation_key, element);
            } else if let Some(Value::Array(collection)) = parent.get_mut(&relation_key) {
                match rsm.index_by_map.get(&dql_alias) {
                    Some(index_by) => collection.insert(row_key(row, index_by), element),
                    None => push(collection, element)?,
                }
            }
        }

        let mut result_key = None;
        for dql_alias in root_aliases {
            let element = elements.get(&dql_alias).cloned();
            let index_by = rsm
                .index_by_map
                .get(&dql_alias)
                .filter(|_| element.is_some());
            let element = root_element(rsm, &dql_alias, element.map_or(Value::Null, Value::Array));
            if let Some(index_by) = index_by {
                let key = row_key(row, index_by);
                result.insert(key.clone(), element);
                result_key = Some(key);
            } else {
                push(result, element)?;
                result_key = result.last().map(|(key, _)| key.clone());
                self.result_counter += 1;
            }
        }
        Ok(result_key)
    }

    /// `materializeNodes()`: replaces the node ids in the nodes and the
    /// result with the nested node data.
    ///
    /// Joined nodes are always created after the node they are joined to, so
    /// iterating the nodes in reverse order completes each node before it is
    /// put into its parent.
    fn materialize_nodes(&mut self) {
        let mut nodes = std::mem::take(&mut self.nodes);
        for node in (0..nodes.len()).rev() {
            let Some(relations) = self.node_relations.get(&nodes[node].0) else {
                continue;
            };
            for relation_alias in relations {
                let relation_key = Key::from(relation_alias.as_str());
                let nested = match nodes[node].1.get(&relation_key) {
                    Some(Value::Array(children)) => Value::Array(
                        children
                            .iter()
                            .filter_map(|(key, child)| {
                                let child = node_of(Some(child))?;
                                Some((key.clone(), Value::Array(nodes[child].1.clone())))
                            })
                            .collect(),
                    ),
                    element => match node_of(element) {
                        Some(child) => Value::Array(nodes[child].1.clone()),
                        None => continue,
                    },
                };
                nodes[node].1.insert(relation_key, nested);
            }
        }

        for (result_key, entity_key, node) in std::mem::take(&mut self.root_nodes) {
            let element = match (self.hydration_result.get_mut(&result_key), &entity_key) {
                (Some(Value::Array(element)), Some(entity_key)) => element.get_mut(entity_key),
                (element, None) => element,
                _ => None,
            };
            if let Some(element) = element
                && node_of(Some(element)) == Some(node)
            {
                *element = Value::Array(std::mem::take(&mut nodes[node].1));
            }
        }
    }

    /// The end of `hydrateRow()`: the scalars and the new objects of a mixed
    /// result.
    fn append_scalars_and_objects(
        &mut self,
        row: &PhpArray,
        row_data: RowData,
        mut result_key: Option<Key>,
        result: &mut PhpArray,
    ) {
        if result_key.is_none() {
            self.result_counter += 1;
        }

        let scalar_count = row_data.scalars.as_ref().map_or(0, PhpArray::len);
        // Append scalar values to mixed result sets
        if let Some(scalars) = row_data.scalars {
            // this only ever happens when no object is fetched (scalar
            // result only)
            let key = match &result_key {
                Some(key) => key.clone(),
                None => match self.columns.rsm.index_by_map.get("scalars") {
                    Some(column) => row_key(row, column),
                    None => Key::Int(self.result_counter - 1),
                },
            };
            for (name, value) in scalars.iter() {
                set_in_row(result, &key, name.clone(), value.clone());
            }
            result_key = Some(key);
        }

        // Append new object to mixed result sets
        if !row_data.new_objects.is_empty() {
            let key = result_key.unwrap_or(Key::Int(self.result_counter - 1));
            let count = row_data.new_objects.len();
            for (obj_index, obj, args) in row_data.new_objects {
                if args == scalar_count || (scalar_count == 0 && count == 1) {
                    result.insert(key.clone(), obj);
                    continue;
                }
                set_in_row(result, &key, obj_index, obj);
            }
        }
    }

    /// The deprecated `hydrateRowData($row, &$result)`, only used for
    /// classes that still override it.
    #[allow(clippy::too_many_lines, reason = "hydrateRowData(), in its order")]
    fn hydrate_row_data(&mut self, row: &PhpArray, result: &mut PhpArray) -> Result<(), Thrown> {
        let rsm = self.columns.rsm;
        // 1) Initialize
        let (mut row_data, ids) = self.gather_row(row)?;
        let RowIds {
            id,
            nonempty_components,
        } = ids;

        let mut result_key: Option<Key> = None;

        // 2) Now hydrate the data found in the current row.
        for (dql_alias, data) in std::mem::take(&mut row_data.data) {
            let dql_alias = dql_alias.as_str();
            let data = data.unwrap_or_default();
            let mut index: Option<Key> = None;

            if let Some(parent) = rsm.parent_alias_map.get(dql_alias) {
                // It's a joined result
                let path = format!("{parent}.{dql_alias}");

                // missing parent data, skipping as RIGHT JOIN hydration is
                // not supported.
                if !nonempty_components.contains(parent) {
                    continue;
                }

                // Get a reference to the right element in the result tree.
                // This element will get the associated element attached.
                let base_path: Vec<Key> =
                    if rsm.is_mixed && self.legacy_root_aliases.contains(parent) {
                        // reset($this->resultPointers) and its first key
                        let first_key = match self.legacy_result_pointers.first() {
                            Some((_, Some(first))) => match at(result, first) {
                                Some(Value::Array(first)) => first.keys().next().cloned(),
                                _ => None,
                            },
                            _ => None,
                        }
                        .unwrap_or_else(|| Key::from(""));
                        if let Some(Some(p)) = self.pointer(parent) {
                            let mut p = p.clone();
                            p.push(first_key);
                            p
                        } else {
                            self.unset_pointer(dql_alias);
                            continue;
                        }
                    } else if let Some(Some(p)) = self.pointer(parent) {
                        p.clone()
                    } else {
                        self.unset_pointer(dql_alias); // Ticket #1228
                        continue;
                    };

                let relation_alias = rsm.relation_map.get(dql_alias).cloned().unwrap_or_default();
                let is_to_one = self.is_to_one(parent, &relation_alias)?;
                let relation_key = Key::from(relation_alias.as_str());
                let Some(base_element) = array_at(result, &base_path) else {
                    continue;
                };

                let one_to_one;
                // Check the type of the relation (many or single-valued)
                if is_to_one {
                    one_to_one = true;
                    if base_element.get(&relation_key).is_none_or(Value::is_null) {
                        if nonempty_components.contains(dql_alias) {
                            base_element.insert(relation_key.clone(), Value::Array(data));
                        } else {
                            base_element.insert(relation_key.clone(), Value::Null);
                        }
                    }
                } else {
                    one_to_one = false;
                    if base_element.get(&relation_key).is_none_or(Value::is_null) {
                        base_element.insert(relation_key.clone(), Value::Array(PhpArray::new()));
                    }

                    if nonempty_components.contains(dql_alias) {
                        let parent_id = id.get(parent).cloned().unwrap_or_default();
                        let own_id = id.get(dql_alias).cloned().unwrap_or_default();
                        index = self
                            .identifier_map
                            .get(&path)
                            .and_then(|m| m.get(&parent_id))
                            .and_then(|m| m.get(&own_id))
                            .cloned();
                        let index_is_valid = index.as_ref().is_some_and(|index| {
                            matches!(base_element.get(&relation_key), Some(Value::Array(coll)) if coll.get(index).is_some_and(|v| !v.is_null()))
                        });

                        if !index_is_valid {
                            let Some(Value::Array(coll)) = base_element.get_mut(&relation_key)
                            else {
                                continue;
                            };
                            if let Some(index_by) = rsm.index_by_map.get(dql_alias) {
                                let key = row_key(row, index_by);
                                coll.insert(key, Value::Array(data));
                            } else {
                                push(coll, Value::Array(data))?;
                            }
                            let last = coll.last().map_or(Key::Int(0), |(k, _)| k.clone());
                            self.identifier_map
                                .entry(path)
                                .or_default()
                                .entry(parent_id)
                                .or_default()
                                .insert(own_id, last);
                        }
                    }
                }

                let mut coll_path = base_path;
                coll_path.push(relation_key);
                if matches!(at(result, &coll_path), Some(Value::Array(_))) {
                    self.update_result_pointer(result, coll_path, index, dql_alias, one_to_one);
                }
            } else {
                // It's a root result element

                self.legacy_root_aliases.insert(dql_alias.to_owned()); // Mark as root
                // if this row has a NULL value for the root result id then
                // make it a null result.
                if !nonempty_components.contains(dql_alias) {
                    push(result, root_element(rsm, dql_alias, Value::Null))?;
                    result_key = Some(Key::Int(self.result_counter));
                    self.result_counter += 1;
                    continue;
                }

                let own_id = id.get(dql_alias).cloned().unwrap_or_default();
                // Check for an existing element
                let existing = self
                    .root_identifier_map
                    .get(dql_alias)
                    .and_then(|m| m.get(&own_id))
                    .cloned();
                match existing {
                    Some(existing) if !self.is_simple_query => {
                        result_key = Some(existing.clone());
                        index = Some(existing);
                    }
                    _ => {
                        let element = root_element(rsm, dql_alias, Value::Array(data));
                        let key = if let Some(index_by) = rsm.index_by_map.get(dql_alias) {
                            let key = row_key(row, index_by);
                            result.insert(key.clone(), element);
                            key
                        } else {
                            let key = Key::Int(self.result_counter);
                            push(result, element)?;
                            self.result_counter += 1;
                            key
                        };
                        self.root_identifier_map
                            .entry(dql_alias.to_owned())
                            .or_default()
                            .insert(own_id, key.clone());
                        result_key = Some(key);
                    }
                }

                self.update_result_pointer(result, Vec::new(), index, dql_alias, false);
            }
        }

        self.append_scalars_and_objects(row, row_data, result_key, result);
        Ok(())
    }

    /// `updateLegacyResultPointer(&$coll, $index, $dqlAlias, $oneToOne)`.
    fn update_result_pointer(
        &mut self,
        result: &PhpArray,
        coll_path: Vec<Key>,
        index: Option<Key>,
        dql_alias: &str,
        one_to_one: bool,
    ) {
        let coll = if coll_path.is_empty() {
            Some(result)
        } else {
            match at(result, &coll_path) {
                Some(Value::Array(coll)) => Some(coll),
                _ => None,
            }
        };
        let Some(coll) = coll else {
            self.unset_pointer(dql_alias); // Ticket #1228
            return;
        };

        if one_to_one {
            self.set_pointer(dql_alias, coll_path);
            return;
        }

        if let Some(index) = index {
            let mut path = coll_path;
            path.push(index);
            self.set_pointer(dql_alias, path);
            return;
        }

        let Some((last, _)) = coll.last() else {
            return;
        };
        let mut path = coll_path;
        path.push(last.clone());
        self.set_pointer(dql_alias, path);
    }
}
