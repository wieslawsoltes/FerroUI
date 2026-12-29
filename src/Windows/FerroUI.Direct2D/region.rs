use ferroui_rendering_contracts::platform::{
    IPlatformRenderInterfaceRegion, LtrbPixelRect, LtrbRect, PlatformPixelRegion,
};
use ferroui_rendering_contracts::{PixelRegion, Point};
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
    #[allow(dead_code)]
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direct2d_region_debands_and_queries_via_pixel_region() {
        let region = Direct2DRegionImpl::new();
        assert!(region.is_empty());
        region.add_rect(LtrbPixelRect::new(0, 0, 40, 20));
        region.add_rect(LtrbPixelRect::new(40, 0, 80, 20));
        assert_eq!(region.rects(), vec![LtrbPixelRect::new(0, 0, 80, 20)]);
        assert!(region.contains(Point::new(50.0, 10.0)));
        assert!(!region.contains(Point::new(f64::NAN, 10.0)));
        assert!(!region.intersects(LtrbRect::new(10.5, 10.5, 10.5, 10.5)));
        region.reset();
        assert!(region.is_empty());
    }
}
