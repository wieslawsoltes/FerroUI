//! Unified CRDT Document (`CrdtDoc`), atomic transactions, wire synchronization envelopes,
//! bounded delta paging, snapshots, equivocation rejection, and fine-grained [`ChangeSet`] diffs.

use crate::clock::{ActorId, LamportClock, OpId, VersionVector};
use crate::error::{
    serialized_json_size, validate_identifier, validate_key, CrdtError, Result,
    MAX_EDITS_PER_TRANSACTION, MAX_MESSAGE_BYTES, MAX_OPERATIONS, MAX_SNAPSHOT_BYTES,
    PROTOCOL_VERSION,
};
use crate::order_key::OrderKey;
use crate::types::{
    CharId, ItemId, LwwMap, LwwRegister, MoveTree, NodeId, OrderedList, PnCounter, RgaText,
    TreeMoveOp, TreeParent,
};
use crate::value::CrdtValue;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Bound::{Excluded, Included};

/// A single atomic CRDT mutation carried inside an [`Operation`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op")]
pub enum CrdtEdit {
    /// Writes a value into a top-level LWW register (backs `CrdtSignal<T>`).
    SetRegister { key: String, value: CrdtValue },

    /// Sets a key inside a named `LwwMap`.
    MapSet {
        map: String,
        key: String,
        value: CrdtValue,
    },
    /// Tombstones a key inside a named `LwwMap`.
    MapRemove { map: String, key: String },

    /// Inserts an item into a named `OrderedList`.
    ListInsert {
        list: String,
        id: ItemId,
        order_key: OrderKey,
        value: CrdtValue,
    },
    /// Updates an existing item's value in a named `OrderedList`.
    ListSetValue {
        list: String,
        id: ItemId,
        value: CrdtValue,
    },
    /// Reorders an item in a named `OrderedList`.
    ListMove {
        list: String,
        id: ItemId,
        order_key: OrderKey,
    },
    /// Deletes (`alive = false`) or resurrects (`alive = true`) an item in a named `OrderedList`.
    ListSetAlive {
        list: String,
        id: ItemId,
        alive: bool,
    },

    /// Inserts a UTF-8 character span into a named `RgaText`.
    TextInsert {
        text: String,
        origin_left: Option<CharId>,
        content: String,
    },
    /// Marks character IDs deleted (`true`) or resurrected (`false`) in a named `RgaText`.
    TextSetDeleted {
        text: String,
        ids: Vec<CharId>,
        deleted: bool,
    },

    /// Adds a signed delta to a named `PnCounter`.
    CounterAdd { counter: String, delta: i64 },

    /// Inserts a row with initial cells into a named flat CRDT table (`TableView` / `FlatTreeDataGridSource`).
    TableInsertRow {
        table: String,
        row_id: ItemId,
        order_key: OrderKey,
        cells: BTreeMap<String, CrdtValue>,
    },
    /// Updates one cell in a named CRDT table.
    TableSetCell {
        table: String,
        row_id: ItemId,
        column: String,
        value: CrdtValue,
    },
    /// Removes (tombstones) one cell in a named CRDT table.
    TableRemoveCell {
        table: String,
        row_id: ItemId,
        column: String,
    },
    /// Reorders a row inside a named CRDT table.
    TableMoveRow {
        table: String,
        row_id: ItemId,
        order_key: OrderKey,
    },
    /// Deletes (`alive = false`) or resurrects (`alive = true`) a row in a named CRDT table.
    TableSetRowAlive {
        table: String,
        row_id: ItemId,
        alive: bool,
    },

    /// Inserts, reparents, reorders, deletes (`TreeParent::Trash`), or restores a node in a named `MoveTree`.
    TreeMoveNode {
        tree: String,
        node_id: NodeId,
        parent: TreeParent,
        order_key: OrderKey,
    },
    /// Sets one cell/field on a node in a named `MoveTree`.
    TreeSetField {
        tree: String,
        node_id: NodeId,
        field: String,
        value: CrdtValue,
    },
    /// Removes (tombstones) one cell/field on a node in a named `MoveTree`.
    TreeRemoveField {
        tree: String,
        node_id: NodeId,
        field: String,
    },
}

impl CrdtEdit {
    /// Validates every identifier, key, order key, and float inside this edit.
    pub fn validate(&self) -> Result<()> {
        match self {
            Self::SetRegister { key, value } => {
                validate_key(key, "register key")?;
                value.validate()
            }
            Self::MapSet { map, key, value } => {
                validate_identifier(map, "map name")?;
                validate_key(key, "map key")?;
                value.validate()
            }
            Self::MapRemove { map, key } => {
                validate_identifier(map, "map name")?;
                validate_key(key, "map key")
            }
            Self::ListInsert {
                list,
                id,
                order_key,
                value,
            } => {
                validate_identifier(list, "list name")?;
                validate_identifier(id.as_str(), "list item id")?;
                order_key.validate()?;
                value.validate()
            }
            Self::ListSetValue { list, id, value } => {
                validate_identifier(list, "list name")?;
                validate_identifier(id.as_str(), "list item id")?;
                value.validate()
            }
            Self::ListMove {
                list,
                id,
                order_key,
            } => {
                validate_identifier(list, "list name")?;
                validate_identifier(id.as_str(), "list item id")?;
                order_key.validate()
            }
            Self::ListSetAlive { list, id, .. } => {
                validate_identifier(list, "list name")?;
                validate_identifier(id.as_str(), "list item id")
            }
            Self::TextInsert {
                text,
                origin_left,
                content,
            } => {
                validate_identifier(text, "text name")?;
                if let Some(origin) = origin_left {
                    origin.op.validate()?;
                }
                if content.len() > MAX_MESSAGE_BYTES {
                    return Err(CrdtError::LimitExceeded(
                        "text insert payload exceeds limit".into(),
                    ));
                }
                Ok(())
            }
            Self::TextSetDeleted { text, ids, .. } => {
                validate_identifier(text, "text name")?;
                if ids.len() > 262_144 {
                    return Err(CrdtError::LimitExceeded(
                        "text delete span exceeds limit".into(),
                    ));
                }
                for id in ids {
                    id.op.validate()?;
                }
                Ok(())
            }
            Self::CounterAdd { counter, .. } => validate_identifier(counter, "counter name"),
            Self::TableInsertRow {
                table,
                row_id,
                order_key,
                cells,
            } => {
                validate_identifier(table, "table name")?;
                validate_identifier(row_id.as_str(), "table row_id")?;
                order_key.validate()?;
                for (col, val) in cells {
                    validate_key(col, "table column")?;
                    val.validate()?;
                }
                Ok(())
            }
            Self::TableSetCell {
                table,
                row_id,
                column,
                value,
            } => {
                validate_identifier(table, "table name")?;
                validate_identifier(row_id.as_str(), "table row_id")?;
                validate_key(column, "table column")?;
                value.validate()
            }
            Self::TableRemoveCell {
                table,
                row_id,
                column,
            } => {
                validate_identifier(table, "table name")?;
                validate_identifier(row_id.as_str(), "table row_id")?;
                validate_key(column, "table column")
            }
            Self::TableMoveRow {
                table,
                row_id,
                order_key,
            } => {
                validate_identifier(table, "table name")?;
                validate_identifier(row_id.as_str(), "table row_id")?;
                order_key.validate()
            }
            Self::TableSetRowAlive { table, row_id, .. } => {
                validate_identifier(table, "table name")?;
                validate_identifier(row_id.as_str(), "table row_id")
            }
            Self::TreeMoveNode {
                tree,
                node_id,
                parent,
                order_key,
            } => {
                validate_identifier(tree, "tree name")?;
                validate_identifier(node_id.as_str(), "tree node_id")?;
                if let TreeParent::Node(p) = parent {
                    validate_identifier(p.as_str(), "tree parent id")?;
                }
                order_key.validate()
            }
            Self::TreeSetField {
                tree,
                node_id,
                field,
                value,
            } => {
                validate_identifier(tree, "tree name")?;
                validate_identifier(node_id.as_str(), "tree node_id")?;
                validate_key(field, "tree field")?;
                value.validate()
            }
            Self::TreeRemoveField {
                tree,
                node_id,
                field,
            } => {
                validate_identifier(tree, "tree name")?;
                validate_identifier(node_id.as_str(), "tree node_id")?;
                validate_key(field, "tree field")
            }
        }
    }
}

/// An atomic replicated transaction authored by one peer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Operation {
    pub id: OpId,
    pub document_id: String,
    pub label: String,
    pub edits: Vec<CrdtEdit>,
}

impl Operation {
    /// Validates operation envelope invariants and every nested edit.
    pub fn validate(&self) -> Result<()> {
        self.id.validate()?;
        validate_identifier(&self.document_id, "operation document_id")?;
        if self.label.len() > 4096 {
            return Err(CrdtError::LimitExceeded(
                "operation label exceeds 4096 bytes".into(),
            ));
        }
        if self.edits.is_empty() || self.edits.len() > MAX_EDITS_PER_TRANSACTION {
            return Err(CrdtError::InvalidValue(format!(
                "operation must contain 1..={MAX_EDITS_PER_TRANSACTION} edits"
            )));
        }
        for edit in &self.edits {
            edit.validate()?;
        }
        Ok(())
    }
}

/// Wire synchronization envelope exchanged between replicas over any transport.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncEnvelope {
    pub protocol: u32,
    pub document_id: String,
    pub operations: Vec<Operation>,
}

impl SyncEnvelope {
    /// Encodes this envelope to JSON while enforcing [`MAX_MESSAGE_BYTES`].
    pub fn to_json(&self) -> Result<String> {
        let json = serde_json::to_string(self).map_err(|e| CrdtError::Codec(e.to_string()))?;
        if json.len() > MAX_MESSAGE_BYTES {
            return Err(CrdtError::LimitExceeded(format!(
                "sync envelope exceeds {MAX_MESSAGE_BYTES} bytes"
            )));
        }
        Ok(json)
    }

    /// Decodes a JSON sync envelope while enforcing [`MAX_MESSAGE_BYTES`].
    pub fn from_json(json: &str) -> Result<Self> {
        if json.len() > MAX_MESSAGE_BYTES {
            return Err(CrdtError::LimitExceeded(format!(
                "sync envelope exceeds {MAX_MESSAGE_BYTES} bytes"
            )));
        }
        serde_json::from_str(json).map_err(|e| CrdtError::Codec(e.to_string()))
    }
}

/// Durable complete checkpoint of a [`CrdtDoc`] suitable for local storage, IndexedDB,
/// file persistence, or onboarding a late-joining peer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentSnapshot {
    pub protocol: u32,
    pub document_id: String,
    pub operations: Vec<Operation>,
}

impl DocumentSnapshot {
    /// Serializes this snapshot to JSON while enforcing [`MAX_SNAPSHOT_BYTES`].
    pub fn to_json(&self) -> Result<String> {
        let json = serde_json::to_string(self).map_err(|e| CrdtError::Codec(e.to_string()))?;
        if json.len() > MAX_SNAPSHOT_BYTES {
            return Err(CrdtError::LimitExceeded(format!(
                "snapshot exceeds {MAX_SNAPSHOT_BYTES} bytes"
            )));
        }
        Ok(json)
    }

    /// Deserializes a snapshot from JSON while enforcing [`MAX_SNAPSHOT_BYTES`].
    pub fn from_json(json: &str) -> Result<Self> {
        if json.len() > MAX_SNAPSHOT_BYTES {
            return Err(CrdtError::LimitExceeded(format!(
                "snapshot exceeds {MAX_SNAPSHOT_BYTES} bytes"
            )));
        }
        serde_json::from_str(json).map_err(|e| CrdtError::Codec(e.to_string()))
    }
}

/// Fine-grained change summary for a single CRDT table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TableDelta {
    /// `true` if rows were inserted, deleted, restored, or reordered.
    pub structure_changed: bool,
    /// Per-row modified column names (for in-place `INotifyPropertyChanged` updates without row rebuild).
    pub modified_cells: BTreeMap<ItemId, BTreeSet<String>>,
}

/// Fine-grained change summary for a single CRDT MoveTree.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TreeDelta {
    /// `true` if nodes were inserted, moved, reparented, deleted, or restored.
    pub structure_changed: bool,
    /// Per-node modified field names (for in-place `INotifyPropertyChanged` updates).
    pub modified_fields: BTreeMap<NodeId, BTreeSet<String>>,
}

/// Fine-grained dirty report produced by every local commit or remote merge.
///
/// Used by the `ferroui-view` signal bridge, `TableView` models, and `TreeDataGrid` models
/// to notify *only* the exact affected signals, rows, and cells inside one glitch-free batch.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChangeSet {
    pub applied_ops: usize,
    pub duplicate_ops: usize,
    pub registers: BTreeSet<String>,
    pub maps: BTreeMap<String, BTreeSet<String>>,
    pub lists: BTreeSet<String>,
    pub texts: BTreeSet<String>,
    pub counters: BTreeSet<String>,
    pub tables: BTreeMap<String, TableDelta>,
    pub trees: BTreeMap<String, TreeDelta>,
}

impl ChangeSet {
    /// Returns `true` if no observable container state changed.
    pub fn is_empty(&self) -> bool {
        self.registers.is_empty()
            && self.maps.is_empty()
            && self.lists.is_empty()
            && self.texts.is_empty()
            && self.counters.is_empty()
            && self.tables.is_empty()
            && self.trees.is_empty()
    }

    /// Merges `other` into `self`.
    pub fn merge_from(&mut self, other: ChangeSet) {
        self.applied_ops += other.applied_ops;
        self.duplicate_ops += other.duplicate_ops;
        self.registers.extend(other.registers);
        for (m, keys) in other.maps {
            self.maps.entry(m).or_default().extend(keys);
        }
        self.lists.extend(other.lists);
        self.texts.extend(other.texts);
        self.counters.extend(other.counters);
        for (t, delta) in other.tables {
            let entry = self.tables.entry(t).or_default();
            entry.structure_changed |= delta.structure_changed;
            for (row, cols) in delta.modified_cells {
                entry.modified_cells.entry(row).or_default().extend(cols);
            }
        }
        for (t, delta) in other.trees {
            let entry = self.trees.entry(t).or_default();
            entry.structure_changed |= delta.structure_changed;
            for (node, fields) in delta.modified_fields {
                entry
                    .modified_fields
                    .entry(node)
                    .or_default()
                    .extend(fields);
            }
        }
    }
}

/// Internal CRDT storage for a flat collaborative table (rows ordered by [`OrderedList`] + per-row [`LwwMap`]).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableState {
    pub rows: OrderedList,
    pub cells: BTreeMap<ItemId, LwwMap>,
}

impl TableState {
    /// Returns the ordered live row IDs.
    pub fn live_row_ids(&self) -> Vec<ItemId> {
        self.rows
            .live_entries()
            .into_iter()
            .map(|e| e.id.clone())
            .collect()
    }

    /// Returns the live cell value at `(row_id, column)`.
    pub fn cell(&self, row_id: &ItemId, column: &str) -> Option<&CrdtValue> {
        self.cells.get(row_id).and_then(|m| m.get(column))
    }

    /// Returns the LWW writer `OpId` for `(row_id, column)`.
    pub fn cell_writer(&self, row_id: &ItemId, column: &str) -> Option<&OpId> {
        self.cells.get(row_id).and_then(|m| m.writer(column))
    }

    /// Returns the full live cell map for `row_id`.
    pub fn row_cells(&self, row_id: &ItemId) -> BTreeMap<String, CrdtValue> {
        self.cells
            .get(row_id)
            .map(LwwMap::to_live_map)
            .unwrap_or_default()
    }
}

/// Portable, thread-safe (`Send + Sync`) CRDT document combining signals (registers),
/// maps, ordered lists, collaborative RGA text, PN-counters, flat tables, and Kleppmann MoveTrees.
///
/// `CrdtDoc` has zero UI, socket, or platform dependencies and runs identically on Desktop,
/// Mobile, Server, and WebAssembly (`wasm32-unknown-unknown` & `wasm32-unknown-emscripten`).
#[derive(Clone, Debug)]
pub struct CrdtDoc {
    document_id: String,
    clock: LamportClock,
    operations: BTreeMap<OpId, Operation>,
    identities: BTreeMap<(ActorId, u64), OpId>,
    version: VersionVector,
    contiguous_operations: usize,
    registers: BTreeMap<String, LwwRegister>,
    maps: BTreeMap<String, LwwMap>,
    lists: BTreeMap<String, OrderedList>,
    texts: BTreeMap<String, RgaText>,
    counters: BTreeMap<String, PnCounter>,
    tables: BTreeMap<String, TableState>,
    trees: BTreeMap<String, MoveTree>,
}

impl CrdtDoc {
    /// Creates a new empty CRDT document for `actor` and `document_id`.
    pub fn new(actor: impl Into<String>, document_id: impl Into<String>) -> Result<Self> {
        let actor = ActorId::new(actor)?;
        let document_id = document_id.into();
        validate_identifier(&document_id, "document_id")?;
        Ok(Self {
            document_id,
            clock: LamportClock::new(actor),
            operations: BTreeMap::new(),
            identities: BTreeMap::new(),
            version: VersionVector::new(),
            contiguous_operations: 0,
            registers: BTreeMap::new(),
            maps: BTreeMap::new(),
            lists: BTreeMap::new(),
            texts: BTreeMap::new(),
            counters: BTreeMap::new(),
            tables: BTreeMap::new(),
            trees: BTreeMap::new(),
        })
    }

    /// Reconstructs a document replica for `actor` from a durable [`DocumentSnapshot`].
    pub fn from_snapshot(actor: impl Into<String>, snapshot: DocumentSnapshot) -> Result<Self> {
        if snapshot.protocol != PROTOCOL_VERSION {
            return Err(CrdtError::ProtocolMismatch(format!(
                "unsupported snapshot protocol {}",
                snapshot.protocol
            )));
        }
        serialized_json_size(&snapshot, MAX_SNAPSHOT_BYTES)?;
        let mut doc = Self::new(actor, snapshot.document_id)?;
        doc.merge_operations(snapshot.operations)?;
        Ok(doc)
    }

    /// Returns this replica's local [`ActorId`].
    #[inline]
    pub fn actor(&self) -> &ActorId {
        self.clock.actor()
    }

    /// Returns the shared document identifier.
    #[inline]
    pub fn document_id(&self) -> &str {
        &self.document_id
    }

    /// Returns the current Lamport timestamp.
    #[inline]
    pub fn lamport(&self) -> u64 {
        self.clock.lamport()
    }

    /// Peeks the exact [`OpId`] that the next local commit will allocate.
    pub fn next_op_id(&self) -> Result<OpId> {
        self.clock.peek_next()
    }

    /// Returns the current contiguous [`VersionVector`].
    pub fn version(&self) -> VersionVector {
        self.version.clone()
    }

    /// Returns `true` if any actor has unseen holes below an already-received sequence number.
    #[inline]
    pub fn has_sequence_gaps(&self) -> bool {
        self.contiguous_operations != self.operations.len()
    }

    /// Returns the total number of retained operations in this replica's log.
    #[inline]
    pub fn operation_count(&self) -> usize {
        self.operations.len()
    }

    /// Returns an iterator over all retained operations in canonical `OpId` order.
    pub fn operations(&self) -> impl Iterator<Item = &Operation> {
        self.operations.values()
    }

    /// Looks up a retained operation by its `OpId`.
    pub fn operation(&self, id: &OpId) -> Option<&Operation> {
        self.operations.get(id)
    }

    /// Counts how many operations authored by `actor` are newer than `remote_version`.
    pub fn pending_operation_count(
        &self,
        remote_version: &VersionVector,
        actor: &ActorId,
    ) -> usize {
        let seq = remote_version.get(actor);
        self.identities
            .range((
                Excluded((actor.clone(), seq)),
                Included((actor.clone(), u64::MAX)),
            ))
            .count()
    }

    /// Wraps `operations` in a [`SyncEnvelope`] for this document.
    pub fn envelope(&self, operations: Vec<Operation>) -> SyncEnvelope {
        SyncEnvelope {
            protocol: PROTOCOL_VERSION,
            document_id: self.document_id.clone(),
            operations,
        }
    }

    /// Produces a [`SyncEnvelope`] containing all operations beyond `remote_version`.
    pub fn changes_since(&self, remote_version: &VersionVector) -> SyncEnvelope {
        let ops = self
            .operations
            .values()
            .filter(|op| op.id.sequence > remote_version.get(&op.id.actor))
            .cloned()
            .collect();
        self.envelope(ops)
    }

    /// Produces one wire-budgeted [`SyncEnvelope`] page whose exact JSON encoding fits `max_bytes`.
    ///
    /// Only operations within each sender's contiguous prefix are paged so sequence gaps
    /// cannot stall sync progress.
    pub fn changes_since_bounded(
        &self,
        remote_version: &VersionVector,
        actor_filter: Option<&ActorId>,
        max_bytes: usize,
    ) -> Result<SyncEnvelope> {
        let limit = max_bytes.min(MAX_MESSAGE_BYTES);
        let mut envelope = self.envelope(Vec::new());
        let mut used = serialized_json_size(&envelope, limit)?;
        for op in self.operations.values().filter(|op| {
            actor_filter.is_none_or(|a| &op.id.actor == a)
                && op.id.sequence > remote_version.get(&op.id.actor)
                && op.id.sequence <= self.version.get(&op.id.actor)
        }) {
            let op_bytes = serialized_json_size(op, MAX_MESSAGE_BYTES)?;
            let comma = usize::from(!envelope.operations.is_empty());
            if op_bytes.saturating_add(comma) > limit.saturating_sub(used) {
                if envelope.operations.is_empty() {
                    return Err(CrdtError::LimitExceeded(
                        "single operation exceeds requested sync page budget".into(),
                    ));
                }
                break;
            }
            used += op_bytes + comma;
            envelope.operations.push(op.clone());
        }
        Ok(envelope)
    }

    /// Captures a complete durable [`DocumentSnapshot`].
    pub fn snapshot(&self) -> DocumentSnapshot {
        DocumentSnapshot {
            protocol: PROTOCOL_VERSION,
            document_id: self.document_id.clone(),
            operations: self.operations.values().cloned().collect(),
        }
    }

    /// Merges a [`DocumentSnapshot`] into this replica.
    pub fn merge_snapshot(&mut self, snapshot: DocumentSnapshot) -> Result<ChangeSet> {
        if snapshot.protocol != PROTOCOL_VERSION || snapshot.document_id != self.document_id {
            return Err(CrdtError::ProtocolMismatch(
                "snapshot protocol or document_id does not match".into(),
            ));
        }
        serialized_json_size(&snapshot, MAX_SNAPSHOT_BYTES)?;
        self.merge_operations(snapshot.operations)
    }

    /// Validates and merges a remote [`SyncEnvelope`] into this replica.
    ///
    /// Validation runs strictly before mutation: equivocation (same `(actor, sequence)` with
    /// conflicting timestamp or payload) rejects the entire envelope atomically.
    pub fn merge(&mut self, envelope: SyncEnvelope) -> Result<ChangeSet> {
        if envelope.protocol != PROTOCOL_VERSION || envelope.document_id != self.document_id {
            return Err(CrdtError::ProtocolMismatch(
                "sync envelope protocol or document_id does not match".into(),
            ));
        }
        serialized_json_size(&envelope, MAX_MESSAGE_BYTES)?;
        self.merge_operations(envelope.operations)
    }

    /// Commits an atomic local transaction containing `edits`, advancing the local Lamport clock
    /// and returning `(Operation, ChangeSet)`.
    pub fn commit(
        &mut self,
        label: impl Into<String>,
        edits: Vec<CrdtEdit>,
    ) -> Result<(Operation, ChangeSet)> {
        if self.version.get(self.clock.actor()) != self.clock.sequence() {
            return Err(CrdtError::SequenceGap(
                "local actor history has unhealed sequence gaps; synchronize before authoring"
                    .into(),
            ));
        }
        let id = self.clock.peek_next()?;
        let op = Operation {
            id,
            document_id: self.document_id.clone(),
            label: label.into(),
            edits,
        };
        op.validate()?;
        let envelope = self.envelope(vec![op.clone()]);
        serialized_json_size(&envelope, MAX_MESSAGE_BYTES)?;
        let changes = self.merge_operations(vec![op.clone()])?;
        Ok((op, changes))
    }

    /// Plans edits using a [`Transaction`] builder without mutating the document yet.
    pub fn plan_transaction<F>(&mut self, f: F) -> Result<Vec<CrdtEdit>>
    where
        F: FnOnce(&mut Transaction<'_>) -> Result<()>,
    {
        let next_id = self.clock.peek_next()?;
        let mut tx = Transaction {
            doc: self,
            planned_id: next_id,
            edits: Vec::new(),
            pending_list_keys: BTreeMap::new(),
            pending_table_keys: BTreeMap::new(),
            pending_tree_keys: BTreeMap::new(),
        };
        f(&mut tx)?;
        Ok(tx.edits)
    }

    /// Runs a grouped local transaction builder and commits all recorded edits under one [`OpId`].
    ///
    /// Returns `Ok(None)` if the closure recorded zero edits.
    pub fn transact<F>(
        &mut self,
        label: impl Into<String>,
        f: F,
    ) -> Result<Option<(Operation, ChangeSet)>>
    where
        F: FnOnce(&mut Transaction<'_>) -> Result<()>,
    {
        let edits = self.plan_transaction(f)?;
        if edits.is_empty() {
            return Ok(None);
        }
        self.commit(label, edits).map(Some)
    }

    fn merge_operations(&mut self, incoming: Vec<Operation>) -> Result<ChangeSet> {
        if incoming.len() > MAX_OPERATIONS {
            return Err(CrdtError::LimitExceeded(
                "incoming batch exceeds maximum operation count".into(),
            ));
        }

        // Phase 1: Full pre-flight validation + equivocation detection BEFORE mutating state.
        let mut staged: BTreeMap<OpId, Operation> = BTreeMap::new();
        let mut staged_ids: BTreeMap<(ActorId, u64), OpId> = BTreeMap::new();
        let mut duplicates = 0usize;

        for op in incoming {
            op.validate()?;
            if op.document_id != self.document_id {
                return Err(CrdtError::ProtocolMismatch(
                    "operation targets a different document_id".into(),
                ));
            }
            let actor_key = (op.id.actor.clone(), op.id.sequence);
            if let Some(existing_id) = self
                .identities
                .get(&actor_key)
                .or_else(|| staged_ids.get(&actor_key))
            {
                if existing_id != &op.id {
                    return Err(CrdtError::Equivocation(format!(
                        "actor {} reused sequence {} with conflicting timestamp",
                        op.id.actor, op.id.sequence
                    )));
                }
                let existing_op = self
                    .operations
                    .get(existing_id)
                    .or_else(|| staged.get(existing_id))
                    .expect("identity map mirrors operation log");
                if existing_op != &op {
                    return Err(CrdtError::Equivocation(format!(
                        "actor {} reused sequence {} with conflicting payload",
                        op.id.actor, op.id.sequence
                    )));
                }
                duplicates += 1;
                continue;
            }
            // Validate per-actor causal-space monotonicity against immediate predecessor & successor:
            // for any s1 < s2 of the same actor, l2 - l1 >= s2 - s1 (strictly increasing slack).
            let actor_ref = &op.id.actor;
            let seq = op.id.sequence;
            let prev_existing = self
                .identities
                .range((
                    Included((actor_ref.clone(), 0)),
                    Excluded((actor_ref.clone(), seq)),
                ))
                .next_back()
                .map(|(_, id)| id);
            let prev_staged = staged_ids
                .range((
                    Included((actor_ref.clone(), 0)),
                    Excluded((actor_ref.clone(), seq)),
                ))
                .next_back()
                .map(|(_, id)| id);
            let pred = match (prev_existing, prev_staged) {
                (Some(a), Some(b)) => Some(if a.sequence >= b.sequence { a } else { b }),
                (Some(a), None) => Some(a),
                (None, Some(b)) => Some(b),
                (None, None) => None,
            };
            if let Some(p) = pred {
                let d_seq = op.id.sequence.saturating_sub(p.sequence);
                if op.id.lamport < p.lamport.saturating_add(d_seq) {
                    return Err(CrdtError::InvalidValue(format!(
                        "actor {} violated causal Lamport monotonicity between seq {} and {}",
                        op.id.actor, p.sequence, op.id.sequence
                    )));
                }
            }
            let next_existing = self
                .identities
                .range((
                    Excluded((actor_ref.clone(), seq)),
                    Included((actor_ref.clone(), u64::MAX)),
                ))
                .next()
                .map(|(_, id)| id);
            let next_staged = staged_ids
                .range((
                    Excluded((actor_ref.clone(), seq)),
                    Included((actor_ref.clone(), u64::MAX)),
                ))
                .next()
                .map(|(_, id)| id);
            let succ = match (next_existing, next_staged) {
                (Some(a), Some(b)) => Some(if a.sequence <= b.sequence { a } else { b }),
                (Some(a), None) => Some(a),
                (None, Some(b)) => Some(b),
                (None, None) => None,
            };
            if let Some(s) = succ {
                let d_seq = s.sequence.saturating_sub(op.id.sequence);
                if s.lamport < op.id.lamport.saturating_add(d_seq) {
                    return Err(CrdtError::InvalidValue(format!(
                        "actor {} violated causal Lamport monotonicity between seq {} and {}",
                        op.id.actor, op.id.sequence, s.sequence
                    )));
                }
            }
            staged_ids.insert(actor_key, op.id.clone());
            staged.insert(op.id.clone(), op);
        }

        if self.operations.len().saturating_add(staged.len()) > MAX_OPERATIONS {
            return Err(CrdtError::LimitExceeded(format!(
                "document operation log exceeds {MAX_OPERATIONS} operations"
            )));
        }

        // Phase 2: Commit staged operations and materialize fine-grained CRDT state.
        let mut changes = ChangeSet {
            applied_ops: staged.len(),
            duplicate_ops: duplicates,
            ..ChangeSet::default()
        };

        let mut touched_actors = BTreeSet::new();
        for (op_id, op) in staged {
            self.clock.observe(&op_id);
            touched_actors.insert(op_id.actor.clone());
            self.identities
                .insert((op_id.actor.clone(), op_id.sequence), op_id.clone());
            self.apply_operation_to_state(&op, &mut changes);
            self.operations.insert(op_id, op);
        }

        // Advance contiguous version vectors incrementally for touched actors.
        for actor in touched_actors {
            let mut next = self.version.get(&actor).saturating_add(1);
            while self.identities.contains_key(&(actor.clone(), next)) {
                self.version.advance(actor.clone(), next);
                self.contiguous_operations += 1;
                next = next.saturating_add(1);
            }
        }

        Ok(changes)
    }

    fn apply_operation_to_state(&mut self, op: &Operation, changes: &mut ChangeSet) {
        let op_id = &op.id;
        let mut text_offsets: BTreeMap<&str, u32> = BTreeMap::new();
        for (edit_index, edit) in op.edits.iter().enumerate() {
            match edit {
                CrdtEdit::SetRegister { key, value } => {
                    let reg = self.registers.entry(key.clone()).or_default();
                    if reg.apply(op_id.clone(), value.clone()) {
                        changes.registers.insert(key.clone());
                    }
                }
                CrdtEdit::MapSet { map, key, value } => {
                    let m = self.maps.entry(map.clone()).or_default();
                    if m.apply(key.clone(), Some(value.clone()), op_id.clone())
                        .is_some()
                    {
                        changes
                            .maps
                            .entry(map.clone())
                            .or_default()
                            .insert(key.clone());
                    }
                }
                CrdtEdit::MapRemove { map, key } => {
                    let m = self.maps.entry(map.clone()).or_default();
                    if m.apply(key.clone(), None, op_id.clone()).is_some() {
                        changes
                            .maps
                            .entry(map.clone())
                            .or_default()
                            .insert(key.clone());
                    }
                }
                CrdtEdit::ListInsert {
                    list,
                    id,
                    order_key,
                    value,
                } => {
                    let l = self.lists.entry(list.clone()).or_default();
                    if l.apply_insert(id.clone(), order_key.clone(), value.clone(), op_id.clone()) {
                        changes.lists.insert(list.clone());
                    }
                }
                CrdtEdit::ListSetValue { list, id, value } => {
                    let l = self.lists.entry(list.clone()).or_default();
                    if l.apply_set_value(id, value.clone(), op_id.clone()) {
                        changes.lists.insert(list.clone());
                    }
                }
                CrdtEdit::ListMove {
                    list,
                    id,
                    order_key,
                } => {
                    let l = self.lists.entry(list.clone()).or_default();
                    if l.apply_move(id, order_key.clone(), op_id.clone()) {
                        changes.lists.insert(list.clone());
                    }
                }
                CrdtEdit::ListSetAlive { list, id, alive } => {
                    let l = self.lists.entry(list.clone()).or_default();
                    if l.apply_set_alive(id, *alive, op_id.clone()) {
                        changes.lists.insert(list.clone());
                    }
                }
                CrdtEdit::TextInsert {
                    text,
                    origin_left,
                    content,
                } => {
                    let offset_slot = text_offsets.entry(text.as_str()).or_insert(0);
                    let base_offset = *offset_slot;
                    let char_count = content.chars().count() as u32;
                    *offset_slot = offset_slot.saturating_add(char_count);
                    let t = self.texts.entry(text.clone()).or_default();
                    if !t
                        .apply_insert_with_offset(
                            origin_left.clone(),
                            content,
                            op_id.clone(),
                            base_offset,
                        )
                        .is_empty()
                    {
                        changes.texts.insert(text.clone());
                    }
                }
                CrdtEdit::TextSetDeleted { text, ids, deleted } => {
                    let t = self.texts.entry(text.clone()).or_default();
                    if !t.apply_set_deleted(ids, *deleted, op_id).is_empty() {
                        changes.texts.insert(text.clone());
                    }
                }
                CrdtEdit::CounterAdd { counter, delta } => {
                    let c = self.counters.entry(counter.clone()).or_default();
                    let before = c.value();
                    c.apply_delta(&op_id.actor, *delta);
                    if c.value() != before {
                        changes.counters.insert(counter.clone());
                    }
                }
                CrdtEdit::TableInsertRow {
                    table,
                    row_id,
                    order_key,
                    cells,
                } => {
                    let tbl = self.tables.entry(table.clone()).or_default();
                    let struct_changed = tbl.rows.apply_insert(
                        row_id.clone(),
                        order_key.clone(),
                        CrdtValue::Null,
                        op_id.clone(),
                    );
                    let row_cells = tbl.cells.entry(row_id.clone()).or_default();
                    let delta = changes.tables.entry(table.clone()).or_default();
                    if struct_changed {
                        delta.structure_changed = true;
                    }
                    for (col, val) in cells {
                        if row_cells
                            .apply(col.clone(), Some(val.clone()), op_id.clone())
                            .is_some()
                        {
                            delta
                                .modified_cells
                                .entry(row_id.clone())
                                .or_default()
                                .insert(col.clone());
                        }
                    }
                }
                CrdtEdit::TableSetCell {
                    table,
                    row_id,
                    column,
                    value,
                } => {
                    let tbl = self.tables.entry(table.clone()).or_default();
                    let row_cells = tbl.cells.entry(row_id.clone()).or_default();
                    if row_cells
                        .apply(column.clone(), Some(value.clone()), op_id.clone())
                        .is_some()
                    {
                        changes
                            .tables
                            .entry(table.clone())
                            .or_default()
                            .modified_cells
                            .entry(row_id.clone())
                            .or_default()
                            .insert(column.clone());
                    }
                }
                CrdtEdit::TableRemoveCell {
                    table,
                    row_id,
                    column,
                } => {
                    let tbl = self.tables.entry(table.clone()).or_default();
                    let row_cells = tbl.cells.entry(row_id.clone()).or_default();
                    if row_cells
                        .apply(column.clone(), None, op_id.clone())
                        .is_some()
                    {
                        changes
                            .tables
                            .entry(table.clone())
                            .or_default()
                            .modified_cells
                            .entry(row_id.clone())
                            .or_default()
                            .insert(column.clone());
                    }
                }
                CrdtEdit::TableMoveRow {
                    table,
                    row_id,
                    order_key,
                } => {
                    let tbl = self.tables.entry(table.clone()).or_default();
                    if tbl
                        .rows
                        .apply_move(row_id, order_key.clone(), op_id.clone())
                    {
                        changes
                            .tables
                            .entry(table.clone())
                            .or_default()
                            .structure_changed = true;
                    }
                }
                CrdtEdit::TableSetRowAlive {
                    table,
                    row_id,
                    alive,
                } => {
                    let tbl = self.tables.entry(table.clone()).or_default();
                    if tbl.rows.apply_set_alive(row_id, *alive, op_id.clone()) {
                        changes
                            .tables
                            .entry(table.clone())
                            .or_default()
                            .structure_changed = true;
                    }
                }
                CrdtEdit::TreeMoveNode {
                    tree,
                    node_id,
                    parent,
                    order_key,
                } => {
                    let tr = self.trees.entry(tree.clone()).or_default();
                    if tr.apply_move(TreeMoveOp {
                        id: op_id.clone(),
                        edit_index: edit_index as u32,
                        node: node_id.clone(),
                        parent: parent.clone(),
                        order_key: order_key.clone(),
                    }) {
                        changes
                            .trees
                            .entry(tree.clone())
                            .or_default()
                            .structure_changed = true;
                    }
                }
                CrdtEdit::TreeSetField {
                    tree,
                    node_id,
                    field,
                    value,
                } => {
                    let tr = self.trees.entry(tree.clone()).or_default();
                    if tr.apply_field(node_id, field.clone(), Some(value.clone()), op_id.clone()) {
                        changes
                            .trees
                            .entry(tree.clone())
                            .or_default()
                            .modified_fields
                            .entry(node_id.clone())
                            .or_default()
                            .insert(field.clone());
                    }
                }
                CrdtEdit::TreeRemoveField {
                    tree,
                    node_id,
                    field,
                } => {
                    let tr = self.trees.entry(tree.clone()).or_default();
                    if tr.apply_field(node_id, field.clone(), None, op_id.clone()) {
                        changes
                            .trees
                            .entry(tree.clone())
                            .or_default()
                            .modified_fields
                            .entry(node_id.clone())
                            .or_default()
                            .insert(field.clone());
                    }
                }
            }
        }
    }

    // ---- Read accessors across all 7 CRDT container families ----

    /// Returns the LWW register at `key`, if written.
    pub fn register(&self, key: &str) -> Option<&LwwRegister> {
        self.registers.get(key)
    }

    /// Returns the live register value at `key`.
    pub fn get_register(&self, key: &str) -> Option<&CrdtValue> {
        self.registers.get(key).map(LwwRegister::value)
    }

    /// Returns a named `LwwMap`.
    pub fn map(&self, name: &str) -> Option<&LwwMap> {
        self.maps.get(name)
    }

    /// Returns a named `OrderedList`.
    pub fn list(&self, name: &str) -> Option<&OrderedList> {
        self.lists.get(name)
    }

    /// Returns a mutable reference to a named `RgaText` (for lazy DFS cache evaluation).
    pub fn text_mut(&mut self, name: &str) -> &mut RgaText {
        self.texts.entry(name.to_owned()).or_default()
    }

    /// Returns the current live string of a named `RgaText`.
    pub fn get_text(&mut self, name: &str) -> String {
        self.texts
            .get_mut(name)
            .map_or_else(String::new, RgaText::to_string_live)
    }

    /// Returns the current signed value of a named `PnCounter` (0 if untouched).
    pub fn get_counter(&self, name: &str) -> i64 {
        self.counters.get(name).map_or(0, PnCounter::value)
    }

    /// Returns a named flat CRDT table state.
    pub fn table(&self, name: &str) -> Option<&TableState> {
        self.tables.get(name)
    }

    /// Returns a mutable reference to a named `MoveTree` (for lazy materialization).
    pub fn tree_mut(&mut self, name: &str) -> &mut MoveTree {
        self.trees.entry(name.to_owned()).or_default()
    }

    /// Returns an immutable reference to a named `MoveTree`, if created.
    pub fn tree(&self, name: &str) -> Option<&MoveTree> {
        self.trees.get(name)
    }

    // ---- High-level ergonomic single-op mutators ----

    /// Writes a value to the top-level LWW register `key`.
    pub fn set_register(
        &mut self,
        key: impl Into<String>,
        value: impl Into<CrdtValue>,
    ) -> Result<(Operation, ChangeSet)> {
        let key = key.into();
        self.commit(
            format!("Set {key}"),
            vec![CrdtEdit::SetRegister {
                key,
                value: value.into(),
            }],
        )
    }

    /// Sets `key = value` inside named map `map`.
    pub fn map_set(
        &mut self,
        map: impl Into<String>,
        key: impl Into<String>,
        value: impl Into<CrdtValue>,
    ) -> Result<(Operation, ChangeSet)> {
        let map = map.into();
        let key = key.into();
        self.commit(
            format!("Set {map}.{key}"),
            vec![CrdtEdit::MapSet {
                map,
                key,
                value: value.into(),
            }],
        )
    }

    /// Removes `key` from named map `map`.
    pub fn map_remove(
        &mut self,
        map: impl Into<String>,
        key: impl Into<String>,
    ) -> Result<(Operation, ChangeSet)> {
        let map = map.into();
        let key = key.into();
        self.commit(
            format!("Remove {map}.{key}"),
            vec![CrdtEdit::MapRemove { map, key }],
        )
    }

    /// Inserts `value` at `index` inside named `OrderedList`, returning its stable [`ItemId`].
    pub fn list_insert(
        &mut self,
        list: impl Into<String>,
        index: usize,
        value: impl Into<CrdtValue>,
    ) -> Result<(ItemId, Operation, ChangeSet)> {
        let list = list.into();
        let order_key = self
            .lists
            .get(&list)
            .map_or_else(OrderKey::initial, |l| l.key_for_insert_at(index));
        let item_id = ItemId::from_op(&self.clock.peek_next()?, 0);
        let (op, changes) = self.commit(
            format!("Insert into {list}"),
            vec![CrdtEdit::ListInsert {
                list,
                id: item_id.clone(),
                order_key,
                value: value.into(),
            }],
        )?;
        Ok((item_id, op, changes))
    }

    /// Moves `id` to `target_index` inside named `OrderedList`.
    pub fn list_move(
        &mut self,
        list: impl Into<String>,
        id: ItemId,
        target_index: usize,
    ) -> Result<(Operation, ChangeSet)> {
        let list = list.into();
        let order_key = self
            .lists
            .get(&list)
            .map_or_else(OrderKey::initial, |l| l.key_for_move_to(&id, target_index));
        self.commit(
            format!("Move in {list}"),
            vec![CrdtEdit::ListMove {
                list,
                id,
                order_key,
            }],
        )
    }

    /// Soft-deletes `id` from named `OrderedList`.
    pub fn list_remove(
        &mut self,
        list: impl Into<String>,
        id: ItemId,
    ) -> Result<(Operation, ChangeSet)> {
        let list = list.into();
        self.commit(
            format!("Remove from {list}"),
            vec![CrdtEdit::ListSetAlive {
                list,
                id,
                alive: false,
            }],
        )
    }

    /// Inserts `content` at character offset `char_index` inside named `RgaText`.
    pub fn text_insert(
        &mut self,
        text: impl Into<String>,
        char_index: usize,
        content: impl Into<String>,
    ) -> Result<(Operation, ChangeSet)> {
        let text = text.into();
        let content = content.into();
        let origin_left = self.text_mut(&text).origin_left_at(char_index);
        self.commit(
            format!("Insert text in {text}"),
            vec![CrdtEdit::TextInsert {
                text,
                origin_left,
                content,
            }],
        )
    }

    /// Deletes `len` characters starting at `char_index` inside named `RgaText`.
    pub fn text_delete(
        &mut self,
        text: impl Into<String>,
        char_index: usize,
        len: usize,
    ) -> Result<Option<(Operation, ChangeSet)>> {
        let text = text.into();
        let ids = self.text_mut(&text).char_ids_in_range(char_index, len);
        if ids.is_empty() {
            return Ok(None);
        }
        self.commit(
            format!("Delete text in {text}"),
            vec![CrdtEdit::TextSetDeleted {
                text,
                ids,
                deleted: true,
            }],
        )
        .map(Some)
    }

    /// Applies a minimal character-level diff transforming the current text in `text` to `new_text`.
    pub fn text_apply_diff(
        &mut self,
        text: impl Into<String>,
        new_text: &str,
    ) -> Result<Option<(Operation, ChangeSet)>> {
        let text = text.into();
        let current = self.get_text(&text);
        let Some(span) = RgaText::compute_diff_splice(&current, new_text) else {
            return Ok(None);
        };
        let mut edits = Vec::new();
        if span.delete_len > 0 {
            let ids = self
                .text_mut(&text)
                .char_ids_in_range(span.char_index, span.delete_len);
            if !ids.is_empty() {
                edits.push(CrdtEdit::TextSetDeleted {
                    text: text.clone(),
                    ids,
                    deleted: true,
                });
            }
        }
        if !span.insert_text.is_empty() {
            let origin_left = self.text_mut(&text).origin_left_at(span.char_index);
            edits.push(CrdtEdit::TextInsert {
                text: text.clone(),
                origin_left,
                content: span.insert_text,
            });
        }
        if edits.is_empty() {
            return Ok(None);
        }
        self.commit(format!("Edit {text}"), edits).map(Some)
    }

    /// Adds signed `delta` to named `PnCounter`.
    pub fn counter_add(
        &mut self,
        counter: impl Into<String>,
        delta: i64,
    ) -> Result<(Operation, ChangeSet)> {
        let counter = counter.into();
        self.commit(
            format!("Update {counter}"),
            vec![CrdtEdit::CounterAdd { counter, delta }],
        )
    }

    /// Inserts a row at `index` into a named CRDT table, returning its stable [`ItemId`].
    pub fn table_insert_row(
        &mut self,
        table: impl Into<String>,
        index: usize,
        cells: BTreeMap<String, CrdtValue>,
    ) -> Result<(ItemId, Operation, ChangeSet)> {
        let table = table.into();
        let order_key = self
            .tables
            .get(&table)
            .map_or_else(OrderKey::initial, |t| t.rows.key_for_insert_at(index));
        let row_id = ItemId::from_op(&self.clock.peek_next()?, 0);
        let (op, changes) = self.commit(
            format!("Insert row in {table}"),
            vec![CrdtEdit::TableInsertRow {
                table,
                row_id: row_id.clone(),
                order_key,
                cells,
            }],
        )?;
        Ok((row_id, op, changes))
    }

    /// Sets a single cell `(row_id, column) = value` inside a named CRDT table.
    pub fn table_set_cell(
        &mut self,
        table: impl Into<String>,
        row_id: ItemId,
        column: impl Into<String>,
        value: impl Into<CrdtValue>,
    ) -> Result<(Operation, ChangeSet)> {
        let table = table.into();
        let column = column.into();
        self.commit(
            format!("Edit {table}.{column}"),
            vec![CrdtEdit::TableSetCell {
                table,
                row_id,
                column,
                value: value.into(),
            }],
        )
    }

    /// Reorders `row_id` to `target_index` inside a named CRDT table.
    pub fn table_move_row(
        &mut self,
        table: impl Into<String>,
        row_id: ItemId,
        target_index: usize,
    ) -> Result<(Operation, ChangeSet)> {
        let table = table.into();
        let order_key = self.tables.get(&table).map_or_else(OrderKey::initial, |t| {
            t.rows.key_for_move_to(&row_id, target_index)
        });
        self.commit(
            format!("Reorder row in {table}"),
            vec![CrdtEdit::TableMoveRow {
                table,
                row_id,
                order_key,
            }],
        )
    }

    /// Soft-deletes `row_id` from a named CRDT table.
    pub fn table_remove_row(
        &mut self,
        table: impl Into<String>,
        row_id: ItemId,
    ) -> Result<(Operation, ChangeSet)> {
        let table = table.into();
        self.commit(
            format!("Delete row in {table}"),
            vec![CrdtEdit::TableSetRowAlive {
                table,
                row_id,
                alive: false,
            }],
        )
    }

    /// Inserts a new node under `parent` at `index` in a named [`MoveTree`] with initial `fields`.
    pub fn tree_insert_node(
        &mut self,
        tree: impl Into<String>,
        parent: TreeParent,
        index: usize,
        fields: BTreeMap<String, CrdtValue>,
    ) -> Result<(NodeId, Operation, ChangeSet)> {
        let tree = tree.into();
        let order_key = self.tree_mut(&tree).key_for_insert_at(&parent, index);
        let node_id = NodeId::from_op(&self.clock.peek_next()?, 0);
        let mut edits = Vec::with_capacity(1 + fields.len());
        edits.push(CrdtEdit::TreeMoveNode {
            tree: tree.clone(),
            node_id: node_id.clone(),
            parent,
            order_key,
        });
        for (field, value) in fields {
            edits.push(CrdtEdit::TreeSetField {
                tree: tree.clone(),
                node_id: node_id.clone(),
                field,
                value,
            });
        }
        let (op, changes) = self.commit(format!("Insert node in {tree}"), edits)?;
        Ok((node_id, op, changes))
    }

    /// Reparents or reorders `node_id` under `new_parent` at `index` in a named [`MoveTree`].
    pub fn tree_move_node(
        &mut self,
        tree: impl Into<String>,
        node_id: NodeId,
        new_parent: TreeParent,
        index: usize,
    ) -> Result<(Operation, ChangeSet)> {
        let tree = tree.into();
        let order_key = self
            .tree_mut(&tree)
            .key_for_move_to(&node_id, &new_parent, index);
        self.commit(
            format!("Move node in {tree}"),
            vec![CrdtEdit::TreeMoveNode {
                tree,
                node_id,
                parent: new_parent,
                order_key,
            }],
        )
    }

    /// Soft-deletes `node_id` by moving it to [`TreeParent::Trash`].
    pub fn tree_remove_node(
        &mut self,
        tree: impl Into<String>,
        node_id: NodeId,
    ) -> Result<(Operation, ChangeSet)> {
        let tree = tree.into();
        self.commit(
            format!("Delete node in {tree}"),
            vec![CrdtEdit::TreeMoveNode {
                tree,
                node_id,
                parent: TreeParent::Trash,
                order_key: OrderKey::initial(),
            }],
        )
    }

    /// Sets one field on `node_id` in a named [`MoveTree`].
    pub fn tree_set_field(
        &mut self,
        tree: impl Into<String>,
        node_id: NodeId,
        field: impl Into<String>,
        value: impl Into<CrdtValue>,
    ) -> Result<(Operation, ChangeSet)> {
        let tree = tree.into();
        let field = field.into();
        self.commit(
            format!("Edit {tree}.{field}"),
            vec![CrdtEdit::TreeSetField {
                tree,
                node_id,
                field,
                value: value.into(),
            }],
        )
    }
}

/// Builder for authoring multiple CRDT mutations inside one atomic [`Operation`].
pub struct Transaction<'a> {
    doc: &'a mut CrdtDoc,
    planned_id: OpId,
    edits: Vec<CrdtEdit>,
    pending_list_keys: BTreeMap<String, Vec<OrderKey>>,
    pending_table_keys: BTreeMap<String, Vec<OrderKey>>,
    pending_tree_keys: BTreeMap<(String, TreeParent), Vec<OrderKey>>,
}

fn allocate_key_at(keys: &mut Vec<OrderKey>, index: usize) -> OrderKey {
    let clamped = index.min(keys.len());
    let left = clamped.checked_sub(1).and_then(|i| keys.get(i));
    let right = keys.get(clamped);
    let key = OrderKey::between(left, right);
    keys.insert(clamped, key.clone());
    key
}

impl<'a> Transaction<'a> {
    /// Sets a top-level LWW register inside this transaction.
    pub fn set_register(
        &mut self,
        key: impl Into<String>,
        value: impl Into<CrdtValue>,
    ) -> &mut Self {
        self.edits.push(CrdtEdit::SetRegister {
            key: key.into(),
            value: value.into(),
        });
        self
    }

    /// Sets a map key inside this transaction.
    pub fn map_set(
        &mut self,
        map: impl Into<String>,
        key: impl Into<String>,
        value: impl Into<CrdtValue>,
    ) -> &mut Self {
        self.edits.push(CrdtEdit::MapSet {
            map: map.into(),
            key: key.into(),
            value: value.into(),
        });
        self
    }

    /// Removes a map key inside this transaction.
    pub fn map_remove(&mut self, map: impl Into<String>, key: impl Into<String>) -> &mut Self {
        self.edits.push(CrdtEdit::MapRemove {
            map: map.into(),
            key: key.into(),
        });
        self
    }

    /// Inserts an item into a named `OrderedList` inside this transaction, returning its
    /// allocated [`ItemId`]. Multiple inserts in the same transaction preserve exact order.
    pub fn list_insert(
        &mut self,
        list: impl Into<String>,
        index: usize,
        value: impl Into<CrdtValue>,
    ) -> ItemId {
        let list = list.into();
        let keys = self
            .pending_list_keys
            .entry(list.clone())
            .or_insert_with(|| {
                self.doc
                    .lists
                    .get(&list)
                    .map_or_else(Vec::new, OrderedList::live_order_keys)
            });
        let order_key = allocate_key_at(keys, index);
        let id = ItemId::from_op(&self.planned_id, self.edits.len());
        self.edits.push(CrdtEdit::ListInsert {
            list,
            id: id.clone(),
            order_key,
            value: value.into(),
        });
        id
    }

    /// Updates an existing list item's value inside this transaction.
    pub fn list_set_value(
        &mut self,
        list: impl Into<String>,
        id: ItemId,
        value: impl Into<CrdtValue>,
    ) -> &mut Self {
        self.edits.push(CrdtEdit::ListSetValue {
            list: list.into(),
            id,
            value: value.into(),
        });
        self
    }

    /// Reorders an existing list item inside this transaction.
    pub fn list_move(
        &mut self,
        list: impl Into<String>,
        id: ItemId,
        target_index: usize,
    ) -> &mut Self {
        let list = list.into();
        let order_key = self
            .doc
            .lists
            .get(&list)
            .map_or_else(OrderKey::initial, |l| l.key_for_move_to(&id, target_index));
        self.edits.push(CrdtEdit::ListMove {
            list,
            id,
            order_key,
        });
        self
    }

    /// Soft-deletes a list item inside this transaction.
    pub fn list_remove(&mut self, list: impl Into<String>, id: ItemId) -> &mut Self {
        self.edits.push(CrdtEdit::ListSetAlive {
            list: list.into(),
            id,
            alive: false,
        });
        self
    }

    /// Inserts UTF-8 text at `char_index` inside this transaction.
    pub fn text_insert(
        &mut self,
        text: impl Into<String>,
        char_index: usize,
        content: impl Into<String>,
    ) -> &mut Self {
        let text = text.into();
        let origin_left = self.doc.text_mut(&text).origin_left_at(char_index);
        self.edits.push(CrdtEdit::TextInsert {
            text,
            origin_left,
            content: content.into(),
        });
        self
    }

    /// Deletes `len` characters starting at `char_index` inside this transaction.
    pub fn text_delete(
        &mut self,
        text: impl Into<String>,
        char_index: usize,
        len: usize,
    ) -> &mut Self {
        let text = text.into();
        let ids = self.doc.text_mut(&text).char_ids_in_range(char_index, len);
        if !ids.is_empty() {
            self.edits.push(CrdtEdit::TextSetDeleted {
                text,
                ids,
                deleted: true,
            });
        }
        self
    }

    /// Adds `delta` to a counter inside this transaction.
    pub fn counter_add(&mut self, counter: impl Into<String>, delta: i64) -> &mut Self {
        self.edits.push(CrdtEdit::CounterAdd {
            counter: counter.into(),
            delta,
        });
        self
    }

    /// Inserts a table row inside this transaction, returning its allocated [`ItemId`].
    /// Multiple inserts into the same table inside one transaction preserve exact order.
    pub fn table_insert_row(
        &mut self,
        table: impl Into<String>,
        index: usize,
        cells: BTreeMap<String, CrdtValue>,
    ) -> ItemId {
        let table = table.into();
        let keys = self
            .pending_table_keys
            .entry(table.clone())
            .or_insert_with(|| {
                self.doc
                    .tables
                    .get(&table)
                    .map_or_else(Vec::new, |t| t.rows.live_order_keys())
            });
        let order_key = allocate_key_at(keys, index);
        let row_id = ItemId::from_op(&self.planned_id, self.edits.len());
        self.edits.push(CrdtEdit::TableInsertRow {
            table,
            row_id: row_id.clone(),
            order_key,
            cells,
        });
        row_id
    }

    /// Updates one table cell inside this transaction.
    pub fn table_set_cell(
        &mut self,
        table: impl Into<String>,
        row_id: ItemId,
        column: impl Into<String>,
        value: impl Into<CrdtValue>,
    ) -> &mut Self {
        self.edits.push(CrdtEdit::TableSetCell {
            table: table.into(),
            row_id,
            column: column.into(),
            value: value.into(),
        });
        self
    }

    /// Removes (tombstones) one table cell inside this transaction.
    pub fn table_remove_cell(
        &mut self,
        table: impl Into<String>,
        row_id: ItemId,
        column: impl Into<String>,
    ) -> &mut Self {
        self.edits.push(CrdtEdit::TableRemoveCell {
            table: table.into(),
            row_id,
            column: column.into(),
        });
        self
    }

    /// Reorders a table row to `target_index` inside this transaction.
    pub fn table_move_row(
        &mut self,
        table: impl Into<String>,
        row_id: ItemId,
        target_index: usize,
    ) -> &mut Self {
        let table = table.into();
        let order_key = self
            .doc
            .tables
            .get(&table)
            .map_or_else(OrderKey::initial, |t| {
                t.rows.key_for_move_to(&row_id, target_index)
            });
        self.edits.push(CrdtEdit::TableMoveRow {
            table,
            row_id,
            order_key,
        });
        self
    }

    /// Soft-deletes a table row inside this transaction.
    pub fn table_remove_row(&mut self, table: impl Into<String>, row_id: ItemId) -> &mut Self {
        self.edits.push(CrdtEdit::TableSetRowAlive {
            table: table.into(),
            row_id,
            alive: false,
        });
        self
    }

    /// Inserts a tree node inside this transaction, returning its allocated [`NodeId`].
    /// Multiple sibling or parent+child inserts in one transaction preserve exact order.
    pub fn tree_insert_node(
        &mut self,
        tree: impl Into<String>,
        parent: TreeParent,
        index: usize,
        fields: BTreeMap<String, CrdtValue>,
    ) -> NodeId {
        let tree = tree.into();
        let key = (tree.clone(), parent.clone());
        let keys = self
            .pending_tree_keys
            .entry(key)
            .or_insert_with(|| self.doc.tree_mut(&tree).child_order_keys(&parent));
        let order_key = allocate_key_at(keys, index);
        let node_id = NodeId::from_op(&self.planned_id, self.edits.len());
        self.edits.push(CrdtEdit::TreeMoveNode {
            tree: tree.clone(),
            node_id: node_id.clone(),
            parent,
            order_key,
        });
        for (field, value) in fields {
            self.edits.push(CrdtEdit::TreeSetField {
                tree: tree.clone(),
                node_id: node_id.clone(),
                field,
                value,
            });
        }
        node_id
    }

    /// Reparents or reorders a tree node inside this transaction.
    pub fn tree_move_node(
        &mut self,
        tree: impl Into<String>,
        node_id: NodeId,
        new_parent: TreeParent,
        index: usize,
    ) -> &mut Self {
        let tree = tree.into();
        let order_key = self
            .doc
            .tree_mut(&tree)
            .key_for_move_to(&node_id, &new_parent, index);
        self.edits.push(CrdtEdit::TreeMoveNode {
            tree,
            node_id,
            parent: new_parent,
            order_key,
        });
        self
    }

    /// Soft-deletes a tree node by moving it to [`TreeParent::Trash`] inside this transaction.
    pub fn tree_remove_node(&mut self, tree: impl Into<String>, node_id: NodeId) -> &mut Self {
        self.edits.push(CrdtEdit::TreeMoveNode {
            tree: tree.into(),
            node_id,
            parent: TreeParent::Trash,
            order_key: OrderKey::initial(),
        });
        self
    }

    /// Sets one tree node field inside this transaction.
    pub fn tree_set_field(
        &mut self,
        tree: impl Into<String>,
        node_id: NodeId,
        field: impl Into<String>,
        value: impl Into<CrdtValue>,
    ) -> &mut Self {
        self.edits.push(CrdtEdit::TreeSetField {
            tree: tree.into(),
            node_id,
            field: field.into(),
            value: value.into(),
        });
        self
    }

    /// Removes (tombstones) one tree node field inside this transaction.
    pub fn tree_remove_field(
        &mut self,
        tree: impl Into<String>,
        node_id: NodeId,
        field: impl Into<String>,
    ) -> &mut Self {
        self.edits.push(CrdtEdit::TreeRemoveField {
            tree: tree.into(),
            node_id,
            field: field.into(),
        });
        self
    }

    /// Pushes a raw [`CrdtEdit`] into this transaction.
    pub fn push_edit(&mut self, edit: CrdtEdit) -> &mut Self {
        self.edits.push(edit);
        self
    }
}
