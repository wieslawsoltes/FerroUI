pub use ferroui_rendering_contracts::media::IPen;

use crate::media::immutable::ImmutablePen;
use crate::media::ref_adapter::RefAdapter;
use crate::media::{CompositionResourceExt, IBrush, IDashStyle, MediaObjectExt, Pen, PenLineCap, PenLineJoin};
use crate::rendering::composition::drawing::ICompositionRenderResource;
use crate::{FerroObject, ObjectType, Ref, Upcast};
use std::any::Any;
use std::rc::Rc;

impl MediaObjectExt for dyn IPen {
    fn as_object(&self) -> Option<&FerroObject> {
        self.as_any().downcast_ref::<Pen>().map(|pen| pen.upcast())
    }
}

impl CompositionResourceExt for dyn IPen {
    fn as_composition_render_resource(&self) -> Option<&dyn ICompositionRenderResource> {
        if let Some(pen) = self.as_any().downcast_ref::<Pen>() {
            return Some(pen);
        }
        #[cfg(test)]
        if let Some(res) = crate::rendering::scene_graph::test_pen_render_resource(self.as_any()) {
            return Some(res);
        }
        None
    }
}

impl<T: ObjectType + Upcast<Pen>> IPen for RefAdapter<T> {
    fn brush(&self) -> Option<Rc<dyn IBrush>> {
        Upcast::<Pen>::upcast(&*self.0).brush()
    }

    fn dash_style(&self) -> Option<Rc<dyn IDashStyle>> {
        Upcast::<Pen>::upcast(&*self.0).dash_style()
    }

    #[inline]
    fn line_cap(&self) -> PenLineCap {
        Upcast::<Pen>::upcast(&*self.0).line_cap()
    }

    #[inline]
    fn line_join(&self) -> PenLineJoin {
        Upcast::<Pen>::upcast(&*self.0).line_join()
    }

    #[inline]
    fn miter_limit(&self) -> f64 {
        Upcast::<Pen>::upcast(&*self.0).miter_limit()
    }

    #[inline]
    fn thickness(&self) -> f64 {
        Upcast::<Pen>::upcast(&*self.0).thickness()
    }

    fn as_any(&self) -> &dyn Any {
        Upcast::<Pen>::upcast(&*self.0)
    }

    fn into_immutable_pen(self: Rc<Self>) -> Rc<ImmutablePen> {
        Rc::new(Upcast::<Pen>::upcast(&*self.0).to_immutable())
    }

    fn reference_id(&self) -> *const () {
        RefAdapter::reference_id(self)
    }
}

impl<T: ObjectType + Upcast<Pen>> From<Ref<T>> for Rc<dyn IPen> {
    #[inline]
    fn from(value: Ref<T>) -> Self {
        Rc::new(RefAdapter(value))
    }
}

impl<T: ObjectType + Upcast<Pen>> From<&Ref<T>> for Rc<dyn IPen> {
    #[inline]
    fn from(value: &Ref<T>) -> Self {
        Rc::new(RefAdapter(value.clone()))
    }
}
