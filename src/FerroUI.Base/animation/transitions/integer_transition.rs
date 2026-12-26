use crate::animation::animators::Int32Animator;
use crate::animation::{TransitionBase, TransitionSteps};
use crate::ferro_transition_class;

ferro_transition_class!(
    /// Transition class that handles properties with `i32` types.
    IntegerTransition: i32
);

transition_by_steps!(IntegerTransition: i32, |_, from, to| TransitionSteps::by(from, to, Int32Animator::interpolate_core));
