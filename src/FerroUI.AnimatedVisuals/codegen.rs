//! What the ported animated visuals are written against: the composition types they build and the
//! few helpers their generated code calls (`scripts/animated-visuals/port_lottiegen.py`).
//!
//! An animated visual of WinUI (LottieGen's output) builds a tree of composition objects once:
//! container and shape visuals, container and sprite shapes, path and ellipse geometries, colour
//! brushes, and key frame and expression animations bound to the `Progress` property of the root
//! visual. The ports here build the same tree on FerroUI's compositor; each frame the compositor
//! evaluates the animations and draws the shapes on the GPU path of the backend (Skia or Vello).
//! Nothing is drawn by the CPU and nothing is rebuilt per frame.
//!
//! An application that ports a visual of its own with the script uses this module the same way
//! (`--crate-path ferroui_animated_visuals`).

pub use ferroui_base::media::Color;
pub use ferroui_base::numerics::{Vector2, Vector3};
pub use ferroui_base::rendering::composition::animations::{
    CubicBezierEasingFunction, LinearEasingFunction, StepEasingFunction,
};
pub use ferroui_base::rendering::composition::{
    AsCompositionObject, CompositionPath, CompositionPropertySet, CompositionStrokeCap,
    CompositionStrokeLineJoin, CompositionVisual, Compositor, ICompositionObjectAnimations,
};
pub use ferroui_base::{Matrix, Vector, Vector3D};
pub use std::rc::Rc;

use ferroui_base::animation::easings::{Easing, IEasing};
use std::time::Duration;

/// The path of the path data `data` (the path mini-language, `F1` for the non-zero fill rule).
///
/// # Panics
///
/// When `data` is not path data: the ported visuals are generated, so this is a bug of the port.
pub fn path(data: &str) -> CompositionPath {
    CompositionPath::parse(data).expect("the path data of a ported visual is valid")
}

/// A cubic Bézier easing with the control points `(x1, y1)` and `(x2, y2)`.
pub fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32) -> Rc<CubicBezierEasingFunction> {
    Rc::new(CubicBezierEasingFunction::new(Vector2::new(x1, y1), Vector2::new(x2, y2)))
}

/// A step easing with one step, to be configured (`IsInitialStepSingleFrame`, ...).
pub fn step_easing() -> Rc<StepEasingFunction> {
    Rc::new(StepEasingFunction::new())
}

/// The linear easing.
pub fn linear_easing() -> Rc<LinearEasingFunction> {
    Rc::new(LinearEasingFunction::new())
}

/// The easing handle of a shared easing, for an expression key frame.
pub fn easing(easing: Rc<dyn IEasing>) -> Easing {
    Easing::from_rc(easing)
}

/// A duration of `ticks` ticks of 100 nanoseconds (a `TimeSpan` of .NET).
pub fn ticks(ticks: i64) -> Duration {
    Duration::from_nanos(ticks.max(0) as u64 * 100)
}

/// The property set of a composition object (`CompositionObject.Properties`).
pub fn properties(object: &dyn AsCompositionObject) -> Rc<CompositionPropertySet> {
    object.as_composition_object().properties()
}

/// A colour as the `Vector4` an animated visual keeps it in (R, G, B, A from 0 to 255), as the
/// theme properties of LottieGen's sources keep their colours.
pub fn color_as_vector4(color: Color) -> ferroui_base::numerics::Vector4 {
    ferroui_base::numerics::Vector4::new(color.r as f32, color.g as f32, color.b as f32, color.a as f32)
}
