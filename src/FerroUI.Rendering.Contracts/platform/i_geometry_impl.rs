use crate::media::{IPen, IntersectionResult};
use crate::platform::ITransformedGeometryImpl;
use crate::{Matrix, Point, Rect};
use std::sync::Arc;

/// Defines the platform-specific interface for a geometry.
pub trait IGeometryImpl: Send + Sync + 'static {
    /// The geometry's bounding rectangle.
    fn bounds(&self) -> Rect;

    /// The geometry's total length as if all its contours are placed in a
    /// straight line.
    fn contour_length(&self) -> f64;

    /// Gets the geometry's bounding rectangle with the specified pen.
    fn get_render_bounds(&self, pen: Option<&dyn IPen>) -> Rect;

    /// Gets a geometry that is the shape defined by the stroke on the
    /// geometry produced by the specified pen.
    fn get_widened_geometry(&self, pen: &dyn IPen) -> Arc<dyn IGeometryImpl>;

    /// Indicates whether the geometry's fill contains the specified point.
    fn fill_contains(&self, point: Point) -> bool;

    /// Gets the relation between this geometry's fill and another one's.
    fn get_fill_intersection_result(&self, geometry: &dyn IGeometryImpl) -> IntersectionResult;

    /// Intersects the geometry with another geometry.
    ///
    /// Returns a new geometry object representing the intersection or `None`
    /// when the operation failed.
    fn intersect(&self, geometry: &dyn IGeometryImpl) -> Option<Arc<dyn IGeometryImpl>>;

    /// Indicates whether the geometry's stroke contains the specified point.
    fn stroke_contains(&self, pen: Option<&dyn IPen>, point: Point) -> bool;

    /// Makes a clone of the geometry with the specified transform.
    fn with_transform(&self, transform: Matrix) -> Arc<dyn ITransformedGeometryImpl>;

    /// Attempts to get the corresponding point at the specified distance.
    fn try_get_point_at_distance(&self, distance: f64) -> Option<Point>;

    /// Attempts to get the corresponding point and tangent from the
    /// specified distance along the contour of the geometry.
    fn try_get_point_and_tangent_at_distance(&self, distance: f64) -> Option<(Point, Point)>;

    /// Attempts to get the corresponding path segment given by the two
    /// distances specified. Imagine it like snipping a part of the current
    /// geometry.
    ///
    /// When `start_on_begin_figure` is true, the resulting snipped path
    /// begins with a figure start.
    fn try_get_segment(
        &self,
        start_distance: f64,
        stop_distance: f64,
        start_on_begin_figure: bool,
    ) -> Option<Arc<dyn IGeometryImpl>>;

    /// Exports the exact Bezier commands used to fill and stroke this geometry.
    /// Transformed implementations include their transform. Unsupported
    /// backends return `None`; an empty geometry returns present, empty data.
    fn try_get_path_data(&self) -> Option<crate::media::GeometryPathData> {
        None
    }

    /// Lets the backend recover its concrete type.
    fn as_any(&self) -> &dyn std::any::Any;

    /// The geometry viewed as [`ITransformedGeometryImpl`], when it is one.
    fn as_transformed_geometry(&self) -> Option<&dyn ITransformedGeometryImpl> {
        None
    }
}

/// Geometry abstraction used by hit-testing, custom draw operations, and
/// composition paths so lower layers do not depend on the UI-layer `Geometry`.
pub trait IHitTestGeometry {
    /// Returns the underlying platform geometry implementation, if any.
    fn hit_test_geometry_impl(&self) -> Option<Arc<dyn IGeometryImpl>>;

    /// Returns the bounding rectangle of the geometry.
    fn hit_test_geometry_bounds(&self) -> Rect {
        self.hit_test_geometry_impl().map_or(Rect::default(), |geometry| geometry.bounds())
    }

    /// Optional type-erased view of the concrete geometry wrapper, allowing
    /// upper layers (such as `ferroui-base`) to recover a `Ref<Geometry>`
    /// without re-wrapping.
    fn as_any_geometry(&self) -> Option<&dyn std::any::Any> {
        None
    }
}

impl IHitTestGeometry for dyn IGeometryImpl {
    fn hit_test_geometry_impl(&self) -> Option<Arc<dyn IGeometryImpl>> {
        None
    }

    fn hit_test_geometry_bounds(&self) -> Rect {
        self.bounds()
    }
}

impl IHitTestGeometry for Arc<dyn IGeometryImpl> {
    fn hit_test_geometry_impl(&self) -> Option<Arc<dyn IGeometryImpl>> {
        Some(self.clone())
    }

    fn hit_test_geometry_bounds(&self) -> Rect {
        self.bounds()
    }
}

impl IHitTestGeometry for Option<Arc<dyn IGeometryImpl>> {
    fn hit_test_geometry_impl(&self) -> Option<Arc<dyn IGeometryImpl>> {
        self.clone()
    }

    fn hit_test_geometry_bounds(&self) -> Rect {
        self.as_ref().map_or(Rect::default(), |geometry| geometry.bounds())
    }
}

impl<T: IHitTestGeometry + ?Sized> IHitTestGeometry for &T {
    fn hit_test_geometry_impl(&self) -> Option<Arc<dyn IGeometryImpl>> {
        (**self).hit_test_geometry_impl()
    }

    fn hit_test_geometry_bounds(&self) -> Rect {
        (**self).hit_test_geometry_bounds()
    }

    fn as_any_geometry(&self) -> Option<&dyn std::any::Any> {
        (**self).as_any_geometry()
    }
}

