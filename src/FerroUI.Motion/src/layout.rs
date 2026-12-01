//! FLIP (First-Last-Invert-Play) `LayoutAnimator` backed by FerroUI `CompositionVisual`s.

use crate::animation::{MotionAnimation, PropertyTrack};
use crate::compositor::{start_on_visuals, CompositorBinding};
use crate::eases::MotionEase;
use crate::timer::MotionDefaults;
use crate::value::MotionValue;
use ferroui_base::rendering::composition::CompositionVisual;
use ferroui_base::Rect;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::rc::Rc;

/// Serializable layout transition metadata registered in `MotionRegistry`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LayoutTransitionSpec {
    pub id: String,
    pub root_selector: String,
    pub duration_ms: f64,
    pub ease: MotionEase,
    pub animate_scale: bool,
}

impl Default for LayoutTransitionSpec {
    fn default() -> Self {
        Self {
            id: "Layout transition".into(),
            root_selector: "Panel".into(),
            duration_ms: 450.0,
            ease: MotionEase::cubic_bezier(0.22, 1.0, 0.36, 1.0),
            animate_scale: true,
        }
    }
}

/// Computes and runs FLIP layout animations between recorded before/after element bounds.
#[derive(Clone, Debug, Default)]
pub struct LayoutAnimator {
    pub spec: LayoutTransitionSpec,
    recorded_bounds: BTreeMap<String, Rect>,
}

/// Computed FLIP delta for one moved/resized element.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlipDelta {
    pub dx: f64,
    pub dy: f64,
    pub scale_x: f64,
    pub scale_y: f64,
}

impl LayoutAnimator {
    pub fn new(id: impl Into<String>, root_selector: impl Into<String>) -> Self {
        Self {
            spec: LayoutTransitionSpec {
                id: id.into(),
                root_selector: root_selector.into(),
                ..LayoutTransitionSpec::default()
            },
            recorded_bounds: BTreeMap::new(),
        }
    }

    /// Records the "First" bounding box snapshot for each keyed item before a layout mutation.
    pub fn record(&mut self, bounds: impl IntoIterator<Item = (String, Rect)>) {
        self.recorded_bounds.clear();
        for (key, rect) in bounds {
            self.recorded_bounds.insert(key, rect);
        }
    }

    /// Computes FLIP inversion deltas against the "Last" bounds after a layout mutation.
    pub fn compute_deltas(&self, after: &BTreeMap<String, Rect>) -> BTreeMap<String, FlipDelta> {
        let mut deltas = BTreeMap::new();
        for (key, after_rect) in after {
            let Some(before_rect) = self.recorded_bounds.get(key) else {
                continue;
            };
            let dx = before_rect.x - after_rect.x;
            let dy = before_rect.y - after_rect.y;
            let scale_x = if self.spec.animate_scale && after_rect.width.abs() > 1e-3 {
                (before_rect.width / after_rect.width).clamp(0.01, 100.0)
            } else {
                1.0
            };
            let scale_y = if self.spec.animate_scale && after_rect.height.abs() > 1e-3 {
                (before_rect.height / after_rect.height).clamp(0.01, 100.0)
            } else {
                1.0
            };
            if dx.abs() > 0.1
                || dy.abs() > 0.1
                || (scale_x - 1.0).abs() > 0.005
                || (scale_y - 1.0).abs() > 0.005
            {
                deltas.insert(
                    key.clone(),
                    FlipDelta {
                        dx,
                        dy,
                        scale_x,
                        scale_y,
                    },
                );
            }
        }
        deltas
    }

    /// Builds a `MotionAnimation` that animates a single delta back to identity `(0, 0, 1, 1)`.
    pub fn build_animation_for_delta(&self, key: &str, delta: FlipDelta) -> MotionAnimation {
        let mut anim = MotionAnimation::new(format!("{}:{key}", self.spec.id), key)
            .with_duration(self.spec.duration_ms)
            .with_ease(self.spec.ease.clone());
        if delta.dx.abs() > 0.1 {
            anim.tracks.push(PropertyTrack::from_to(
                "x",
                MotionValue::Number(delta.dx),
                MotionValue::Number(0.0),
            ));
        }
        if delta.dy.abs() > 0.1 {
            anim.tracks.push(PropertyTrack::from_to(
                "y",
                MotionValue::Number(delta.dy),
                MotionValue::Number(0.0),
            ));
        }
        if (delta.scale_x - 1.0).abs() > 0.005 {
            anim.tracks.push(PropertyTrack::from_to(
                "scaleX",
                MotionValue::Number(delta.scale_x),
                MotionValue::Number(1.0),
            ));
        }
        if (delta.scale_y - 1.0).abs() > 0.005 {
            anim.tracks.push(PropertyTrack::from_to(
                "scaleY",
                MotionValue::Number(delta.scale_y),
                MotionValue::Number(1.0),
            ));
        }
        anim
    }

    /// Launches compositor FLIP animations on matching `CompositionVisual` instances.
    pub fn play_on_visuals(
        &self,
        after_bounds: &BTreeMap<String, Rect>,
        visuals: &BTreeMap<String, Rc<CompositionVisual>>,
    ) -> Vec<CompositorBinding> {
        let deltas = self.compute_deltas(after_bounds);
        let defaults = MotionDefaults::default();
        let mut bindings = Vec::new();
        for (key, delta) in deltas {
            let Some(visual) = visuals.get(&key) else {
                continue;
            };
            let anim = self.build_animation_for_delta(&key, delta);
            let binding = start_on_visuals(
                visual.compositor(),
                std::slice::from_ref(visual),
                &anim,
                &defaults,
                false,
            );
            bindings.push(binding);
        }
        bindings
    }
}
