use super::{LtrbPixelRect, LtrbRect};
use crate::{PixelRegion, Point};
use std::any::Any;
use std::cell::RefCell;

/// A platform region: a set of pixel rectangles.
pub trait IPlatformRenderInterfaceRegion {
    fn add_rect(&self, rect: LtrbPixelRect);
    fn reset(&self);
    fn is_empty(&self) -> bool;
    fn bounds(&self) -> LtrbPixelRect;
    fn rects(&self) -> Vec<LtrbPixelRect>;
    fn intersects(&self, rect: LtrbRect) -> bool;
    fn contains(&self, pt: Point) -> bool;
    fn dispose(&self);
    /// Lets the backend recover its concrete type.
    fn as_any(&self) -> &dyn std::any::Any;

    /// Returns a canonical [`PixelRegion`] snapshot of this platform region.
    fn to_pixel_region(&self) -> PixelRegion {
        PixelRegion::from_ltrb_rects(&self.rects())
    }
}

/// Unified CPU-side [`IPlatformRenderInterfaceRegion`] implementation backed by
/// [`PixelRegion`].
///
/// Rendering backends (`ferroui-vello`, `ferroui-quartz`, `ferroui-direct2d`,
/// `ferroui-progpu`, and `ferroui-skia-core`) delegate all CPU-side set algebra,
/// bounds tracking, hit-testing, and debanded rectangle enumeration to this type
/// and materialize GPU clip primitives lazily on demand.
pub struct PlatformPixelRegion {
    region: RefCell<Option<PixelRegion>>,
}

impl PlatformPixelRegion {
    /// Creates an empty platform pixel region without heap allocation.
    #[inline]
    pub fn new() -> Self {
        Self {
            region: RefCell::new(Some(PixelRegion::new())),
        }
    }

    /// Wraps an existing canonical [`PixelRegion`].
    #[inline]
    pub fn from_pixel_region(region: PixelRegion) -> Self {
        Self {
            region: RefCell::new(Some(region)),
        }
    }

    /// Borrows the underlying canonical [`PixelRegion`].
    ///
    /// # Panics
    /// Panics if the region has been disposed.
    #[inline]
    pub fn with_pixel_region<R>(&self, f: impl FnOnce(&PixelRegion) -> R) -> R {
        let borrow = self.region.borrow();
        f(borrow.as_ref().expect("PlatformPixelRegion has been disposed"))
    }

    /// Mutably borrows the underlying canonical [`PixelRegion`].
    ///
    /// # Panics
    /// Panics if the region has been disposed.
    #[inline]
    pub fn with_pixel_region_mut<R>(&self, f: impl FnOnce(&mut PixelRegion) -> R) -> R {
        let mut borrow = self.region.borrow_mut();
        f(borrow.as_mut().expect("PlatformPixelRegion has been disposed"))
    }

    /// Returns `true` if `dispose` has been called.
    #[inline]
    pub fn is_disposed(&self) -> bool {
        self.region.borrow().is_none()
    }
}

impl Default for PlatformPixelRegion {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl IPlatformRenderInterfaceRegion for PlatformPixelRegion {
    #[inline]
    fn add_rect(&self, rect: LtrbPixelRect) {
        self.with_pixel_region_mut(|region| region.add_ltrb(rect));
    }

    #[inline]
    fn reset(&self) {
        self.with_pixel_region_mut(PixelRegion::clear);
    }

    #[inline]
    fn is_empty(&self) -> bool {
        self.with_pixel_region(PixelRegion::is_empty)
    }

    #[inline]
    fn bounds(&self) -> LtrbPixelRect {
        self.with_pixel_region(PixelRegion::bounds)
    }

    fn rects(&self) -> Vec<LtrbPixelRect> {
        self.with_pixel_region(|region| region.ltrb_rects().collect())
    }

    #[inline]
    fn intersects(&self, rect: LtrbRect) -> bool {
        let left = rect.left.floor() as i32;
        let top = rect.top.floor() as i32;
        let right = rect.right.ceil() as i32;
        let bottom = rect.bottom.ceil() as i32;
        if left >= right || top >= bottom {
            return false;
        }
        self.with_pixel_region(|region| {
            region.intersects_ltrb(LtrbPixelRect::new(left, top, right, bottom))
        })
    }

    #[inline]
    fn contains(&self, pt: Point) -> bool {
        let x = pt.x.floor() as i32;
        let y = pt.y.floor() as i32;
        self.with_pixel_region(|region| region.contains_xy(x, y))
    }

    #[inline]
    fn dispose(&self) {
        *self.region.borrow_mut() = None;
    }

    #[inline]
    fn as_any(&self) -> &dyn Any {
        self
    }

    #[inline]
    fn to_pixel_region(&self) -> PixelRegion {
        self.with_pixel_region(Clone::clone)
    }
}
