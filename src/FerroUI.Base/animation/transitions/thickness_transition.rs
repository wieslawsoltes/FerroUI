use crate::animation::animators::ThicknessAnimator;
use crate::animation::{TransitionBase, TransitionSteps};
use crate::ferro_transition_class;
use crate::Thickness;

ferro_transition_class!(
    /// Transition class that handles properties with [`Thickness`] types.
    ThicknessTransition: Thickness
);

transition_by_steps!(ThicknessTransition: Thickness, |_, from, to| TransitionSteps::by(from, to, ThicknessAnimator::interpolate_core));
