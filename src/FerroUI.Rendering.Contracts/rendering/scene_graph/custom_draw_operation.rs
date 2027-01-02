use crate::media::{ImmediateDrawingContext, IntersectionResult};
use crate::platform::IHitTestGeometry;
use crate::{Point, Rect};

/// Represents a custom draw operation in the low-level scene graph.
///
/// An operation is created on the UI thread and rendered on the render
/// thread, so it is `Send + Sync`: what it draws with is captured by value
/// or in thread-safe form.
pub trait ICustomDrawOperation: Send + Sync + 'static {
    /// The bounds of the visible content in the node in global coordinates.
    fn bounds(&self) -> Rect;

    /// Hit tests the node against a point, in global coordinates.
    ///
    /// The implementation is responsible for checking transforms and
    /// geometry clips if necessary.
    fn hit_test(&self, p: Point) -> bool;

    /// Hit tests the node against a geometry.
    fn hit_test_geometry(&self, _geometry: &dyn IHitTestGeometry) -> IntersectionResult {
        IntersectionResult::Empty
    }

    /// Renders the node to a drawing context.
    fn render(&self, context: &mut ImmediateDrawingContext<'_>);

    /// Value equality between operations (C# `IEquatable<ICustomDrawOperation>`).
    fn equals(&self, other: &dyn ICustomDrawOperation) -> bool;

    /// Releases the operation's resources.
    fn dispose(&self);

    /// Where the node takes away what was drawn before it, so that something below the surface of
    /// the window shows: a native view. A group around the node (an opacity, an effect) takes it
    /// away below itself too.
    #[doc(hidden)]
    fn place_below_surface(&self) -> Option<Rect> {
        None
    }
}
