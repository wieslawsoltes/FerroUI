use crate::geometry_impl::{impl_geometry_impl, register, FillPath, GeometryImpl, GeometryImplBase, VelloPath};
use crate::vello_extensions::ellipse_path;
use ferroui_rendering_contracts::media::FillRule;
use ferroui_rendering_contracts::Rect;
use std::sync::Arc;

/// A kurbo implementation of an ellipse geometry.
pub struct EllipseGeometryImpl {
    base: GeometryImplBase,
    bounds: Rect,
    stroke_path: VelloPath,
}

impl EllipseGeometryImpl {
    /// Creates the geometry of the ellipse inscribed in `rect`.
    pub fn new(rect: Rect) -> Arc<Self> {
        let path = VelloPath::new(ellipse_path(rect), FillRule::NonZero);

        register(Self { base: GeometryImplBase::new(), bounds: rect, stroke_path: path })
    }

    fn geometry_bounds(&self) -> Rect {
        self.bounds
    }
}

impl GeometryImpl for EllipseGeometryImpl {
    fn base(&self) -> &GeometryImplBase {
        &self.base
    }

    fn stroke_path(&self) -> Option<VelloPath> {
        Some(self.stroke_path.clone())
    }

    fn fill(&self) -> FillPath {
        FillPath::SameAsStroke
    }
}

impl_geometry_impl!(EllipseGeometryImpl);
