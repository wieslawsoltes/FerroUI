use ferroui_rendering_contracts::platform::{
    IPlatformRenderInterfaceRegion, LtrbPixelRect, LtrbRect, PlatformPixelRegion,
};
use ferroui_rendering_contracts::{PixelRegion, Point};
use kurbo::BezPath;
use std::any::Any;

/// An implementation of a platform region backed by [`PixelRegion`].
pub struct VelloRegionImpl {
    inner: PlatformPixelRegion,
}

impl VelloRegionImpl {
    /// Creates an empty region.
    #[inline]
    pub fn new() -> Self {
        Self {
            inner: PlatformPixelRegion::new(),
        }
    }

    /// Borrows the canonical [`PixelRegion`] backing this region.
    #[inline]
    pub fn with_pixel_region<R>(&self, f: impl FnOnce(&PixelRegion) -> R) -> R {
        self.inner.with_pixel_region(f)
    }

    /// The area of the region as a path: one closed figure per debanded
    /// rectangle of [`PixelRegion::ltrb_rects`]. The figures do not overlap,
    /// so either fill rule fills the region.
    pub fn path(&self) -> BezPath {
        self.inner.with_pixel_region(|region| {
            let mut path = BezPath::new();
            for rect in region.ltrb_rects() {
                let (left, top, right, bottom) = (
                    rect.left as f64,
                    rect.top as f64,
                    rect.right as f64,
                    rect.bottom as f64,
                );
                path.move_to((left, top));
                path.line_to((right, top));
                path.line_to((right, bottom));
                path.line_to((left, bottom));
                path.close_path();
            }
            path
        })
    }
}

impl Default for VelloRegionImpl {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl IPlatformRenderInterfaceRegion for VelloRegionImpl {
    #[inline]
    fn add_rect(&self, rect: LtrbPixelRect) {
        self.inner.add_rect(rect);
    }

    #[inline]
    fn reset(&self) {
        self.inner.reset();
    }

    #[inline]
    fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    #[inline]
    fn bounds(&self) -> LtrbPixelRect {
        self.inner.bounds()
    }

    #[inline]
    fn rects(&self) -> Vec<LtrbPixelRect> {
        self.inner.rects()
    }

    #[inline]
    fn intersects(&self, rect: LtrbRect) -> bool {
        self.inner.intersects(rect)
    }

    #[inline]
    fn contains(&self, pt: Point) -> bool {
        self.inner.contains(pt)
    }

    #[inline]
    fn dispose(&self) {
        self.inner.dispose();
    }

    #[inline]
    fn as_any(&self) -> &dyn Any {
        self
    }

    #[inline]
    fn to_pixel_region(&self) -> PixelRegion {
        self.inner.to_pixel_region()
    }
}
