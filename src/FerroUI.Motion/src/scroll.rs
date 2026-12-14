//! Scroll-driven playback triggers with interactive container/target enter & leave thresholds.

use crate::eases::MotionEase;
use serde::{Deserialize, Serialize};

/// Scroll axis monitored by a `ScrollTrigger`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ScrollAxis {
    X,
    #[default]
    Y,
}

/// Edge position expressed as normalized fraction (`0.0` = top/left, `0.5` = center, `1.0` = bottom/right)
/// plus an optional pixel offset.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScrollThreshold {
    /// Normalized anchor position on the container or target (`0.0..=1.0`).
    pub fraction: f64,
    /// Additional pixel offset from the anchor.
    pub offset_px: f64,
}

impl ScrollThreshold {
    pub fn start() -> Self {
        Self {
            fraction: 0.0,
            offset_px: 0.0,
        }
    }

    pub fn center() -> Self {
        Self {
            fraction: 0.5,
            offset_px: 0.0,
        }
    }

    pub fn end() -> Self {
        Self {
            fraction: 1.0,
            offset_px: 0.0,
        }
    }

    pub fn new(fraction: f64, offset_px: f64) -> Self {
        Self {
            fraction: fraction.clamp(0.0, 1.0),
            offset_px,
        }
    }

    pub fn resolve_px(&self, origin: f64, length: f64) -> f64 {
        origin + length * self.fraction + self.offset_px
    }
}

/// Pair of Container (`C`) and Target (`T`) threshold positions defining an enter or leave point.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThresholdPair {
    pub container: ScrollThreshold,
    pub target: ScrollThreshold,
}

/// Synchronization behavior between scroll progress and animation playback.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum ScrollSyncMode {
    /// Trigger play/reverse/pause on threshold crossing without scrubbing.
    TriggerOnly,
    /// Direct 1:1 scrubbing tied to scroll progress.
    #[default]
    Direct,
    /// Smoothed scrubbing with damping factor (`0.05..=1.0`).
    Smooth(f64),
    /// Scrubbing reshaped by a custom easing curve.
    Eased(MotionEase),
}

/// Scroll-driven trigger definition bound to an animation or timeline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScrollTrigger {
    pub container: String,
    pub target: String,
    pub axis: ScrollAxis,
    /// Pair of thresholds where progress reaches `0.0` (animation enters).
    pub enter: ThresholdPair,
    /// Pair of thresholds where progress reaches `1.0` (animation leaves).
    pub leave: ThresholdPair,
    pub sync: ScrollSyncMode,
    pub repeat: bool,
    pub debug: bool,
}

impl Default for ScrollTrigger {
    fn default() -> Self {
        Self {
            container: "Viewport".into(),
            target: "Target".into(),
            axis: ScrollAxis::Y,
            enter: ThresholdPair {
                container: ScrollThreshold::end(),
                target: ScrollThreshold::start(),
            },
            leave: ThresholdPair {
                container: ScrollThreshold::start(),
                target: ScrollThreshold::end(),
            },
            sync: ScrollSyncMode::Direct,
            repeat: true,
            debug: false,
        }
    }
}

/// Result of evaluating a `ScrollTrigger` against live viewport and target geometry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollEvaluation {
    /// Normalized scroll progress in `0.0..=1.0` (after sync curve if applicable).
    pub progress: f64,
    /// True while target is between `enter` and `leave`.
    pub is_in_view: bool,
    /// Scroll coordinate where `enter` triggers.
    pub enter_scroll_px: f64,
    /// Scroll coordinate where `leave` triggers.
    pub leave_scroll_px: f64,
}

impl ScrollTrigger {
    /// Evaluates scroll progress given current scroll offset, viewport length, target offset
    /// in content space, and target length along the active axis.
    pub fn evaluate(
        &self,
        scroll_offset: f64,
        viewport_length: f64,
        target_content_origin: f64,
        target_length: f64,
    ) -> ScrollEvaluation {
        let enter_target = self.enter.target.resolve_px(target_content_origin, target_length);
        let enter_container = self.enter.container.resolve_px(0.0, viewport_length);
        let enter_scroll_px = enter_target - enter_container;

        let leave_target = self.leave.target.resolve_px(target_content_origin, target_length);
        let leave_container = self.leave.container.resolve_px(0.0, viewport_length);
        let leave_scroll_px = leave_target - leave_container;

        let span = leave_scroll_px - enter_scroll_px;
        let raw = if span.abs() < 1e-6 {
            if scroll_offset >= enter_scroll_px {
                1.0
            } else {
                0.0
            }
        } else {
            ((scroll_offset - enter_scroll_px) / span).clamp(0.0, 1.0)
        };

        let progress = match &self.sync {
            ScrollSyncMode::Eased(ease) => ease.eval(raw),
            _ => raw,
        };
        let is_in_view = raw > 0.0 && raw < 1.0;

        ScrollEvaluation {
            progress,
            is_in_view,
            enter_scroll_px,
            leave_scroll_px,
        }
    }

    /// Applies smoothed damping toward a target scroll progress.
    pub fn step_smooth(&self, current: f64, target: f64) -> f64 {
        match self.sync {
            ScrollSyncMode::Smooth(factor) => {
                let f = factor.clamp(0.01, 1.0);
                current + (target - current) * f
            }
            _ => target,
        }
    }
}
