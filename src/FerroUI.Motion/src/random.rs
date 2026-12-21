//! Deterministic seeded and unseeded random value distributions for motion properties.

use crate::eases::splitmix64;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_UNSEEDED_STATE: AtomicU64 = AtomicU64::new(0x517C_C1B7_2722_0A95);

/// Random value generator specification (`min`, `max`, `decimals`, `seed`, `per_target`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RandomSpec {
    pub min: f64,
    pub max: f64,
    /// Number of decimal places to round to (`0` = integer).
    pub decimals: u8,
    /// Optional deterministic seed. When `None`, draws from a process-local counter.
    pub seed: Option<u64>,
    /// When `true`, each target receives an independent random sample; when `false`,
    /// all targets share the same sample for a given run.
    pub per_target: bool,
}

impl Default for RandomSpec {
    fn default() -> Self {
        Self {
            min: 0.0,
            max: 100.0,
            decimals: 0,
            seed: Some(42),
            per_target: true,
        }
    }
}

impl RandomSpec {
    pub fn new(min: f64, max: f64) -> Self {
        Self {
            min,
            max,
            ..Self::default()
        }
    }

    pub fn with_decimals(mut self, decimals: u8) -> Self {
        self.decimals = decimals.min(6);
        self
    }

    pub fn with_seed(mut self, seed: Option<u64>) -> Self {
        self.seed = seed;
        self
    }

    pub fn with_per_target(mut self, per_target: bool) -> Self {
        self.per_target = per_target;
        self
    }

    /// Evaluates the random distribution for `target_index` out of `total_targets`.
    pub fn sample_for_target(&self, target_index: usize) -> f64 {
        let index = if self.per_target { target_index as u64 } else { 0 };
        let raw_state = match self.seed {
            Some(seed) => seed.wrapping_add(index.wrapping_mul(0x9E37_79B9_7F4A_7C15)),
            None => NEXT_UNSEEDED_STATE.fetch_add(1, Ordering::Relaxed),
        };
        let bits = splitmix64(raw_state);
        let unit = ((bits >> 11) as f64) * (1.0 / ((1u64 << 53) as f64));
        let lo = self.min.min(self.max);
        let hi = self.min.max(self.max);
        let raw = lo + (hi - lo) * unit;
        round_decimals(raw, self.decimals)
    }

    /// Samples a preview distribution of `count` bars for the visual Random Editor.
    pub fn preview_samples(&self, count: usize) -> Vec<f64> {
        let seed = self.seed.unwrap_or(1337);
        let deterministic = Self {
            seed: Some(seed),
            per_target: true,
            ..*self
        };
        (0..count.max(1))
            .map(|i| deterministic.sample_for_target(i))
            .collect()
    }

    pub fn to_rust_code(&self) -> String {
        format!(
            "RandomSpec {{ min: {:.3}, max: {:.3}, decimals: {}, seed: {:?}, per_target: {} }}",
            self.min, self.max, self.decimals, self.seed, self.per_target
        )
    }
}

fn round_decimals(value: f64, decimals: u8) -> f64 {
    if decimals == 0 {
        value.round()
    } else {
        let factor = 10_f64.powi(i32::from(decimals.min(6)));
        (value * factor).round() / factor
    }
}
