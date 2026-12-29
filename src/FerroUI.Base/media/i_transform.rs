pub use ferroui_rendering_contracts::media::ITransform;

use crate::media::ref_adapter::RefAdapter;
use crate::media::{CompositionResourceExt, IMutableTransform, MediaObjectExt, Transform};
use crate::reactive::IDisposable;
use crate::rendering::composition::drawing::ICompositionRenderResource;
use crate::{FerroObject, Matrix, ObjectType, Ref, Upcast};
use std::any::Any;
use std::rc::Rc;

impl MediaObjectExt for dyn ITransform {
    fn as_object(&self) -> Option<&FerroObject> {
        self.as_any().downcast_ref::<Transform>().map(|transform| transform.upcast())
    }
}

impl CompositionResourceExt for dyn ITransform {
    fn as_composition_render_resource(&self) -> Option<&dyn ICompositionRenderResource> {
        if let Some(transform) = self.as_any().downcast_ref::<Transform>() {
            return Some(transform);
        }
        #[cfg(test)]
        if let Some(res) = crate::rendering::scene_graph::test_transform_render_resource(self.as_any()) {
            return Some(res);
        }
        None
    }
}

impl<T: ObjectType + Upcast<Transform>> RefAdapter<T> {
    #[inline]
    fn transform(&self) -> &Transform {
        (*self.0).upcast()
    }
}

impl<T: ObjectType + Upcast<Transform>> ITransform for RefAdapter<T> {
    #[inline]
    fn value(&self) -> Matrix {
        self.transform().value()
    }

    fn as_any(&self) -> &dyn Any {
        self.transform()
    }

    fn as_mutable_transform(&self) -> Option<&dyn IMutableTransform> {
        Some(self)
    }

    fn reference_id(&self) -> *const () {
        RefAdapter::reference_id(self)
    }
}

impl<T: ObjectType + Upcast<Transform>> IMutableTransform for RefAdapter<T> {
    fn changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.transform().changed(move || handler()).detach()
    }
}

impl<T: ObjectType + Upcast<Transform>> From<Ref<T>> for Rc<dyn ITransform> {
    #[inline]
    fn from(value: Ref<T>) -> Self {
        Rc::new(RefAdapter(value))
    }
}

impl<T: ObjectType + Upcast<Transform>> From<&Ref<T>> for Rc<dyn ITransform> {
    #[inline]
    fn from(value: &Ref<T>) -> Self {
        Rc::new(RefAdapter(value.clone()))
    }
}
