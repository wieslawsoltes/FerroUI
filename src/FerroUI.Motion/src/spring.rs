//! Dual-mode analytical spring physics solver (Perceived & Physics modes).
//!
//! Supports both perceptual parameters (`bounce` in `-1.0..=1.0` and `duration_ms`)
//! and classical damped harmonic oscillator parameters (`mass`, `stiffness`, `damping`,
//! `velocity`), with bidirectional conversion, analytical velocity, fast settling-time
//! estimation, time stretching, and lowering to FerroUI compositor
//! `Spring*NaturalMotionAnimation` parameters.

use serde::{Deserialize, Serialize};
use std::f64::consts::PI;
use std::time::Duration;

const REST_DISPLACEMENT_EPS: f64 = 0.0005;
const REST_VELOCITY_EPS: f64 = 0.0005;
const MAX_SOLVE_SECONDS: f64 = 30.0;

/// Authoring mode for a spring curve.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SpringMode {
    /// Perceptual parameters: `bounce` (`-1.0..=1.0`) and `duration_ms`.
    #[default]
    Perceived,
    /// Physical parameters: `mass`, `stiffness`, `damping`, `velocity`.
    Physics,
}

/// Analytical spring configuration supporting both Perceived and Physics authoring.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct SpringConfig {
    pub mode: SpringMode,
    /// Perceptual bounce in `-1.0..=1.0` (`< 0` overdamped, `0` critically damped, `> 0` bouncy).
    pub bounce: f64,
    /// Perceptual duration in milliseconds (positive).
    pub duration_ms: f64,
    /// Physical mass (positive, default `1.0`).
    pub mass: f64,
    /// Physical spring constant / stiffness (positive, default `100.0`).
    pub stiffness: f64,
    /// Physical damping coefficient (non-negative, default `10.0`).
    pub damping: f64,
    /// Initial velocity in normalized units per second (default `0.0`).
    pub velocity: f64,
    /// Optional time stretch multiplier (`1.0` = natural speed).
    pub time_scale: f64,
    /// Cached unscaled settling duration in ms (`0.0` when deserialized/uninitialized).
    #[serde(skip, default)]
    cached_natural_settling_ms: f64,
}

impl PartialEq for SpringConfig {
    fn eq(&self, other: &Self) -> bool {
        self.mode == other.mode
            && self.bounce == other.bounce
            && self.duration_ms == other.duration_ms
            && self.mass == other.mass
            && self.stiffness == other.stiffness
            && self.damping == other.damping
            && self.velocity == other.velocity
            && self.time_scale == other.time_scale
    }
}

impl Default for SpringConfig {
    fn default() -> Self {
        Self::perceived(0.5, 628.0)
    }
}

impl SpringConfig {
    /// Creates a spring using perceptual `bounce` (`-1.0..=1.0`) and `duration_ms`.
    pub fn perceived(bounce: f64, duration_ms: f64) -> Self {
        let bounce = bounce.clamp(-0.999, 0.999);
        let duration_ms = duration_ms.clamp(10.0, 10_000.0);
        let (mass, stiffness, damping) = perceived_to_physics(bounce, duration_ms);
        let mut cfg = Self {
            mode: SpringMode::Perceived,
            bounce,
            duration_ms,
            mass,
            stiffness,
            damping,
            velocity: 0.0,
            time_scale: 1.0,
            cached_natural_settling_ms: 0.0,
        };
        cfg.cached_natural_settling_ms = cfg.compute_natural_settling_ms();
        cfg
    }

    /// Creates a spring using physical `mass`, `stiffness`, `damping`, and `velocity`.
    pub fn physics(mass: f64, stiffness: f64, damping: f64, velocity: f64) -> Self {
        let mass = mass.clamp(0.01, 1000.0);
        let stiffness = stiffness.clamp(0.1, 100_000.0);
        let damping = damping.clamp(0.0, 10_000.0);
        let velocity = if velocity.is_finite() { velocity } else { 0.0 };
        let (bounce, duration_ms) = physics_to_perceived(mass, stiffness, damping);
        let mut cfg = Self {
            mode: SpringMode::Physics,
            bounce,
            duration_ms,
            mass,
            stiffness,
            damping,
            velocity,
            time_scale: 1.0,
            cached_natural_settling_ms: 0.0,
        };
        cfg.cached_natural_settling_ms = cfg.compute_natural_settling_ms();
        cfg
    }

    /// Named built-in spring presets matching studio motion feel.
    pub fn preset(name: &str) -> Option<Self> {
        match name {
            "default" => Some(Self::perceived(0.5, 628.0)),
            "snappy" => Some(Self::perceived(0.15, 380.0)),
            "bouncy" => Some(Self::perceived(0.65, 600.0)),
            "strong" => Some(Self::perceived(0.35, 450.0)),
            "gentle" => Some(Self::perceived(0.0, 750.0)),
            "smooth" => Some(Self::perceived(-0.2, 550.0)),
            _ => None,
        }
    }

    /// Updates perceptual bounce/duration and synchronizes derived physics parameters.
    pub fn with_perceived(mut self, bounce: f64, duration_ms: f64) -> Self {
        self.mode = SpringMode::Perceived;
        self.bounce = bounce.clamp(-0.999, 0.999);
        self.duration_ms = duration_ms.clamp(10.0, 10_000.0);
        let (mass, stiffness, damping) = perceived_to_physics(self.bounce, self.duration_ms);
        self.mass = mass;
        self.stiffness = stiffness;
        self.damping = damping;
        self.cached_natural_settling_ms = self.compute_natural_settling_ms();
        self
    }

    /// Updates physical parameters and synchronizes derived perceptual parameters.
    pub fn with_physics(mut self, mass: f64, stiffness: f64, damping: f64, velocity: f64) -> Self {
        self.mode = SpringMode::Physics;
        self.mass = mass.clamp(0.01, 1000.0);
        self.stiffness = stiffness.clamp(0.1, 100_000.0);
        self.damping = damping.clamp(0.0, 10_000.0);
        self.velocity = if velocity.is_finite() { velocity } else { 0.0 };
        let (bounce, duration_ms) = physics_to_perceived(self.mass, self.stiffness, self.damping);
        self.bounce = bounce;
        self.duration_ms = duration_ms;
        self.cached_natural_settling_ms = self.compute_natural_settling_ms();
        self
    }

    /// Sets initial velocity.
    pub fn with_velocity(mut self, velocity: f64) -> Self {
        if velocity.is_finite() {
            self.velocity = velocity;
            self.cached_natural_settling_ms = self.compute_natural_settling_ms();
        }
        self
    }

    /// Stretches or compresses this spring so its settling duration matches `target_duration_ms`.
    pub fn stretch(mut self, target_duration_ms: f64) -> Self {
        let natural = self.natural_settling_duration_ms();
        if target_duration_ms.is_finite() && target_duration_ms > 1.0 && natural > 1.0 {
            self.time_scale = (natural / target_duration_ms).clamp(0.01, 100.0);
        }
        self
    }

    /// Natural angular frequency `omega_0 = sqrt(stiffness / mass)`.
    #[inline]
    pub fn angular_frequency(&self) -> f64 {
        (self.stiffness.max(0.001) / self.mass.max(0.001)).sqrt()
    }

    /// Damping ratio `zeta = damping / (2 * sqrt(stiffness * mass))`.
    #[inline]
    pub fn damping_ratio(&self) -> f64 {
        let denom = 2.0 * (self.stiffness.max(0.001) * self.mass.max(0.001)).sqrt();
        (self.damping.max(0.0) / denom).max(0.0)
    }

    /// Undamped oscillation period `T = 2 * pi / omega_0`, directly usable by FerroUI's
    /// `SpringScalarNaturalMotionAnimation::set_period`.
    pub fn compositor_period(&self) -> Duration {
        let period_secs = (2.0 * PI / self.angular_frequency() / self.time_scale.max(0.01))
            .clamp(0.001, 60.0);
        Duration::from_secs_f64(period_secs)
    }

    /// Damping ratio clamped to `f32` for FerroUI compositor natural-motion springs.
    pub fn compositor_damping_ratio(&self) -> f32 {
        self.damping_ratio().clamp(0.0, 10.0) as f32
    }

    /// Perceptual duration in milliseconds (scaled by `time_scale`).
    pub fn perceived_duration_ms(&self) -> f64 {
        (self.duration_ms / self.time_scale.max(0.01)).max(1.0)
    }

    /// Analytical displacement `x(t)` and velocity `dx/dt` at unscaled time `t` seconds.
    #[inline]
    fn eval_unscaled_pos_vel(&self, t: f64) -> (f64, f64) {
        let w0 = self.angular_frequency();
        let zeta = self.damping_ratio();
        let v0 = self.velocity;

        if zeta < 1.0 - 1e-6 {
            let wd = w0 * (1.0 - zeta * zeta).sqrt();
            let decay = zeta * w0;
            let env = (-decay * t).exp();
            let c1 = -1.0;
            let c2 = (v0 - decay) / wd;
            let (s, c) = (wd * t).sin_cos();
            let y = env * (c1 * c + c2 * s);
            let dy = env * ((c2 * wd - decay * c1) * c - (c1 * wd + decay * c2) * s);
            (1.0 + y, dy)
        } else if (zeta - 1.0).abs() <= 1e-6 {
            let env = (-w0 * t).exp();
            let a = v0 - w0;
            let y = env * (-1.0 + a * t);
            let dy = env * (a - w0 * (-1.0 + a * t));
            (1.0 + y, dy)
        } else {
            let root = w0 * (zeta * zeta - 1.0).sqrt();
            let r1 = -zeta * w0 + root;
            let r2 = -zeta * w0 - root;
            let c1 = (v0 + r2) / (r1 - r2);
            let c2 = -1.0 - c1;
            let e1 = (r1 * t).exp();
            let e2 = (r2 * t).exp();
            let y = c1 * e1 + c2 * e2;
            let dy = c1 * r1 * e1 + c2 * r2 * e2;
            (1.0 + y, dy)
        }
    }

    /// Analytical displacement `x(t)` for elapsed time in seconds (`x(0) = 0`, target `1`).
    #[inline]
    pub fn sample_seconds(&self, seconds: f64) -> f64 {
        if !seconds.is_finite() || seconds <= 0.0 {
            return 0.0;
        }
        let t = seconds * self.time_scale.max(0.01);
        self.eval_unscaled_pos_vel(t).0
    }

    /// Exact analytical velocity `dx/dt` at elapsed time in seconds.
    #[inline]
    pub fn velocity_at_seconds(&self, seconds: f64) -> f64 {
        if !seconds.is_finite() || seconds < 0.0 {
            return self.velocity;
        }
        let scale = self.time_scale.max(0.01);
        self.eval_unscaled_pos_vel(seconds * scale).1 * scale
    }

    /// Fast envelope-bounded settling solver (typically < 60 evaluations vs. thousands).
    fn compute_natural_settling_ms(&self) -> f64 {
        let zeta = self.damping_ratio();
        if zeta <= 1e-4 {
            return (self.duration_ms * 4.0).clamp(500.0, 10_000.0);
        }
        let w0 = self.angular_frequency();
        // Analytical envelope upper bound: A * exp(-decay * t) < eps
        let decay = if zeta < 1.0 {
            zeta * w0
        } else {
            // Dominant slow root for overdamped / critically damped
            w0 * (zeta - (zeta * zeta - 1.0).max(0.0).sqrt()).max(1e-4)
        };
        let amp = (1.0 + (self.velocity / w0.max(0.1)).abs()).max(1.0);
        let approx_t = ((amp * (1.0 + w0) / REST_DISPLACEMENT_EPS).ln() / decay.max(1e-4))
            .clamp(0.05, MAX_SOLVE_SECONDS);

        // Refine downward from upper bound using coarse-to-fine scan
        let step = 0.008;
        let mut t = approx_t.min(MAX_SOLVE_SECONDS);
        let mut last_unsettled = 0.0_f64;
        // Walk backward in coarse steps to bracket the exact settling point quickly
        while t > 0.02 {
            let (pos, vel) = self.eval_unscaled_pos_vel(t);
            if (1.0 - pos).abs() >= REST_DISPLACEMENT_EPS || vel.abs() >= REST_VELOCITY_EPS {
                last_unsettled = t;
                break;
            }
            t -= 0.04;
        }
        // Fine forward scan from last unsettled time
        let mut scan = last_unsettled;
        let mut settled_run = 0;
        while scan < MAX_SOLVE_SECONDS {
            let (pos, vel) = self.eval_unscaled_pos_vel(scan);
            if (1.0 - pos).abs() < REST_DISPLACEMENT_EPS && vel.abs() < REST_VELOCITY_EPS {
                settled_run += 1;
                if settled_run >= 4 {
                    return ((scan - 3.0 * step).max(0.05)) * 1000.0;
                }
            } else {
                settled_run = 0;
            }
            scan += step;
        }
        MAX_SOLVE_SECONDS * 1000.0
    }

    /// Computes unscaled settling duration in milliseconds until displacement and velocity
    /// stay within rest thresholds (O(1) when cached).
    #[inline]
    pub fn natural_settling_duration_ms(&self) -> f64 {
        if self.cached_natural_settling_ms > 0.0 {
            self.cached_natural_settling_ms
        } else {
            self.compute_natural_settling_ms()
        }
    }

    /// Total effective settling duration in milliseconds including `time_scale`.
    #[inline]
    pub fn settling_duration_ms(&self) -> f64 {
        (self.natural_settling_duration_ms() / self.time_scale.max(0.01)).max(16.0)
    }

    /// Evaluates normalized progress `p` in `0.0..=1.0` across the spring's settling duration.
    #[inline]
    pub fn sample_normalized(&self, progress: f64) -> f64 {
        if progress <= 0.0 {
            return 0.0;
        }
        if progress >= 1.0 {
            return 1.0;
        }
        let total_secs = self.settling_duration_ms() * 0.001;
        self.sample_seconds(progress * total_secs)
    }
}

/// Converts perceptual `(bounce, duration_ms)` into `(mass, stiffness, damping)`.
pub fn perceived_to_physics(bounce: f64, duration_ms: f64) -> (f64, f64, f64) {
    let duration_s = (duration_ms / 1000.0).clamp(0.01, 10.0);
    let bounce = bounce.clamp(-0.99, 0.99);
    let mass = 1.0;
    let w0 = (2.0 * PI) / duration_s;
    let stiffness = w0 * w0 * mass;
    let zeta = if bounce >= 0.0 {
        (1.0 - bounce).max(0.02)
    } else {
        1.0 / (1.0 + bounce).max(0.02)
    };
    let damping = 2.0 * zeta * (stiffness * mass).sqrt();
    (mass, stiffness, damping)
}

/// Converts physical `(mass, stiffness, damping)` into perceptual `(bounce, duration_ms)`.
pub fn physics_to_perceived(mass: f64, stiffness: f64, damping: f64) -> (f64, f64) {
    let mass = mass.max(0.001);
    let stiffness = stiffness.max(0.001);
    let damping = damping.max(0.0);
    let w0 = (stiffness / mass).sqrt();
    let duration_ms = ((2.0 * PI) / w0 * 1000.0).clamp(10.0, 10_000.0);
    let zeta = damping / (2.0 * (stiffness * mass).sqrt());
    let bounce = if zeta <= 1.0 {
        (1.0 - zeta).clamp(0.0, 0.99)
    } else {
        (1.0 / zeta - 1.0).clamp(-0.99, 0.0)
    };
    (bounce, duration_ms)
}
