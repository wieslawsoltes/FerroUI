use crate::animation::animators::ColorAnimator;
use crate::animation::{TransitionBase, TransitionSteps};
use crate::ferro_transition_class;
use crate::media::Color;

ferro_transition_class!(
    /// Transition class that handles properties with [`Color`] types.
    ColorTransition: Color
);

transition_by_steps!(ColorTransition: Color, |_, from, to| TransitionSteps::by(from, to, ColorAnimator::interpolate_core));
