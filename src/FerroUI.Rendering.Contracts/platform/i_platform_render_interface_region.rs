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
        if !rect.left.is_finite()
            || !rect.top.is_finite()
            || !rect.right.is_finite()
            || !rect.bottom.is_finite()
            || rect.left >= rect.right
            || rect.top >= rect.bottom
        {
            return false;
        }
        let min_f = f64::from(PixelRegion::MIN_COORD);
        let max_f = f64::from(PixelRegion::MAX_COORD);
        if rect.right <= min_f || rect.bottom <= min_f || rect.left >= max_f || rect.top >= max_f {
            return false;
        }
        let left = rect.left.floor().clamp(min_f, max_f) as i32;
        let top = rect.top.floor().clamp(min_f, max_f) as i32;
        let right = rect.right.ceil().clamp(min_f, max_f) as i32;
        let bottom = rect.bottom.ceil().clamp(min_f, max_f) as i32;
        if left >= right || top >= bottom {
            return false;
        }
        self.with_pixel_region(|region| {
            region.intersects_ltrb(LtrbPixelRect::new(left, top, right, bottom))
        })
    }

    #[inline]
    fn contains(&self, pt: Point) -> bool {
        if !pt.x.is_finite() || !pt.y.is_finite() {
            return false;
        }
        let fx = pt.x.floor();
        let fy = pt.y.floor();
        let min_f = f64::from(PixelRegion::MIN_COORD);
        let max_f = f64::from(PixelRegion::MAX_COORD);
        if fx < min_f || fx >= max_f || fy < min_f || fy >= max_f {
            return false;
        }
        self.with_pixel_region(|region| region.contains_xy(fx as i32, fy as i32))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_pixel_region_rejects_empty_inverted_and_nan_queries() {
        let region = PlatformPixelRegion::new();
        region.add_rect(LtrbPixelRect::new(0, 0, 20, 20));

        // Empty fractional and inverted rects must never falsely intersect.
        assert!(!region.intersects(LtrbRect::new(0.5, 0.5, 0.5, 0.5)));
        assert!(!region.intersects(LtrbRect::new(0.6, 0.6, 0.4, 0.4)));
        assert!(!region.intersects(LtrbRect::new(f64::NAN, 0.0, 10.0, 10.0)));
        assert!(!region.intersects(LtrbRect::new(0.0, f64::INFINITY, 10.0, 10.0)));

        // Non-finite points must never falsely hit (0, 0).
        assert!(!region.contains(Point::new(f64::NAN, f64::NAN)));
        assert!(!region.contains(Point::new(f64::NEG_INFINITY, 5.0)));
        assert!(!region.contains(Point::new(f64::INFINITY, 5.0)));

        // Valid fractional points & rects work accurately.
        assert!(region.contains(Point::new(0.5, 0.5)));
        assert!(region.intersects(LtrbRect::new(19.2, 19.2, 25.0, 25.0)));
    }
}
