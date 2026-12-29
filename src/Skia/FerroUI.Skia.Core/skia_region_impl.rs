use ferroui_rendering_contracts::platform::{
    IPlatformRenderInterfaceRegion, LtrbPixelRect, LtrbRect, PlatformPixelRegion,
};
use ferroui_rendering_contracts::{PixelRegion, Point};
use skia_safe::{IRect, Region};
use smallvec::SmallVec;
use std::any::Any;
use std::cell::{Ref, RefCell};

/// A Skia implementation of a platform region backed by [`PixelRegion`].
///
/// CPU-side mutations, bounds, hit-testing, and debanded rectangle enumeration
/// execute directly on [`PixelRegion`]; the native `SkRegion` is lazily
/// materialized via `set_rects` only when [`Self::region`] is requested for
/// `SkCanvas::clip_region` or `SkCanvas::draw_region` (#2495).
pub struct SkiaRegionImpl {
    inner: PlatformPixelRegion,
    skia_region: RefCell<Option<Region>>,
}

impl SkiaRegionImpl {
    /// Creates an empty region.
    #[inline]
    pub fn new() -> Self {
        Self {
            inner: PlatformPixelRegion::new(),
            skia_region: RefCell::new(None),
        }
    }

    /// Borrows the canonical [`PixelRegion`] backing this region.
    #[inline]
    pub fn with_pixel_region<R>(&self, f: impl FnOnce(&PixelRegion) -> R) -> R {
        self.inner.with_pixel_region(f)
    }

    /// Returns the lazily materialized Skia `Region`, populated via `set_rects`
    /// from the canonical [`PixelRegion`] debanded rectangles on first access
    /// after any mutation.
    ///
    /// # Panics
    /// Panics when the region has been disposed.
    pub fn region(&self) -> Ref<'_, Region> {
        if self.inner.is_disposed() {
            panic!("SkiaRegionImpl has been disposed");
        }
        if self.skia_region.borrow().is_none() {
            let materialized = self.inner.with_pixel_region(|pixel_region| {
                let mut sk = Region::new();
                if pixel_region.is_rect() {
                    let b = pixel_region.bounds();
                    sk.set_rect(IRect::new(b.left, b.top, b.right, b.bottom));
                } else if !pixel_region.is_empty() {
                    let mut irects: SmallVec<[IRect; 16]> =
                        SmallVec::with_capacity(pixel_region.rect_count());
                    for r in pixel_region.ltrb_rects() {
                        irects.push(IRect::new(r.left, r.top, r.right, r.bottom));
                    }
                    sk.set_rects(&irects);
                }
                sk
            });
            *self.skia_region.borrow_mut() = Some(materialized);
        }
        Ref::map(self.skia_region.borrow(), |region| {
            region
                .as_ref()
                .expect("SkiaRegionImpl region was just materialized")
        })
    }
}

impl Default for SkiaRegionImpl {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl IPlatformRenderInterfaceRegion for SkiaRegionImpl {
    #[inline]
    fn add_rect(&self, rect: LtrbPixelRect) {
        *self.skia_region.borrow_mut() = None;
        self.inner.add_rect(rect);
    }

    #[inline]
    fn reset(&self) {
        *self.skia_region.borrow_mut() = None;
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
        *self.skia_region.borrow_mut() = None;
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
