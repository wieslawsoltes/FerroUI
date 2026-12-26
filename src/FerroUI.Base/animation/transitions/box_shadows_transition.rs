use crate::animation::animators::BoxShadowsAnimator;
use crate::animation::{TransitionBase, TransitionSteps};
use crate::ferro_transition_class;
use crate::media::BoxShadows;

ferro_transition_class!(
    /// Transition class that handles properties with [`BoxShadows`] types.
    BoxShadowsTransition: BoxShadows
);

transition_by_steps!(BoxShadowsTransition: BoxShadows, |_, from, to| TransitionSteps::by(from, to, BoxShadowsAnimator::interpolate_core));
