use crate::geometry_impl::{
    cache_path_bounds, impl_geometry_impl, register, FillPath, GeometryImpl, GeometryImplBase, Shared,
};
use crate::skia_sharp_extensions::{to_rect, to_sk_matrix};
use ferroui_rendering_contracts::platform::{IGeometryImpl, ITransformedGeometryImpl};
use ferroui_rendering_contracts::{Matrix, Rect};
use skia_safe::Path;
use std::sync::Arc;

/// A Skia implementation of a transformed geometry.
pub struct TransformedGeometryImpl {
    base: GeometryImplBase,
    bounds: Rect,
    stroke_path: Shared<Option<Path>>,
    fill: Shared<FillPath>,
    source_geometry: Arc<dyn GeometryImpl>,
    transform: Matrix,
}

impl TransformedGeometryImpl {
    /// Creates a geometry that is `source` with `transform` applied.
    pub fn new(source: Arc<dyn GeometryImpl>, transform: Matrix) -> Arc<Self> {
        let matrix = to_sk_matrix(transform);

        let stroke_path = source.stroke_path().map(|path| cache_path_bounds(path.make_transform(&matrix)));
        let bounds = stroke_path.as_ref().map(|path| to_rect(crate::skia_sharp_extensions::tight_bounds(path))).unwrap_or_default();

        let fill = match source.fill() {
            FillPath::SameAsStroke if stroke_path.is_some() => FillPath::SameAsStroke,
            FillPath::Separate(fill_path) => FillPath::Separate(cache_path_bounds(fill_path.make_transform(&matrix))),
            _ => FillPath::None,
        };

        register(Self {
            base: GeometryImplBase::new(),
            bounds,
            stroke_path: Shared::new(stroke_path),
            fill: Shared::new(fill),
            source_geometry: source,
            transform,
        })
    }

    fn geometry_bounds(&self) -> Rect {
        self.bounds
    }
}

impl GeometryImpl for TransformedGeometryImpl {
    fn base(&self) -> &GeometryImplBase {
        &self.base
    }

    fn stroke_path(&self) -> Option<Path> {
        self.stroke_path.get()
    }

    fn fill(&self) -> FillPath {
        self.fill.get()
    }
}

impl ITransformedGeometryImpl for TransformedGeometryImpl {
    fn source_geometry(&self) -> Arc<dyn IGeometryImpl> {
        self.source_geometry.clone()
    }

    fn transform(&self) -> Matrix {
        self.transform
    }
}

impl_geometry_impl!(TransformedGeometryImpl, {
    fn as_transformed_geometry(&self) -> Option<&dyn ITransformedGeometryImpl> {
        Some(self)
    }
});
