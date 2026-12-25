use ferroui_base::platform::{
    IPlatformRenderInterfaceRegion, LtrbPixelRect, LtrbRect, PlatformPixelRegion,
};
use ferroui_base::{PixelRegion, Point};
use std::any::Any;

/// An implementation of a platform region backed by [`PixelRegion`].
///
/// Regions remain backend-independent canonical Y-X pixel bands; Direct2D
/// clip paths consume [`PixelRegion::ltrb_rects`] directly.
pub struct Direct2DRegionImpl {
    inner: PlatformPixelRegion,
}

impl Direct2DRegionImpl {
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
}

impl Default for Direct2DRegionImpl {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl IPlatformRenderInterfaceRegion for Direct2DRegionImpl {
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
