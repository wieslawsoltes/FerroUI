//! Arbitrary-precision dense fractional order keys for conflict-free list and tree ordering.
//!
//! Each [`OrderKey`] is a non-empty sequence of base-`2^32` digits in the open interval `(0, 1)`
//! whose final digit is guaranteed nonzero (preventing trailing-zero aliasing). Between any two
//! distinct keys `a < b`, [`OrderKey::between`] always produces a strictly intermediate key
//! `a < k < b` without ever exhausting numeric precision.
//!
//! When two peers concurrently allocate the exact same `OrderKey`, callers break ties with the
//! item's unique immutable [`crate::OpId`], yielding a strict total order that is commutative,
//! associative, and idempotent across all replicas.

use crate::error::{CrdtError, Result};
use serde::{Deserialize, Serialize};
use smallvec::SmallVec;
use std::cmp::Ordering;

/// Maximum digit depth accepted from untrusted wire payloads.
pub const MAX_ORDER_KEY_DIGITS: usize = 256;

const DIGIT_MIN: u32 = 0;
const DIGIT_MID: u32 = 0x8000_0000;
const DIGIT_MAX: u32 = u32::MAX;
const STEP: u32 = 0x0001_0000;

/// Dense arbitrary-precision fractional ordering key in `(0, 1)`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OrderKey(SmallVec<[u32; 4]>);

impl Serialize for OrderKey {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        self.0.as_slice().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for OrderKey {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let digits = Vec::<u32>::deserialize(deserializer)?;
        Ok(Self(SmallVec::from_vec(digits)))
    }
}

impl OrderKey {
    /// Default key for the very first element in an empty sequence.
    pub fn initial() -> Self {
        let mut digits = SmallVec::new();
        digits.push(DIGIT_MID);
        Self(digits)
    }

    /// Validates canonical representation (non-empty, bounded length, no trailing zero).
    pub fn validate(&self) -> Result<()> {
        if self.0.is_empty() || self.0.len() > MAX_ORDER_KEY_DIGITS {
            return Err(CrdtError::InvalidValue(
                "order key length must be in 1..=256 digits".into(),
            ));
        }
        if *self.0.last().unwrap_or(&0) == 0 {
            return Err(CrdtError::InvalidValue(
                "order key must not end with a zero digit".into(),
            ));
        }
        Ok(())
    }

    /// Returns the raw base-`2^32` digits.
    #[inline]
    pub fn digits(&self) -> &[u32] {
        &self.0
    }

    /// Generates a key strictly less than `right`.
    pub fn before(right: &Self) -> Self {
        // Walk from the most significant digit until we find a nonzero digit > 1,
        // or descend one more digit if right starts with [0, ..., 1].
        let mut out = SmallVec::new();
        for &d in &right.0 {
            if d > 1 {
                // Step back gently near the middle to leave room for many prepends.
                let next = if d > STEP { d - STEP } else { d / 2 };
                out.push(next.max(1));
                return Self(out);
            } else if d == 1 {
                out.push(0);
                out.push(DIGIT_MID);
                return Self(out);
            } else {
                out.push(0);
            }
        }
        // Unreachable for valid canonical keys (last digit is nonzero), fallback safely.
        out.push(DIGIT_MID);
        Self(out)
    }

    /// Generates a key strictly greater than `left`.
    pub fn after(left: &Self) -> Self {
        let first = left.0[0];
        if first < DIGIT_MAX - STEP {
            let mut out = SmallVec::new();
            out.push(first + STEP);
            return Self(out);
        }
        // Walk until a digit has room below DIGIT_MAX; otherwise append DIGIT_MID.
        let mut out = SmallVec::new();
        for &d in &left.0 {
            if d < DIGIT_MAX {
                let mid = d + ((DIGIT_MAX - d) / 2).max(1);
                out.push(mid);
                return Self(out);
            }
            out.push(d);
        }
        out.push(DIGIT_MID);
        Self(out)
    }

    /// Generates a canonical key strictly between `left` and `right`.
    ///
    /// - `(None, None)` -> `OrderKey::initial()`
    /// - `(None, Some(r))` -> `OrderKey::before(r)`
    /// - `(Some(l), None)` -> `OrderKey::after(l)`
    /// - `(Some(l), Some(r))` with `l < r` -> strictly intermediate `k` (`l < k < r`)
    /// - If `l >= r` (e.g. concurrent identical keys), returns `OrderKey::after(l)` so
    ///   callers never panic.
    pub fn between(left: Option<&Self>, right: Option<&Self>) -> Self {
        match (left, right) {
            (None, None) => Self::initial(),
            (None, Some(r)) => Self::before(r),
            (Some(l), None) => Self::after(l),
            (Some(l), Some(r)) => match l.cmp(r) {
                Ordering::Less => Self::strictly_between(l, r),
                Ordering::Equal => {
                    // When two items share the exact same key (concurrent inserts),
                    // bisect by appending a midpoint digit after `l`.
                    let mut out = l.0.clone();
                    out.push(DIGIT_MID);
                    Self(out)
                }
                Ordering::Greater => Self::after(l),
            },
        }
    }

    fn strictly_between(left: &Self, right: &Self) -> Self {
        let mut out = SmallVec::new();
        let max_len = left.0.len().max(right.0.len());
        for i in 0..max_len {
            let a = left.0.get(i).copied().unwrap_or(DIGIT_MIN);
            let b = right.0.get(i).copied().unwrap_or(DIGIT_MIN);
            if a == b {
                out.push(a);
                continue;
            }
            // Since left < right, at the first differing digit we always have a < b.
            let diff = b - a;
            if diff > 1 {
                let mid = a + diff / 2;
                out.push(mid);
                return Self(out);
            }
            // Adjacent digits: b == a + 1. Keep `a` and pick a suffix strictly greater
            // than the remaining digits of `left`.
            out.push(a);
            for j in (i + 1)..left.0.len() {
                let lj = left.0[j];
                if lj < DIGIT_MAX {
                    let mid = lj + ((DIGIT_MAX - lj) / 2).max(1);
                    out.push(mid);
                    return Self(out);
                }
                out.push(lj);
            }
            out.push(DIGIT_MID);
            return Self(out);
        }
        out.push(DIGIT_MID);
        Self(out)
    }
}

impl Ord for OrderKey {
    fn cmp(&self, other: &Self) -> Ordering {
        let len = self.0.len().max(other.0.len());
        for i in 0..len {
            let a = self.0.get(i).copied().unwrap_or(0);
            let b = other.0.get(i).copied().unwrap_or(0);
            match a.cmp(&b) {
                Ordering::Equal => continue,
                non_eq => return non_eq,
            }
        }
        Ordering::Equal
    }
}

impl PartialOrd for OrderKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
