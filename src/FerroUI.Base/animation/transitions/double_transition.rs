use crate::animation::animators::DoubleAnimator;
use crate::animation::{TransitionBase, TransitionSteps};
use crate::ferro_transition_class;

ferro_transition_class!(
    /// Transition class that handles properties with `f64` types.
    ///
    /// A change from or to a value that is not a number (`NaN`, the automatic size of `Width`
    /// and `Height`) is not interpolated: an interpolation with `NaN` is `NaN` for the whole
    /// duration, so the new value is taken at once, when the delay has passed.
    DoubleTransition: f64
);

transition_by_steps!(DoubleTransition: f64, |delay, from, to| {
    // Deviation (DEVIATIONS.md, Animation): upstream interpolates NaN, which is NaN for the
    // whole duration; the value that is not a number is taken at once.
    if from.is_nan() || to.is_nan() {
        return TransitionSteps::after(delay, from, to);
    }
    TransitionSteps::by(from, to, DoubleAnimator::interpolate_core)
});
