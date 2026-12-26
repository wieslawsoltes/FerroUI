//! Pure animation math and timing primitives shared by `ferroui-compositor` and `ferroui-base`.

mod easing_utils;
mod key_spline_solver;
mod playback_direction;

pub use easing_utils::{BounceEaseUtils, EasingUtils};
pub use key_spline_solver::KeySplineSolver;
pub use playback_direction::PlaybackDirection;
