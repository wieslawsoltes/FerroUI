//! The region of the backend backed by [`PlatformPixelRegion`] (#2495).

use ferroui_rendering_contracts::platform::{
    IPlatformRenderInterfaceRegion, LtrbPixelRect, LtrbRect, PlatformPixelRegion,
};
use ferroui_rendering_contracts::{PixelRegion, Point};
use std::any::Any;

/// Canonical Y-X banded pixel region for the pure-Rust ProGPU backend.
#[derive(Default)]
pub struct ProGpuRegion {
    inner: PlatformPixelRegion,
}

impl ProGpuRegion {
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

impl IPlatformRenderInterfaceRegion for ProGpuRegion {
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
    fn contains(&self, point: Point) -> bool {
        self.inner.contains(point)
    }

    #[inline]
    fn dispose(&self) {
        self.inner.reset();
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
