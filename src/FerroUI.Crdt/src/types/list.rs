//! Conflict-free ordered list CRDT with stable item identities, fractional positioning,
//! in-place moves/reordering, and tombstone resurrection for conflict-free undo/redo.

use crate::clock::OpId;
use crate::error::{validate_identifier, Result};
use crate::order_key::OrderKey;
use crate::value::CrdtValue;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

/// Stable cross-replica identifier for an item or table row in an [`OrderedList`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ItemId(String);

impl ItemId {
    /// Creates a validated `ItemId`.
    pub fn new(id: impl Into<String>) -> Result<Self> {
        let id = id.into();
        validate_identifier(&id, "item id")?;
        Ok(Self(id))
    }

    /// Derives a globally unique `ItemId` from the creating operation's `OpId` and edit index.
    pub fn from_op(op_id: &OpId, ordinal: usize) -> Self {
        if ordinal == 0 {
            Self(op_id.stable_key())
        } else {
            Self(format!("{}:{}", op_id.stable_key(), ordinal))
        }
    }

    /// Returns the string slice of this item ID.
    #[inline]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ItemId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for ItemId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl From<&str> for ItemId {
    fn from(s: &str) -> Self {
        Self(s.to_owned())
    }
}

impl From<String> for ItemId {
    fn from(s: String) -> Self {
        Self(s)
    }
}

/// Internal CRDT state for a single item in an [`OrderedList`].
///
/// Each aspect (`alive`, `order_key`, `value`) is its own independent LWW register,
/// so concurrent edits, moves, and delete/restore operations form a pure join-semilattice.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListEntry {
    pub id: ItemId,
    pub value: CrdtValue,
    pub value_writer: OpId,
    pub order_key: OrderKey,
    pub pos_writer: OpId,
    pub alive: bool,
    pub alive_writer: OpId,
}

/// Ordered sequence CRDT supporting insert, update, delete, restore (undo), and conflict-free move.
///
/// Materialized order is strictly sorted by `(order_key, id)`, making concurrent inserts and
/// concurrent reorders completely commutative, associative, idempotent, and cycle-free.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderedList {
    entries: BTreeMap<ItemId, ListEntry>,
}

impl OrderedList {
    /// Creates an empty ordered list.
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts a new item (or merges into an existing entry if operations arrived out of order).
    pub fn apply_insert(
        &mut self,
        id: ItemId,
        order_key: OrderKey,
        value: CrdtValue,
        op_id: OpId,
    ) -> bool {
        match self.entries.get_mut(&id) {
            Some(entry) => {
                let mut changed = false;
                if op_id > entry.value_writer {
                    entry.value = value;
                    entry.value_writer = op_id.clone();
                    changed = true;
                }
                if op_id > entry.pos_writer {
                    entry.order_key = order_key;
                    entry.pos_writer = op_id.clone();
                    changed = true;
                }
                if op_id > entry.alive_writer {
                    entry.alive = true;
                    entry.alive_writer = op_id;
                    changed = true;
                }
                changed
            }
            None => {
                self.entries.insert(
                    id.clone(),
                    ListEntry {
                        id,
                        value,
                        value_writer: op_id.clone(),
                        order_key,
                        pos_writer: op_id.clone(),
                        alive: true,
                        alive_writer: op_id,
                    },
                );
                true
            }
        }
    }

    /// Updates an item's payload register.
    pub fn apply_set_value(&mut self, id: &ItemId, value: CrdtValue, op_id: OpId) -> bool {
        if let Some(entry) = self.entries.get_mut(id) {
            if op_id > entry.value_writer {
                entry.value = value;
                entry.value_writer = op_id;
                return true;
            }
            false
        } else {
            // Out-of-order value update arrived before insert: create a placeholder tombstone
            // that keeps this newer value writer until the insert op arrives.
            self.entries.insert(
                id.clone(),
                ListEntry {
                    id: id.clone(),
                    value,
                    value_writer: op_id.clone(),
                    order_key: OrderKey::initial(),
                    pos_writer: OpId::new(0, "", 0),
                    alive: false,
                    alive_writer: OpId::new(0, "", 0),
                },
            );
            true
        }
    }

    /// Moves an item to a new fractional position `order_key`.
    pub fn apply_move(&mut self, id: &ItemId, order_key: OrderKey, op_id: OpId) -> bool {
        if let Some(entry) = self.entries.get_mut(id) {
            if op_id > entry.pos_writer {
                entry.order_key = order_key;
                entry.pos_writer = op_id;
                return true;
            }
            false
        } else {
            self.entries.insert(
                id.clone(),
                ListEntry {
                    id: id.clone(),
                    value: CrdtValue::Null,
                    value_writer: OpId::new(0, "", 0),
                    order_key,
                    pos_writer: op_id,
                    alive: false,
                    alive_writer: OpId::new(0, "", 0),
                },
            );
            true
        }
    }

    /// Soft-deletes (`alive = false`) or resurrects (`alive = true`) an item.
    pub fn apply_set_alive(&mut self, id: &ItemId, alive: bool, op_id: OpId) -> bool {
        if let Some(entry) = self.entries.get_mut(id) {
            if op_id > entry.alive_writer {
                entry.alive = alive;
                entry.alive_writer = op_id;
                return true;
            }
            false
        } else {
            self.entries.insert(
                id.clone(),
                ListEntry {
                    id: id.clone(),
                    value: CrdtValue::Null,
                    value_writer: OpId::new(0, "", 0),
                    order_key: OrderKey::initial(),
                    pos_writer: OpId::new(0, "", 0),
                    alive,
                    alive_writer: op_id,
                },
            );
            true
        }
    }

    /// Returns a reference to the raw entry (alive or tombstoned) for `id`.
    pub fn entry(&self, id: &ItemId) -> Option<&ListEntry> {
        self.entries.get(id)
    }

    /// Returns the live entries sorted in canonical `(order_key, id)` order.
    pub fn live_entries(&self) -> Vec<&ListEntry> {
        let mut live: Vec<&ListEntry> = self.entries.values().filter(|e| e.alive).collect();
        live.sort_by(|a, b| a.order_key.cmp(&b.order_key).then_with(|| a.id.cmp(&b.id)));
        live
    }

    /// Returns the live `(ItemId, CrdtValue)` pairs in canonical order.
    pub fn to_vec(&self) -> Vec<(ItemId, CrdtValue)> {
        self.live_entries()
            .into_iter()
            .map(|e| (e.id.clone(), e.value.clone()))
            .collect()
    }

    /// Returns the number of currently live items.
    pub fn live_len(&self) -> usize {
        self.entries.values().filter(|e| e.alive).count()
    }

    /// Returns the current visual index of a live item, if present.
    pub fn index_of(&self, id: &ItemId) -> Option<usize> {
        self.live_entries().iter().position(|e| &e.id == id)
    }

    /// Returns the live order keys in canonical order.
    pub fn live_order_keys(&self) -> Vec<OrderKey> {
        self.live_entries()
            .into_iter()
            .map(|e| e.order_key.clone())
            .collect()
    }

    /// Computes a fractional [`OrderKey`] for inserting a new item at `index`
    /// (clamped to `0..=live_len()`).
    pub fn key_for_insert_at(&self, index: usize) -> OrderKey {
        let live = self.live_entries();
        let clamped = index.min(live.len());
        let left = clamped
            .checked_sub(1)
            .and_then(|i| live.get(i))
            .map(|e| &e.order_key);
        let right = live.get(clamped).map(|e| &e.order_key);
        OrderKey::between(left, right)
    }

    /// Computes a fractional [`OrderKey`] for moving an existing item `moving_id` to `target_index`
    /// among the remaining live items.
    pub fn key_for_move_to(&self, moving_id: &ItemId, target_index: usize) -> OrderKey {
        let others: Vec<&ListEntry> = self
            .live_entries()
            .into_iter()
            .filter(|e| &e.id != moving_id)
            .collect();
        let clamped = target_index.min(others.len());
        let left = clamped
            .checked_sub(1)
            .and_then(|i| others.get(i))
            .map(|e| &e.order_key);
        let right = others.get(clamped).map(|e| &e.order_key);
        OrderKey::between(left, right)
    }
}
