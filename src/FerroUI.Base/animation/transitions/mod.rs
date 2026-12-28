//! The transition classes for the built-in value types.

/// Implements [`Transition`](crate::animation::Transition) for a class by its steps from one value to another.
macro_rules! transition_by_steps {
    ($name:ident : $value:ty, $steps:expr) => {
        impl $crate::animation::Transition<$value> for $name {
            const STEPS: Option<$crate::animation::StepsOf<$value>> = Some($steps);

            fn do_transition(
                this: &Self,
                progress: ::std::rc::Rc<dyn $crate::reactive::IObservable<f64>>,
                old_value: $value,
                new_value: $value,
            ) -> ::std::rc::Rc<dyn $crate::reactive::IObservable<$value>> {
                $crate::animation::observe_steps(this, $steps, progress, old_value, new_value)
            }
        }
    };
}

mod bool_transition;
mod box_shadows_transition;
mod brush_transition;
mod color_transition;
mod corner_radius_transition;
mod double_transition;
mod effect_transition;
mod float_transition;
mod font_variation_settings_transition;
mod integer_transition;
mod point_transition;
mod relative_point_transition;
mod rotate_3d_transition;
mod size_transition;
mod solid_color_brush_transition;
mod thickness_transition;
mod transform_operations_transition;
mod vector_transition;

pub use bool_transition::BoolTransition;
pub use box_shadows_transition::BoxShadowsTransition;
pub use brush_transition::BrushTransition;
pub use color_transition::ColorTransition;
pub use corner_radius_transition::CornerRadiusTransition;
pub use double_transition::DoubleTransition;
pub use effect_transition::EffectTransition;
pub use float_transition::FloatTransition;
pub use font_variation_settings_transition::FontVariationSettingsTransition;
pub use integer_transition::IntegerTransition;
pub use point_transition::PointTransition;
pub use relative_point_transition::RelativePointTransition;
pub use rotate_3d_transition::Rotate3DTransition;
pub use size_transition::SizeTransition;
pub use solid_color_brush_transition::SolidColorBrushTransition;
pub use thickness_transition::ThicknessTransition;
pub use transform_operations_transition::TransformOperationsTransition;
pub use vector_transition::VectorTransition;
