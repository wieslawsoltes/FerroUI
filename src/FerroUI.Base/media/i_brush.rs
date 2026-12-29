pub use ferroui_rendering_contracts::media::IBrush;

use crate::media::immutable::{
    IConicGradientBrushSource, IGradientBrushSource, ILinearGradientBrushSource, IRadialGradientBrushSource,
    ImmutableGradientStop,
};
use crate::media::ref_adapter::RefAdapter;
use crate::media::{
    Brush, Color, ConicGradientBrush, DrawingBrush, GradientBrush, GradientSpreadMethod, IConicGradientBrush,
    IGradientBrush, IGradientStop, IImageBrush, IImmutableBrush, ILinearGradientBrush, IMutableBrush,
    IRadialGradientBrush, ISceneBrush, ISolidColorBrush, ITileBrush, ITransform, ImageBrush, LinearGradientBrush,
    RadialGradientBrush, SolidColorBrush, TileBrush, VisualBrush,
};
pub use ferroui_compositor::BrushCompositionExt;
use crate::rendering::composition::drawing::ICompositionRenderResource;
use crate::{FerroObject, ObjectType, Ref, RelativePoint, RelativeScalar, Upcast};
use std::any::Any;
use std::rc::Rc;

/// Extension trait providing [`FerroObject`] downcasts for media interface trait objects.
pub trait MediaObjectExt {
    /// The mutable [`FerroObject`] behind the media interface handle, when it is one.
    fn as_object(&self) -> Option<&FerroObject>;
}

/// Extension trait providing [`ICompositionRenderResource`] downcasts for media interface trait objects.
pub trait CompositionResourceExt {
    /// The composition render resource behind the object, when it has server-side counterparts.
    fn as_composition_render_resource(&self) -> Option<&dyn ICompositionRenderResource>;
}

impl MediaObjectExt for dyn IBrush {
    fn as_object(&self) -> Option<&FerroObject> {
        self.as_any().downcast_ref::<Brush>().map(|brush| brush.upcast())
    }
}

impl CompositionResourceExt for dyn IBrush {
    fn as_composition_render_resource(&self) -> Option<&dyn ICompositionRenderResource> {
        if let Some(brush) = self.as_any().downcast_ref::<Brush>() {
            return brush.factory().map(|_| brush as &dyn ICompositionRenderResource);
        }
        #[cfg(test)]
        if let Some(res) = crate::rendering::scene_graph::test_brush_render_resource(self.as_any()) {
            return Some(res);
        }
        None
    }
}

fn resolve_brush_resource(brush: &dyn IBrush) -> Option<&dyn ICompositionRenderResource> {
    brush.as_composition_render_resource()
}

fn resolve_pen_resource(pen: &dyn crate::media::IPen) -> Option<&dyn ICompositionRenderResource> {
    pen.as_composition_render_resource()
}

fn resolve_transform_resource(transform: &dyn ITransform) -> Option<&dyn ICompositionRenderResource> {
    transform.as_composition_render_resource()
}

pub(crate) static MUTABLE_RESOURCE_HOOKS: ferroui_compositor::MutableResourceHooks =
    ferroui_compositor::MutableResourceHooks {
        brush_render_resource: resolve_brush_resource,
        pen_render_resource: resolve_pen_resource,
        transform_render_resource: resolve_transform_resource,
    };

impl<T: ObjectType + Upcast<Brush>> RefAdapter<T> {
    #[inline]
    fn brush(&self) -> &Brush {
        (*self.0).upcast()
    }

    /// The brush for who asks for the colors it has now ([`Brush::is_read`]).
    #[inline]
    fn read(&self) -> Option<&Self> {
        self.brush().is_read();
        Some(self)
    }
}

impl<T: ObjectType + Upcast<Brush>> IBrush for RefAdapter<T> {
    #[inline]
    fn opacity(&self) -> f64 {
        self.brush().opacity()
    }

    #[inline]
    fn transform(&self) -> Option<Rc<dyn ITransform>> {
        self.brush().transform()
    }

    #[inline]
    fn transform_origin(&self) -> RelativePoint {
        self.brush().transform_origin()
    }

    #[inline]
    fn relative_transform(&self) -> Option<Rc<dyn ITransform>> {
        self.brush().relative_transform()
    }

    fn as_any(&self) -> &dyn Any {
        self.brush()
    }

    fn as_solid_color_brush(&self) -> Option<&dyn ISolidColorBrush> {
        if self.object().is::<SolidColorBrush>() {
            self.read().map(|brush| brush as _)
        } else {
            None
        }
    }

    fn fallback_color(&self) -> Option<Color> {
        self.object()
            .downcast_ref::<crate::media::XamlCompositionBrushBase>()
            .map(|xaml| xaml.fallback_color())
    }

    fn as_gradient_brush(&self) -> Option<&dyn IGradientBrush> {
        if self.object().is::<GradientBrush>() {
            self.read().map(|brush| brush as _)
        } else {
            None
        }
    }

    fn as_linear_gradient_brush(&self) -> Option<&dyn ILinearGradientBrush> {
        if self.object().is::<LinearGradientBrush>() { Some(self) } else { None }
    }

    fn as_radial_gradient_brush(&self) -> Option<&dyn IRadialGradientBrush> {
        if self.object().is::<RadialGradientBrush>() { Some(self) } else { None }
    }

    fn as_conic_gradient_brush(&self) -> Option<&dyn IConicGradientBrush> {
        if self.object().is::<ConicGradientBrush>() { Some(self) } else { None }
    }

    fn as_tile_brush(&self) -> Option<&dyn ITileBrush> {
        if self.object().is::<TileBrush>() { Some(self) } else { None }
    }

    fn as_image_brush(&self) -> Option<&dyn IImageBrush> {
        if self.object().is::<ImageBrush>() { Some(self) } else { None }
    }

    fn as_scene_brush(&self) -> Option<&dyn ISceneBrush> {
        if self.object().is::<VisualBrush>() || self.object().is::<DrawingBrush>() { Some(self) } else { None }
    }

    fn as_mutable_brush(&self) -> Option<&dyn IMutableBrush> {
        if self.object().is::<SolidColorBrush>()
            || self.object().is::<GradientBrush>()
            || self.object().is::<ImageBrush>()
        {
            Some(self)
        } else {
            None
        }
    }

    fn reference_id(&self) -> *const () {
        RefAdapter::reference_id(self)
    }
}

impl<T: ObjectType + Upcast<Brush>> ISolidColorBrush for RefAdapter<T> {
    #[inline]
    fn color(&self) -> Color {
        self.class::<SolidColorBrush>().color()
    }
}

impl<T: ObjectType + Upcast<Brush>> IGradientBrush for RefAdapter<T> {
    fn gradient_stops(&self) -> Vec<Rc<dyn IGradientStop>> {
        self.class::<GradientBrush>().gradient_stops().iter().map(Into::into).collect()
    }

    #[inline]
    fn spread_method(&self) -> GradientSpreadMethod {
        self.class::<GradientBrush>().spread_method()
    }
}

impl<T: ObjectType + Upcast<Brush>> ILinearGradientBrush for RefAdapter<T> {
    #[inline]
    fn start_point(&self) -> RelativePoint {
        self.class::<LinearGradientBrush>().start_point()
    }

    #[inline]
    fn end_point(&self) -> RelativePoint {
        self.class::<LinearGradientBrush>().end_point()
    }
}

impl<T: ObjectType + Upcast<Brush>> IRadialGradientBrush for RefAdapter<T> {
    #[inline]
    fn center(&self) -> RelativePoint {
        self.class::<RadialGradientBrush>().center()
    }

    #[inline]
    fn gradient_origin(&self) -> RelativePoint {
        self.class::<RadialGradientBrush>().gradient_origin()
    }

    #[inline]
    fn radius_x(&self) -> RelativeScalar {
        self.class::<RadialGradientBrush>().radius_x()
    }

    #[inline]
    fn radius_y(&self) -> RelativeScalar {
        self.class::<RadialGradientBrush>().radius_y()
    }
}

impl<T: ObjectType + Upcast<Brush>> IConicGradientBrush for RefAdapter<T> {
    #[inline]
    fn center(&self) -> RelativePoint {
        self.class::<ConicGradientBrush>().center()
    }

    #[inline]
    fn angle(&self) -> f64 {
        self.class::<ConicGradientBrush>().angle()
    }
}

impl<T: ObjectType + Upcast<Brush>> IMutableBrush for RefAdapter<T> {
    fn to_immutable(&self) -> Rc<dyn IImmutableBrush> {
        self.brush().is_read();
        let object = self.object();
        if let Some(solid) = object.downcast_ref::<SolidColorBrush>() {
            solid.to_immutable()
        } else if let Some(image) = object.downcast_ref::<ImageBrush>() {
            image.to_immutable()
        } else {
            self.class::<GradientBrush>().to_immutable()
        }
    }
}

impl<T: ObjectType + Upcast<Brush>> From<Ref<T>> for Rc<dyn IBrush> {
    #[inline]
    fn from(value: Ref<T>) -> Self {
        Rc::new(RefAdapter(value))
    }
}

impl<T: ObjectType + Upcast<Brush>> From<&Ref<T>> for Rc<dyn IBrush> {
    #[inline]
    fn from(value: &Ref<T>) -> Self {
        Rc::new(RefAdapter(value.clone()))
    }
}

// --- IGradientBrushSource impls for mutable GradientBrush classes and their Ref<T> handles ---

macro_rules! impl_gradient_source_for_class {
    ($ty:ty) => {
        impl IGradientBrushSource for $ty {
            fn source_gradient_stops(&self) -> Vec<ImmutableGradientStop> {
                let g: &GradientBrush = self.upcast();
                g.gradient_stops().to_immutable()
            }
            fn source_opacity(&self) -> f64 {
                let g: &GradientBrush = self.upcast();
                g.opacity()
            }
            fn source_transform(&self) -> Option<Rc<dyn ITransform>> {
                let g: &GradientBrush = self.upcast();
                g.transform()
            }
            fn source_transform_origin(&self) -> RelativePoint {
                let g: &GradientBrush = self.upcast();
                g.transform_origin()
            }
            fn source_spread_method(&self) -> GradientSpreadMethod {
                let g: &GradientBrush = self.upcast();
                g.spread_method()
            }
            fn source_relative_transform(&self) -> Option<Rc<dyn ITransform>> {
                let g: &GradientBrush = self.upcast();
                g.relative_transform()
            }
        }
    };
}

impl_gradient_source_for_class!(GradientBrush);
impl_gradient_source_for_class!(LinearGradientBrush);
impl_gradient_source_for_class!(RadialGradientBrush);
impl_gradient_source_for_class!(ConicGradientBrush);

impl<T: ObjectType + Upcast<GradientBrush>> IGradientBrushSource for Ref<T> {
    fn source_gradient_stops(&self) -> Vec<ImmutableGradientStop> {
        let g: &GradientBrush = (**self).upcast();
        g.gradient_stops().to_immutable()
    }
    fn source_opacity(&self) -> f64 {
        let g: &GradientBrush = (**self).upcast();
        g.opacity()
    }
    fn source_transform(&self) -> Option<Rc<dyn ITransform>> {
        let g: &GradientBrush = (**self).upcast();
        g.transform()
    }
    fn source_transform_origin(&self) -> RelativePoint {
        let g: &GradientBrush = (**self).upcast();
        g.transform_origin()
    }
    fn source_spread_method(&self) -> GradientSpreadMethod {
        let g: &GradientBrush = (**self).upcast();
        g.spread_method()
    }
    fn source_relative_transform(&self) -> Option<Rc<dyn ITransform>> {
        let g: &GradientBrush = (**self).upcast();
        g.relative_transform()
    }
}

impl ILinearGradientBrushSource for LinearGradientBrush {
    fn source_start_point(&self) -> RelativePoint { self.start_point() }
    fn source_end_point(&self) -> RelativePoint { self.end_point() }
}
impl<T: ObjectType + Upcast<LinearGradientBrush> + Upcast<GradientBrush>> ILinearGradientBrushSource for Ref<T> {
    fn source_start_point(&self) -> RelativePoint { Upcast::<LinearGradientBrush>::upcast(&**self).start_point() }
    fn source_end_point(&self) -> RelativePoint { Upcast::<LinearGradientBrush>::upcast(&**self).end_point() }
}

impl IRadialGradientBrushSource for RadialGradientBrush {
    fn source_center(&self) -> RelativePoint { self.center() }
    fn source_gradient_origin(&self) -> RelativePoint { self.gradient_origin() }
    fn source_radius_x(&self) -> RelativeScalar { self.radius_x() }
    fn source_radius_y(&self) -> RelativeScalar { self.radius_y() }
}
impl<T: ObjectType + Upcast<RadialGradientBrush> + Upcast<GradientBrush>> IRadialGradientBrushSource for Ref<T> {
    fn source_center(&self) -> RelativePoint { Upcast::<RadialGradientBrush>::upcast(&**self).center() }
    fn source_gradient_origin(&self) -> RelativePoint { Upcast::<RadialGradientBrush>::upcast(&**self).gradient_origin() }
    fn source_radius_x(&self) -> RelativeScalar { Upcast::<RadialGradientBrush>::upcast(&**self).radius_x() }
    fn source_radius_y(&self) -> RelativeScalar { Upcast::<RadialGradientBrush>::upcast(&**self).radius_y() }
}

impl IConicGradientBrushSource for ConicGradientBrush {
    fn source_center(&self) -> RelativePoint { self.center() }
    fn source_angle(&self) -> f64 { self.angle() }
}
impl<T: ObjectType + Upcast<ConicGradientBrush> + Upcast<GradientBrush>> IConicGradientBrushSource for Ref<T> {
    fn source_center(&self) -> RelativePoint { Upcast::<ConicGradientBrush>::upcast(&**self).center() }
    fn source_angle(&self) -> f64 { Upcast::<ConicGradientBrush>::upcast(&**self).angle() }
}
