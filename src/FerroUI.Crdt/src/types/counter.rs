//! Conflict-free Positive-Negative Counter (PN-Counter) CRDT.

use crate::clock::ActorId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A conflict-free Positive-Negative Counter CRDT.
///
/// Concurrent increments and decrements from any number of peers commute without losing updates.
/// Undoing a local `+delta` simply applies `-delta`, remaining 100% conflict-free even while
/// remote peers mutate the counter concurrently.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PnCounter {
    pos: BTreeMap<ActorId, u64>,
    neg: BTreeMap<ActorId, u64>,
}

impl PnCounter {
    /// Creates a zero-initialized PN-Counter.
    pub fn new() -> Self {
        Self::default()
    }

    /// Computes the current signed integer value (`sum(pos) - sum(neg)` using saturating math).
    pub fn value(&self) -> i64 {
        let p: i128 = self.pos.values().map(|&v| i128::from(v)).sum();
        let n: i128 = self.neg.values().map(|&v| i128::from(v)).sum();
        (p - n).clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
    }

    /// Applies an additive delta attributed to `actor`.
    ///
    /// Positive deltas advance `pos[actor]`; negative deltas advance `neg[actor]`.
    pub fn apply_delta(&mut self, actor: &ActorId, delta: i64) {
        if delta > 0 {
            let entry = self.pos.entry(actor.clone()).or_insert(0);
            *entry = entry.saturating_add(delta as u64);
        } else if delta < 0 {
            let entry = self.neg.entry(actor.clone()).or_insert(0);
            *entry = entry.saturating_add(delta.unsigned_abs());
        }
    }

    /// Joins another PN-Counter replica by taking the element-wise maximum per actor.
    pub fn merge(&mut self, other: &Self) -> bool {
        let before = self.value();
        for (actor, &val) in &other.pos {
            let slot = self.pos.entry(actor.clone()).or_insert(0);
            if val > *slot {
                *slot = val;
            }
        }
        for (actor, &val) in &other.neg {
            let slot = self.neg.entry(actor.clone()).or_insert(0);
            if val > *slot {
                *slot = val;
            }
        }
        self.value() != before
    }
}
