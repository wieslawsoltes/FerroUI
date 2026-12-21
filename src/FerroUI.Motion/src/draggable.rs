//! Interactive `MotionDraggable` physics model with axis locks, bounds, grid snapping,
//! velocity tracking, and spring-settled release inertia.

use crate::spring::SpringConfig;
use serde::{Deserialize, Serialize};

/// Axis constraint for dragging.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DragAxisLock {
    #[default]
    Free,
    XOnly,
    YOnly,
}

/// Optional rectangular bounds constraining a draggable item.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DragBounds {
    pub min_x: f64,
    pub max_x: f64,
    pub min_y: f64,
    pub max_y: f64,
}

impl DragBounds {
    pub fn clamp(&self, x: f64, y: f64) -> (f64, f64) {
        (
            x.clamp(self.min_x.min(self.max_x), self.min_x.max(self.max_x)),
            y.clamp(self.min_y.min(self.max_y), self.min_y.max(self.max_y)),
        )
    }
}

/// Configuration for `MotionDraggable`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DraggableOptions {
    pub axis: DragAxisLock,
    pub bounds: Option<DragBounds>,
    pub snap_x: Option<f64>,
    pub snap_y: Option<f64>,
    pub release_spring: SpringConfig,
    /// Projection horizon (seconds) converting release velocity into target slide distance.
    pub inertia_projection_secs: f64,
}

impl Default for DraggableOptions {
    fn default() -> Self {
        Self {
            axis: DragAxisLock::Free,
            bounds: None,
            snap_x: None,
            snap_y: None,
            release_spring: SpringConfig::perceived(0.25, 420.0),
            inertia_projection_secs: 0.18,
        }
    }
}

/// Stateful draggable motion controller.
#[derive(Clone, Debug)]
pub struct MotionDraggable {
    pub options: DraggableOptions,
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    pub dragging: bool,
    settle_from: (f64, f64),
    settle_to: (f64, f64),
    settle_elapsed_ms: f64,
    settling: bool,
}

impl MotionDraggable {
    pub fn new(options: DraggableOptions) -> Self {
        Self {
            options,
            x: 0.0,
            y: 0.0,
            vx: 0.0,
            vy: 0.0,
            dragging: false,
            settle_from: (0.0, 0.0),
            settle_to: (0.0, 0.0),
            settle_elapsed_ms: 0.0,
            settling: false,
        }
    }

    pub fn begin_drag(&mut self) {
        self.dragging = true;
        self.settling = false;
        self.vx = 0.0;
        self.vy = 0.0;
    }

    pub fn update_drag(&mut self, dx: f64, dy: f64, dt_secs: f64) -> (f64, f64) {
        if !self.dragging {
            return (self.x, self.y);
        }
        let step_x = match self.options.axis {
            DragAxisLock::YOnly => 0.0,
            _ => dx,
        };
        let step_y = match self.options.axis {
            DragAxisLock::XOnly => 0.0,
            _ => dy,
        };
        let mut nx = self.x + step_x;
        let mut ny = self.y + step_y;
        if let Some(bounds) = self.options.bounds {
            let (cx, cy) = bounds.clamp(nx, ny);
            nx = cx;
            ny = cy;
        }
        let dt = dt_secs.max(0.001);
        self.vx = (nx - self.x) / dt;
        self.vy = (ny - self.y) / dt;
        self.x = nx;
        self.y = ny;
        (self.x, self.y)
    }

    /// Ends drag, projects inertia + grid snap + bounds, and initiates spring settle.
    pub fn end_drag(&mut self) -> (f64, f64) {
        self.dragging = false;
        let mut target_x = self.x + self.vx * self.options.inertia_projection_secs;
        let mut target_y = self.y + self.vy * self.options.inertia_projection_secs;
        if let Some(step) = self.options.snap_x.filter(|s| *s > 0.0) {
            target_x = (target_x / step).round() * step;
        }
        if let Some(step) = self.options.snap_y.filter(|s| *s > 0.0) {
            target_y = (target_y / step).round() * step;
        }
        if let Some(bounds) = self.options.bounds {
            let (cx, cy) = bounds.clamp(target_x, target_y);
            target_x = cx;
            target_y = cy;
        }
        self.settle_from = (self.x, self.y);
        self.settle_to = (target_x, target_y);
        self.settle_elapsed_ms = 0.0;
        self.settling = true;
        (target_x, target_y)
    }

    pub fn is_settling(&self) -> bool {
        self.settling
    }

    /// Advances release spring settling by `dt_ms`.
    pub fn tick(&mut self, dt_ms: f64) -> (f64, f64) {
        if !self.settling {
            return (self.x, self.y);
        }
        let total = self.options.release_spring.settling_duration_ms().max(1.0);
        self.settle_elapsed_ms = (self.settle_elapsed_ms + dt_ms.max(0.0)).min(total);
        let p = (self.settle_elapsed_ms / total).clamp(0.0, 1.0);
        let eased = self.options.release_spring.sample_normalized(p);
        self.x = self.settle_from.0 + (self.settle_to.0 - self.settle_from.0) * eased;
        self.y = self.settle_from.1 + (self.settle_to.1 - self.settle_from.1) * eased;
        if p >= 1.0 {
            self.x = self.settle_to.0;
            self.y = self.settle_to.1;
            self.settling = false;
        }
        (self.x, self.y)
    }
}
