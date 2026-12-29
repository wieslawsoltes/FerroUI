use crate::animation::AnimatorKeyFrame;
use crate::media::transformation::TransformOperations;
use crate::media::ITransform;
use crate::Ref;
use std::rc::Rc;

/// Interpolates transform operation lists.
///
/// The operations used by
/// [`TransformOperationsTransition`](crate::animation::TransformOperationsTransition).
#[derive(Default)]
pub struct TransformOperationsAnimator;

impl TransformOperationsAnimator {
    pub fn new() -> Self {
        Self
    }

    /// Interpolates between two operation lists using the specified
    /// progress.
    pub fn interpolate(
        &self,
        progress: f64,
        old_value: &Rc<TransformOperations>,
        new_value: &Rc<TransformOperations>,
    ) -> Rc<TransformOperations> {
        TransformOperations::interpolate(old_value, new_value, progress)
    }

    /// Validates a key frame: its value must be an operation list.
    pub fn validate(&self, item: &Ref<AnimatorKeyFrame>) {
        let valid = item.with_value(|value| {
            value
                .and_then(|value| value.downcast_ref::<Option<Rc<dyn ITransform>>>())
                .and_then(|value| value.as_ref())
                .is_some_and(|value| value.as_any().is::<TransformOperations>())
        });
        if !valid {
            crate::refuse!(State, return, "{} must have a value of type TransformOperations.", **item);
        }
    }
}
