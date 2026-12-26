use crate::media::immutable::ImmutablePen;
use crate::media::{IBrush, IDashStyle, PenLineCap, PenLineJoin, SharedPen};
use std::any::Any;
use std::rc::Rc;

/// Describes how a stroke is drawn.
///
/// Implemented by [`ImmutablePen`] and, in `ferroui-base`, through an adapter
/// by handles of `Pen`.
pub trait IPen: 'static {
    /// The brush used to draw the stroke.
    fn brush(&self) -> Option<Rc<dyn IBrush>>;

    /// The style of dashed lines drawn with the pen.
    fn dash_style(&self) -> Option<Rc<dyn IDashStyle>>;

    /// The type of shape to use on both ends of a line.
    fn line_cap(&self) -> PenLineCap;

    /// A value describing how to join consecutive line or curve segments.
    fn line_join(&self) -> PenLineJoin;

    /// The limit of the ratio of the miter length to half this pen's
    /// thickness.
    fn miter_limit(&self) -> f64;

    /// The stroke thickness.
    fn thickness(&self) -> f64;

    /// The implementing value, for downcasts to concrete pen types.
    fn as_any(&self) -> &dyn Any;

    /// The pen viewed as an [`ImmutablePen`], when it is one (the `is
    /// ImmutablePen` test of upstream, which a class deriving from it
    /// passes).
    fn as_immutable_pen(&self) -> Option<&ImmutablePen> {
        self.as_any().downcast_ref::<ImmutablePen>()
    }

    /// Converts the pen to an immutable pen; an immutable pen returns itself.
    fn into_immutable_pen(self: Rc<Self>) -> Rc<ImmutablePen>;

    /// The form of the pen that is sent to the render thread, when the
    /// type keeps one: see [`SharedPen`].
    fn to_shared(&self) -> Option<SharedPen> {
        None
    }

    /// The identity of the pen, used for reference equality.
    #[doc(hidden)]
    fn reference_id(&self) -> *const () {
        self as *const Self as *const ()
    }

    /// Whether the pen equals `other`. Mutable pens compare by reference,
    /// immutable ones structurally (against any pen).
    fn equals(&self, other: &dyn IPen) -> bool {
        self.reference_id() == other.reference_id()
    }
}

impl PartialEq for dyn IPen {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.equals(other)
    }
}

impl std::fmt::Debug for dyn IPen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IPen")
            .field("brush", &self.brush())
            .field("thickness", &self.thickness())
            .field("dash_style", &self.dash_style())
            .field("line_cap", &self.line_cap())
            .field("line_join", &self.line_join())
            .field("miter_limit", &self.miter_limit())
            .finish()
    }
}
