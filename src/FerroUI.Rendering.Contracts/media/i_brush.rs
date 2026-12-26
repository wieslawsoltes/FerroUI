use crate::media::{
    IConicGradientBrush, IGradientBrush, IImageBrush, IImmutableBrush, ILinearGradientBrush, IMutableBrush,
    IRadialGradientBrush, ISceneBrush, ISolidColorBrush, ITileBrush, ITransform, SharedBrush,
};
use ferroui_geometry::RelativePoint;
use std::any::Any;
use std::rc::Rc;

/// Describes how an area is painted.
///
/// Implemented by the immutable brush types and, in `ferroui-base`, through an
/// adapter by every class deriving from `Brush`. The `as_*` members replace
/// interface casts (`brush as ISolidColorBrush`).
pub trait IBrush: 'static {
    /// The opacity of the brush.
    fn opacity(&self) -> f64;

    /// The transform of the brush.
    fn transform(&self) -> Option<Rc<dyn ITransform>>;

    /// The origin of the brush [`transform`](Self::transform).
    fn transform_origin(&self) -> RelativePoint;

    /// The transform of the brush, relative to the bounds of the painted
    /// area.
    fn relative_transform(&self) -> Option<Rc<dyn ITransform>>;

    /// The implementing value, for downcasts to concrete brush types.
    fn as_any(&self) -> &dyn Any;

    /// The brush viewed as [`ISolidColorBrush`], when it is one.
    fn as_solid_color_brush(&self) -> Option<&dyn ISolidColorBrush> {
        None
    }

    /// Fallback solid color for composition-driven brushes (such as XAML
    /// composition brushes) when rendered in immediate mode without a
    /// composition graph.
    fn fallback_color(&self) -> Option<crate::media::Color> {
        None
    }

    /// The brush viewed as [`IGradientBrush`], when it is one.
    fn as_gradient_brush(&self) -> Option<&dyn IGradientBrush> {
        None
    }

    /// The brush viewed as [`ILinearGradientBrush`], when it is one.
    fn as_linear_gradient_brush(&self) -> Option<&dyn ILinearGradientBrush> {
        None
    }

    /// The brush viewed as [`IRadialGradientBrush`], when it is one.
    fn as_radial_gradient_brush(&self) -> Option<&dyn IRadialGradientBrush> {
        None
    }

    /// The brush viewed as [`IConicGradientBrush`], when it is one.
    fn as_conic_gradient_brush(&self) -> Option<&dyn IConicGradientBrush> {
        None
    }

    /// The brush viewed as [`ITileBrush`], when it is one.
    fn as_tile_brush(&self) -> Option<&dyn ITileBrush> {
        None
    }

    /// The brush viewed as [`IImageBrush`], when it is one.
    fn as_image_brush(&self) -> Option<&dyn IImageBrush> {
        None
    }

    /// The brush viewed as [`ISceneBrush`], when it is one.
    fn as_scene_brush(&self) -> Option<&dyn ISceneBrush> {
        None
    }

    /// The brush viewed as [`IMutableBrush`], when it is one.
    fn as_mutable_brush(&self) -> Option<&dyn IMutableBrush> {
        None
    }

    /// The brush viewed as [`IImmutableBrush`], when it is one (the `is
    /// IImmutableBrush` test of upstream).
    fn as_immutable_brush(&self) -> Option<&dyn IImmutableBrush> {
        None
    }

    /// The brush as an [`IImmutableBrush`] handle, when it is immutable.
    fn into_immutable_brush(self: Rc<Self>) -> Option<Rc<dyn IImmutableBrush>> {
        None
    }

    /// The form of the brush that is sent to the render thread, when the
    /// type keeps one: see [`SharedBrush`]. An immutable brush creates it
    /// once, so its identity is stable.
    fn to_shared(&self) -> Option<SharedBrush> {
        None
    }

    /// The identity of the brush, used for reference equality.
    #[doc(hidden)]
    fn reference_id(&self) -> *const () {
        self as *const Self as *const ()
    }

    /// Whether the brush equals `other`. Brushes compare by reference unless
    /// the type defines structural equality (immutable solid color brushes).
    fn equals(&self, other: &dyn IBrush) -> bool {
        self.reference_id() == other.reference_id()
    }
}

impl PartialEq for dyn IBrush {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.equals(other)
    }
}

impl PartialEq for dyn ISolidColorBrush {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        IBrush::equals(self, other as &dyn IBrush)
    }
}

impl PartialEq for dyn IImmutableBrush {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        IBrush::equals(self, other as &dyn IBrush)
    }
}

impl PartialEq for dyn crate::media::IImmutableSolidColorBrush {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        IBrush::equals(self, other as &dyn IBrush)
    }
}

impl std::fmt::Debug for dyn IBrush {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.as_solid_color_brush() {
            Some(solid) => write!(f, "IBrush({})", solid.color()),
            None => f.write_str("IBrush"),
        }
    }
}
