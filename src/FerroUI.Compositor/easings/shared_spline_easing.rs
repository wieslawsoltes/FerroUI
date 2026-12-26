use ferroui_platform_core::animation::KeySplineSolver;
use ferroui_windowing_contracts::easing::{IEasing, SharedEasing};
use std::sync::{Arc, Mutex};

/// A spline easing with fixed cubic Bezier control points, safe to share across
/// threads and usable without UI-layer `KeySpline` objects.
pub struct SharedSplineEasing {
    control_points: [f64; 4],
    solver: Mutex<KeySplineSolver>,
}

impl SharedSplineEasing {
    /// Creates a cubic Bezier easing with control points `(x1, y1)` and `(x2, y2)`.
    pub fn new(x1: f64, y1: f64, x2: f64, y2: f64) -> Self {
        Self {
            control_points: [x1, y1, x2, y2],
            solver: Mutex::new(KeySplineSolver::new(x1, y1, x2, y2)),
        }
    }
}

impl IEasing for SharedSplineEasing {
    fn to_shared(&self) -> Arc<SharedEasing> {
        let [x1, y1, x2, y2] = self.control_points;
        Arc::new(SharedSplineEasing::new(x1, y1, x2, y2))
    }

    fn ease(&self, progress: f64) -> f64 {
        self.solver.lock().unwrap().get_spline_progress(progress)
    }
}
