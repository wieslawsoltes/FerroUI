//! UI-thread multiplayer session coordinator tying [`CrdtDoc`], [`UndoManager`],
//! [`PresenceStore`], [`SyncTransport`], and fine-grained change/presence subscriptions together.

use crate::clock::{ActorId, MonotonicClock, VersionVector};
use crate::doc::{
    ChangeSet, CrdtDoc, CrdtEdit, DocumentSnapshot, Operation, SyncEnvelope, Transaction,
};
use crate::error::{CrdtError, Result, MAX_MESSAGE_BYTES};
use crate::order_key::OrderKey;
use crate::presence::{
    AwarenessMessage, PeerCursor, PeerIdentity, PeerPresence, PeerSelection, PeerStatus,
    PresenceStore,
};
use crate::transport::{SyncTransport, WirePacket};
use crate::types::{ItemId, NodeId, TreeParent};
use crate::undo::{ConflictPolicy, UndoManager, UndoOutcome};
use crate::value::CrdtValue;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// Subscription handle returned by [`MultiplayerSession`] listeners.
pub type ListenerToken = u64;

type ChangeListener = Rc<dyn Fn(&ChangeSet)>;
type PresenceListener = Rc<dyn Fn(&[PeerPresence])>;
type UndoListener = Rc<dyn Fn(bool, bool)>;

struct SessionInner {
    doc: CrdtDoc,
    undo: UndoManager,
    presence: PresenceStore,
    clock: MonotonicClock,
    manual_now_ms: Option<u64>,
    transport: Option<Rc<dyn SyncTransport>>,
    sync_page_budget: usize,
    next_token: u64,
    change_listeners: Vec<(ListenerToken, ChangeListener)>,
    presence_listeners: Vec<(ListenerToken, PresenceListener)>,
    undo_listeners: Vec<(ListenerToken, UndoListener)>,
    revision: u64,
}

impl SessionInner {
    fn now_ms(&self) -> u64 {
        self.manual_now_ms.unwrap_or_else(|| self.clock.now_ms())
    }
}

/// Shared UI-thread multiplayer session handle (`Clone` is an `Rc` bump).
///
/// Combines:
/// - Durable CRDT state ([`CrdtDoc`])
/// - Per-actor conflict-free undo/redo ([`UndoManager`])
/// - Ephemeral multi-user cursors and selections ([`PresenceStore`])
/// - Optional pluggable network transport ([`SyncTransport`])
/// - Fine-grained change/presence/undo notifications consumed by FerroUI signals,
///   `TableView`, `TreeDataGrid`, and `PresenceOverlay`.
#[derive(Clone)]
pub struct MultiplayerSession {
    inner: Rc<RefCell<SessionInner>>,
}

impl MultiplayerSession {
    /// Creates a new multiplayer session for `actor` (`display_name`) editing `document_id`.
    pub fn new(
        actor: impl Into<String>,
        document_id: impl Into<String>,
        display_name: impl Into<String>,
    ) -> Result<Self> {
        let actor_str = actor.into();
        let doc_str = document_id.into();
        let doc = CrdtDoc::new(actor_str.clone(), doc_str.clone())?;
        let identity = PeerIdentity::new(doc.actor().clone(), display_name)?;
        let presence = PresenceStore::new(doc_str, identity)?;
        Ok(Self {
            inner: Rc::new(RefCell::new(SessionInner {
                doc,
                undo: UndoManager::new(),
                presence,
                clock: MonotonicClock::new(),
                manual_now_ms: None,
                transport: None,
                sync_page_budget: MAX_MESSAGE_BYTES.saturating_sub(256),
                next_token: 1,
                change_listeners: Vec::new(),
                presence_listeners: Vec::new(),
                undo_listeners: Vec::new(),
                revision: 0,
            })),
        })
    }

    /// Creates a session initialized from a persisted [`DocumentSnapshot`].
    pub fn from_snapshot(
        actor: impl Into<String>,
        display_name: impl Into<String>,
        snapshot: DocumentSnapshot,
    ) -> Result<Self> {
        let actor_str = actor.into();
        let doc = CrdtDoc::from_snapshot(actor_str, snapshot)?;
        let identity = PeerIdentity::new(doc.actor().clone(), display_name)?;
        let presence = PresenceStore::new(doc.document_id().to_owned(), identity)?;
        Ok(Self {
            inner: Rc::new(RefCell::new(SessionInner {
                doc,
                undo: UndoManager::new(),
                presence,
                clock: MonotonicClock::new(),
                manual_now_ms: None,
                transport: None,
                sync_page_budget: MAX_MESSAGE_BYTES.saturating_sub(256),
                next_token: 1,
                change_listeners: Vec::new(),
                presence_listeners: Vec::new(),
                undo_listeners: Vec::new(),
                revision: 0,
            })),
        })
    }

    fn transport(&self) -> Option<Rc<dyn SyncTransport>> {
        self.inner.borrow().transport.clone()
    }

    fn try_send_via_transport(&self, packet: WirePacket) {
        if let Some(transport) = self.transport() {
            let _ = transport.send(packet);
        }
    }

    /// Overrides the local peer's cursor/highlight color (`0xAARRGGBB`).
    pub fn set_local_color(&self, color_argb: u32) {
        let msg = self.inner.borrow_mut().presence.set_local_color(color_argb);
        self.try_send_via_transport(WirePacket::Awareness(msg));
    }

    /// Injects an explicit monotonic clock value (milliseconds) for deterministic tests.
    pub fn set_manual_clock_ms(&self, now_ms: Option<u64>) {
        self.inner.borrow_mut().manual_now_ms = now_ms;
    }

    /// Returns the current monotonic timestamp in milliseconds.
    pub fn now_ms(&self) -> u64 {
        self.inner.borrow().now_ms()
    }

    /// Attaches a [`SyncTransport`] for automatic outbound broadcast and inbound polling.
    pub fn attach_transport(&self, transport: impl SyncTransport + 'static) {
        self.inner.borrow_mut().transport = Some(Rc::new(transport));
    }

    /// Detaches any active transport (sending a graceful `Leave` awareness packet first).
    pub fn detach_transport(&self) {
        let (transport, leave) = {
            let mut inner = self.inner.borrow_mut();
            let leave = inner.presence.local_leave_message();
            (inner.transport.take(), leave)
        };
        if let Some(transport) = transport {
            let _ = transport.send(WirePacket::Awareness(leave));
        }
    }

    /// Returns the local [`ActorId`].
    pub fn actor(&self) -> ActorId {
        self.inner.borrow().doc.actor().clone()
    }

    /// Returns the shared document ID.
    pub fn document_id(&self) -> String {
        self.inner.borrow().doc.document_id().to_owned()
    }

    /// Returns the local peer identity.
    pub fn local_identity(&self) -> PeerIdentity {
        self.inner.borrow().presence.local().identity.clone()
    }

    /// Returns the current contiguous [`VersionVector`].
    pub fn version(&self) -> VersionVector {
        self.inner.borrow().doc.version()
    }

    /// Returns the local monotonic mutation revision counter.
    pub fn revision(&self) -> u64 {
        self.inner.borrow().revision
    }

    /// Borrows the underlying [`CrdtDoc`] immutably.
    pub fn with_doc<R>(&self, f: impl FnOnce(&CrdtDoc) -> R) -> R {
        f(&self.inner.borrow().doc)
    }

    /// Borrows the underlying [`CrdtDoc`] mutably (for read-side caches like `RgaText`/`MoveTree`).
    pub fn with_doc_mut<R>(&self, f: impl FnOnce(&mut CrdtDoc) -> R) -> R {
        f(&mut self.inner.borrow_mut().doc)
    }

    /// Configures the undo/redo conflict policy (`SkipOverwritten` or `ForceRestore`).
    pub fn set_undo_policy(&self, policy: ConflictPolicy) {
        self.inner.borrow_mut().undo.set_policy(policy);
    }

    /// Configures the undo coalescing timeout in milliseconds (`0` disables coalescing).
    pub fn set_undo_capture_timeout_ms(&self, timeout_ms: u64) {
        self.inner
            .borrow_mut()
            .undo
            .set_capture_timeout_ms(timeout_ms);
    }

    /// Ends the current undo coalescing group so the next local edit starts a new undo entry.
    pub fn stop_undo_capturing(&self) {
        self.inner.borrow_mut().undo.stop_capturing();
    }

    /// Returns whether local undo is currently available.
    pub fn can_undo(&self) -> bool {
        self.inner.borrow().undo.can_undo()
    }

    /// Returns whether local redo is currently available.
    pub fn can_redo(&self) -> bool {
        self.inner.borrow().undo.can_redo()
    }

    /// Returns the human-readable label of the next step to undo, if any.
    pub fn peek_undo_label(&self) -> Option<String> {
        self.inner
            .borrow()
            .undo
            .peek_undo_label()
            .map(str::to_owned)
    }

    /// Returns the human-readable label of the next step to redo, if any.
    pub fn peek_redo_label(&self) -> Option<String> {
        self.inner
            .borrow()
            .undo
            .peek_redo_label()
            .map(str::to_owned)
    }

    /// Subscribes to fine-grained [`ChangeSet`] notifications (both local and remote).
    pub fn subscribe_changes(&self, listener: impl Fn(&ChangeSet) + 'static) -> ListenerToken {
        let mut inner = self.inner.borrow_mut();
        let token = inner.next_token;
        inner.next_token += 1;
        inner.change_listeners.push((token, Rc::new(listener)));
        token
    }

    /// Removes a change listener by token.
    pub fn unsubscribe_changes(&self, token: ListenerToken) {
        self.inner
            .borrow_mut()
            .change_listeners
            .retain(|(t, _)| *t != token);
    }

    /// Subscribes to remote peer presence changes.
    pub fn subscribe_presence(
        &self,
        listener: impl Fn(&[PeerPresence]) + 'static,
    ) -> ListenerToken {
        let mut inner = self.inner.borrow_mut();
        let token = inner.next_token;
        inner.next_token += 1;
        inner.presence_listeners.push((token, Rc::new(listener)));
        token
    }

    /// Removes a presence listener by token.
    pub fn unsubscribe_presence(&self, token: ListenerToken) {
        self.inner
            .borrow_mut()
            .presence_listeners
            .retain(|(t, _)| *t != token);
    }

    /// Subscribes to `(can_undo, can_redo)` state transitions.
    pub fn subscribe_undo(&self, listener: impl Fn(bool, bool) + 'static) -> ListenerToken {
        let mut inner = self.inner.borrow_mut();
        let token = inner.next_token;
        inner.next_token += 1;
        inner.undo_listeners.push((token, Rc::new(listener)));
        token
    }

    /// Removes an undo listener by token.
    pub fn unsubscribe_undo(&self, token: ListenerToken) {
        self.inner
            .borrow_mut()
            .undo_listeners
            .retain(|(t, _)| *t != token);
    }

    fn emit_changes(&self, changes: &ChangeSet) {
        let listeners: Vec<ChangeListener> = {
            let mut inner = self.inner.borrow_mut();
            if !changes.is_empty() || changes.applied_ops > 0 {
                inner.revision = inner.revision.saturating_add(1);
            }
            inner
                .change_listeners
                .iter()
                .map(|(_, l)| l.clone())
                .collect()
        };
        for listener in listeners {
            listener(changes);
        }
    }

    fn emit_presence(&self) {
        let (peers, listeners): (Vec<PeerPresence>, Vec<PresenceListener>) = {
            let inner = self.inner.borrow();
            let now = inner.now_ms();
            (
                inner.presence.active_peers_default(now),
                inner
                    .presence_listeners
                    .iter()
                    .map(|(_, l)| l.clone())
                    .collect(),
            )
        };
        for listener in listeners {
            listener(&peers);
        }
    }

    fn emit_undo_state(&self) {
        let (can_undo, can_redo, listeners): (bool, bool, Vec<UndoListener>) = {
            let inner = self.inner.borrow();
            (
                inner.undo.can_undo(),
                inner.undo.can_redo(),
                inner
                    .undo_listeners
                    .iter()
                    .map(|(_, l)| l.clone())
                    .collect(),
            )
        };
        for listener in listeners {
            listener(can_undo, can_redo);
        }
    }

    /// Commits a local atomic set of edits, records them on the conflict-free undo stack,
    /// broadcasts over the attached transport (if any), and notifies subscribers.
    pub fn commit_local(
        &self,
        label: impl Into<String>,
        edits: Vec<CrdtEdit>,
        coalesce_key: Option<String>,
    ) -> Result<(Operation, ChangeSet)> {
        let (op, changes, sync_packet) = {
            let mut inner = self.inner.borrow_mut();
            let now = inner.now_ms();
            let SessionInner {
                doc,
                undo,
                transport,
                ..
            } = &mut *inner;
            let capture = undo.capture_before(doc, &edits);
            let (op, changes) = doc.commit(label, edits)?;
            undo.record(capture, &op, now, coalesce_key);
            let sync_packet = transport
                .as_ref()
                .map(|t| (t.clone(), WirePacket::Sync(doc.envelope(vec![op.clone()]))));
            (op, changes, sync_packet)
        };
        if let Some((transport, packet)) = sync_packet {
            let _ = transport.send(packet);
        }
        self.emit_changes(&changes);
        self.emit_undo_state();
        Ok((op, changes))
    }

    /// Executes a grouped local transaction recorded as one atomic CRDT operation and one undo step.
    pub fn transact<F>(
        &self,
        label: impl Into<String>,
        f: F,
    ) -> Result<Option<(Operation, ChangeSet)>>
    where
        F: FnOnce(&mut Transaction<'_>) -> Result<()>,
    {
        let planned_edits = {
            let mut inner = self.inner.borrow_mut();
            inner.doc.plan_transaction(f)?
        };
        if planned_edits.is_empty() {
            return Ok(None);
        }
        self.commit_local(label, planned_edits, None).map(Some)
    }

    // ---- Ergonomic high-level local mutators ----

    /// Writes a top-level LWW register (`CrdtSignal`).
    pub fn set_register(
        &self,
        key: impl Into<String>,
        value: impl Into<CrdtValue>,
    ) -> Result<Operation> {
        let key = key.into();
        let coalesce = format!("reg:{key}");
        let (op, _) = self.commit_local(
            format!("Set {key}"),
            vec![CrdtEdit::SetRegister {
                key,
                value: value.into(),
            }],
            Some(coalesce),
        )?;
        Ok(op)
    }

    /// Reads a top-level LWW register.
    pub fn get_register(&self, key: &str) -> Option<CrdtValue> {
        self.inner.borrow().doc.get_register(key).cloned()
    }

    /// Sets `key = value` in a named LWW map.
    pub fn map_set(
        &self,
        map: impl Into<String>,
        key: impl Into<String>,
        value: impl Into<CrdtValue>,
    ) -> Result<Operation> {
        let map = map.into();
        let key = key.into();
        let coalesce = format!("map:{map}.{key}");
        let (op, _) = self.commit_local(
            format!("Set {map}.{key}"),
            vec![CrdtEdit::MapSet {
                map,
                key,
                value: value.into(),
            }],
            Some(coalesce),
        )?;
        Ok(op)
    }

    /// Removes `key` from a named LWW map.
    pub fn map_remove(&self, map: impl Into<String>, key: impl Into<String>) -> Result<Operation> {
        let map = map.into();
        let key = key.into();
        let (op, _) = self.commit_local(
            format!("Remove {map}.{key}"),
            vec![CrdtEdit::MapRemove { map, key }],
            None,
        )?;
        Ok(op)
    }

    /// Inserts an item into a named `OrderedList` at `index`, returning its stable [`ItemId`].
    pub fn list_insert(
        &self,
        list: impl Into<String>,
        index: usize,
        value: impl Into<CrdtValue>,
    ) -> Result<ItemId> {
        let list = list.into();
        let (item_id, order_key) = {
            let inner = self.inner.borrow();
            let order_key = inner
                .doc
                .list(&list)
                .map_or_else(OrderKey::initial, |l| l.key_for_insert_at(index));
            let next_id = inner.doc.next_op_id()?;
            (ItemId::from_op(&next_id, 0), order_key)
        };
        self.commit_local(
            format!("Insert into {list}"),
            vec![CrdtEdit::ListInsert {
                list,
                id: item_id.clone(),
                order_key,
                value: value.into(),
            }],
            None,
        )?;
        Ok(item_id)
    }

    /// Updates an item's value in a named `OrderedList`.
    pub fn list_set_value(
        &self,
        list: impl Into<String>,
        id: ItemId,
        value: impl Into<CrdtValue>,
    ) -> Result<Operation> {
        let list = list.into();
        let coalesce = format!("list:{list}:{id}");
        let (op, _) = self.commit_local(
            format!("Update {list}"),
            vec![CrdtEdit::ListSetValue {
                list,
                id,
                value: value.into(),
            }],
            Some(coalesce),
        )?;
        Ok(op)
    }

    /// Reorders an item inside a named `OrderedList`.
    pub fn list_move(
        &self,
        list: impl Into<String>,
        id: ItemId,
        target_index: usize,
    ) -> Result<Operation> {
        let list = list.into();
        let order_key = self
            .inner
            .borrow()
            .doc
            .list(&list)
            .map_or_else(OrderKey::initial, |l| l.key_for_move_to(&id, target_index));
        let (op, _) = self.commit_local(
            format!("Move in {list}"),
            vec![CrdtEdit::ListMove {
                list,
                id,
                order_key,
            }],
            None,
        )?;
        Ok(op)
    }

    /// Removes (soft-deletes) an item from a named `OrderedList`.
    pub fn list_remove(&self, list: impl Into<String>, id: ItemId) -> Result<Operation> {
        let list = list.into();
        let (op, _) = self.commit_local(
            format!("Remove from {list}"),
            vec![CrdtEdit::ListSetAlive {
                list,
                id,
                alive: false,
            }],
            None,
        )?;
        Ok(op)
    }

    /// Inserts UTF-8 text into a named `RgaText` at character index `char_index`.
    pub fn text_insert(
        &self,
        text: impl Into<String>,
        char_index: usize,
        content: impl Into<String>,
    ) -> Result<Operation> {
        let text = text.into();
        let content = content.into();
        let origin_left = self
            .inner
            .borrow_mut()
            .doc
            .text_mut(&text)
            .origin_left_at(char_index);
        let coalesce = format!("text:{text}:ins");
        let (op, _) = self.commit_local(
            format!("Type in {text}"),
            vec![CrdtEdit::TextInsert {
                text,
                origin_left,
                content,
            }],
            Some(coalesce),
        )?;
        Ok(op)
    }

    /// Deletes `len` characters starting at `char_index` in a named `RgaText`.
    pub fn text_delete(
        &self,
        text: impl Into<String>,
        char_index: usize,
        len: usize,
    ) -> Result<Option<Operation>> {
        let text = text.into();
        let ids = self
            .inner
            .borrow_mut()
            .doc
            .text_mut(&text)
            .char_ids_in_range(char_index, len);
        if ids.is_empty() {
            return Ok(None);
        }
        let coalesce = format!("text:{text}:del");
        let (op, _) = self.commit_local(
            format!("Delete in {text}"),
            vec![CrdtEdit::TextSetDeleted {
                text,
                ids,
                deleted: true,
            }],
            Some(coalesce),
        )?;
        Ok(Some(op))
    }

    /// Applies a minimal character-level diff to a named `RgaText` (for `TextBox` two-way binding).
    pub fn text_apply_diff(
        &self,
        text: impl Into<String>,
        new_text: &str,
    ) -> Result<Option<Operation>> {
        let text = text.into();
        let edits = {
            let mut inner = self.inner.borrow_mut();
            let current = inner.doc.get_text(&text);
            let Some(span) = crate::types::RgaText::compute_diff_splice(&current, new_text) else {
                return Ok(None);
            };
            let mut edits = Vec::new();
            if span.delete_len > 0 {
                let ids = inner
                    .doc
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
                let origin_left = inner.doc.text_mut(&text).origin_left_at(span.char_index);
                edits.push(CrdtEdit::TextInsert {
                    text: text.clone(),
                    origin_left,
                    content: span.insert_text,
                });
            }
            edits
        };
        if edits.is_empty() {
            return Ok(None);
        }
        let coalesce = format!("text:{text}:diff");
        let (op, _) = self.commit_local(format!("Edit {text}"), edits, Some(coalesce))?;
        Ok(Some(op))
    }

    /// Reads the live text string of a named `RgaText`.
    pub fn get_text(&self, text: &str) -> String {
        self.inner.borrow_mut().doc.get_text(text)
    }

    /// Adds signed `delta` to a named `PnCounter`.
    pub fn counter_add(&self, counter: impl Into<String>, delta: i64) -> Result<Operation> {
        let counter = counter.into();
        let (op, _) = self.commit_local(
            format!("Update {counter}"),
            vec![CrdtEdit::CounterAdd { counter, delta }],
            None,
        )?;
        Ok(op)
    }

    /// Reads the current signed value of a named `PnCounter`.
    pub fn get_counter(&self, counter: &str) -> i64 {
        self.inner.borrow().doc.get_counter(counter)
    }

    /// Inserts a row at `index` into a named CRDT table, returning its stable [`ItemId`].
    pub fn table_insert_row(
        &self,
        table: impl Into<String>,
        index: usize,
        cells: BTreeMap<String, CrdtValue>,
    ) -> Result<ItemId> {
        let table = table.into();
        let (row_id, order_key) = {
            let inner = self.inner.borrow();
            let order_key = inner
                .doc
                .table(&table)
                .map_or_else(OrderKey::initial, |t| t.rows.key_for_insert_at(index));
            let next_id = inner.doc.next_op_id()?;
            (ItemId::from_op(&next_id, 0), order_key)
        };
        self.commit_local(
            format!("Insert row in {table}"),
            vec![CrdtEdit::TableInsertRow {
                table,
                row_id: row_id.clone(),
                order_key,
                cells,
            }],
            None,
        )?;
        Ok(row_id)
    }

    /// Sets one cell `(row_id, column) = value` inside a named CRDT table.
    pub fn table_set_cell(
        &self,
        table: impl Into<String>,
        row_id: ItemId,
        column: impl Into<String>,
        value: impl Into<CrdtValue>,
    ) -> Result<Operation> {
        let table = table.into();
        let column = column.into();
        let coalesce = format!("tbl:{table}:{row_id}:{column}");
        let (op, _) = self.commit_local(
            format!("Edit {table}.{column}"),
            vec![CrdtEdit::TableSetCell {
                table,
                row_id,
                column,
                value: value.into(),
            }],
            Some(coalesce),
        )?;
        Ok(op)
    }

    /// Removes one cell `(row_id, column)` from a named CRDT table.
    pub fn table_remove_cell(
        &self,
        table: impl Into<String>,
        row_id: ItemId,
        column: impl Into<String>,
    ) -> Result<Operation> {
        let table = table.into();
        let column = column.into();
        let (op, _) = self.commit_local(
            format!("Clear {table}.{column}"),
            vec![CrdtEdit::TableRemoveCell {
                table,
                row_id,
                column,
            }],
            None,
        )?;
        Ok(op)
    }

    /// Reorders `row_id` to `target_index` inside a named CRDT table.
    pub fn table_move_row(
        &self,
        table: impl Into<String>,
        row_id: ItemId,
        target_index: usize,
    ) -> Result<Operation> {
        let table = table.into();
        let order_key = self
            .inner
            .borrow()
            .doc
            .table(&table)
            .map_or_else(OrderKey::initial, |t| {
                t.rows.key_for_move_to(&row_id, target_index)
            });
        let (op, _) = self.commit_local(
            format!("Reorder row in {table}"),
            vec![CrdtEdit::TableMoveRow {
                table,
                row_id,
                order_key,
            }],
            None,
        )?;
        Ok(op)
    }

    /// Removes (soft-deletes) `row_id` from a named CRDT table.
    pub fn table_remove_row(&self, table: impl Into<String>, row_id: ItemId) -> Result<Operation> {
        let table = table.into();
        let (op, _) = self.commit_local(
            format!("Delete row in {table}"),
            vec![CrdtEdit::TableSetRowAlive {
                table,
                row_id,
                alive: false,
            }],
            None,
        )?;
        Ok(op)
    }

    /// Inserts a hierarchical node into a named [`crate::MoveTree`] under `parent` at `index`.
    pub fn tree_insert_node(
        &self,
        tree: impl Into<String>,
        parent: TreeParent,
        index: usize,
        fields: BTreeMap<String, CrdtValue>,
    ) -> Result<NodeId> {
        let tree = tree.into();
        let (node_id, order_key) = {
            let mut inner = self.inner.borrow_mut();
            let order_key = inner.doc.tree_mut(&tree).key_for_insert_at(&parent, index);
            let next_id = inner.doc.next_op_id()?;
            (NodeId::from_op(&next_id, 0), order_key)
        };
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
        self.commit_local(format!("Insert node in {tree}"), edits, None)?;
        Ok(node_id)
    }

    /// Reparents or reorders `node_id` inside a named [`crate::MoveTree`].
    pub fn tree_move_node(
        &self,
        tree: impl Into<String>,
        node_id: NodeId,
        new_parent: TreeParent,
        index: usize,
    ) -> Result<Operation> {
        let tree = tree.into();
        let order_key = self.inner.borrow_mut().doc.tree_mut(&tree).key_for_move_to(
            &node_id,
            &new_parent,
            index,
        );
        let (op, _) = self.commit_local(
            format!("Move node in {tree}"),
            vec![CrdtEdit::TreeMoveNode {
                tree,
                node_id,
                parent: new_parent,
                order_key,
            }],
            None,
        )?;
        Ok(op)
    }

    /// Soft-deletes `node_id` in a named [`crate::MoveTree`] by moving it to `TreeParent::Trash`.
    pub fn tree_remove_node(&self, tree: impl Into<String>, node_id: NodeId) -> Result<Operation> {
        let tree = tree.into();
        let (op, _) = self.commit_local(
            format!("Delete node in {tree}"),
            vec![CrdtEdit::TreeMoveNode {
                tree,
                node_id,
                parent: TreeParent::Trash,
                order_key: OrderKey::initial(),
            }],
            None,
        )?;
        Ok(op)
    }

    /// Sets one cell/field on `node_id` inside a named [`crate::MoveTree`].
    pub fn tree_set_field(
        &self,
        tree: impl Into<String>,
        node_id: NodeId,
        field: impl Into<String>,
        value: impl Into<CrdtValue>,
    ) -> Result<Operation> {
        let tree = tree.into();
        let field = field.into();
        let coalesce = format!("tree:{tree}:{node_id}:{field}");
        let (op, _) = self.commit_local(
            format!("Edit {tree}.{field}"),
            vec![CrdtEdit::TreeSetField {
                tree,
                node_id,
                field,
                value: value.into(),
            }],
            Some(coalesce),
        )?;
        Ok(op)
    }

    /// Removes one cell/field from `node_id` inside a named [`crate::MoveTree`].
    pub fn tree_remove_field(
        &self,
        tree: impl Into<String>,
        node_id: NodeId,
        field: impl Into<String>,
    ) -> Result<Operation> {
        let tree = tree.into();
        let field = field.into();
        let (op, _) = self.commit_local(
            format!("Clear {tree}.{field}"),
            vec![CrdtEdit::TreeRemoveField {
                tree,
                node_id,
                field,
            }],
            None,
        )?;
        Ok(op)
    }

    // ---- Conflict-free Undo / Redo ----

    /// Undoes the latest local transaction conflict-freely, broadcasting the compensating op.
    pub fn undo(&self) -> Result<UndoOutcome> {
        let (outcome, sync_packet) = {
            let mut inner = self.inner.borrow_mut();
            let SessionInner {
                doc,
                undo,
                transport,
                ..
            } = &mut *inner;
            let outcome = undo.undo(doc)?;
            let sync_packet = match (&outcome.operation, transport) {
                (Some(op), Some(t)) => {
                    Some((t.clone(), WirePacket::Sync(doc.envelope(vec![op.clone()]))))
                }
                _ => None,
            };
            (outcome, sync_packet)
        };
        if let Some((transport, packet)) = sync_packet {
            let _ = transport.send(packet);
        }
        if outcome.operation.is_some() {
            self.emit_changes(&outcome.changes);
        }
        self.emit_undo_state();
        Ok(outcome)
    }

    /// Redoes the latest undone local transaction conflict-freely, broadcasting the compensating op.
    pub fn redo(&self) -> Result<UndoOutcome> {
        let (outcome, sync_packet) = {
            let mut inner = self.inner.borrow_mut();
            let SessionInner {
                doc,
                undo,
                transport,
                ..
            } = &mut *inner;
            let outcome = undo.redo(doc)?;
            let sync_packet = match (&outcome.operation, transport) {
                (Some(op), Some(t)) => {
                    Some((t.clone(), WirePacket::Sync(doc.envelope(vec![op.clone()]))))
                }
                _ => None,
            };
            (outcome, sync_packet)
        };
        if let Some((transport, packet)) = sync_packet {
            let _ = transport.send(packet);
        }
        if outcome.operation.is_some() {
            self.emit_changes(&outcome.changes);
        }
        self.emit_undo_state();
        Ok(outcome)
    }

    // ---- Presence & Cursors ----

    /// Sets the local peer's cursor (canvas coordinates, grid cell, or relative text selection)
    /// and broadcasts the awareness packet over any attached transport.
    pub fn set_cursor(&self, cursor: Option<PeerCursor>) -> Result<AwarenessMessage> {
        let msg = self.inner.borrow_mut().presence.set_local_cursor(cursor)?;
        self.try_send_via_transport(WirePacket::Awareness(msg.clone()));
        Ok(msg)
    }

    /// Sets the local peer's selection and broadcasts it over any attached transport.
    pub fn set_selection(&self, selection: PeerSelection) -> Result<AwarenessMessage> {
        let msg = self
            .inner
            .borrow_mut()
            .presence
            .set_local_selection(selection)?;
        self.try_send_via_transport(WirePacket::Awareness(msg.clone()));
        Ok(msg)
    }

    /// Sets the local peer's status and broadcasts it.
    pub fn set_status(&self, status: PeerStatus) -> Result<AwarenessMessage> {
        let msg = self.inner.borrow_mut().presence.set_local_status(status)?;
        self.try_send_via_transport(WirePacket::Awareness(msg.clone()));
        Ok(msg)
    }

    /// Sets custom presence metadata and broadcasts it.
    pub fn set_presence_custom(
        &self,
        key: impl Into<String>,
        value: impl Into<CrdtValue>,
    ) -> Result<AwarenessMessage> {
        let msg = self
            .inner
            .borrow_mut()
            .presence
            .set_local_custom(key, value.into())?;
        self.try_send_via_transport(WirePacket::Awareness(msg.clone()));
        Ok(msg)
    }

    /// Broadcasts a presence heartbeat immediately.
    pub fn broadcast_presence(&self) {
        let packet = {
            let inner = self.inner.borrow();
            inner.transport.as_ref().map(|t| {
                (
                    t.clone(),
                    WirePacket::Awareness(inner.presence.local_update_message()),
                )
            })
        };
        if let Some((transport, packet)) = packet {
            let _ = transport.send(packet);
        }
    }

    /// Returns currently active remote peers within the store's TTL.
    pub fn active_peers(&self) -> Vec<PeerPresence> {
        let inner = self.inner.borrow();
        inner.presence.active_peers_default(inner.now_ms())
    }

    /// Returns active remote peers whose presence targets `grid_id`.
    pub fn grid_peers(&self, grid_id: &str) -> Vec<PeerPresence> {
        let inner = self.inner.borrow();
        inner.presence.grid_peers(grid_id, inner.now_ms())
    }

    /// Returns active remote peers whose text caret/selection targets `target_id`.
    pub fn text_peers(&self, target_id: &str) -> Vec<PeerPresence> {
        let inner = self.inner.borrow();
        inner.presence.text_peers(target_id, inner.now_ms())
    }

    /// Configures remote peer presence expiry TTL in milliseconds.
    pub fn set_presence_ttl_ms(&self, ttl_ms: u64) {
        self.inner.borrow_mut().presence.set_ttl_ms(ttl_ms);
    }

    /// Configures the per-message JSON byte budget used when paging `SyncRequest` catch-up replies.
    pub fn set_sync_page_budget(&self, max_bytes: usize) {
        self.inner.borrow_mut().sync_page_budget =
            max_bytes.clamp(256, MAX_MESSAGE_BYTES.saturating_sub(256));
    }

    /// Prunes expired peers and notifies presence listeners if any expired.
    pub fn prune_expired_peers(&self) -> usize {
        let pruned = {
            let mut inner = self.inner.borrow_mut();
            let now = inner.now_ms();
            let ttl = inner.presence.ttl_ms();
            inner.presence.prune_expired(now, ttl)
        };
        if pruned > 0 {
            self.emit_presence();
        }
        pruned
    }

    // ---- Sync / Merge / Snapshot ----

    /// Merges a remote [`SyncEnvelope`] directly and notifies affected listeners.
    pub fn merge(&self, envelope: SyncEnvelope) -> Result<ChangeSet> {
        let changes = self.inner.borrow_mut().doc.merge(envelope)?;
        if !changes.is_empty() || changes.applied_ops > 0 {
            self.emit_changes(&changes);
        }
        Ok(changes)
    }

    /// Merges a full [`DocumentSnapshot`] directly and notifies affected listeners.
    pub fn merge_snapshot(&self, snapshot: DocumentSnapshot) -> Result<ChangeSet> {
        let changes = self.inner.borrow_mut().doc.merge_snapshot(snapshot)?;
        if !changes.is_empty() || changes.applied_ops > 0 {
            self.emit_changes(&changes);
        }
        Ok(changes)
    }

    /// Applies a remote [`AwarenessMessage`] directly and notifies presence listeners if changed.
    pub fn apply_awareness(&self, message: AwarenessMessage) -> Result<bool> {
        let changed = {
            let mut inner = self.inner.borrow_mut();
            let now = inner.now_ms();
            inner.presence.apply_message(message, now)?
        };
        if changed {
            self.emit_presence();
        }
        Ok(changed)
    }

    /// Sends a `SyncRequest` packet over the attached transport to catch up after joining or reconnecting.
    pub fn request_sync(&self) -> Result<()> {
        let request = {
            let inner = self.inner.borrow();
            inner.transport.as_ref().map(|t| {
                (
                    t.clone(),
                    WirePacket::SyncRequest {
                        from: inner.doc.actor().clone(),
                        document_id: inner.doc.document_id().to_owned(),
                        version: inner.doc.version(),
                    },
                )
            })
        };
        if let Some((transport, packet)) = request {
            transport.send(packet)?;
        }
        Ok(())
    }

    /// Produces a delta [`SyncEnvelope`] containing operations newer than `remote_version`.
    pub fn changes_since(&self, remote_version: &VersionVector) -> SyncEnvelope {
        self.inner.borrow().doc.changes_since(remote_version)
    }

    /// Captures a complete durable [`DocumentSnapshot`].
    pub fn snapshot(&self) -> DocumentSnapshot {
        self.inner.borrow().doc.snapshot()
    }

    /// Drains all inbound packets from the attached transport, merges CRDT deltas, answers
    /// `SyncRequest`s using wire-budgeted pages, updates remote presence, prunes expired peers,
    /// and dispatches batched listener notifications.
    ///
    /// Packets targeting a different `document_id` on a shared channel are safely ignored.
    /// If a packet fails validation, earlier/other valid packets in the same batch still flush
    /// their UI notifications before returning the first encountered error.
    pub fn poll(&self) -> Result<ChangeSet> {
        let packets = self.transport().map(|t| t.poll()).unwrap_or_default();
        let doc_id = self.document_id();

        let mut aggregate = ChangeSet::default();
        let mut presence_changed = false;
        let mut first_err: Option<CrdtError> = None;

        for packet in packets {
            match packet {
                WirePacket::Sync(env) => {
                    if env.document_id != doc_id {
                        continue;
                    }
                    match self.inner.borrow_mut().doc.merge(env) {
                        Ok(delta) => aggregate.merge_from(delta),
                        Err(err) => {
                            if first_err.is_none() {
                                first_err = Some(err);
                            }
                        }
                    }
                }
                WirePacket::Awareness(msg) => {
                    if msg.document_id != doc_id {
                        continue;
                    }
                    let res = {
                        let mut inner = self.inner.borrow_mut();
                        let now = inner.now_ms();
                        inner.presence.apply_message(msg, now)
                    };
                    match res {
                        Ok(true) => presence_changed = true,
                        Ok(false) => {}
                        Err(err) => {
                            if first_err.is_none() {
                                first_err = Some(err);
                            }
                        }
                    }
                }
                WirePacket::SyncRequest {
                    document_id,
                    version,
                    ..
                } => {
                    if document_id != doc_id {
                        continue;
                    }
                    let outbound: Option<(Rc<dyn SyncTransport>, Vec<WirePacket>)> = {
                        let inner = self.inner.borrow();
                        inner.transport.as_ref().map(|t| {
                            let mut packets_out = Vec::new();
                            let budget = inner.sync_page_budget;
                            let mut cursor = version;
                            loop {
                                match inner.doc.changes_since_bounded(&cursor, None, budget) {
                                    Ok(page) if !page.operations.is_empty() => {
                                        let prev = cursor.clone();
                                        for op in &page.operations {
                                            cursor.advance(op.id.actor.clone(), op.id.sequence);
                                        }
                                        packets_out.push(WirePacket::Sync(page));
                                        if cursor == prev {
                                            break;
                                        }
                                    }
                                    _ => break,
                                }
                            }
                            packets_out
                                .push(WirePacket::Awareness(inner.presence.local_update_message()));
                            (t.clone(), packets_out)
                        })
                    };
                    if let Some((transport, packets_out)) = outbound {
                        for out in packets_out {
                            let _ = transport.send(out);
                        }
                    }
                }
            }
        }

        {
            let mut inner = self.inner.borrow_mut();
            let now = inner.now_ms();
            let ttl = inner.presence.ttl_ms();
            if inner.presence.prune_expired(now, ttl) > 0 {
                presence_changed = true;
            }
        }

        if !aggregate.is_empty() || aggregate.applied_ops > 0 {
            self.emit_changes(&aggregate);
        }
        if presence_changed {
            self.emit_presence();
        }

        if let Some(err) = first_err {
            Err(err)
        } else {
            Ok(aggregate)
        }
    }
}
