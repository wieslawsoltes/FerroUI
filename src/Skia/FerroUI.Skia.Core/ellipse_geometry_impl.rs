use crate::geometry_impl::{impl_geometry_impl, register, FillPath, GeometryImpl, GeometryImplBase, Shared};
use crate::skia_sharp_extensions::to_sk_rect;
use ferroui_rendering_contracts::Rect;
use skia_safe::{Path, PathBuilder};
use std::sync::Arc;

/// A Skia implementation of an ellipse geometry.
pub struct EllipseGeometryImpl {
    base: GeometryImplBase,
    bounds: Rect,
    stroke_path: Shared<Path>,
}

impl EllipseGeometryImpl {
    /// Creates the geometry of the ellipse inscribed in `rect`.
    pub fn new(rect: Rect) -> Arc<Self> {
        let mut path = PathBuilder::new();
        path.add_oval(to_sk_rect(rect), None, None);

        register(Self { base: GeometryImplBase::new(), bounds: rect, stroke_path: Shared::new(path.detach()) })
    }

    fn geometry_bounds(&self) -> Rect {
        self.bounds
    }
}

impl GeometryImpl for EllipseGeometryImpl {
    fn base(&self) -> &GeometryImplBase {
        &self.base
    }

    fn stroke_path(&self) -> Option<Path> {
        Some(self.stroke_path.get())
    }

    fn fill(&self) -> FillPath {
        FillPath::SameAsStroke
    }
}

impl_geometry_impl!(EllipseGeometryImpl);
