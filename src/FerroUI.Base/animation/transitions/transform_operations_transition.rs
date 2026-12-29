use crate::animation::{TransitionBase, TransitionSteps};
use crate::ferro_transition_class;
use crate::media::transformation::TransformOperations;
use crate::media::ITransform;
use std::rc::Rc;

ferro_transition_class!(
    /// Transition class that handles transform properties whose values are
    /// transform operation lists. Any other transform is treated as the
    /// identity.
    TransformOperationsTransition: Option<Rc<dyn ITransform>>
);

type TransformValue = Option<Rc<dyn ITransform>>;

transition_by_steps!(TransformOperationsTransition: TransformValue, |_, from, to| {
    TransitionSteps::by(operations_of(from), operations_of(to), between)
});

/// The transform when it is a list of operations, and the identity for any other.
fn operations_of(value: TransformValue) -> TransformValue {
    let is_list = value.as_ref().is_some_and(|transform| transform.as_any().is::<TransformOperations>());
    if is_list { value } else { Some(TransformOperations::identity()) }
}

/// The list between two of [`operations_of`]; the other one from the middle on where their matrices cannot be interpolated.
fn between(progress: f64, from: &TransformValue, to: &TransformValue) -> TransformValue {
    fn list(value: &TransformValue) -> Option<&TransformOperations> {
        value.as_ref()?.as_any().downcast_ref()
    }
    let (Some(old), Some(new)) = (list(from), list(to)) else { return to.clone() };
    match TransformOperations::try_interpolate(old, new, progress, std::marker::PhantomData) {
        Some(value) => Some(value),
        None if progress < 0.5 => from.clone(),
        None => to.clone(),
    }
}
