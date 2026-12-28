use crate::animation::animators::FloatAnimator;
use crate::animation::{TransitionBase, TransitionSteps};
use crate::ferro_transition_class;

ferro_transition_class!(
    /// Transition class that handles properties with `f32` types.
    FloatTransition: f32
);

transition_by_steps!(FloatTransition: f32, |_, from, to| TransitionSteps::by(from, to, FloatAnimator::interpolate_core));
