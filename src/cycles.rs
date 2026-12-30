//! Frees entities that refer to each other, as PHP's cycle collector does.
//!
//! The two sides of a bidirectional association hold each other. PHP's
//! `gc_collect_cycles()` frees them when nothing else refers to them; a
//! reference count alone never does, so each request that loaded a user
//! with its phone numbers kept both for ever.
//!
//! The collection starts when a `UnitOfWork` lets its entities go
//! (`clear()`, or the end of its entity manager), and it uses trial
//! deletion: it counts the references to each object that come from the
//! properties and collections of the other objects. An object with more
//! references than that is in use outside, and so is everything that it
//! refers to. The rest is unreachable, and its properties are emptied.
//!
//! Each reference that this module does not know, such as one from a
//! closure or from an object of another kind, counts as a use from
//! outside. So an error in the count keeps an object, and never empties
//! one that is in use. Objects still in use are examined again at the next
//! collection.
//!
//! Upstream: none

use std::collections::{HashMap, VecDeque};
use std::mem;
use std::sync::{Arc, Mutex, Weak};

use php2rs_compatibility_tools::value::{Object, PhpArray, PhpObject, Value};
use php2rs_doctrine_collections::ArrayCollection;
use php2rs_doctrine_collections::object::ArrayCollectionObject;

use crate::object::EntityObject;
use crate::persistent_collection::PersistentCollection;
use crate::poison::IgnorePoison as _;

/// The entities that were in use when their `UnitOfWork` let them go.
static IN_USE: Mutex<Vec<Weak<dyn PhpObject>>> = Mutex::new(Vec::new());

/// An object that the collection reached.
struct Node {
    /// The only reference of the collection itself.
    object: Object,
    /// The references from properties and collections of other nodes.
    known_references: usize,
    /// The positions of the objects that this one refers to.
    targets: Vec<usize>,
}

/// The objects that can be reached from the released entities.
#[derive(Default)]
struct Graph {
    nodes: Vec<Node>,
    /// The position of each object, by its address.
    positions: HashMap<usize, usize>,
}

impl Graph {
    /// The position of an object, which is added when it is new.
    fn position(&mut self, object: Object) -> usize {
        let next = self.nodes.len();
        let address = Arc::as_ptr(&object).addr();
        let position = *self.positions.entry(address).or_insert(next);
        if position == next {
            self.nodes.push(Node {
                object,
                known_references: 0,
                targets: Vec::new(),
            });
        }
        position
    }

    /// Follows the references of the node at `position`.
    fn follow(&mut self, position: usize) {
        let object = Arc::clone(&self.nodes[position].object);
        let mut found = Vec::new();
        let owner = visit_references(&*object, &mut |target| {
            if is_followed(&**target) {
                found.push(Arc::clone(target));
            }
        });
        let mut targets = Vec::with_capacity(found.len());
        for target in found {
            let target = self.position(target);
            self.nodes[target].known_references += 1;
            targets.push(target);
        }
        targets.extend(owner.map(|owner| self.position(owner)));
        self.nodes[position].targets = targets;
    }

    /// Whether each node is in use outside, or by a node that is.
    fn in_use(&self) -> Vec<bool> {
        let mut in_use: Vec<bool> = self
            .nodes
            .iter()
            .map(|node| Arc::strong_count(&node.object) > node.known_references + 1)
            .collect();
        let mut queue: VecDeque<usize> = (0..self.nodes.len())
            .filter(|position| in_use[*position])
            .collect();
        while let Some(position) = queue.pop_front() {
            for &target in &self.nodes[position].targets {
                if !mem::replace(&mut in_use[target], true) {
                    queue.push_back(target);
                }
            }
        }
        in_use
    }
}

/// Whether the references of an object are known.
fn is_followed(object: &dyn PhpObject) -> bool {
    object.downcast_ref::<EntityObject>().is_some()
        || object.downcast_ref::<PersistentCollection>().is_some()
        || object.downcast_ref::<ArrayCollectionObject>().is_some()
}

/// Calls `visit` for each reference that an object holds, and gives the
/// owner of a persistent collection. PHP's collection holds its owner. Here
/// it does so weakly: the owner is in use when the collection is, but the
/// collection is no reference to it.
fn visit_references(object: &dyn PhpObject, visit: &mut dyn FnMut(&Object)) -> Option<Object> {
    if let Some(entity) = object.downcast_ref::<EntityObject>() {
        entity.visit_values(&mut |value| visit_value(value, visit));
    } else if let Some(collection) = object.downcast_ref::<PersistentCollection>() {
        return collection.visit_contents(|elements, snapshot| {
            visit_collection(elements, visit);
            visit_array(snapshot, visit);
        });
    } else if let Some(collection) = object.downcast_ref::<ArrayCollectionObject>() {
        visit_collection(&mut collection.lock(), visit);
    }
    None
}

/// Takes what an unreachable object holds.
fn take_contents(object: &dyn PhpObject) -> Vec<Value> {
    let mut contents = Vec::new();
    if let Some(entity) = object.downcast_ref::<EntityObject>() {
        entity.visit_values(&mut |value| contents.push(mem::take(value)));
    } else if let Some(collection) = object.downcast_ref::<PersistentCollection>() {
        collection.visit_contents(|elements, snapshot| {
            contents.push(Value::Array(elements.to_array()));
            elements.clear();
            contents.push(Value::Array(mem::take(snapshot)));
        });
    } else if let Some(collection) = object.downcast_ref::<ArrayCollectionObject>() {
        let mut elements = collection.lock();
        contents.push(Value::Array(elements.to_array()));
        elements.clear();
    }
    contents
}

/// Calls `visit` for each element that is an object.
fn visit_collection(collection: &mut ArrayCollection, visit: &mut dyn FnMut(&Object)) {
    // `set()` separates the storage: see `visit_array()`.
    let first = collection.to_array();
    if let Some((key, value)) = first.first() {
        collection.set(key.clone(), value.clone());
    }
    for value in collection.to_array().values() {
        if let Value::Object(object) = value {
            visit(object);
        }
    }
}

fn visit_value(value: &mut Value, visit: &mut dyn FnMut(&Object)) {
    match value {
        Value::Object(object) => visit(object),
        Value::Array(array) => visit_array(array, visit),
        _ => {}
    }
}

/// Calls `visit` for each object in an array.
///
/// Copies of an array share one storage, and so one reference to each
/// object. `get_mut()` separates this array from its copies, so that each
/// reference that is counted here belongs to this array alone.
fn visit_array(array: &mut PhpArray, visit: &mut dyn FnMut(&Object)) {
    let is_nested = |value: &Value| matches!(value, Value::Object(_) | Value::Array(_));
    let keys: Vec<_> = array
        .iter()
        .filter(|(_, value)| is_nested(value))
        .map(|(key, _)| key.clone())
        .collect();
    for key in keys {
        if let Some(value) = array.get_mut(&key) {
            visit_value(value, visit);
        }
    }
}

/// Frees the unreachable objects among `released` and what they refer to.
pub(crate) fn collect(released: Vec<Object>) {
    let earlier = mem::take(&mut *IN_USE.lock().ignore_poison());
    let mut graph = Graph::default();
    for object in released
        .into_iter()
        .chain(earlier.iter().filter_map(Weak::upgrade))
    {
        if is_followed(&*object) {
            graph.position(object);
        }
    }
    drop(earlier);
    let mut position = 0;
    while position < graph.nodes.len() {
        graph.follow(position);
        position += 1;
    }

    let in_use = graph.in_use();
    let mut remaining = Vec::new();
    // The contents are dropped when all objects are empty, so that a long
    // chain of entities is not freed by recursion.
    let mut contents = Vec::new();
    for (node, is_in_use) in graph.nodes.iter().zip(in_use) {
        if is_in_use {
            if node.object.downcast_ref::<EntityObject>().is_some() {
                remaining.push(Arc::downgrade(&node.object));
            }
        } else {
            contents.append(&mut take_contents(&*node.object));
        }
    }
    drop(contents);
    drop(graph);
    if !remaining.is_empty() {
        IN_USE.lock().ignore_poison().append(&mut remaining);
    }
}
