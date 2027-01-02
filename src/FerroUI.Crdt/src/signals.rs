//! Fine-grained `ferroui-view` reactive signal wiring for `ferroui-crdt`.
//!
//! Bridges [`MultiplayerSession`] directly into FerroUI's `Signal<T>`, `Memo<T>`, `TwoWay<T>`,
//! `batch`, `effect`, `Owner`, and `IntoProp`:
//! - Remote merges and local undo/redo coalesce all affected signal writes inside one
//!   glitch-free `ferroui_view::batch`.
//! - Only the exact registers, map keys, lists, texts, or counters touched by a [`ChangeSet`]
//!   notify their subscribers.
//! - `CrdtSignal::two_way()` and `CrdtTextSignal::two_way()` bind directly to any FerroUI
//!   input control (`TextBox`, `CheckBox`, `Slider`, etc.) with re-entrancy protection and
//!   minimal-diff character splicing for collaborative text.
//! - Subscriptions automatically detach via `ferroui_view::on_cleanup` when an `Owner` disposes.

use crate::doc::{ChangeSet, DocumentSnapshot, SyncEnvelope};
use crate::error::Result;
use crate::presence::{PeerCursor, PeerPresence, PeerSelection, PeerStatus};
use crate::session::{ListenerToken, MultiplayerSession};
use crate::transport::SyncTransport;
use crate::types::{AnchorBias, ItemId, TextAnchor};
use crate::undo::UndoOutcome;
use crate::value::{FromCrdtValue, IntoCrdtValue};
use ferroui_base::StyledValue;
use ferroui_view::builder::markers::FromSignal;
use ferroui_view::builder::{IntoProp, IntoValue};
use ferroui_view::element::PropValue;
use ferroui_view::{batch, effect, memo, on_cleanup, signal, Memo, Signal, TwoWay};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::marker::PhantomData;
use std::rc::{Rc, Weak};

type WatcherId = u64;
type KeyWatcher = Rc<dyn Fn()>;

struct Watchers {
    next_id: WatcherId,
    registers: BTreeMap<String, Vec<(WatcherId, KeyWatcher)>>,
    maps: BTreeMap<String, Vec<(WatcherId, KeyWatcher)>>,
    map_keys: BTreeMap<(String, String), Vec<(WatcherId, KeyWatcher)>>,
    lists: BTreeMap<String, Vec<(WatcherId, KeyWatcher)>>,
    texts: BTreeMap<String, Vec<(WatcherId, KeyWatcher)>>,
    counters: BTreeMap<String, Vec<(WatcherId, KeyWatcher)>>,
}

impl Default for Watchers {
    fn default() -> Self {
        Self {
            next_id: 1,
            registers: BTreeMap::new(),
            maps: BTreeMap::new(),
            map_keys: BTreeMap::new(),
            lists: BTreeMap::new(),
            texts: BTreeMap::new(),
            counters: BTreeMap::new(),
        }
    }
}

struct ReactiveSessionInner {
    session: MultiplayerSession,
    watchers: RefCell<Watchers>,
    revision: Signal<u64>,
    can_undo: Signal<bool>,
    can_redo: Signal<bool>,
    undo_label: Signal<Option<String>>,
    redo_label: Signal<Option<String>>,
    peers: Signal<Vec<PeerPresence>>,
    change_token: Cell<Option<ListenerToken>>,
    presence_token: Cell<Option<ListenerToken>>,
    undo_token: Cell<Option<ListenerToken>>,
}

impl ReactiveSessionInner {
    fn detach_listeners(&self) {
        if let Some(t) = self.change_token.take() {
            self.session.unsubscribe_changes(t);
        }
        if let Some(t) = self.presence_token.take() {
            self.session.unsubscribe_presence(t);
        }
        if let Some(t) = self.undo_token.take() {
            self.session.unsubscribe_undo(t);
        }
    }
}

impl Drop for ReactiveSessionInner {
    fn drop(&mut self) {
        self.detach_listeners();
    }
}

/// Reactive `ferroui-view` facade over [`MultiplayerSession`].
///
/// Cheaply `Clone`-able. Its reactive signals belong to the `ferroui_view::Owner` active when
/// constructed and automatically unsubscribe from the underlying session on owner disposal.
#[derive(Clone)]
pub struct ReactiveCrdtSession {
    inner: Rc<ReactiveSessionInner>,
}

impl ReactiveCrdtSession {
    /// Creates a reactive wrapper around an existing [`MultiplayerSession`].
    pub fn from_session(session: MultiplayerSession) -> Self {
        let revision = signal(session.revision());
        let can_undo = signal(session.can_undo());
        let can_redo = signal(session.can_redo());
        let undo_label = signal(session.peek_undo_label());
        let redo_label = signal(session.peek_redo_label());
        let peers = signal(session.active_peers());

        let inner = Rc::new(ReactiveSessionInner {
            session: session.clone(),
            watchers: RefCell::new(Watchers::default()),
            revision,
            can_undo,
            can_redo,
            undo_label,
            redo_label,
            peers,
            change_token: Cell::new(None),
            presence_token: Cell::new(None),
            undo_token: Cell::new(None),
        });

        let weak_change: Weak<ReactiveSessionInner> = Rc::downgrade(&inner);
        let change_token = session.subscribe_changes(move |changes: &ChangeSet| {
            let Some(this) = weak_change.upgrade() else {
                return;
            };
            if !this.revision.is_alive() {
                this.detach_listeners();
                return;
            }
            let callbacks = collect_callbacks(&this.watchers.borrow(), changes);
            let rev = this.session.revision();
            batch(move || {
                this.revision.set_if_changed(rev);
                for cb in callbacks {
                    cb();
                }
            });
        });
        inner.change_token.set(Some(change_token));

        let weak_presence: Weak<ReactiveSessionInner> = Rc::downgrade(&inner);
        let presence_token = session.subscribe_presence(move |active: &[PeerPresence]| {
            let Some(this) = weak_presence.upgrade() else {
                return;
            };
            if !this.peers.is_alive() {
                this.detach_listeners();
                return;
            }
            let list = active.to_vec();
            this.peers.set_if_changed(list);
        });
        inner.presence_token.set(Some(presence_token));

        let weak_undo: Weak<ReactiveSessionInner> = Rc::downgrade(&inner);
        let undo_token = session.subscribe_undo(move |u, r| {
            let Some(this) = weak_undo.upgrade() else {
                return;
            };
            if !this.can_undo.is_alive() {
                this.detach_listeners();
                return;
            }
            let next_undo_label = this.session.peek_undo_label();
            let next_redo_label = this.session.peek_redo_label();
            batch(move || {
                this.can_undo.set_if_changed(u);
                this.can_redo.set_if_changed(r);
                this.undo_label.set_if_changed(next_undo_label);
                this.redo_label.set_if_changed(next_redo_label);
            });
        });
        inner.undo_token.set(Some(undo_token));

        let weak_cleanup = Rc::downgrade(&inner);
        on_cleanup(move || {
            if let Some(this) = weak_cleanup.upgrade() {
                this.detach_listeners();
            }
        });

        Self { inner }
    }

    /// Creates a brand new [`MultiplayerSession`] and wraps it reactively in one call.
    pub fn open(
        actor: impl Into<String>,
        document_id: impl Into<String>,
        display_name: impl Into<String>,
    ) -> Result<Self> {
        Ok(Self::from_session(MultiplayerSession::new(
            actor,
            document_id,
            display_name,
        )?))
    }

    /// Opens a reactive session initialized from a [`DocumentSnapshot`].
    pub fn from_snapshot(
        actor: impl Into<String>,
        display_name: impl Into<String>,
        snapshot: DocumentSnapshot,
    ) -> Result<Self> {
        Ok(Self::from_session(MultiplayerSession::from_snapshot(
            actor,
            display_name,
            snapshot,
        )?))
    }

    /// Returns the underlying [`MultiplayerSession`].
    pub fn session(&self) -> &MultiplayerSession {
        &self.inner.session
    }

    /// Attaches a [`SyncTransport`] to the underlying session.
    pub fn attach_transport(&self, transport: impl SyncTransport + 'static) {
        self.inner.session.attach_transport(transport);
    }

    /// Polls inbound transport packets, merges CRDT deltas, and updates reactive signals in one batch.
    pub fn poll(&self) -> Result<ChangeSet> {
        self.inner.session.poll()
    }

    /// Requests missing operations from peers over the attached transport.
    pub fn request_sync(&self) -> Result<()> {
        self.inner.session.request_sync()
    }

    /// Merges a remote [`SyncEnvelope`] directly, batching all resulting UI signal updates.
    pub fn merge(&self, envelope: SyncEnvelope) -> Result<ChangeSet> {
        self.inner.session.merge(envelope)
    }

    /// Merges a durable [`DocumentSnapshot`] directly, batching all resulting UI signal updates.
    pub fn merge_snapshot(&self, snapshot: DocumentSnapshot) -> Result<ChangeSet> {
        self.inner.session.merge_snapshot(snapshot)
    }

    /// Captures a complete durable [`DocumentSnapshot`].
    pub fn snapshot(&self) -> DocumentSnapshot {
        self.inner.session.snapshot()
    }

    /// Undoes the latest local transaction conflict-freely.
    pub fn undo(&self) -> Result<UndoOutcome> {
        self.inner.session.undo()
    }

    /// Redoes the latest undone local transaction conflict-freely.
    pub fn redo(&self) -> Result<UndoOutcome> {
        self.inner.session.redo()
    }

    /// Updates local peer cursor presence.
    pub fn set_cursor(&self, cursor: Option<PeerCursor>) -> Result<()> {
        self.inner.session.set_cursor(cursor)?;
        Ok(())
    }

    /// Updates local peer selection presence.
    pub fn set_selection(&self, selection: PeerSelection) -> Result<()> {
        self.inner.session.set_selection(selection)?;
        Ok(())
    }

    /// Updates local peer status.
    pub fn set_status(&self, status: PeerStatus) -> Result<()> {
        self.inner.session.set_status(status)?;
        Ok(())
    }

    /// Monotonic revision signal incrementing on every local or remote CRDT change.
    pub fn revision_signal(&self) -> Signal<u64> {
        self.inner.revision
    }

    /// Fine-grained signal reporting whether local conflict-free undo is currently available.
    pub fn can_undo_signal(&self) -> Signal<bool> {
        self.inner.can_undo
    }

    /// Fine-grained signal reporting whether local conflict-free redo is currently available.
    pub fn can_redo_signal(&self) -> Signal<bool> {
        self.inner.can_redo
    }

    /// Fine-grained signal holding the label of the next local transaction to undo, if any.
    pub fn undo_label_signal(&self) -> Signal<Option<String>> {
        self.inner.undo_label
    }

    /// Fine-grained signal holding the label of the next local transaction to redo, if any.
    pub fn redo_label_signal(&self) -> Signal<Option<String>> {
        self.inner.redo_label
    }

    /// Fine-grained signal holding currently active remote peers (excluding the local peer).
    pub fn peers_signal(&self) -> Signal<Vec<PeerPresence>> {
        self.inner.peers
    }

    /// Memo computing the current count of active remote peers.
    pub fn peer_count(&self) -> Memo<usize> {
        let peers = self.inner.peers;
        memo(move |_| peers.with(Vec::len))
    }

    /// Returns a convenient undo/redo handle for toolbars and keyboard shortcuts.
    pub fn undo_handle(&self) -> CrdtUndoHandle {
        CrdtUndoHandle {
            session: self.inner.session.clone(),
            can_undo: self.inner.can_undo,
            can_redo: self.inner.can_redo,
            undo_label: self.inner.undo_label,
            redo_label: self.inner.redo_label,
        }
    }

    /// Creates a fine-grained reactive CRDT signal backed by the LWW register at `key`.
    pub fn signal<T>(&self, key: impl Into<String>, default: T) -> CrdtSignal<T>
    where
        T: IntoCrdtValue + FromCrdtValue + Clone + PartialEq + 'static,
    {
        let key = key.into();
        let initial = self
            .inner
            .session
            .get_register(&key)
            .and_then(|v| T::from_crdt_value(&v))
            .unwrap_or_else(|| default.clone());
        let inner_sig = signal(initial.clone());
        let syncing = Rc::new(Cell::new(false));
        let last_committed = Rc::new(RefCell::new(initial));
        let default_rc = Rc::new(default);

        let watcher_id = {
            let mut watchers = self.inner.watchers.borrow_mut();
            let id = watchers.next_id;
            watchers.next_id += 1;
            let session_ref = self.inner.session.clone();
            let key_clone = key.clone();
            let syncing_clone = syncing.clone();
            let last_clone = last_committed.clone();
            let default_clone = default_rc.clone();
            watchers.registers.entry(key.clone()).or_default().push((
                id,
                Rc::new(move || {
                    if !inner_sig.is_alive() {
                        return;
                    }
                    let next = session_ref
                        .get_register(&key_clone)
                        .and_then(|v| T::from_crdt_value(&v))
                        .unwrap_or_else(|| (*default_clone).clone());
                    syncing_clone.set(true);
                    *last_clone.borrow_mut() = next.clone();
                    inner_sig.set_if_changed(next);
                    syncing_clone.set(false);
                }),
            ));
            id
        };

        let weak_inner = Rc::downgrade(&self.inner);
        let cleanup_key = key.clone();
        on_cleanup(move || {
            if let Some(this) = weak_inner.upgrade() {
                let mut watchers = this.watchers.borrow_mut();
                if let Some(list) = watchers.registers.get_mut(&cleanup_key) {
                    list.retain(|(id, _)| *id != watcher_id);
                    if list.is_empty() {
                        watchers.registers.remove(&cleanup_key);
                    }
                }
            }
        });

        CrdtSignal {
            session: self.inner.session.clone(),
            key: Rc::new(key),
            inner: inner_sig,
            syncing_from_crdt: syncing,
            last_committed,
            two_way_wired: Rc::new(Cell::new(false)),
        }
    }

    /// Creates a fine-grained reactive collaborative text signal backed by an [`crate::RgaText`].
    ///
    /// If `initial` is non-empty and the CRDT text is currently empty, seeds the text once.
    pub fn text(&self, name: impl Into<String>, initial: impl Into<String>) -> CrdtTextSignal {
        let name = name.into();
        let initial_str = initial.into();
        let current = self.inner.session.get_text(&name);
        let seed = if current.is_empty() && !initial_str.is_empty() {
            let _ = self.inner.session.text_insert(&name, 0, &initial_str);
            self.inner.session.get_text(&name)
        } else {
            current
        };
        let inner_sig = signal(seed.clone());
        let syncing = Rc::new(Cell::new(false));
        let last_committed = Rc::new(RefCell::new(seed));

        let watcher_id = {
            let mut watchers = self.inner.watchers.borrow_mut();
            let id = watchers.next_id;
            watchers.next_id += 1;
            let session_ref = self.inner.session.clone();
            let name_clone = name.clone();
            let syncing_clone = syncing.clone();
            let last_clone = last_committed.clone();
            watchers.texts.entry(name.clone()).or_default().push((
                id,
                Rc::new(move || {
                    if !inner_sig.is_alive() {
                        return;
                    }
                    let next = session_ref.get_text(&name_clone);
                    syncing_clone.set(true);
                    *last_clone.borrow_mut() = next.clone();
                    inner_sig.set_if_changed(next);
                    syncing_clone.set(false);
                }),
            ));
            id
        };

        let weak_inner = Rc::downgrade(&self.inner);
        let cleanup_name = name.clone();
        on_cleanup(move || {
            if let Some(this) = weak_inner.upgrade() {
                let mut watchers = this.watchers.borrow_mut();
                if let Some(list) = watchers.texts.get_mut(&cleanup_name) {
                    list.retain(|(id, _)| *id != watcher_id);
                    if list.is_empty() {
                        watchers.texts.remove(&cleanup_name);
                    }
                }
            }
        });

        CrdtTextSignal {
            session: self.inner.session.clone(),
            name: Rc::new(name),
            inner: inner_sig,
            syncing_from_crdt: syncing,
            last_committed,
            two_way_wired: Rc::new(Cell::new(false)),
        }
    }

    /// Creates a fine-grained reactive PN-Counter signal backed by `name`.
    pub fn counter(&self, name: impl Into<String>) -> CrdtCounterSignal {
        let name = name.into();
        let initial = self.inner.session.get_counter(&name);
        let inner_sig = signal(initial);

        let watcher_id = {
            let mut watchers = self.inner.watchers.borrow_mut();
            let id = watchers.next_id;
            watchers.next_id += 1;
            let session_ref = self.inner.session.clone();
            let name_clone = name.clone();
            watchers.counters.entry(name.clone()).or_default().push((
                id,
                Rc::new(move || {
                    if !inner_sig.is_alive() {
                        return;
                    }
                    inner_sig.set_if_changed(session_ref.get_counter(&name_clone));
                }),
            ));
            id
        };

        let weak_inner = Rc::downgrade(&self.inner);
        let cleanup_name = name.clone();
        on_cleanup(move || {
            if let Some(this) = weak_inner.upgrade() {
                let mut watchers = this.watchers.borrow_mut();
                if let Some(list) = watchers.counters.get_mut(&cleanup_name) {
                    list.retain(|(id, _)| *id != watcher_id);
                    if list.is_empty() {
                        watchers.counters.remove(&cleanup_name);
                    }
                }
            }
        });

        CrdtCounterSignal {
            session: self.inner.session.clone(),
            name: Rc::new(name),
            inner: inner_sig,
        }
    }

    /// Creates a fine-grained reactive ordered list signal backed by `name`.
    pub fn list<T>(&self, name: impl Into<String>) -> CrdtListSignal<T>
    where
        T: IntoCrdtValue + FromCrdtValue + Clone + PartialEq + 'static,
    {
        let name = name.into();
        let read_list = |session: &MultiplayerSession, list_name: &str| -> Vec<(ItemId, T)> {
            session.with_doc(|doc| {
                doc.list(list_name)
                    .map(|l| {
                        l.to_vec()
                            .into_iter()
                            .filter_map(|(id, v)| T::from_crdt_value(&v).map(|typed| (id, typed)))
                            .collect()
                    })
                    .unwrap_or_default()
            })
        };
        let initial = read_list(&self.inner.session, &name);
        let inner_sig = signal(initial);

        let watcher_id = {
            let mut watchers = self.inner.watchers.borrow_mut();
            let id = watchers.next_id;
            watchers.next_id += 1;
            let session_ref = self.inner.session.clone();
            let name_clone = name.clone();
            watchers.lists.entry(name.clone()).or_default().push((
                id,
                Rc::new(move || {
                    if !inner_sig.is_alive() {
                        return;
                    }
                    let next = read_list(&session_ref, &name_clone);
                    inner_sig.set_if_changed(next);
                }),
            ));
            id
        };

        let weak_inner = Rc::downgrade(&self.inner);
        let cleanup_name = name.clone();
        on_cleanup(move || {
            if let Some(this) = weak_inner.upgrade() {
                let mut watchers = this.watchers.borrow_mut();
                if let Some(list) = watchers.lists.get_mut(&cleanup_name) {
                    list.retain(|(id, _)| *id != watcher_id);
                    if list.is_empty() {
                        watchers.lists.remove(&cleanup_name);
                    }
                }
            }
        });

        CrdtListSignal {
            session: self.inner.session.clone(),
            name: Rc::new(name),
            inner: inner_sig,
        }
    }

    /// Creates a fine-grained reactive LWW map signal backed by `name`.
    pub fn map<T>(&self, name: impl Into<String>) -> CrdtMapSignal<T>
    where
        T: IntoCrdtValue + FromCrdtValue + Clone + PartialEq + 'static,
    {
        let name = name.into();
        let read_map = |session: &MultiplayerSession, map_name: &str| -> BTreeMap<String, T> {
            session.with_doc(|doc| {
                doc.map(map_name)
                    .map(|m| {
                        m.iter_live()
                            .filter_map(|(k, v)| {
                                T::from_crdt_value(v).map(|typed| (k.to_owned(), typed))
                            })
                            .collect()
                    })
                    .unwrap_or_default()
            })
        };
        let initial = read_map(&self.inner.session, &name);
        let inner_sig = signal(initial);

        let watcher_id = {
            let mut watchers = self.inner.watchers.borrow_mut();
            let id = watchers.next_id;
            watchers.next_id += 1;
            let session_ref = self.inner.session.clone();
            let name_clone = name.clone();
            watchers.maps.entry(name.clone()).or_default().push((
                id,
                Rc::new(move || {
                    if !inner_sig.is_alive() {
                        return;
                    }
                    inner_sig.set_if_changed(read_map(&session_ref, &name_clone));
                }),
            ));
            id
        };

        let weak_inner = Rc::downgrade(&self.inner);
        let cleanup_name = name.clone();
        on_cleanup(move || {
            if let Some(this) = weak_inner.upgrade() {
                let mut watchers = this.watchers.borrow_mut();
                if let Some(list) = watchers.maps.get_mut(&cleanup_name) {
                    list.retain(|(id, _)| *id != watcher_id);
                    if list.is_empty() {
                        watchers.maps.remove(&cleanup_name);
                    }
                }
            }
        });

        CrdtMapSignal {
            reactive: self.clone(),
            name: Rc::new(name),
            inner: inner_sig,
        }
    }

    fn map_key_signal<T>(&self, map_name: &str, key: impl Into<String>, default: T) -> Signal<T>
    where
        T: FromCrdtValue + Clone + PartialEq + 'static,
    {
        let key = key.into();
        let initial = self.inner.session.with_doc(|doc| {
            doc.map(map_name)
                .and_then(|m| m.get(&key))
                .and_then(T::from_crdt_value)
                .unwrap_or_else(|| default.clone())
        });
        let sig = signal(initial);
        let default_rc = Rc::new(default);
        let watcher_id = {
            let mut watchers = self.inner.watchers.borrow_mut();
            let id = watchers.next_id;
            watchers.next_id += 1;
            let session_ref = self.inner.session.clone();
            let m_clone = map_name.to_owned();
            let k_clone = key.clone();
            let def_clone = default_rc.clone();
            watchers
                .map_keys
                .entry((map_name.to_owned(), key.clone()))
                .or_default()
                .push((
                    id,
                    Rc::new(move || {
                        if !sig.is_alive() {
                            return;
                        }
                        let next = session_ref.with_doc(|doc| {
                            doc.map(&m_clone)
                                .and_then(|m| m.get(&k_clone))
                                .and_then(T::from_crdt_value)
                                .unwrap_or_else(|| (*def_clone).clone())
                        });
                        sig.set_if_changed(next);
                    }),
                ));
            id
        };
        let weak_inner = Rc::downgrade(&self.inner);
        let cleanup_pair = (map_name.to_owned(), key);
        on_cleanup(move || {
            if let Some(this) = weak_inner.upgrade() {
                let mut watchers = this.watchers.borrow_mut();
                if let Some(list) = watchers.map_keys.get_mut(&cleanup_pair) {
                    list.retain(|(id, _)| *id != watcher_id);
                    if list.is_empty() {
                        watchers.map_keys.remove(&cleanup_pair);
                    }
                }
            }
        });
        sig
    }
}

fn collect_callbacks(watchers: &Watchers, changes: &ChangeSet) -> Vec<KeyWatcher> {
    let mut out = Vec::new();
    for key in &changes.registers {
        if let Some(list) = watchers.registers.get(key) {
            out.extend(list.iter().map(|(_, cb)| cb.clone()));
        }
    }
    for (map, keys) in &changes.maps {
        if let Some(list) = watchers.maps.get(map) {
            out.extend(list.iter().map(|(_, cb)| cb.clone()));
        }
        for key in keys {
            if let Some(list) = watchers.map_keys.get(&(map.clone(), key.clone())) {
                out.extend(list.iter().map(|(_, cb)| cb.clone()));
            }
        }
    }
    for name in &changes.lists {
        if let Some(list) = watchers.lists.get(name) {
            out.extend(list.iter().map(|(_, cb)| cb.clone()));
        }
    }
    for name in &changes.texts {
        if let Some(list) = watchers.texts.get(name) {
            out.extend(list.iter().map(|(_, cb)| cb.clone()));
        }
    }
    for name in &changes.counters {
        if let Some(list) = watchers.counters.get(name) {
            out.extend(list.iter().map(|(_, cb)| cb.clone()));
        }
    }
    out
}

/// Fine-grained CRDT-backed signal for any typed value `T`.
///
/// Reads track reactive dependencies identically to `ferroui_view::Signal<T>`.
/// Writes commit causal CRDT operations, push onto the local conflict-free undo stack,
/// and broadcast over the attached transport.
#[derive(Clone)]
pub struct CrdtSignal<T: 'static> {
    session: MultiplayerSession,
    key: Rc<String>,
    inner: Signal<T>,
    syncing_from_crdt: Rc<Cell<bool>>,
    last_committed: Rc<RefCell<T>>,
    two_way_wired: Rc<Cell<bool>>,
}

impl<T> CrdtSignal<T>
where
    T: IntoCrdtValue + FromCrdtValue + Clone + PartialEq + 'static,
{
    /// Returns the CRDT register key backing this signal.
    pub fn key(&self) -> &str {
        &self.key
    }

    /// Reads the current value and tracks this signal in the active `ferroui-view` effect/memo.
    pub fn get(&self) -> T {
        self.inner.get()
    }

    /// Reads the current value without recording a reactive dependency.
    pub fn get_untracked(&self) -> T {
        self.inner.get_untracked()
    }

    /// Borrows the current value while tracking a reactive dependency.
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        self.inner.with(f)
    }

    /// Borrows the current value without tracking a reactive dependency.
    pub fn with_untracked<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        self.inner.with_untracked(f)
    }

    /// Commits a new value as a causal LWW CRDT operation, returning an error without mutating
    /// the signal if validation fails (for example `f64::NAN`).
    pub fn try_set(&self, value: T) -> Result<()> {
        if *self.last_committed.borrow() == value && self.inner.get_untracked() == value {
            return Ok(());
        }
        self.session
            .set_register(self.key.as_str(), value.clone().into_crdt_value())?;
        self.syncing_from_crdt.set(true);
        *self.last_committed.borrow_mut() = value.clone();
        self.inner.set_if_changed(value);
        self.syncing_from_crdt.set(false);
        Ok(())
    }

    /// Commits a new value as a causal LWW CRDT operation (and updates local subscribers).
    ///
    /// If validation rejects the value (e.g. non-finite float), the signal stays at its previous
    /// committed value. Use [`try_set`](Self::try_set) to inspect validation errors.
    pub fn set(&self, value: T) {
        let _ = self.try_set(value);
    }

    /// Mutates the value in place and commits the updated value to the CRDT.
    pub fn update(&self, f: impl FnOnce(&mut T)) {
        let mut next = self.inner.get_untracked();
        f(&mut next);
        self.set(next);
    }

    /// Returns the underlying `ferroui_view::Signal<T>` for one-way reactive binding.
    pub fn signal(&self) -> Signal<T> {
        self.inner
    }

    /// Returns a `ferroui_view::TwoWay<T>` binding so any FerroUI input control
    /// (`text_box().text(s.two_way())`, `check_box().is_checked(s.two_way())`,
    /// `slider().value(s.two_way())`) writes straight into the CRDT without echo loops.
    pub fn two_way(&self) -> TwoWay<T> {
        if !self.two_way_wired.replace(true) {
            let inner = self.inner;
            let syncing = self.syncing_from_crdt.clone();
            let last = self.last_committed.clone();
            let session = self.session.clone();
            let key = self.key.clone();
            effect(move || {
                let current = inner.get();
                if syncing.get() {
                    return;
                }
                let changed = *last.borrow() != current;
                if changed {
                    match session.set_register(key.as_str(), current.clone().into_crdt_value()) {
                        Ok(_) => {
                            *last.borrow_mut() = current;
                        }
                        Err(_) => {
                            // Keep the reactive signal consistent with the CRDT if validation fails.
                            let prev = last.borrow().clone();
                            syncing.set(true);
                            inner.set_if_changed(prev);
                            syncing.set(false);
                        }
                    }
                }
            });
        }
        self.inner.two_way()
    }
}

/// Marker type enabling direct `.prop(crdt_signal)` in `ferroui-view` builders and `rsx!`.
pub struct FromCrdtSignal<V>(PhantomData<V>);

impl<
        T: StyledValue,
        V: IntoValue<T> + IntoCrdtValue + FromCrdtValue + Clone + PartialEq + 'static,
    > IntoProp<T, FromCrdtSignal<V>> for CrdtSignal<V>
{
    fn into_prop(self) -> PropValue {
        <Signal<V> as IntoProp<T, FromSignal<V>>>::into_prop(self.signal())
    }
}

/// Active remote peer caret / selection inside a [`CrdtTextSignal`], resolved to live UTF-8
/// character offsets even after concurrent insertions or deletions elsewhere in the document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedTextPeerSelection {
    pub identity: crate::presence::PeerIdentity,
    /// Character index of the selection anchor.
    pub anchor_index: usize,
    /// Character index of the active caret/focus.
    pub focus_index: usize,
}

/// Fine-grained collaborative text signal backed by character-level [`crate::RgaText`].
///
/// Using [`two_way`](Self::two_way) on a `TextBox` computes minimal character-level RGA diffs so
/// two users typing in the same `TextBox` concurrently merge seamlessly without clobbering.
#[derive(Clone)]
pub struct CrdtTextSignal {
    session: MultiplayerSession,
    name: Rc<String>,
    inner: Signal<String>,
    syncing_from_crdt: Rc<Cell<bool>>,
    last_committed: Rc<RefCell<String>>,
    two_way_wired: Rc<Cell<bool>>,
}

impl CrdtTextSignal {
    /// Returns the CRDT text container name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Reads the current text while tracking a reactive dependency.
    pub fn get(&self) -> String {
        self.inner.get()
    }

    /// Reads the current text without tracking a dependency.
    pub fn get_untracked(&self) -> String {
        self.inner.get_untracked()
    }

    /// Inserts `content` at character index `char_index`.
    pub fn insert(&self, char_index: usize, content: &str) -> Result<()> {
        self.session
            .text_insert(self.name.as_str(), char_index, content)?;
        Ok(())
    }

    /// Deletes `len` characters starting at `char_index`.
    pub fn delete(&self, char_index: usize, len: usize) -> Result<()> {
        self.session
            .text_delete(self.name.as_str(), char_index, len)?;
        Ok(())
    }

    /// Applies a minimal character-level CRDT splice transforming the current text to `new_text`.
    pub fn set_diff(&self, new_text: &str) -> Result<()> {
        self.session.text_apply_diff(self.name.as_str(), new_text)?;
        Ok(())
    }

    /// Creates a relative [`TextAnchor`] for multiplayer text cursor/selection presence.
    pub fn anchor_at(&self, char_index: usize, bias: AnchorBias) -> TextAnchor {
        let name = self.name.clone();
        self.session
            .with_doc_mut(|doc| doc.text_mut(&name).anchor_at(char_index, bias))
    }

    /// Resolves a remote peer's [`TextAnchor`] to its current live character offset.
    pub fn resolve_anchor(&self, anchor: &TextAnchor) -> usize {
        let name = self.name.clone();
        self.session
            .with_doc_mut(|doc| doc.text_mut(&name).resolve_anchor(anchor))
    }

    /// Broadcasts the local peer's caret / text selection range using relative [`TextAnchor`]s
    /// so remote carets stay anchored through concurrent typing.
    pub fn set_local_selection(&self, anchor_char: usize, focus_char: usize) -> Result<()> {
        let anchor = self.anchor_at(anchor_char, AnchorBias::Left);
        let focus = self.anchor_at(focus_char, AnchorBias::Right);
        self.session.set_cursor(Some(PeerCursor::TextSelection {
            target_id: self.name.as_str().to_owned(),
            anchor,
            focus,
        }))?;
        Ok(())
    }

    /// Resolves all active remote peers targeting this collaborative text into live UTF-8
    /// character indices.
    pub fn peer_selections(&self) -> Vec<ResolvedTextPeerSelection> {
        let peers = self.session.text_peers(self.name.as_str());
        let name = self.name.clone();
        self.session.with_doc_mut(|doc| {
            let text = doc.text_mut(&name);
            peers
                .into_iter()
                .filter_map(|peer| match peer.cursor {
                    Some(PeerCursor::TextSelection {
                        target_id,
                        anchor,
                        focus,
                    }) if target_id == name.as_str() => Some(ResolvedTextPeerSelection {
                        identity: peer.identity,
                        anchor_index: text.resolve_anchor(&anchor),
                        focus_index: text.resolve_anchor(&focus),
                    }),
                    _ => None,
                })
                .collect()
        })
    }

    /// Returns the underlying `ferroui_view::Signal<String>`.
    pub fn signal(&self) -> Signal<String> {
        self.inner
    }

    /// Returns a two-way `Signal<String>` binding that converts `TextBox` snapshots into minimal
    /// character-level RGA CRDT splices automatically.
    pub fn two_way(&self) -> TwoWay<String> {
        if !self.two_way_wired.replace(true) {
            let inner = self.inner;
            let syncing = self.syncing_from_crdt.clone();
            let last = self.last_committed.clone();
            let session = self.session.clone();
            let name = self.name.clone();
            effect(move || {
                let current = inner.get();
                if syncing.get() {
                    return;
                }
                let changed = *last.borrow() != current;
                if changed {
                    *last.borrow_mut() = current.clone();
                    let _ = session.text_apply_diff(name.as_str(), &current);
                }
            });
        }
        self.inner.two_way()
    }
}

/// Marker type enabling direct `.text(crdt_text)` in `ferroui-view` builders and `rsx!`.
pub struct FromCrdtText;

impl<T: StyledValue> IntoProp<T, FromCrdtText> for CrdtTextSignal
where
    String: IntoValue<T>,
{
    fn into_prop(self) -> PropValue {
        <Signal<String> as IntoProp<T, FromSignal<String>>>::into_prop(self.signal())
    }
}

/// Fine-grained reactive PN-Counter signal.
#[derive(Clone)]
pub struct CrdtCounterSignal {
    session: MultiplayerSession,
    name: Rc<String>,
    inner: Signal<i64>,
}

impl CrdtCounterSignal {
    /// Reads the current signed counter value (tracked).
    pub fn get(&self) -> i64 {
        self.inner.get()
    }

    /// Reads the current signed counter value (untracked).
    pub fn get_untracked(&self) -> i64 {
        self.inner.get_untracked()
    }

    /// Adds `+delta` conflict-freely.
    pub fn increment(&self, delta: i64) -> Result<()> {
        self.session.counter_add(self.name.as_str(), delta)?;
        Ok(())
    }

    /// Subtracts `delta` conflict-freely.
    pub fn decrement(&self, delta: i64) -> Result<()> {
        self.session
            .counter_add(self.name.as_str(), delta.saturating_neg())?;
        Ok(())
    }

    /// Returns the underlying `ferroui_view::Signal<i64>`.
    pub fn signal(&self) -> Signal<i64> {
        self.inner
    }
}

/// Marker type enabling direct `.prop(crdt_counter)` in `ferroui-view` builders.
pub struct FromCrdtCounter;

impl<T: StyledValue> IntoProp<T, FromCrdtCounter> for CrdtCounterSignal
where
    i64: IntoValue<T>,
{
    fn into_prop(self) -> PropValue {
        <Signal<i64> as IntoProp<T, FromSignal<i64>>>::into_prop(self.signal())
    }
}

/// Fine-grained reactive ordered list signal backed by [`crate::OrderedList`].
#[derive(Clone)]
pub struct CrdtListSignal<T: 'static> {
    session: MultiplayerSession,
    name: Rc<String>,
    inner: Signal<Vec<(ItemId, T)>>,
}

impl<T> CrdtListSignal<T>
where
    T: IntoCrdtValue + FromCrdtValue + Clone + PartialEq + 'static,
{
    /// Reads all live `(ItemId, T)` items in canonical order (tracked).
    pub fn get(&self) -> Vec<(ItemId, T)> {
        self.inner.get()
    }

    /// Reads only the live values in canonical order (tracked).
    pub fn values(&self) -> Vec<T> {
        self.inner
            .with(|items| items.iter().map(|(_, v)| v.clone()).collect())
    }

    /// Returns the current number of live items (tracked).
    pub fn len(&self) -> usize {
        self.inner.with(Vec::len)
    }

    /// Returns `true` if the list currently has zero live items (tracked).
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Appends `value` to the end of the list, returning its stable [`ItemId`].
    pub fn push(&self, value: T) -> Result<ItemId> {
        let len = self.inner.with_untracked(Vec::len);
        self.insert(len, value)
    }

    /// Inserts `value` at `index`, returning its stable [`ItemId`].
    pub fn insert(&self, index: usize, value: T) -> Result<ItemId> {
        self.session
            .list_insert(self.name.as_str(), index, value.into_crdt_value())
    }

    /// Updates an existing item's value by stable [`ItemId`].
    pub fn set_item(&self, id: ItemId, value: T) -> Result<()> {
        self.session
            .list_set_value(self.name.as_str(), id, value.into_crdt_value())?;
        Ok(())
    }

    /// Moves an item to `target_index` conflict-freely.
    pub fn move_item(&self, id: ItemId, target_index: usize) -> Result<()> {
        self.session
            .list_move(self.name.as_str(), id, target_index)?;
        Ok(())
    }

    /// Soft-deletes an item by stable [`ItemId`].
    pub fn remove(&self, id: ItemId) -> Result<()> {
        self.session.list_remove(self.name.as_str(), id)?;
        Ok(())
    }

    /// Returns the underlying `ferroui_view::Signal<Vec<(ItemId, T)>>` (ready for `for_each`).
    pub fn signal(&self) -> Signal<Vec<(ItemId, T)>> {
        self.inner
    }
}

/// Fine-grained reactive LWW map signal backed by [`crate::LwwMap`].
#[derive(Clone)]
pub struct CrdtMapSignal<T: 'static> {
    reactive: ReactiveCrdtSession,
    name: Rc<String>,
    inner: Signal<BTreeMap<String, T>>,
}

impl<T> CrdtMapSignal<T>
where
    T: IntoCrdtValue + FromCrdtValue + Clone + PartialEq + 'static,
{
    /// Reads the entire live map (tracked).
    pub fn get_all(&self) -> BTreeMap<String, T> {
        self.inner.get()
    }

    /// Reads one key from the map (tracks the map signal).
    pub fn get(&self, key: &str) -> Option<T> {
        self.inner.with(|m| m.get(key).cloned())
    }

    /// Creates a **per-key** fine-grained `Signal<T>` that only notifies when *this specific key* changes.
    pub fn key_signal(&self, key: impl Into<String>, default: T) -> Signal<T> {
        self.reactive
            .map_key_signal(self.name.as_str(), key, default)
    }

    /// Sets `key = value` as a causal CRDT write.
    pub fn set(&self, key: impl Into<String>, value: T) -> Result<()> {
        self.reactive
            .session()
            .map_set(self.name.as_str(), key, value.into_crdt_value())?;
        Ok(())
    }

    /// Removes (tombstones) `key`.
    pub fn remove(&self, key: impl Into<String>) -> Result<()> {
        self.reactive
            .session()
            .map_remove(self.name.as_str(), key)?;
        Ok(())
    }

    /// Returns the underlying `ferroui_view::Signal<BTreeMap<String, T>>`.
    pub fn signal(&self) -> Signal<BTreeMap<String, T>> {
        self.inner
    }
}

/// Ergonomic reactive handle for wiring toolbar Undo/Redo buttons and `Ctrl+Z` / `Ctrl+Y` shortcuts.
#[derive(Clone)]
pub struct CrdtUndoHandle {
    session: MultiplayerSession,
    pub can_undo: Signal<bool>,
    pub can_redo: Signal<bool>,
    pub undo_label: Signal<Option<String>>,
    pub redo_label: Signal<Option<String>>,
}

impl CrdtUndoHandle {
    /// Executes conflict-free local undo.
    pub fn undo(&self) -> Result<UndoOutcome> {
        self.session.undo()
    }

    /// Executes conflict-free local redo.
    pub fn redo(&self) -> Result<UndoOutcome> {
        self.session.redo()
    }
}
