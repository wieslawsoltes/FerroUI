//! Causal identities, Lamport clocks, contiguous version vectors, and portable monotonic time.

use crate::error::{validate_identifier, CrdtError, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

/// Unique identifier for a replica/peer authoring CRDT operations.
///
/// Each durable writer must use a distinct `ActorId` (or persist its snapshot/sequence
/// before restarting under the same `ActorId`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ActorId(String);

impl ActorId {
    /// Creates and validates an `ActorId`.
    pub fn new(id: impl Into<String>) -> Result<Self> {
        let id = id.into();
        validate_identifier(&id, "actor id")?;
        Ok(Self(id))
    }

    /// Returns the underlying string slice.
    #[inline]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Deterministically picks an accessible high-contrast ARGB color from this actor's bytes.
    pub fn default_color_argb(&self) -> u32 {
        const PALETTE: [u32; 10] = [
            0xFF2563EB, // cobalt blue
            0xFF059669, // emerald
            0xFFD97706, // amber
            0xFFDC2626, // crimson
            0xFF7C3AED, // violet
            0xFF0891B2, // cyan
            0xFFDB2777, // rose
            0xFF65A30D, // lime
            0xFFEA580C, // orange
            0xFF4F46E5, // indigo
        ];
        let hash = self.0.bytes().fold(0x811C_9DC5u32, |acc, b| {
            (acc ^ u32::from(b)).wrapping_mul(0x0100_0193)
        });
        PALETTE[(hash as usize) % PALETTE.len()]
    }
}

impl fmt::Display for ActorId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for ActorId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl From<&str> for ActorId {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl From<String> for ActorId {
    fn from(value: String) -> Self {
        Self(value)
    }
}

/// Strictly totally ordered causal operation identifier.
///
/// Ordered lexicographically by `(lamport, actor, sequence)`, guaranteeing every replica
/// breaks concurrent ties identically without server coordination or wall-clock sync.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct OpId {
    pub lamport: u64,
    pub actor: ActorId,
    pub sequence: u64,
}

impl OpId {
    /// Creates a new `OpId`.
    pub fn new(lamport: u64, actor: impl Into<ActorId>, sequence: u64) -> Self {
        Self {
            lamport,
            actor: actor.into(),
            sequence,
        }
    }

    /// Validates identifier and Lamport/sequence invariants.
    pub fn validate(&self) -> Result<()> {
        validate_identifier(self.actor.as_str(), "operation actor")?;
        if self.sequence == 0 || self.lamport < self.sequence {
            return Err(CrdtError::InvalidValue(
                "operation sequence must be nonzero and <= lamport timestamp".into(),
            ));
        }
        Ok(())
    }

    /// Compact canonical string representation (`"{actor}:{sequence}"`), suitable as a stable item key.
    pub fn stable_key(&self) -> String {
        format!("{}:{}", self.actor.as_str(), self.sequence)
    }
}

impl fmt::Display for OpId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}@{}#{}", self.lamport, self.actor, self.sequence)
    }
}

/// Per-replica Lamport timestamp and actor sequence generator.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LamportClock {
    actor: ActorId,
    lamport: u64,
    sequence: u64,
}

impl LamportClock {
    /// Initializes a clock for `actor` at `(lamport = 0, sequence = 0)`.
    pub fn new(actor: ActorId) -> Self {
        Self {
            actor,
            lamport: 0,
            sequence: 0,
        }
    }

    /// Returns the local actor identifier.
    #[inline]
    pub fn actor(&self) -> &ActorId {
        &self.actor
    }

    /// Returns the current Lamport timestamp.
    #[inline]
    pub fn lamport(&self) -> u64 {
        self.lamport
    }

    /// Returns the highest local sequence issued so far.
    #[inline]
    pub fn sequence(&self) -> u64 {
        self.sequence
    }

    /// Computes the next causal `OpId` without mutating the clock yet (for pre-validation).
    pub fn peek_next(&self) -> Result<OpId> {
        let lamport = self
            .lamport
            .checked_add(1)
            .ok_or_else(|| CrdtError::LimitExceeded("Lamport clock overflow".into()))?;
        let sequence = self
            .sequence
            .checked_add(1)
            .ok_or_else(|| CrdtError::LimitExceeded("actor sequence overflow".into()))?;
        Ok(OpId {
            lamport,
            actor: self.actor.clone(),
            sequence,
        })
    }

    /// Advances the clock and returns the newly allocated `OpId`.
    pub fn tick(&mut self) -> Result<OpId> {
        let id = self.peek_next()?;
        self.lamport = id.lamport;
        self.sequence = id.sequence;
        Ok(id)
    }

    /// Observes a received operation's timestamp, advancing the local Lamport clock and
    /// local sequence if the operation belonged to this actor (e.g. snapshot restore).
    pub fn observe(&mut self, id: &OpId) {
        if id.lamport > self.lamport {
            self.lamport = id.lamport;
        }
        if id.actor == self.actor && id.sequence > self.sequence {
            self.sequence = id.sequence;
        }
    }
}

/// Highest contiguous sequence number observed per actor.
///
/// Sequence gaps do not advance an actor's entry so delta sync (`changes_since`) never
/// skips missing operations.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct VersionVector {
    entries: BTreeMap<ActorId, u64>,
}

impl VersionVector {
    /// Creates an empty version vector.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the highest contiguous sequence observed for `actor` (0 if unseen).
    #[inline]
    pub fn get(&self, actor: &ActorId) -> u64 {
        self.entries.get(actor).copied().unwrap_or(0)
    }

    /// Sets the contiguous sequence for `actor` if `seq` is larger than the current entry.
    pub fn advance(&mut self, actor: ActorId, seq: u64) {
        if seq == 0 {
            return;
        }
        let slot = self.entries.entry(actor).or_insert(0);
        if seq > *slot {
            *slot = seq;
        }
    }

    /// Returns `true` if `self` has observed every contiguous sequence in `other`.
    pub fn dominates(&self, other: &Self) -> bool {
        other
            .entries
            .iter()
            .all(|(actor, &seq)| self.get(actor) >= seq)
    }

    /// Computes the component-wise maximum of two version vectors.
    pub fn merge(&mut self, other: &Self) {
        for (actor, &seq) in &other.entries {
            self.advance(actor.clone(), seq);
        }
    }

    /// Iterates over `(actor, contiguous_sequence)` pairs.
    pub fn iter(&self) -> impl Iterator<Item = (&ActorId, &u64)> {
        self.entries.iter()
    }

    /// Returns the number of tracked actors.
    #[inline]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if no actors have been observed.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns the underlying map.
    #[inline]
    pub fn as_map(&self) -> &BTreeMap<ActorId, u64> {
        &self.entries
    }
}

/// Cross-platform monotonic millisecond clock compatible with desktop, mobile, server,
/// `wasm32-unknown-emscripten`, and `wasm32-unknown-unknown`.
#[derive(Clone, Debug)]
pub struct MonotonicClock {
    #[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
    started: std::time::Instant,
    #[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
    started: web_time::Instant,
}

impl Default for MonotonicClock {
    fn default() -> Self {
        Self::new()
    }
}

impl MonotonicClock {
    /// Captures the clock origin.
    pub fn new() -> Self {
        Self {
            #[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
            started: std::time::Instant::now(),
            #[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
            started: web_time::Instant::now(),
        }
    }

    /// Returns elapsed monotonic milliseconds since clock creation.
    pub fn now_ms(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }
}
