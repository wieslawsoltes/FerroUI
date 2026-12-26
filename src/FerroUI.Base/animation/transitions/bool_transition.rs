use crate::animation::animators::BoolAnimator;
use crate::animation::{TransitionBase, TransitionSteps};
use crate::ferro_transition_class;

ferro_transition_class!(
    /// Transition class that handles properties with `bool` types.
    BoolTransition: bool
);

transition_by_steps!(BoolTransition: bool, |_, from, to| TransitionSteps::by(from, to, BoolAnimator::interpolate_core));
