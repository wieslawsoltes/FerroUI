//! Easing functions: curves that map the linear progress of an animation or
//! transition to the progress that is actually applied.

mod spline_easing;

pub use ferroui_compositor::easings::{
    BackEaseIn, BackEaseInOut, BackEaseOut, BounceEaseIn, BounceEaseInOut, BounceEaseOut, CircularEaseIn,
    CircularEaseInOut, CircularEaseOut, CubicEaseIn, CubicEaseInOut, CubicEaseOut, Easing, ElasticEaseIn,
    ElasticEaseInOut, ElasticEaseOut, ExponentialEaseIn, ExponentialEaseInOut, ExponentialEaseOut, IEasing,
    LinearEasing, QuadraticEaseIn, QuadraticEaseInOut, QuadraticEaseOut, QuarticEaseIn, QuarticEaseInOut,
    QuarticEaseOut, QuinticEaseIn, QuinticEaseInOut, QuinticEaseOut, SharedEasing, SharedSplineEasing, SineEaseIn,
    SineEaseInOut, SineEaseOut, SpringEasing,
};
pub use spline_easing::SplineEasing;
pub(crate) use spline_easing::SPLINE_EASING_PARSE_HOOKS;
