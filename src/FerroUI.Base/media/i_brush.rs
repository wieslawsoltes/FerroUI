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

static PEN_RESOURCE_RESOLVER: std::sync::OnceLock<
    fn(&dyn crate::media::IPen) -> Option<&dyn ICompositionRenderResource>,
> = std::sync::OnceLock::new();

pub(crate) fn register_pen_resource_resolver(
    resolver: fn(&dyn crate::media::IPen) -> Option<&dyn ICompositionRenderResource>,
) {
    let _ = PEN_RESOURCE_RESOLVER.set(resolver);
}

fn resolve_pen_resource(pen: &dyn crate::media::IPen) -> Option<&dyn ICompositionRenderResource> {
    PEN_RESOURCE_RESOLVER.get().and_then(|resolver| resolver(pen))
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

macro_rules! impl_brush_adapter {
    ($ty:ty { $($extra:item)* }) => {
        impl IBrush for RefAdapter<$ty> {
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

            fn reference_id(&self) -> *const () {
                RefAdapter::reference_id(self)
            }

            $($extra)*
        }
    };
}

impl_brush_adapter!(Brush {});

impl_brush_adapter!(SolidColorBrush {
    fn as_solid_color_brush(&self) -> Option<&dyn ISolidColorBrush> {
        self.read().map(|brush| brush as _)
    }

    fn as_mutable_brush(&self) -> Option<&dyn IMutableBrush> {
        Some(self)
    }
});

impl_brush_adapter!(crate::media::XamlCompositionBrushBase {
    fn fallback_color(&self) -> Option<Color> {
        Some(self.0.fallback_color())
    }
});

impl_brush_adapter!(GradientBrush {
    fn as_gradient_brush(&self) -> Option<&dyn IGradientBrush> {
        self.read().map(|brush| brush as _)
    }

    fn as_mutable_brush(&self) -> Option<&dyn IMutableBrush> {
        Some(self)
    }
});

impl_brush_adapter!(LinearGradientBrush {
    fn as_gradient_brush(&self) -> Option<&dyn IGradientBrush> {
        self.read().map(|brush| brush as _)
    }

    fn as_linear_gradient_brush(&self) -> Option<&dyn ILinearGradientBrush> {
        Some(self)
    }

    fn as_mutable_brush(&self) -> Option<&dyn IMutableBrush> {
        Some(self)
    }
});

impl_brush_adapter!(RadialGradientBrush {
    fn as_gradient_brush(&self) -> Option<&dyn IGradientBrush> {
        self.read().map(|brush| brush as _)
    }

    fn as_radial_gradient_brush(&self) -> Option<&dyn IRadialGradientBrush> {
        Some(self)
    }

    fn as_mutable_brush(&self) -> Option<&dyn IMutableBrush> {
        Some(self)
    }
});

impl_brush_adapter!(ConicGradientBrush {
    fn as_gradient_brush(&self) -> Option<&dyn IGradientBrush> {
        self.read().map(|brush| brush as _)
    }

    fn as_conic_gradient_brush(&self) -> Option<&dyn IConicGradientBrush> {
        Some(self)
    }

    fn as_mutable_brush(&self) -> Option<&dyn IMutableBrush> {
        Some(self)
    }
});

impl_brush_adapter!(TileBrush {
    fn as_tile_brush(&self) -> Option<&dyn ITileBrush> {
        Some(self)
    }
});

impl_brush_adapter!(ImageBrush {
    fn as_tile_brush(&self) -> Option<&dyn ITileBrush> {
        Some(self)
    }

    fn as_image_brush(&self) -> Option<&dyn IImageBrush> {
        Some(self)
    }

    fn as_mutable_brush(&self) -> Option<&dyn IMutableBrush> {
        Some(self)
    }
});

impl_brush_adapter!(VisualBrush {
    fn as_tile_brush(&self) -> Option<&dyn ITileBrush> {
        Some(self)
    }

    fn as_scene_brush(&self) -> Option<&dyn ISceneBrush> {
        Some(self)
    }
});

impl_brush_adapter!(DrawingBrush {
    fn as_tile_brush(&self) -> Option<&dyn ITileBrush> {
        Some(self)
    }

    fn as_scene_brush(&self) -> Option<&dyn ISceneBrush> {
        Some(self)
    }
});

impl ISolidColorBrush for RefAdapter<SolidColorBrush> {
    #[inline]
    fn color(&self) -> Color {
        self.0.color()
    }
}

impl<T: ObjectType + Upcast<GradientBrush>> IGradientBrush for RefAdapter<T>
where
    RefAdapter<T>: IBrush,
{
    fn gradient_stops(&self) -> Vec<Rc<dyn IGradientStop>> {
        Upcast::<GradientBrush>::upcast(&*self.0).gradient_stops().iter().map(Into::into).collect()
    }

    #[inline]
    fn spread_method(&self) -> GradientSpreadMethod {
        Upcast::<GradientBrush>::upcast(&*self.0).spread_method()
    }
}

impl ILinearGradientBrush for RefAdapter<LinearGradientBrush> {
    #[inline]
    fn start_point(&self) -> RelativePoint {
        self.0.start_point()
    }

    #[inline]
    fn end_point(&self) -> RelativePoint {
        self.0.end_point()
    }
}

impl IRadialGradientBrush for RefAdapter<RadialGradientBrush> {
    #[inline]
    fn center(&self) -> RelativePoint {
        self.0.center()
    }

    #[inline]
    fn gradient_origin(&self) -> RelativePoint {
        self.0.gradient_origin()
    }

    #[inline]
    fn radius_x(&self) -> RelativeScalar {
        self.0.radius_x()
    }

    #[inline]
    fn radius_y(&self) -> RelativeScalar {
        self.0.radius_y()
    }
}

impl IConicGradientBrush for RefAdapter<ConicGradientBrush> {
    #[inline]
    fn center(&self) -> RelativePoint {
        self.0.center()
    }

    #[inline]
    fn angle(&self) -> f64 {
        self.0.angle()
    }
}

impl IMutableBrush for RefAdapter<SolidColorBrush> {
    fn to_immutable(&self) -> Rc<dyn IImmutableBrush> {
        self.brush().is_read();
        self.0.to_immutable()
    }
}

impl IMutableBrush for RefAdapter<ImageBrush> {
    fn to_immutable(&self) -> Rc<dyn IImmutableBrush> {
        self.brush().is_read();
        self.0.to_immutable()
    }
}

macro_rules! impl_mutable_gradient_brush {
    ($($ty:ty),*) => {
        $(
            impl IMutableBrush for RefAdapter<$ty> {
                fn to_immutable(&self) -> Rc<dyn IImmutableBrush> {
                    self.brush().is_read();
                    Upcast::<GradientBrush>::upcast(&*self.0).to_immutable()
                }
            }
        )*
    };
}

impl_mutable_gradient_brush!(GradientBrush, LinearGradientBrush, RadialGradientBrush, ConicGradientBrush);

impl<T: ObjectType + Upcast<Brush>> From<Ref<T>> for Rc<dyn IBrush> {
    #[inline]
    fn from(value: Ref<T>) -> Self {
        Upcast::<Brush>::upcast(&*value).to_brush_interface()
    }
}

impl<T: ObjectType + Upcast<Brush>> From<&Ref<T>> for Rc<dyn IBrush> {
    #[inline]
    fn from(value: &Ref<T>) -> Self {
        Upcast::<Brush>::upcast(&**value).to_brush_interface()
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
