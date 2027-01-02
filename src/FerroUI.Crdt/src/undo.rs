//! Conflict-free local Undo/Redo manager for collaborative CRDT documents.
//!
//! Unlike naive snapshot-rollback undo (which clobbers concurrent edits made by other users),
//! [`UndoManager`] records per-local-actor causal inverse actions and executes undo/redo by
//! committing *new* causally later CRDT operations:
//! - **RGA Text**: undoes only the exact [`CharId`]s inserted/deleted by the local actor while
//!   leaving concurrent remote keystrokes intact.
//! - **PN-Counter**: emits the exact opposite signed delta, commuting cleanly with all peers.
//! - **Ordered Lists & Tables**: tombstones or resurrects only local rows while preserving
//!   concurrent edits to other rows or cells.
//! - **MoveTree**: emits a cycle-safe Kleppmann compensating move back to the prior parent.
//! - **LWW Registers, Maps & Cells**: checks [`ConflictPolicy`] before restoring so remote edits
//!   that overwrote a cell after the local write are preserved by default (`SkipOverwritten`).

use crate::clock::OpId;
use crate::doc::{ChangeSet, CrdtDoc, CrdtEdit, Operation};
use crate::error::Result;
use crate::order_key::OrderKey;
use crate::types::{CharId, ItemId, NodeId, TreeParent};
use crate::value::CrdtValue;
use std::collections::VecDeque;

/// Policy when undoing or redoing an LWW field/register that another operation has since overwritten.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConflictPolicy {
    /// Preserve the newer remote/later write and skip reverting this field while still
    /// undoing all uncontested edits in the same transaction (safe multiplayer default).
    #[default]
    SkipOverwritten,
    /// Emit a fresh higher-Lamport write restoring the prior value unconditionally.
    ForceRestore,
}

/// Result returned by [`UndoManager::undo`] and [`UndoManager::redo`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UndoOutcome {
    /// The committed compensating operation, if at least one edit was applied.
    pub operation: Option<Operation>,
    /// The fine-grained change set produced by the compensating operation.
    pub changes: ChangeSet,
    /// Human-readable labels of fields/keys skipped under [`ConflictPolicy::SkipOverwritten`].
    pub skipped_conflicts: Vec<String>,
}

/// Reversible causal inverse record for one atomic [`CrdtEdit`].
#[derive(Clone, Debug)]
enum UndoUnit {
    Register {
        key: String,
        before: CrdtValue,
        after: CrdtValue,
        writer: OpId,
    },
    MapEntry {
        map: String,
        key: String,
        before: Option<CrdtValue>,
        after: Option<CrdtValue>,
        writer: OpId,
    },
    ListInsert {
        list: String,
        id: ItemId,
        writer: OpId,
    },
    ListValue {
        list: String,
        id: ItemId,
        before: CrdtValue,
        after: CrdtValue,
        writer: OpId,
    },
    ListMove {
        list: String,
        id: ItemId,
        before: OrderKey,
        after: OrderKey,
        writer: OpId,
    },
    ListAlive {
        list: String,
        id: ItemId,
        before: bool,
        after: bool,
        writer: OpId,
    },
    TextInsert {
        text: String,
        ids: Vec<CharId>,
    },
    TextDeleted {
        text: String,
        ids: Vec<CharId>,
        before_deleted: bool,
        after_deleted: bool,
    },
    CounterAdd {
        counter: String,
        delta: i64,
    },
    TableInsertRow {
        table: String,
        row_id: ItemId,
        writer: OpId,
    },
    TableCell {
        table: String,
        row_id: ItemId,
        column: String,
        before: Option<CrdtValue>,
        after: Option<CrdtValue>,
        writer: OpId,
    },
    TableMoveRow {
        table: String,
        row_id: ItemId,
        before: OrderKey,
        after: OrderKey,
        writer: OpId,
    },
    TableRowAlive {
        table: String,
        row_id: ItemId,
        before: bool,
        after: bool,
        writer: OpId,
    },
    TreeMove {
        tree: String,
        node_id: NodeId,
        before_parent: TreeParent,
        before_key: OrderKey,
        after_parent: TreeParent,
        after_key: OrderKey,
    },
    TreeField {
        tree: String,
        node_id: NodeId,
        field: String,
        before: Option<CrdtValue>,
        after: Option<CrdtValue>,
        writer: OpId,
    },
}

/// Snapshot captured *before* committing local edits so [`UndoManager`] can build exact inverses.
#[derive(Clone, Debug)]
pub struct PreCommitCapture {
    entries: Vec<PreEditSnapshot>,
}

#[derive(Clone, Debug)]
enum PreEditSnapshot {
    Register {
        key: String,
        before: CrdtValue,
        after: CrdtValue,
    },
    MapEntry {
        map: String,
        key: String,
        before: Option<CrdtValue>,
        after: Option<CrdtValue>,
    },
    ListInsert {
        list: String,
        id: ItemId,
    },
    ListValue {
        list: String,
        id: ItemId,
        before: CrdtValue,
        after: CrdtValue,
    },
    ListMove {
        list: String,
        id: ItemId,
        before: OrderKey,
        after: OrderKey,
    },
    ListAlive {
        list: String,
        id: ItemId,
        before: bool,
        after: bool,
    },
    TextInsert {
        text: String,
        char_count: usize,
    },
    TextDeleted {
        text: String,
        ids: Vec<CharId>,
        before_deleted: bool,
        after_deleted: bool,
    },
    CounterAdd {
        counter: String,
        delta: i64,
    },
    TableInsertRow {
        table: String,
        row_id: ItemId,
    },
    TableCell {
        table: String,
        row_id: ItemId,
        column: String,
        before: Option<CrdtValue>,
        after: Option<CrdtValue>,
    },
    TableMoveRow {
        table: String,
        row_id: ItemId,
        before: OrderKey,
        after: OrderKey,
    },
    TableRowAlive {
        table: String,
        row_id: ItemId,
        before: bool,
        after: bool,
    },
    TreeMove {
        tree: String,
        node_id: NodeId,
        before_parent: TreeParent,
        before_key: OrderKey,
        after_parent: TreeParent,
        after_key: OrderKey,
    },
    TreeField {
        tree: String,
        node_id: NodeId,
        field: String,
        before: Option<CrdtValue>,
        after: Option<CrdtValue>,
    },
}

#[derive(Clone, Debug)]
struct UndoStep {
    label: String,
    timestamp_ms: u64,
    coalesce_key: Option<String>,
    units: Vec<UndoUnit>,
}

/// Per-local-actor conflict-free undo/redo stack with optional time-window coalescing.
#[derive(Clone, Debug)]
pub struct UndoManager {
    undo_stack: VecDeque<UndoStep>,
    redo_stack: Vec<UndoStep>,
    policy: ConflictPolicy,
    max_history: usize,
    capture_timeout_ms: u64,
    capturing_paused: bool,
}

impl Default for UndoManager {
    fn default() -> Self {
        Self::new()
    }
}

impl UndoManager {
    /// Creates an `UndoManager` with `ConflictPolicy::SkipOverwritten`, 200-step history,
    /// and a 500 ms coalescing window for rapid edits to the same target.
    pub fn new() -> Self {
        Self {
            undo_stack: VecDeque::new(),
            redo_stack: Vec::new(),
            policy: ConflictPolicy::SkipOverwritten,
            max_history: 200,
            capture_timeout_ms: 500,
            capturing_paused: false,
        }
    }

    /// Configures the LWW conflict policy on undo/redo.
    pub fn set_policy(&mut self, policy: ConflictPolicy) {
        self.policy = policy;
    }

    /// Returns the active [`ConflictPolicy`].
    #[inline]
    pub fn policy(&self) -> ConflictPolicy {
        self.policy
    }

    /// Sets the maximum retained undo stack depth.
    pub fn set_max_history(&mut self, limit: usize) {
        self.max_history = limit.max(1);
        while self.undo_stack.len() > self.max_history {
            self.undo_stack.pop_front();
        }
    }

    /// Sets the coalescing window in milliseconds (`0` disables coalescing).
    pub fn set_capture_timeout_ms(&mut self, timeout_ms: u64) {
        self.capture_timeout_ms = timeout_ms;
    }

    /// Breaks any active coalescing group so the next edit begins a distinct undo step.
    pub fn stop_capturing(&mut self) {
        if let Some(last) = self.undo_stack.back_mut() {
            last.coalesce_key = None;
        }
    }

    /// Temporarily pauses/resumes recording local edits into the undo stack.
    pub fn set_paused(&mut self, paused: bool) {
        self.capturing_paused = paused;
    }

    /// Clears both undo and redo stacks.
    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }

    /// Returns `true` if at least one local step can be undone.
    #[inline]
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    /// Returns `true` if at least one undone step can be redone.
    #[inline]
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    /// Returns the number of steps currently on the undo stack.
    #[inline]
    pub fn undo_len(&self) -> usize {
        self.undo_stack.len()
    }

    /// Returns the number of steps currently on the redo stack.
    #[inline]
    pub fn redo_len(&self) -> usize {
        self.redo_stack.len()
    }

    /// Label of the next step to undo, if any.
    pub fn peek_undo_label(&self) -> Option<&str> {
        self.undo_stack.back().map(|s| s.label.as_str())
    }

    /// Label of the next step to redo, if any.
    pub fn peek_redo_label(&self) -> Option<&str> {
        self.redo_stack.last().map(|s| s.label.as_str())
    }

    /// Captures pre-commit state from `doc` for `edits` right before `doc.commit(...)`.
    pub fn capture_before(&self, doc: &mut CrdtDoc, edits: &[CrdtEdit]) -> PreCommitCapture {
        let mut entries = Vec::with_capacity(edits.len());
        for edit in edits {
            match edit {
                CrdtEdit::SetRegister { key, value } => {
                    let before = doc.get_register(key).cloned().unwrap_or(CrdtValue::Null);
                    entries.push(PreEditSnapshot::Register {
                        key: key.clone(),
                        before,
                        after: value.clone(),
                    });
                }
                CrdtEdit::MapSet { map, key, value } => {
                    let before = doc.map(map).and_then(|m| m.get(key)).cloned();
                    entries.push(PreEditSnapshot::MapEntry {
                        map: map.clone(),
                        key: key.clone(),
                        before,
                        after: Some(value.clone()),
                    });
                }
                CrdtEdit::MapRemove { map, key } => {
                    let before = doc.map(map).and_then(|m| m.get(key)).cloned();
                    entries.push(PreEditSnapshot::MapEntry {
                        map: map.clone(),
                        key: key.clone(),
                        before,
                        after: None,
                    });
                }
                CrdtEdit::ListInsert { list, id, .. } => {
                    entries.push(PreEditSnapshot::ListInsert {
                        list: list.clone(),
                        id: id.clone(),
                    });
                }
                CrdtEdit::ListSetValue { list, id, value } => {
                    let before = doc
                        .list(list)
                        .and_then(|l| l.entry(id))
                        .map_or(CrdtValue::Null, |e| e.value.clone());
                    entries.push(PreEditSnapshot::ListValue {
                        list: list.clone(),
                        id: id.clone(),
                        before,
                        after: value.clone(),
                    });
                }
                CrdtEdit::ListMove {
                    list,
                    id,
                    order_key,
                } => {
                    let before = doc
                        .list(list)
                        .and_then(|l| l.entry(id))
                        .map_or_else(OrderKey::initial, |e| e.order_key.clone());
                    entries.push(PreEditSnapshot::ListMove {
                        list: list.clone(),
                        id: id.clone(),
                        before,
                        after: order_key.clone(),
                    });
                }
                CrdtEdit::ListSetAlive { list, id, alive } => {
                    let before = doc
                        .list(list)
                        .and_then(|l| l.entry(id))
                        .is_some_and(|e| e.alive);
                    entries.push(PreEditSnapshot::ListAlive {
                        list: list.clone(),
                        id: id.clone(),
                        before,
                        after: *alive,
                    });
                }
                CrdtEdit::TextInsert { text, content, .. } => {
                    entries.push(PreEditSnapshot::TextInsert {
                        text: text.clone(),
                        char_count: content.chars().count(),
                    });
                }
                CrdtEdit::TextSetDeleted { text, ids, deleted } => {
                    entries.push(PreEditSnapshot::TextDeleted {
                        text: text.clone(),
                        ids: ids.clone(),
                        before_deleted: !*deleted,
                        after_deleted: *deleted,
                    });
                }
                CrdtEdit::CounterAdd { counter, delta } => {
                    entries.push(PreEditSnapshot::CounterAdd {
                        counter: counter.clone(),
                        delta: *delta,
                    });
                }
                CrdtEdit::TableInsertRow { table, row_id, .. } => {
                    entries.push(PreEditSnapshot::TableInsertRow {
                        table: table.clone(),
                        row_id: row_id.clone(),
                    });
                }
                CrdtEdit::TableSetCell {
                    table,
                    row_id,
                    column,
                    value,
                } => {
                    let before = doc
                        .table(table)
                        .and_then(|t| t.cell(row_id, column))
                        .cloned();
                    entries.push(PreEditSnapshot::TableCell {
                        table: table.clone(),
                        row_id: row_id.clone(),
                        column: column.clone(),
                        before,
                        after: Some(value.clone()),
                    });
                }
                CrdtEdit::TableRemoveCell {
                    table,
                    row_id,
                    column,
                } => {
                    let before = doc
                        .table(table)
                        .and_then(|t| t.cell(row_id, column))
                        .cloned();
                    entries.push(PreEditSnapshot::TableCell {
                        table: table.clone(),
                        row_id: row_id.clone(),
                        column: column.clone(),
                        before,
                        after: None,
                    });
                }
                CrdtEdit::TableMoveRow {
                    table,
                    row_id,
                    order_key,
                } => {
                    let before = doc
                        .table(table)
                        .and_then(|t| t.rows.entry(row_id))
                        .map_or_else(OrderKey::initial, |e| e.order_key.clone());
                    entries.push(PreEditSnapshot::TableMoveRow {
                        table: table.clone(),
                        row_id: row_id.clone(),
                        before,
                        after: order_key.clone(),
                    });
                }
                CrdtEdit::TableSetRowAlive {
                    table,
                    row_id,
                    alive,
                } => {
                    let before = doc
                        .table(table)
                        .and_then(|t| t.rows.entry(row_id))
                        .is_some_and(|e| e.alive);
                    entries.push(PreEditSnapshot::TableRowAlive {
                        table: table.clone(),
                        row_id: row_id.clone(),
                        before,
                        after: *alive,
                    });
                }
                CrdtEdit::TreeMoveNode {
                    tree,
                    node_id,
                    parent,
                    order_key,
                } => {
                    let (before_parent, before_key) = doc
                        .tree_mut(tree)
                        .location(node_id)
                        .unwrap_or((TreeParent::Trash, OrderKey::initial()));
                    entries.push(PreEditSnapshot::TreeMove {
                        tree: tree.clone(),
                        node_id: node_id.clone(),
                        before_parent,
                        before_key,
                        after_parent: parent.clone(),
                        after_key: order_key.clone(),
                    });
                }
                CrdtEdit::TreeSetField {
                    tree,
                    node_id,
                    field,
                    value,
                } => {
                    let before = doc
                        .tree(tree)
                        .and_then(|t| t.field(node_id, field))
                        .cloned();
                    entries.push(PreEditSnapshot::TreeField {
                        tree: tree.clone(),
                        node_id: node_id.clone(),
                        field: field.clone(),
                        before,
                        after: Some(value.clone()),
                    });
                }
                CrdtEdit::TreeRemoveField {
                    tree,
                    node_id,
                    field,
                } => {
                    let before = doc
                        .tree(tree)
                        .and_then(|t| t.field(node_id, field))
                        .cloned();
                    entries.push(PreEditSnapshot::TreeField {
                        tree: tree.clone(),
                        node_id: node_id.clone(),
                        field: field.clone(),
                        before,
                        after: None,
                    });
                }
            }
        }
        PreCommitCapture { entries }
    }

    /// Records a committed local operation onto the undo stack, clearing the redo stack.
    pub fn record(
        &mut self,
        capture: PreCommitCapture,
        op: &Operation,
        now_ms: u64,
        coalesce_key: Option<String>,
    ) {
        if self.capturing_paused || capture.entries.is_empty() {
            return;
        }
        let op_id = op.id.clone();
        let units: Vec<UndoUnit> = capture
            .entries
            .into_iter()
            .map(|snap| match snap {
                PreEditSnapshot::Register { key, before, after } => UndoUnit::Register {
                    key,
                    before,
                    after,
                    writer: op_id.clone(),
                },
                PreEditSnapshot::MapEntry {
                    map,
                    key,
                    before,
                    after,
                } => UndoUnit::MapEntry {
                    map,
                    key,
                    before,
                    after,
                    writer: op_id.clone(),
                },
                PreEditSnapshot::ListInsert { list, id } => UndoUnit::ListInsert {
                    list,
                    id,
                    writer: op_id.clone(),
                },
                PreEditSnapshot::ListValue {
                    list,
                    id,
                    before,
                    after,
                } => UndoUnit::ListValue {
                    list,
                    id,
                    before,
                    after,
                    writer: op_id.clone(),
                },
                PreEditSnapshot::ListMove {
                    list,
                    id,
                    before,
                    after,
                } => UndoUnit::ListMove {
                    list,
                    id,
                    before,
                    after,
                    writer: op_id.clone(),
                },
                PreEditSnapshot::ListAlive {
                    list,
                    id,
                    before,
                    after,
                } => UndoUnit::ListAlive {
                    list,
                    id,
                    before,
                    after,
                    writer: op_id.clone(),
                },
                PreEditSnapshot::TextInsert { text, char_count } => {
                    let ids = (0..char_count)
                        .map(|idx| CharId::new(op_id.clone(), idx as u32))
                        .collect();
                    UndoUnit::TextInsert { text, ids }
                }
                PreEditSnapshot::TextDeleted {
                    text,
                    ids,
                    before_deleted,
                    after_deleted,
                } => UndoUnit::TextDeleted {
                    text,
                    ids,
                    before_deleted,
                    after_deleted,
                },
                PreEditSnapshot::CounterAdd { counter, delta } => {
                    UndoUnit::CounterAdd { counter, delta }
                }
                PreEditSnapshot::TableInsertRow { table, row_id } => UndoUnit::TableInsertRow {
                    table,
                    row_id,
                    writer: op_id.clone(),
                },
                PreEditSnapshot::TableCell {
                    table,
                    row_id,
                    column,
                    before,
                    after,
                } => UndoUnit::TableCell {
                    table,
                    row_id,
                    column,
                    before,
                    after,
                    writer: op_id.clone(),
                },
                PreEditSnapshot::TableMoveRow {
                    table,
                    row_id,
                    before,
                    after,
                } => UndoUnit::TableMoveRow {
                    table,
                    row_id,
                    before,
                    after,
                    writer: op_id.clone(),
                },
                PreEditSnapshot::TableRowAlive {
                    table,
                    row_id,
                    before,
                    after,
                } => UndoUnit::TableRowAlive {
                    table,
                    row_id,
                    before,
                    after,
                    writer: op_id.clone(),
                },
                PreEditSnapshot::TreeMove {
                    tree,
                    node_id,
                    before_parent,
                    before_key,
                    after_parent,
                    after_key,
                } => UndoUnit::TreeMove {
                    tree,
                    node_id,
                    before_parent,
                    before_key,
                    after_parent,
                    after_key,
                },
                PreEditSnapshot::TreeField {
                    tree,
                    node_id,
                    field,
                    before,
                    after,
                } => UndoUnit::TreeField {
                    tree,
                    node_id,
                    field,
                    before,
                    after,
                    writer: op_id.clone(),
                },
            })
            .collect();

        self.redo_stack.clear();

        // Coalesce rapid sequential edits to the same key/text within `capture_timeout_ms`.
        if self.capture_timeout_ms > 0 {
            if let (Some(new_key), Some(last)) = (&coalesce_key, self.undo_stack.back_mut()) {
                if last.coalesce_key.as_deref() == Some(new_key.as_str())
                    && now_ms.saturating_sub(last.timestamp_ms) <= self.capture_timeout_ms
                {
                    last.timestamp_ms = now_ms;
                    last.units.extend(units);
                    return;
                }
            }
        }

        self.undo_stack.push_back(UndoStep {
            label: op.label.clone(),
            timestamp_ms: now_ms,
            coalesce_key,
            units,
        });
        while self.undo_stack.len() > self.max_history {
            self.undo_stack.pop_front();
        }
    }

    /// Undoes the most recent local step by committing a new causally-later compensating CRDT
    /// transaction into `doc`.
    pub fn undo(&mut self, doc: &mut CrdtDoc) -> Result<UndoOutcome> {
        let Some(step) = self.undo_stack.pop_back() else {
            return Ok(UndoOutcome::default());
        };
        let (edits, skipped, mut redo_units) =
            self.build_compensating_edits(doc, &step.units, true);
        if edits.is_empty() {
            return Ok(UndoOutcome {
                operation: None,
                changes: ChangeSet::default(),
                skipped_conflicts: skipped,
            });
        }
        let (op, changes) = doc.commit(format!("Undo: {}", step.label), edits)?;
        stamp_writer(&mut redo_units, &op.id);
        self.redo_stack.push(UndoStep {
            label: step.label,
            timestamp_ms: step.timestamp_ms,
            coalesce_key: None,
            units: redo_units,
        });
        Ok(UndoOutcome {
            operation: Some(op),
            changes,
            skipped_conflicts: skipped,
        })
    }

    /// Redoes the most recently undone local step by committing a new causally-later CRDT
    /// transaction into `doc`.
    pub fn redo(&mut self, doc: &mut CrdtDoc) -> Result<UndoOutcome> {
        let Some(step) = self.redo_stack.pop() else {
            return Ok(UndoOutcome::default());
        };
        let (edits, skipped, mut undo_units) =
            self.build_compensating_edits(doc, &step.units, false);
        if edits.is_empty() {
            return Ok(UndoOutcome {
                operation: None,
                changes: ChangeSet::default(),
                skipped_conflicts: skipped,
            });
        }
        let (op, changes) = doc.commit(format!("Redo: {}", step.label), edits)?;
        stamp_writer(&mut undo_units, &op.id);
        self.undo_stack.push_back(UndoStep {
            label: step.label,
            timestamp_ms: step.timestamp_ms,
            coalesce_key: None,
            units: undo_units,
        });
        while self.undo_stack.len() > self.max_history {
            self.undo_stack.pop_front();
        }
        Ok(UndoOutcome {
            operation: Some(op),
            changes,
            skipped_conflicts: skipped,
        })
    }

    fn build_compensating_edits(
        &self,
        doc: &CrdtDoc,
        units: &[UndoUnit],
        is_undo: bool,
    ) -> (Vec<CrdtEdit>, Vec<String>, Vec<UndoUnit>) {
        let mut edits = Vec::new();
        let mut skipped = Vec::new();
        let mut mirror = Vec::new();

        // When undoing a multi-edit transaction (or coalesced group), apply inverses in reverse order;
        // when redoing, replay in forward order.
        let ordered: Vec<&UndoUnit> = if is_undo {
            units.iter().rev().collect()
        } else {
            units.iter().collect()
        };

        // For coalesced steps that touched the same LWW key multiple times, compute the newest
        // writer per LWW key inside this step so earlier writes in the same coalesced group do not
        // falsely appear overwritten by later writes within the SAME step.
        for (idx, unit) in ordered.iter().enumerate() {
            match unit {
                UndoUnit::Register {
                    key,
                    before,
                    after,
                    writer,
                } => {
                    // If this coalesced step has another later edit to the same key, skip intermediate
                    // states when undoing and emit only the oldest `before` (or newest `after` for redo).
                    let earlier_in_step_handles = ordered[..idx]
                        .iter()
                        .any(|u| matches!(u, UndoUnit::Register { key: k, .. } if k == key));
                    if earlier_in_step_handles {
                        continue;
                    }
                    let newest_writer_in_step = units
                        .iter()
                        .rev()
                        .find_map(|u| match u {
                            UndoUnit::Register {
                                key: k, writer: w, ..
                            } if k == key => Some(w),
                            _ => None,
                        })
                        .unwrap_or(writer);
                    let oldest_before = units
                        .iter()
                        .find_map(|u| match u {
                            UndoUnit::Register {
                                key: k, before: b, ..
                            } if k == key => Some(b),
                            _ => None,
                        })
                        .unwrap_or(before);
                    let newest_after = units
                        .iter()
                        .rev()
                        .find_map(|u| match u {
                            UndoUnit::Register {
                                key: k, after: a, ..
                            } if k == key => Some(a),
                            _ => None,
                        })
                        .unwrap_or(after);

                    let current_writer = doc.register(key).and_then(|r| r.writer());
                    if self.policy == ConflictPolicy::SkipOverwritten
                        && current_writer != Some(newest_writer_in_step)
                    {
                        skipped.push(format!("register:{key}"));
                        continue;
                    }
                    let target = if is_undo { oldest_before } else { newest_after };
                    edits.push(CrdtEdit::SetRegister {
                        key: key.clone(),
                        value: target.clone(),
                    });
                    mirror.push(UndoUnit::Register {
                        key: key.clone(),
                        before: oldest_before.clone(),
                        after: newest_after.clone(),
                        writer: writer.clone(),
                    });
                }
                UndoUnit::MapEntry {
                    map,
                    key,
                    before,
                    after,
                    writer,
                } => {
                    let current_writer = doc.map(map).and_then(|m| m.writer(key));
                    if self.policy == ConflictPolicy::SkipOverwritten
                        && current_writer != Some(writer)
                    {
                        skipped.push(format!("map:{map}.{key}"));
                        continue;
                    }
                    let target = if is_undo { before } else { after };
                    match target {
                        Some(v) => edits.push(CrdtEdit::MapSet {
                            map: map.clone(),
                            key: key.clone(),
                            value: v.clone(),
                        }),
                        None => edits.push(CrdtEdit::MapRemove {
                            map: map.clone(),
                            key: key.clone(),
                        }),
                    }
                    mirror.push((*unit).clone());
                }
                UndoUnit::ListInsert { list, id, writer } => {
                    let current_writer = doc
                        .list(list)
                        .and_then(|l| l.entry(id))
                        .map(|e| &e.alive_writer);
                    if self.policy == ConflictPolicy::SkipOverwritten
                        && current_writer != Some(writer)
                    {
                        skipped.push(format!("list:{list}[{id}]"));
                        continue;
                    }
                    edits.push(CrdtEdit::ListSetAlive {
                        list: list.clone(),
                        id: id.clone(),
                        alive: !is_undo,
                    });
                    mirror.push((*unit).clone());
                }
                UndoUnit::ListValue {
                    list,
                    id,
                    before,
                    after,
                    writer,
                } => {
                    let current_writer = doc
                        .list(list)
                        .and_then(|l| l.entry(id))
                        .map(|e| &e.value_writer);
                    if self.policy == ConflictPolicy::SkipOverwritten
                        && current_writer != Some(writer)
                    {
                        skipped.push(format!("list:{list}[{id}].value"));
                        continue;
                    }
                    let target = if is_undo { before } else { after };
                    edits.push(CrdtEdit::ListSetValue {
                        list: list.clone(),
                        id: id.clone(),
                        value: target.clone(),
                    });
                    mirror.push((*unit).clone());
                }
                UndoUnit::ListMove {
                    list,
                    id,
                    before,
                    after,
                    writer,
                } => {
                    let current_writer = doc
                        .list(list)
                        .and_then(|l| l.entry(id))
                        .map(|e| &e.pos_writer);
                    if self.policy == ConflictPolicy::SkipOverwritten
                        && current_writer != Some(writer)
                    {
                        skipped.push(format!("list:{list}[{id}].pos"));
                        continue;
                    }
                    let target = if is_undo { before } else { after };
                    edits.push(CrdtEdit::ListMove {
                        list: list.clone(),
                        id: id.clone(),
                        order_key: target.clone(),
                    });
                    mirror.push((*unit).clone());
                }
                UndoUnit::ListAlive {
                    list,
                    id,
                    before,
                    after,
                    writer,
                } => {
                    let current_writer = doc
                        .list(list)
                        .and_then(|l| l.entry(id))
                        .map(|e| &e.alive_writer);
                    if self.policy == ConflictPolicy::SkipOverwritten
                        && current_writer != Some(writer)
                    {
                        skipped.push(format!("list:{list}[{id}].alive"));
                        continue;
                    }
                    let target = if is_undo { *before } else { *after };
                    edits.push(CrdtEdit::ListSetAlive {
                        list: list.clone(),
                        id: id.clone(),
                        alive: target,
                    });
                    mirror.push((*unit).clone());
                }
                UndoUnit::TextInsert { text, ids } => {
                    if !ids.is_empty() {
                        edits.push(CrdtEdit::TextSetDeleted {
                            text: text.clone(),
                            ids: ids.clone(),
                            deleted: is_undo,
                        });
                        mirror.push((*unit).clone());
                    }
                }
                UndoUnit::TextDeleted {
                    text,
                    ids,
                    before_deleted,
                    after_deleted,
                } => {
                    if !ids.is_empty() {
                        edits.push(CrdtEdit::TextSetDeleted {
                            text: text.clone(),
                            ids: ids.clone(),
                            deleted: if is_undo {
                                *before_deleted
                            } else {
                                *after_deleted
                            },
                        });
                        mirror.push((*unit).clone());
                    }
                }
                UndoUnit::CounterAdd { counter, delta } => {
                    edits.push(CrdtEdit::CounterAdd {
                        counter: counter.clone(),
                        delta: if is_undo { -*delta } else { *delta },
                    });
                    mirror.push((*unit).clone());
                }
                UndoUnit::TableInsertRow {
                    table,
                    row_id,
                    writer,
                } => {
                    let current_writer = doc
                        .table(table)
                        .and_then(|t| t.rows.entry(row_id))
                        .map(|e| &e.alive_writer);
                    if self.policy == ConflictPolicy::SkipOverwritten
                        && current_writer != Some(writer)
                    {
                        skipped.push(format!("table:{table}[{row_id}]"));
                        continue;
                    }
                    edits.push(CrdtEdit::TableSetRowAlive {
                        table: table.clone(),
                        row_id: row_id.clone(),
                        alive: !is_undo,
                    });
                    mirror.push((*unit).clone());
                }
                UndoUnit::TableCell {
                    table,
                    row_id,
                    column,
                    before,
                    after,
                    writer,
                } => {
                    let current_writer =
                        doc.table(table).and_then(|t| t.cell_writer(row_id, column));
                    if self.policy == ConflictPolicy::SkipOverwritten
                        && current_writer != Some(writer)
                    {
                        skipped.push(format!("table:{table}[{row_id}].{column}"));
                        continue;
                    }
                    let target = if is_undo { before } else { after };
                    match target {
                        Some(v) => edits.push(CrdtEdit::TableSetCell {
                            table: table.clone(),
                            row_id: row_id.clone(),
                            column: column.clone(),
                            value: v.clone(),
                        }),
                        None => edits.push(CrdtEdit::TableRemoveCell {
                            table: table.clone(),
                            row_id: row_id.clone(),
                            column: column.clone(),
                        }),
                    }
                    mirror.push((*unit).clone());
                }
                UndoUnit::TableMoveRow {
                    table,
                    row_id,
                    before,
                    after,
                    writer,
                } => {
                    let current_writer = doc
                        .table(table)
                        .and_then(|t| t.rows.entry(row_id))
                        .map(|e| &e.pos_writer);
                    if self.policy == ConflictPolicy::SkipOverwritten
                        && current_writer != Some(writer)
                    {
                        skipped.push(format!("table:{table}[{row_id}].pos"));
                        continue;
                    }
                    let target = if is_undo { before } else { after };
                    edits.push(CrdtEdit::TableMoveRow {
                        table: table.clone(),
                        row_id: row_id.clone(),
                        order_key: target.clone(),
                    });
                    mirror.push((*unit).clone());
                }
                UndoUnit::TableRowAlive {
                    table,
                    row_id,
                    before,
                    after,
                    writer,
                } => {
                    let current_writer = doc
                        .table(table)
                        .and_then(|t| t.rows.entry(row_id))
                        .map(|e| &e.alive_writer);
                    if self.policy == ConflictPolicy::SkipOverwritten
                        && current_writer != Some(writer)
                    {
                        skipped.push(format!("table:{table}[{row_id}].alive"));
                        continue;
                    }
                    let target = if is_undo { *before } else { *after };
                    edits.push(CrdtEdit::TableSetRowAlive {
                        table: table.clone(),
                        row_id: row_id.clone(),
                        alive: target,
                    });
                    mirror.push((*unit).clone());
                }
                UndoUnit::TreeMove {
                    tree,
                    node_id,
                    before_parent,
                    before_key,
                    after_parent,
                    after_key,
                } => {
                    let (parent, order_key) = if is_undo {
                        (before_parent.clone(), before_key.clone())
                    } else {
                        (after_parent.clone(), after_key.clone())
                    };
                    edits.push(CrdtEdit::TreeMoveNode {
                        tree: tree.clone(),
                        node_id: node_id.clone(),
                        parent,
                        order_key,
                    });
                    mirror.push((*unit).clone());
                }
                UndoUnit::TreeField {
                    tree,
                    node_id,
                    field,
                    before,
                    after,
                    writer,
                } => {
                    let current_writer = doc
                        .tree(tree)
                        .and_then(|t| t.fields(node_id))
                        .and_then(|m| m.writer(field));
                    if self.policy == ConflictPolicy::SkipOverwritten
                        && current_writer != Some(writer)
                    {
                        skipped.push(format!("tree:{tree}[{node_id}].{field}"));
                        continue;
                    }
                    let target = if is_undo { before } else { after };
                    match target {
                        Some(v) => edits.push(CrdtEdit::TreeSetField {
                            tree: tree.clone(),
                            node_id: node_id.clone(),
                            field: field.clone(),
                            value: v.clone(),
                        }),
                        None => edits.push(CrdtEdit::TreeRemoveField {
                            tree: tree.clone(),
                            node_id: node_id.clone(),
                            field: field.clone(),
                        }),
                    }
                    mirror.push((*unit).clone());
                }
            }
        }

        if is_undo {
            mirror.reverse();
        }
        (edits, skipped, mirror)
    }
}

fn stamp_writer(units: &mut [UndoUnit], op_id: &OpId) {
    for unit in units {
        match unit {
            UndoUnit::Register { writer, .. }
            | UndoUnit::MapEntry { writer, .. }
            | UndoUnit::ListInsert { writer, .. }
            | UndoUnit::ListValue { writer, .. }
            | UndoUnit::ListMove { writer, .. }
            | UndoUnit::ListAlive { writer, .. }
            | UndoUnit::TableInsertRow { writer, .. }
            | UndoUnit::TableCell { writer, .. }
            | UndoUnit::TableMoveRow { writer, .. }
            | UndoUnit::TableRowAlive { writer, .. }
            | UndoUnit::TreeField { writer, .. } => {
                *writer = op_id.clone();
            }
            UndoUnit::TextInsert { .. }
            | UndoUnit::TextDeleted { .. }
            | UndoUnit::CounterAdd { .. }
            | UndoUnit::TreeMove { .. } => {}
        }
    }
}
