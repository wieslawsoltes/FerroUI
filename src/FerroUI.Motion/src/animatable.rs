//! Retargetable reactive value wrapper (`Animatable`) that smoothly redirects on every update.

use crate::eases::MotionEase;

/// Smoothly retargetable scalar value driven by any `MotionEase` or spring curve.
#[derive(Clone, Debug)]
pub struct Animatable {
    current: f64,
    from: f64,
    target: f64,
    elapsed_ms: f64,
    duration_ms: f64,
    ease: MotionEase,
}

impl Animatable {
    pub fn new(initial: f64, duration_ms: f64, ease: MotionEase) -> Self {
        Self {
            current: initial,
            from: initial,
            target: initial,
            elapsed_ms: duration_ms.max(1.0),
            duration_ms: duration_ms.max(1.0),
            ease,
        }
    }

    pub fn value(&self) -> f64 {
        self.current
    }

    pub fn target(&self) -> f64 {
        self.target
    }

    pub fn is_settled(&self) -> bool {
        self.elapsed_ms >= self.duration_ms && (self.current - self.target).abs() < 1e-5
    }

    /// Smoothly redirects from the current in-flight value toward `new_target`.
    pub fn set(&mut self, new_target: f64) {
        if (new_target - self.target).abs() < 1e-9 {
            return;
        }
        self.from = self.current;
        self.target = new_target;
        self.elapsed_ms = 0.0;
    }

    /// Immediately jumps to `value` without animation.
    pub fn jump(&mut self, value: f64) {
        self.current = value;
        self.from = value;
        self.target = value;
        self.elapsed_ms = self.duration_ms;
    }

    /// Advances the transition by `dt_ms` and returns the updated value.
    pub fn tick(&mut self, dt_ms: f64) -> f64 {
        if self.is_settled() {
            self.current = self.target;
            return self.current;
        }
        self.elapsed_ms = (self.elapsed_ms + dt_ms.max(0.0)).min(self.duration_ms);
        let t = (self.elapsed_ms / self.duration_ms.max(1.0)).clamp(0.0, 1.0);
        let eased = self.ease.eval(t);
        self.current = self.from + (self.target - self.from) * eased;
        if t >= 1.0 {
            self.current = self.target;
        }
        self.current
    }
}
