//! Multi-target and 2D/3D grid stagger distributions for delays, values, and timeline positions.

use crate::eases::{splitmix64, MotionEase};
use serde::{Deserialize, Serialize};

/// Value mode for a stagger distribution.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum StaggerRange {
    /// Fixed per-step increment (e.g. `50 ms` per item).
    Step(f64),
    /// Total range distributed across all targets from `min` to `max`.
    Range(f64, f64),
}

impl Default for StaggerRange {
    fn default() -> Self {
        Self::Step(80.0)
    }
}

/// Origin index from which stagger distances radiate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StaggerOrigin {
    #[default]
    First,
    Center,
    Last,
    Random,
    Index(usize),
}

/// Optional axis projection when staggering across a 2D/3D grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StaggerAxis {
    X,
    Y,
    Z,
}

/// Complete stagger configuration.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StaggerSpec {
    pub value: StaggerRange,
    pub from: StaggerOrigin,
    /// Optional `[columns, rows]` grid layout for radial / axis-aligned wave stagger.
    pub grid: Option<[usize; 2]>,
    pub axis: Option<StaggerAxis>,
    pub reversed: bool,
    /// Constant base offset added to every target's staggered value.
    pub start: f64,
    /// Optional easing curve reshaping the stagger progression across targets.
    pub ease: Option<MotionEase>,
    /// Deterministic jitter amount (`0.0` = none).
    pub jitter: f64,
    /// Seed used for `StaggerOrigin::Random` and `jitter`.
    pub seed: u64,
}

impl Default for StaggerSpec {
    fn default() -> Self {
        Self {
            value: StaggerRange::Step(80.0),
            from: StaggerOrigin::First,
            grid: None,
            axis: None,
            reversed: false,
            start: 0.0,
            ease: None,
            jitter: 0.0,
            seed: 1,
        }
    }
}

impl StaggerSpec {
    pub fn step(step: f64) -> Self {
        Self {
            value: StaggerRange::Step(step),
            ..Self::default()
        }
    }

    pub fn range(min: f64, max: f64) -> Self {
        Self {
            value: StaggerRange::Range(min, max),
            ..Self::default()
        }
    }

    pub fn with_from(mut self, from: StaggerOrigin) -> Self {
        self.from = from;
        self
    }

    pub fn with_grid(mut self, cols: usize, rows: usize) -> Self {
        self.grid = Some([cols.max(1), rows.max(1)]);
        self
    }

    pub fn with_axis(mut self, axis: Option<StaggerAxis>) -> Self {
        self.axis = axis;
        self
    }

    pub fn with_reversed(mut self, reversed: bool) -> Self {
        self.reversed = reversed;
        self
    }

    pub fn with_start(mut self, start: f64) -> Self {
        self.start = start;
        self
    }

    pub fn with_ease(mut self, ease: Option<MotionEase>) -> Self {
        self.ease = ease;
        self
    }

    pub fn with_jitter(mut self, jitter: f64, seed: u64) -> Self {
        self.jitter = jitter.max(0.0);
        self.seed = seed;
        self
    }

    /// Evaluates the staggered value for all `total` targets.
    pub fn evaluate_all(&self, total: usize) -> Vec<f64> {
        if total == 0 {
            return Vec::new();
        }
        if total == 1 {
            return vec![self.start];
        }

        let mut distances = vec![0.0_f64; total];
        if let Some([cols, rows]) = self.grid {
            let cols = cols.max(1);
            let rows = rows.max(1);
            let (fx, fy) = match self.from {
                StaggerOrigin::First => (0.0, 0.0),
                StaggerOrigin::Last => ((cols - 1) as f64, (rows - 1) as f64),
                StaggerOrigin::Center => ((cols - 1) as f64 * 0.5, (rows - 1) as f64 * 0.5),
                StaggerOrigin::Index(idx) => {
                    let i = idx.min(total - 1);
                    ((i % cols) as f64, (i / cols) as f64)
                }
                StaggerOrigin::Random => {
                    let r = splitmix64(self.seed) as usize % total;
                    ((r % cols) as f64, (r / cols) as f64)
                }
            };
            for (i, d) in distances.iter_mut().enumerate() {
                let x = (i % cols) as f64;
                let y = (i / cols) as f64;
                let dx = fx - x;
                let dy = fy - y;
                *d = match self.axis {
                    Some(StaggerAxis::X) => dx.abs(),
                    Some(StaggerAxis::Y) => dy.abs(),
                    Some(StaggerAxis::Z) => (dx * dx + dy * dy).sqrt(),
                    None => (dx * dx + dy * dy).sqrt(),
                };
            }
        } else {
            let origin = match self.from {
                StaggerOrigin::First => 0.0,
                StaggerOrigin::Last => (total - 1) as f64,
                StaggerOrigin::Center => (total - 1) as f64 * 0.5,
                StaggerOrigin::Index(idx) => idx.min(total - 1) as f64,
                StaggerOrigin::Random => (splitmix64(self.seed) as usize % total) as f64,
            };
            for (i, d) in distances.iter_mut().enumerate() {
                *d = (i as f64 - origin).abs();
            }
        }

        let max_dist = distances
            .iter()
            .copied()
            .fold(0.0_f64, f64::max)
            .max(1e-9);

        let mut results = Vec::with_capacity(total);
        for (i, &dist) in distances.iter().enumerate() {
            let mut norm = (dist / max_dist).clamp(0.0, 1.0);
            if self.reversed {
                norm = 1.0 - norm;
            }
            if let Some(ease) = &self.ease {
                norm = ease.eval(norm);
            }
            let base = match self.value {
                StaggerRange::Step(step) => norm * step * max_dist,
                StaggerRange::Range(min, max) => min + (max - min) * norm,
            };
            let jitter_offset = if self.jitter > 0.0 {
                let h = splitmix64(self.seed.wrapping_add((i as u64).wrapping_mul(0x9E37_79B9)));
                let u = ((h >> 11) as f64) * (1.0 / ((1u64 << 53) as f64));
                (u * 2.0 - 1.0) * self.jitter
            } else {
                0.0
            };
            results.push(self.start + base + jitter_offset);
        }
        results
    }

    /// Evaluates the staggered value for one target index out of `total` in O(1) with zero allocations.
    pub fn evaluate(&self, index: usize, total: usize) -> f64 {
        if total <= 1 || index >= total {
            return self.start;
        }
        let (dist, max_dist) = if let Some([cols, rows]) = self.grid {
            let cols = cols.max(1);
            let rows = rows.max(1);
            let (fx, fy) = match self.from {
                StaggerOrigin::First => (0.0, 0.0),
                StaggerOrigin::Last => ((cols - 1) as f64, (rows - 1) as f64),
                StaggerOrigin::Center => ((cols - 1) as f64 * 0.5, (rows - 1) as f64 * 0.5),
                StaggerOrigin::Index(idx) => {
                    let i = idx.min(total - 1);
                    ((i % cols) as f64, (i / cols) as f64)
                }
                StaggerOrigin::Random => {
                    let r = splitmix64(self.seed) as usize % total;
                    ((r % cols) as f64, (r / cols) as f64)
                }
            };
            let dist_for = |ix: usize| {
                let x = (ix % cols) as f64;
                let y = (ix / cols) as f64;
                let dx = fx - x;
                let dy = fy - y;
                match self.axis {
                    Some(StaggerAxis::X) => dx.abs(),
                    Some(StaggerAxis::Y) => dy.abs(),
                    Some(StaggerAxis::Z) | None => (dx * dx + dy * dy).sqrt(),
                }
            };
            let max_row = (total - 1) / cols;
            let last_col = (total - 1) % cols;
            // Exact maximum occurs at one of the grid boundary corners
            let corners = [
                0,
                (cols - 1).min(total - 1),
                max_row * cols,
                max_row * cols + last_col,
                if max_row > 0 { (max_row - 1) * cols + (cols - 1) } else { 0 },
            ];
            let max_d = corners
                .into_iter()
                .map(dist_for)
                .fold(0.0_f64, f64::max)
                .max(1e-9);
            (dist_for(index), max_d)
        } else {
            let last = (total - 1) as f64;
            let origin = match self.from {
                StaggerOrigin::First => 0.0,
                StaggerOrigin::Last => last,
                StaggerOrigin::Center => last * 0.5,
                StaggerOrigin::Index(idx) => idx.min(total - 1) as f64,
                StaggerOrigin::Random => (splitmix64(self.seed) as usize % total) as f64,
            };
            let d = (index as f64 - origin).abs();
            let max_d = origin.max(last - origin).max(1e-9);
            (d, max_d)
        };

        let mut norm = (dist / max_dist).clamp(0.0, 1.0);
        if self.reversed {
            norm = 1.0 - norm;
        }
        if let Some(ease) = &self.ease {
            norm = ease.eval(norm);
        }
        let base = match self.value {
            StaggerRange::Step(step) => norm * step * max_dist,
            StaggerRange::Range(min, max) => min + (max - min) * norm,
        };
        let jitter_offset = if self.jitter > 0.0 {
            let h = splitmix64(self.seed.wrapping_add((index as u64).wrapping_mul(0x9E37_79B9)));
            let u = ((h >> 11) as f64) * (1.0 / ((1u64 << 53) as f64));
            (u * 2.0 - 1.0) * self.jitter
        } else {
            0.0
        };
        self.start + base + jitter_offset
    }

    pub fn to_rust_code(&self) -> String {
        let base = match self.value {
            StaggerRange::Step(step) => format!("StaggerSpec::step({step:.2})"),
            StaggerRange::Range(a, b) => format!("StaggerSpec::range({a:.2}, {b:.2})"),
        };
        let mut out = base;
        if self.from != StaggerOrigin::First {
            out.push_str(&format!(".with_from(StaggerOrigin::{:?})", self.from));
        }
        if let Some([c, r]) = self.grid {
            out.push_str(&format!(".with_grid({c}, {r})"));
        }
        if let Some(axis) = self.axis {
            out.push_str(&format!(".with_axis(Some(StaggerAxis::{axis:?}))"));
        }
        if self.reversed {
            out.push_str(".with_reversed(true)");
        }
        if self.start.abs() > 1e-6 {
            out.push_str(&format!(".with_start({:.2})", self.start));
        }
        if let Some(ease) = &self.ease {
            out.push_str(&format!(".with_ease(Some({}))", ease.to_rust_code()));
        }
        if self.jitter > 0.0 {
            out.push_str(&format!(".with_jitter({:.2}, {})", self.jitter, self.seed));
        }
        out
    }
}
