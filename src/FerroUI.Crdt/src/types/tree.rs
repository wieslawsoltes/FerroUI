//! Kleppmann-style cycle-free replicated Move-Tree CRDT with per-node LWW fields.
//!
//! Designed to back hierarchical UI trees and `HierarchicalTreeDataGridSource`:
//! - Concurrent drag-and-drop reparenting (including cyclic moves `A -> B` and `B -> A` or
//!   N-node cycles) deterministically converges to the exact same cycle-free forest on all peers.
//! - Sibling ordering uses arbitrary-precision [`OrderKey`]s with [`NodeId`] tie-breaking.
//! - Per-node cell fields use [`LwwMap`] so renaming/editing a node commutes with moving it.
//! - Soft-deletion moves a node to [`TreeParent::Trash`]; undoing a delete moves it back to its
//!   prior parent without losing concurrent edits inside its subtree.

use crate::clock::OpId;
use crate::error::{validate_identifier, Result};
use crate::order_key::OrderKey;
use crate::types::lww::LwwMap;
use crate::value::CrdtValue;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Stable cross-replica identifier for a node inside a [`MoveTree`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NodeId(String);

impl NodeId {
    /// Creates a validated `NodeId`.
    pub fn new(id: impl Into<String>) -> Result<Self> {
        let id = id.into();
        validate_identifier(&id, "tree node id")?;
        Ok(Self(id))
    }

    /// Derives a globally unique `NodeId` from the creating operation's `OpId` and ordinal.
    pub fn from_op(op_id: &OpId, ordinal: usize) -> Self {
        if ordinal == 0 {
            Self(op_id.stable_key())
        } else {
            Self(format!("{}:{}", op_id.stable_key(), ordinal))
        }
    }

    /// Returns the string slice of this node ID.
    #[inline]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for NodeId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl From<&str> for NodeId {
    fn from(s: &str) -> Self {
        Self(s.to_owned())
    }
}

impl From<String> for NodeId {
    fn from(s: String) -> Self {
        Self(s)
    }
}

/// Logical parent location of a node inside a [`MoveTree`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id")]
pub enum TreeParent {
    /// Top-level root list of the tree.
    Root,
    /// Child of another node.
    Node(NodeId),
    /// Soft-deleted tombstone container (supports conflict-free undo/resurrection).
    Trash,
}

/// A single structural insert/move/delete/restore operation in the Kleppmann move log.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TreeMoveOp {
    pub id: OpId,
    /// Ordinal of this edit inside its parent [`crate::Operation`], allowing multiple
    /// structural moves/inserts inside one atomic transaction or undo step.
    #[serde(default)]
    pub edit_index: u32,
    pub node: NodeId,
    pub parent: TreeParent,
    pub order_key: OrderKey,
}

mod move_log_serde {
    use super::{OpId, TreeMoveOp};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::collections::BTreeMap;

    pub fn serialize<S>(
        map: &BTreeMap<(OpId, u32), TreeMoveOp>,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let entries: Vec<&TreeMoveOp> = map.values().collect();
        entries.serialize(serializer)
    }

    pub fn deserialize<'de, D>(
        deserializer: D,
    ) -> std::result::Result<BTreeMap<(OpId, u32), TreeMoveOp>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let entries = Vec::<TreeMoveOp>::deserialize(deserializer)?;
        let mut map = BTreeMap::new();
        for entry in entries {
            map.insert((entry.id.clone(), entry.edit_index), entry);
        }
        Ok(map)
    }
}

/// Materialized state of a node in a [`MoveTree`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TreeNodeRecord {
    pub id: NodeId,
    pub parent: TreeParent,
    pub order_key: OrderKey,
    pub fields: LwwMap,
}

/// Cycle-free replicated Move-Tree CRDT.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveTree {
    /// Canonical Kleppmann structural log sorted strictly by `(OpId, edit_index)`.
    #[serde(with = "move_log_serde")]
    move_log: BTreeMap<(OpId, u32), TreeMoveOp>,
    /// Per-node LWW field maps (independent of structural moves; always commute).
    fields: BTreeMap<NodeId, LwwMap>,
    /// Materialized structural parents & order keys derived from `move_log`.
    #[serde(skip)]
    structure: BTreeMap<NodeId, (TreeParent, OrderKey)>,
    /// Winning `OpId` that last moved each node in `structure` (for `SkipOverwritten` undo).
    #[serde(skip)]
    structure_writers: BTreeMap<NodeId, OpId>,
    #[serde(skip)]
    max_applied: Option<(OpId, u32)>,
    #[serde(skip)]
    needs_replay: bool,
}

impl MoveTree {
    /// Creates an empty move-tree CRDT.
    pub fn new() -> Self {
        Self::default()
    }

    /// Applies a structural move/insert/delete/restore operation.
    ///
    /// - If `(op.id, op.edit_index)` is strictly greater than every previously applied op,
    ///   executes incrementally in `O(tree_depth)` time.
    /// - If it arrived out of order, marks for deterministic log replay so all replicas
    ///   converge identically and remain strictly cycle-free.
    pub fn apply_move(&mut self, op: TreeMoveOp) -> bool {
        let log_key = (op.id.clone(), op.edit_index);
        if self.move_log.contains_key(&log_key) {
            return false;
        }
        self.fields.entry(op.node.clone()).or_default();
        self.move_log.insert(log_key.clone(), op.clone());

        let is_in_order =
            !self.needs_replay && self.max_applied.as_ref().is_none_or(|max| log_key > *max);
        if is_in_order {
            Self::execute_single_move(&mut self.structure, &mut self.structure_writers, &op);
            self.max_applied = Some(log_key);
        } else {
            self.needs_replay = true;
            self.replay_structure();
        }
        true
    }

    /// Applies a per-node field write (`Some(value)`) or deletion (`None`).
    ///
    /// Returns `true` if `op_id` won for `(node, key)`.
    pub fn apply_field(
        &mut self,
        node: &NodeId,
        key: String,
        value: Option<CrdtValue>,
        op_id: OpId,
    ) -> bool {
        let map = self.fields.entry(node.clone()).or_default();
        map.apply(key, value, op_id).is_some()
    }

    /// Ensures structural materialization is up to date (e.g. immediately after deserialization).
    pub fn ensure_materialized(&mut self) {
        if self.needs_replay || (self.structure.is_empty() && !self.move_log.is_empty()) {
            self.replay_structure();
        }
    }

    fn replay_structure(&mut self) {
        self.structure.clear();
        self.structure_writers.clear();
        let mut last = None;
        for (key, op) in &self.move_log {
            Self::execute_single_move(&mut self.structure, &mut self.structure_writers, op);
            last = Some(key.clone());
        }
        self.max_applied = last;
        self.needs_replay = false;
    }

    /// Kleppmann ancestor cycle check: returns `true` if moving `node` under `target_parent`
    /// would create a cycle (`node` is `target_parent` or an ancestor of `target_parent`).
    fn would_create_cycle(
        structure: &BTreeMap<NodeId, (TreeParent, OrderKey)>,
        node: &NodeId,
        target_parent: &TreeParent,
    ) -> bool {
        let TreeParent::Node(mut cursor) = target_parent.clone() else {
            return false;
        };
        let mut visited = BTreeSet::new();
        loop {
            if &cursor == node {
                return true;
            }
            if !visited.insert(cursor.clone()) {
                // Defensive guard; invariant guarantees no cycle exists in `structure`.
                return true;
            }
            match structure.get(&cursor) {
                Some((TreeParent::Node(next), _)) => cursor = next.clone(),
                _ => return false,
            }
        }
    }

    fn execute_single_move(
        structure: &mut BTreeMap<NodeId, (TreeParent, OrderKey)>,
        writers: &mut BTreeMap<NodeId, OpId>,
        op: &TreeMoveOp,
    ) {
        if Self::would_create_cycle(structure, &op.node, &op.parent) {
            return;
        }
        structure.insert(op.node.clone(), (op.parent.clone(), op.order_key.clone()));
        writers.insert(op.node.clone(), op.id.clone());
    }

    /// Returns the current structural parent and order key of `node`.
    pub fn location(&mut self, node: &NodeId) -> Option<(TreeParent, OrderKey)> {
        self.ensure_materialized();
        self.structure.get(node).cloned()
    }

    /// Returns the [`OpId`] of the move that placed `node` in its current materialized location.
    pub fn location_writer(&self, node: &NodeId) -> Option<&OpId> {
        self.structure_writers.get(node)
    }

    /// Returns `true` if `node` is reachable from [`TreeParent::Root`] (not in Trash or orphaned).
    pub fn is_live(&mut self, node: &NodeId) -> bool {
        self.ensure_materialized();
        let mut cursor = node.clone();
        let mut visited = BTreeSet::new();
        loop {
            if !visited.insert(cursor.clone()) {
                return false;
            }
            match self.structure.get(&cursor) {
                Some((TreeParent::Root, _)) => return true,
                Some((TreeParent::Node(parent), _)) => cursor = parent.clone(),
                _ => return false,
            }
        }
    }

    /// Returns the ordered live child [`NodeId`]s under `parent` (`TreeParent::Root` or `TreeParent::Node(id)`).
    pub fn children_of(&mut self, parent: &TreeParent) -> Vec<NodeId> {
        self.ensure_materialized();
        if matches!(parent, TreeParent::Trash) {
            return Vec::new();
        }
        if let TreeParent::Node(parent_id) = parent {
            if !self.is_live(parent_id) {
                return Vec::new();
            }
        }
        let mut kids: Vec<(&OrderKey, &NodeId)> = self
            .structure
            .iter()
            .filter_map(|(id, (p, key))| (p == parent).then_some((key, id)))
            .collect();
        kids.sort_by(|a, b| a.0.cmp(b.0).then_with(|| a.1.cmp(b.1)));
        kids.into_iter().map(|(_, id)| id.clone()).collect()
    }

    /// Returns the ordered top-level live root [`NodeId`]s.
    pub fn roots(&mut self) -> Vec<NodeId> {
        self.children_of(&TreeParent::Root)
    }

    /// Returns the LWW field map for `node`.
    pub fn fields(&self, node: &NodeId) -> Option<&LwwMap> {
        self.fields.get(node)
    }

    /// Returns a specific live field value for `node`.
    pub fn field(&self, node: &NodeId, key: &str) -> Option<&CrdtValue> {
        self.fields.get(node).and_then(|m| m.get(key))
    }

    /// Returns the hierarchical index path (`[root_idx, child_idx, ...]`) of `node`,
    /// or `None` if `node` is deleted/orphaned.
    pub fn index_path(&mut self, node: &NodeId) -> Option<Vec<usize>> {
        self.ensure_materialized();
        if !self.is_live(node) {
            return None;
        }
        let mut reversed = Vec::new();
        let mut current = node.clone();
        loop {
            let (parent, _) = self.structure.get(&current)?.clone();
            let siblings = self.children_of(&parent);
            let idx = siblings.iter().position(|id| id == &current)?;
            reversed.push(idx);
            match parent {
                TreeParent::Root => break,
                TreeParent::Node(p) => current = p,
                TreeParent::Trash => return None,
            }
        }
        reversed.reverse();
        Some(reversed)
    }

    /// Resolves a hierarchical index path (`[root_idx, child_idx, ...]`) to its live [`NodeId`].
    pub fn node_at_path(&mut self, path: &[usize]) -> Option<NodeId> {
        if path.is_empty() {
            return None;
        }
        let mut parent = TreeParent::Root;
        let mut current = None;
        for &idx in path {
            let kids = self.children_of(&parent);
            let id = kids.get(idx)?.clone();
            parent = TreeParent::Node(id.clone());
            current = Some(id);
        }
        current
    }

    /// Returns the live order keys of all children under `parent` in canonical order.
    pub fn child_order_keys(&mut self, parent: &TreeParent) -> Vec<OrderKey> {
        let kids = self.children_of(parent);
        kids.into_iter()
            .filter_map(|id| self.structure.get(&id).map(|(_, k)| k.clone()))
            .collect()
    }

    /// Computes a fractional [`OrderKey`] for inserting a new child under `parent` at `index`.
    pub fn key_for_insert_at(&mut self, parent: &TreeParent, index: usize) -> OrderKey {
        let kids = self.children_of(parent);
        let clamped = index.min(kids.len());
        let left = clamped
            .checked_sub(1)
            .and_then(|i| kids.get(i))
            .and_then(|id| self.structure.get(id))
            .map(|(_, k)| k);
        let right = kids
            .get(clamped)
            .and_then(|id| self.structure.get(id))
            .map(|(_, k)| k);
        OrderKey::between(left, right)
    }

    /// Computes a fractional [`OrderKey`] for moving `moving_node` under `target_parent` at `index`.
    pub fn key_for_move_to(
        &mut self,
        moving_node: &NodeId,
        target_parent: &TreeParent,
        index: usize,
    ) -> OrderKey {
        let kids: Vec<NodeId> = self
            .children_of(target_parent)
            .into_iter()
            .filter(|id| id != moving_node)
            .collect();
        let clamped = index.min(kids.len());
        let left = clamped
            .checked_sub(1)
            .and_then(|i| kids.get(i))
            .and_then(|id| self.structure.get(id))
            .map(|(_, k)| k);
        let right = kids
            .get(clamped)
            .and_then(|id| self.structure.get(id))
            .map(|(_, k)| k);
        OrderKey::between(left, right)
    }

    /// Returns a complete snapshot of every live node in pre-order DFS traversal.
    pub fn live_nodes_preorder(&mut self) -> Vec<TreeNodeRecord> {
        self.ensure_materialized();
        let mut out = Vec::new();
        let roots = self.roots();
        let mut stack: Vec<NodeId> = roots.into_iter().rev().collect();
        while let Some(id) = stack.pop() {
            if let Some((parent, order_key)) = self.structure.get(&id).cloned() {
                let fields = self.fields.get(&id).cloned().unwrap_or_default();
                out.push(TreeNodeRecord {
                    id: id.clone(),
                    parent,
                    order_key,
                    fields,
                });
                let kids = self.children_of(&TreeParent::Node(id));
                for kid in kids.into_iter().rev() {
                    stack.push(kid);
                }
            }
        }
        out
    }

    /// Verifies that the materialized forest contains zero cycles (useful for invariants and tests).
    pub fn is_acyclic(&mut self) -> bool {
        self.ensure_materialized();
        for node in self.structure.keys() {
            let mut visited = BTreeSet::new();
            let mut cursor = node.clone();
            while let Some((TreeParent::Node(parent), _)) = self.structure.get(&cursor) {
                if !visited.insert(cursor.clone()) {
                    return false;
                }
                cursor = parent.clone();
            }
        }
        true
    }
}
