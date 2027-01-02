//! Last-Writer-Wins Register and Element-Wise Last-Writer-Wins Map CRDTs.

use crate::clock::OpId;
use crate::value::CrdtValue;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A single Last-Writer-Wins (LWW) register ordered strictly by causal [`OpId`].
///
/// Concurrent writes deterministically converge to the value carrying the greatest
/// `(lamport, actor, sequence)`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LwwRegister {
    value: CrdtValue,
    writer: Option<OpId>,
}

impl LwwRegister {
    /// Creates an empty (`Null`) register with no writer yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a register initialized with a baseline value (no writer `OpId` yet).
    pub fn with_default(value: CrdtValue) -> Self {
        Self {
            value,
            writer: None,
        }
    }

    /// Returns the current winning value.
    #[inline]
    pub fn value(&self) -> &CrdtValue {
        &self.value
    }

    /// Returns the `OpId` of the winning writer, if any write has been applied.
    #[inline]
    pub fn writer(&self) -> Option<&OpId> {
        self.writer.as_ref()
    }

    /// Applies a write `(op_id, value)`.
    ///
    /// Returns `true` if `op_id` strictly beats the current writer (mutating the register),
    /// or `false` if a causally greater or identical writer already won.
    pub fn apply(&mut self, op_id: OpId, value: CrdtValue) -> bool {
        let wins = match &self.writer {
            None => true,
            Some(current) => op_id > *current,
        };
        if wins {
            self.value = value;
            self.writer = Some(op_id);
            true
        } else {
            false
        }
    }

    /// Merges another replica's register into `self` (join-semilattice operation).
    pub fn merge(&mut self, other: &Self) -> bool {
        if let Some(other_writer) = &other.writer {
            self.apply(other_writer.clone(), other.value.clone())
        } else {
            false
        }
    }
}

/// Entry in an [`LwwMap`], retaining tombstones (`None`) so deletions commute with older writes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LwwMapEntry {
    pub value: Option<CrdtValue>,
    pub writer: OpId,
}

/// Element-wise Last-Writer-Wins Map CRDT.
///
/// Concurrent writes to different keys always merge without conflict; concurrent write/delete
/// operations on the same key resolve deterministically by [`OpId`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LwwMap {
    entries: BTreeMap<String, LwwMapEntry>,
}

impl LwwMap {
    /// Creates an empty LWW map.
    pub fn new() -> Self {
        Self::default()
    }

    /// Applies a write (`Some(value)`) or tombstone deletion (`None`) for `key`.
    ///
    /// Returns `Some(previous_live_value)` if `op_id` won over the previous writer for `key`,
    /// or `None` if an equal or greater `OpId` already owned `key`.
    pub fn apply(
        &mut self,
        key: String,
        value: Option<CrdtValue>,
        op_id: OpId,
    ) -> Option<Option<CrdtValue>> {
        match self.entries.get_mut(&key) {
            Some(entry) => {
                if op_id > entry.writer {
                    let prev = entry.value.clone();
                    entry.value = value;
                    entry.writer = op_id;
                    Some(prev)
                } else {
                    None
                }
            }
            None => {
                self.entries.insert(
                    key,
                    LwwMapEntry {
                        value,
                        writer: op_id,
                    },
                );
                Some(None)
            }
        }
    }

    /// Returns the current live value for `key`, or `None` if absent or deleted.
    pub fn get(&self, key: &str) -> Option<&CrdtValue> {
        self.entries.get(key).and_then(|e| e.value.as_ref())
    }

    /// Returns the winning writer `OpId` for `key` (including tombstones).
    pub fn writer(&self, key: &str) -> Option<&OpId> {
        self.entries.get(key).map(|e| &e.writer)
    }

    /// Returns `true` if `key` currently holds a live (non-tombstoned) value.
    pub fn contains_key(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    /// Iterates over all live `(key, value)` pairs in deterministic key order.
    pub fn iter_live(&self) -> impl Iterator<Item = (&str, &CrdtValue)> {
        self.entries
            .iter()
            .filter_map(|(k, e)| e.value.as_ref().map(|v| (k.as_str(), v)))
    }

    /// Returns the count of live (non-deleted) keys.
    pub fn live_len(&self) -> usize {
        self.entries.values().filter(|e| e.value.is_some()).count()
    }

    /// Materializes live entries into a plain `BTreeMap`.
    pub fn to_live_map(&self) -> BTreeMap<String, CrdtValue> {
        self.iter_live()
            .map(|(k, v)| (k.to_owned(), v.clone()))
            .collect()
    }

    /// Merges another `LwwMap` into `self` and returns the keys whose live value changed.
    pub fn merge(&mut self, other: &Self) -> Vec<String> {
        let mut changed = Vec::new();
        for (key, entry) in &other.entries {
            if let Some(prev) = self.apply(key.clone(), entry.value.clone(), entry.writer.clone()) {
                if prev != entry.value {
                    changed.push(key.clone());
                }
            }
        }
        changed
    }
}
