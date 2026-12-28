use crate::animation::animators::CornerRadiusAnimator;
use crate::animation::{TransitionBase, TransitionSteps};
use crate::ferro_transition_class;
use crate::CornerRadius;

ferro_transition_class!(
    /// Transition class that handles properties with [`CornerRadius`] types.
    CornerRadiusTransition: CornerRadius
);

transition_by_steps!(CornerRadiusTransition: CornerRadius, |_, from, to| TransitionSteps::by(from, to, CornerRadiusAnimator::interpolate_core));
