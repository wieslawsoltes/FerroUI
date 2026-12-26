use crate::media::immutable::ImmutableDashStyle;
use std::any::Any;
use std::rc::Rc;

/// Represents the sequence of dashes and gaps that will be applied by a pen.
///
/// Implemented by [`ImmutableDashStyle`] and, in `ferroui-base`, through an
/// adapter by handles of `DashStyle`.
pub trait IDashStyle: 'static {
    /// The length of alternating dashes and gaps.
    fn dashes(&self) -> Option<Vec<f64>>;

    /// How far in the dash sequence the stroke will start.
    fn offset(&self) -> f64;

    /// The implementing value, for downcasts to concrete dash style types.
    fn as_any(&self) -> &dyn Any;

    /// Converts the dash style to an immutable dash style; an immutable dash
    /// style returns itself.
    fn into_immutable_dash_style(self: Rc<Self>) -> Rc<ImmutableDashStyle>;

    /// The identity of the dash style, used for reference equality.
    #[doc(hidden)]
    fn reference_id(&self) -> *const () {
        self as *const Self as *const ()
    }

    /// Whether the dash style equals `other`. Mutable dash styles compare by
    /// reference, immutable ones structurally.
    fn equals(&self, other: &dyn IDashStyle) -> bool {
        self.reference_id() == other.reference_id()
    }
}

impl PartialEq for dyn IDashStyle {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.equals(other)
    }
}

impl std::fmt::Debug for dyn IDashStyle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IDashStyle").field("dashes", &self.dashes()).field("offset", &self.offset()).finish()
    }
}
