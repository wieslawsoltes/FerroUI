use crate::animation::animators::PointAnimator;
use crate::animation::{TransitionBase, TransitionSteps};
use crate::ferro_transition_class;
use crate::Point;

ferro_transition_class!(
    /// Transition class that handles properties with [`Point`] types.
    PointTransition: Point
);

transition_by_steps!(PointTransition: Point, |_, from, to| TransitionSteps::by(from, to, PointAnimator::interpolate_core));
