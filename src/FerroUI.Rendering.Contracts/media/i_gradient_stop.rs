use crate::media::Color;
use std::any::Any;

/// Describes the location and color of a transition point in a gradient.
pub trait IGradientStop: 'static {
    /// The gradient stop color.
    fn color(&self) -> Color;

    /// The gradient stop offset.
    fn offset(&self) -> f64;

    /// The implementing value, for optional downcasts to concrete stop types.
    fn as_any(&self) -> Option<&dyn Any> {
        None
    }

    /// Whether the stop is an [`ImmutableGradientStop`](crate::media::immutable::ImmutableGradientStop)
    /// (the `as ImmutableGradientStop` test of upstream).
    fn is_immutable_gradient_stop(&self) -> bool {
        false
    }
}
