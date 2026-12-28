use crate::animation::animators::SizeAnimator;
use crate::animation::{TransitionBase, TransitionSteps};
use crate::ferro_transition_class;
use crate::Size;

ferro_transition_class!(
    /// Transition class that handles properties with [`Size`] types.
    SizeTransition: Size
);

transition_by_steps!(SizeTransition: Size, |_, from, to| TransitionSteps::by(from, to, SizeAnimator::interpolate_core));
