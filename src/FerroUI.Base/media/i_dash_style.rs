pub use ferroui_rendering_contracts::media::IDashStyle;

use crate::media::immutable::ImmutableDashStyle;
use crate::media::ref_adapter::RefAdapter;
use crate::media::{DashStyle, MediaObjectExt};
use crate::{FerroObject, ObjectType, Ref, Upcast};
use std::any::Any;
use std::rc::Rc;

impl MediaObjectExt for dyn IDashStyle {
    fn as_object(&self) -> Option<&FerroObject> {
        self.as_any().downcast_ref::<DashStyle>().map(|dash| dash.upcast())
    }
}

impl<T: ObjectType + Upcast<DashStyle>> IDashStyle for RefAdapter<T> {
    fn dashes(&self) -> Option<Vec<f64>> {
        Upcast::<DashStyle>::upcast(&*self.0).dashes().map(|dashes| dashes.to_vec())
    }

    #[inline]
    fn offset(&self) -> f64 {
        Upcast::<DashStyle>::upcast(&*self.0).offset()
    }

    fn as_any(&self) -> &dyn Any {
        Upcast::<DashStyle>::upcast(&*self.0)
    }

    fn into_immutable_dash_style(self: Rc<Self>) -> Rc<ImmutableDashStyle> {
        Rc::new(Upcast::<DashStyle>::upcast(&*self.0).to_immutable())
    }

    fn reference_id(&self) -> *const () {
        RefAdapter::reference_id(self)
    }
}

impl<T: ObjectType + Upcast<DashStyle>> From<Ref<T>> for Rc<dyn IDashStyle> {
    #[inline]
    fn from(value: Ref<T>) -> Self {
        Rc::new(RefAdapter(value))
    }
}

impl<T: ObjectType + Upcast<DashStyle>> From<&Ref<T>> for Rc<dyn IDashStyle> {
    #[inline]
    fn from(value: &Ref<T>) -> Self {
        Rc::new(RefAdapter(value.clone()))
    }
}
