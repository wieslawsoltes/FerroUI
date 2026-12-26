pub use ferroui_rendering_contracts::media::IExperimentalAcrylicMaterial;

use crate::media::ref_adapter::RefAdapter;
use crate::media::{
    AcrylicBackgroundSource, Color, ExperimentalAcrylicMaterial, IMutableExperimentalAcrylicMaterial, MediaObjectExt,
};
use crate::{FerroObject, ObjectType, Ref, Upcast};
use std::any::Any;
use std::rc::Rc;

impl MediaObjectExt for dyn IExperimentalAcrylicMaterial {
    fn as_object(&self) -> Option<&FerroObject> {
        self.as_any().downcast_ref::<ExperimentalAcrylicMaterial>().map(|m| m.upcast())
    }
}

impl<T: ObjectType + Upcast<ExperimentalAcrylicMaterial>> RefAdapter<T> {
    #[inline]
    fn material(&self) -> &ExperimentalAcrylicMaterial {
        (*self.0).upcast()
    }
}

impl<T: ObjectType + Upcast<ExperimentalAcrylicMaterial>> IExperimentalAcrylicMaterial for RefAdapter<T> {
    #[inline]
    fn background_source(&self) -> AcrylicBackgroundSource {
        self.material().background_source()
    }

    #[inline]
    fn tint_color(&self) -> Color {
        self.material().effective_tint_color()
    }

    #[inline]
    fn tint_opacity(&self) -> f64 {
        self.material().tint_opacity()
    }

    #[inline]
    fn material_color(&self) -> Color {
        self.material().effective_luminosity_color()
    }

    #[inline]
    fn fallback_color(&self) -> Color {
        self.material().fallback_color()
    }

    fn as_any(&self) -> &dyn Any {
        self.material()
    }

    fn as_mutable_material(&self) -> Option<&dyn IMutableExperimentalAcrylicMaterial> {
        Some(self)
    }

    fn reference_id(&self) -> *const () {
        RefAdapter::reference_id(self)
    }
}

impl<T: ObjectType + Upcast<ExperimentalAcrylicMaterial>> IMutableExperimentalAcrylicMaterial for RefAdapter<T> {
    fn to_immutable(&self) -> Rc<dyn IExperimentalAcrylicMaterial> {
        Rc::new(crate::media::ImmutableExperimentalAcrylicMaterial::new(self))
    }
}

impl<T: ObjectType + Upcast<ExperimentalAcrylicMaterial>> From<Ref<T>> for Rc<dyn IExperimentalAcrylicMaterial> {
    #[inline]
    fn from(value: Ref<T>) -> Self {
        Rc::new(RefAdapter(value))
    }
}

impl<T: ObjectType + Upcast<ExperimentalAcrylicMaterial>> From<&Ref<T>> for Rc<dyn IExperimentalAcrylicMaterial> {
    #[inline]
    fn from(value: &Ref<T>) -> Self {
        Rc::new(RefAdapter(value.clone()))
    }
}
