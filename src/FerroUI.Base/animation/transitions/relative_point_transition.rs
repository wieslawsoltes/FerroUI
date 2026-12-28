use crate::animation::animators::RelativePointAnimator;
use crate::animation::{TransitionBase, TransitionSteps};
use crate::ferro_transition_class;
use crate::RelativePoint;

ferro_transition_class!(
    /// Transition class that handles properties with [`RelativePoint`] types.
    RelativePointTransition: RelativePoint
);

transition_by_steps!(RelativePointTransition: RelativePoint, |_, from, to| TransitionSteps::by(from, to, RelativePointAnimator::interpolate_core));
