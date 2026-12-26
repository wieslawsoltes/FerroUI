pub use ferroui_rendering_contracts::media::IGradientStop;

use crate::media::ref_adapter::RefAdapter;
use crate::media::{Color, GradientStop};
use crate::rendering::composition::CompositionGradientStop;
use crate::{ObjectType, Ref, Upcast};
use std::rc::Rc;

/// Extension trait providing [`CompositionGradientStop`] downcasts on [`IGradientStop`].
pub trait GradientStopCompositionExt {
    /// The stop as a [`CompositionGradientStop`], when it is one.
    fn as_composition_gradient_stop(&self) -> Option<&CompositionGradientStop>;
}

impl GradientStopCompositionExt for dyn IGradientStop {
    fn as_composition_gradient_stop(&self) -> Option<&CompositionGradientStop> {
        self.as_any().and_then(|any| any.downcast_ref::<CompositionGradientStop>())
    }
}

impl<T: ObjectType + Upcast<GradientStop>> IGradientStop for RefAdapter<T> {
    #[inline]
    fn color(&self) -> Color {
        Upcast::<GradientStop>::upcast(&*self.0).color()
    }

    #[inline]
    fn offset(&self) -> f64 {
        Upcast::<GradientStop>::upcast(&*self.0).offset()
    }
}

impl<T: ObjectType + Upcast<GradientStop>> From<Ref<T>> for Rc<dyn IGradientStop> {
    #[inline]
    fn from(value: Ref<T>) -> Self {
        Rc::new(RefAdapter(value))
    }
}
