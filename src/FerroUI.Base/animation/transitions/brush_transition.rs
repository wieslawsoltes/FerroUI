use crate::animation::animators::{GradientBrushAnimator, ISolidColorBrushAnimator};
use crate::animation::{TransitionBase, TransitionSteps};
use crate::ferro_transition_class;
use crate::media::IBrush;
use std::rc::Rc;

ferro_transition_class!(
    /// Transition class that handles brush properties.
    ///
    /// Only values of solid color and gradient brushes can be transitioned.
    BrushTransition: Option<Rc<dyn IBrush>>
);

type Brush = Option<Rc<dyn IBrush>>;

transition_by_steps!(BrushTransition: Brush, |_, from, to| {
    let (Some(old_brush), Some(new_brush)) = (&from, &to) else { return TransitionSteps::half_way(from, to) };

    match (old_brush.as_gradient_brush(), new_brush.as_gradient_brush()) {
        (Some(_), Some(_)) => TransitionSteps::by(from, to, GradientBrushAnimator::interpolate_core),
        (Some(_), None) => {
            let Some(solid) = new_brush.as_solid_color_brush() else { return TransitionSteps::half_way(from, to) };
            let converted = GradientBrushAnimator::convert_solid_color_brush_to_gradient(&**old_brush, solid);
            TransitionSteps::by(from, Some(converted), GradientBrushAnimator::interpolate_core)
        }
        (None, Some(_)) => {
            let Some(solid) = old_brush.as_solid_color_brush() else { return TransitionSteps::half_way(from, to) };
            let converted = GradientBrushAnimator::convert_solid_color_brush_to_gradient(&**new_brush, solid);
            TransitionSteps::by(Some(converted), to, GradientBrushAnimator::interpolate_core)
        }
        (None, None) if old_brush.as_solid_color_brush().is_some() && new_brush.as_solid_color_brush().is_some() => {
            TransitionSteps::by(from, to, ISolidColorBrushAnimator::interpolate_core)
        }
        (None, None) => TransitionSteps::half_way(from, to),
    }
});
