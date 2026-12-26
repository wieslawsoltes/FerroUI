use crate::animation::animators::VectorAnimator;
use crate::animation::{TransitionBase, TransitionSteps};
use crate::ferro_transition_class;
use crate::Vector;

ferro_transition_class!(
    /// Transition class that handles properties with [`Vector`] types.
    VectorTransition: Vector
);

transition_by_steps!(VectorTransition: Vector, |_, from, to| TransitionSteps::by(from, to, VectorAnimator::interpolate_core));
