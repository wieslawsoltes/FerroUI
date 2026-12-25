//! Debanded [`PixelRegion`] conversions for X11 XFixes input shapes and
//! partial-damage presentation (#2498).
//!
//! Uses a 16-rectangle stack buffer (`X11_STACK_RECTS`) so common UI regions
//! (<=16 debanded rectangles) issue `XFixesCreateRegion` with zero heap
//! allocations.

use ferroui_base::{PixelRect, PixelRegion, PixelSize, Thickness};

/// Number of `XRectangle` entries kept inline on the stack before spilling to
/// heap when sending regions to XFixes (#2498).
pub const X11_STACK_RECTS: usize = 16;

/// Platform-independent X11 wire rectangle (`x: i16, y: i16, width: u16, height: u16`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WireXRect {
    pub x: i16,
    pub y: i16,
    pub width: u16,
    pub height: u16,
}

impl WireXRect {
    /// Clamps a [`PixelRect`] into X11 protocol 16-bit coordinate limits.
    #[inline]
    pub fn from_pixel_rect(rect: PixelRect) -> Option<Self> {
        if rect.width <= 0 || rect.height <= 0 {
            return None;
        }
        let x0 = rect.x.clamp(i32::from(i16::MIN), i32::from(i16::MAX));
        let y0 = rect.y.clamp(i32::from(i16::MIN), i32::from(i16::MAX));
        let x1 = (i64::from(rect.x) + i64::from(rect.width))
            .clamp(i64::from(i16::MIN), i64::from(i16::MAX) + i64::from(u16::MAX)) as i64;
        let y1 = (i64::from(rect.y) + i64::from(rect.height))
            .clamp(i64::from(i16::MIN), i64::from(i16::MAX) + i64::from(u16::MAX)) as i64;
        let w = (x1 - i64::from(x0)).clamp(0, i64::from(u16::MAX)) as u16;
        let h = (y1 - i64::from(y0)).clamp(0, i64::from(u16::MAX)) as u16;
        (w > 0 && h > 0).then_some(Self {
            x: x0 as i16,
            y: y0 as i16,
            width: w,
            height: h,
        })
    }
}

/// Converts a canonical [`PixelRegion`] into debanded [`WireXRect`] entries,
/// executing `f` over a stack array for `<= 16` rectangles and spilling to a
/// heap `Vec` only when `region.rect_count() > 16`.
pub fn with_wire_x_rects<R>(region: &PixelRegion, f: impl FnOnce(&mut [WireXRect]) -> R) -> R {
    let count = region.rect_count();
    if count <= X11_STACK_RECTS {
        let mut stack = [WireXRect::default(); X11_STACK_RECTS];
        let mut len = 0usize;
        for rect in region.rects() {
            if let Some(wr) = WireXRect::from_pixel_rect(rect) {
                stack[len] = wr;
                len += 1;
            }
        }
        f(&mut stack[..len])
    } else {
        let mut heap = Vec::with_capacity(count);
        for rect in region.rects() {
            if let Some(wr) = WireXRect::from_pixel_rect(rect) {
                heap.push(wr);
            }
        }
        f(&mut heap)
    }
}

/// Computes the interactive CSD input [`PixelRegion`] for an X11 window with
/// outer drop shadow margins (`shadow_extents`) and an interactive resize ring
/// (`resize_border_px`), excluding decorative outer shadows for click-through.
pub fn build_csd_input_region(
    window_size: PixelSize,
    shadow_extents: Thickness,
    resize_border_px: i32,
) -> PixelRegion {
    if window_size.width <= 0 || window_size.height <= 0 {
        return PixelRegion::new();
    }
    let border = resize_border_px.max(0);
    let left = ((shadow_extents.left.floor() as i32) - border).clamp(0, window_size.width);
    let top = ((shadow_extents.top.floor() as i32) - border).clamp(0, window_size.height);
    let right = (window_size.width - ((shadow_extents.right.floor() as i32) - border).max(0))
        .clamp(left, window_size.width);
    let bottom = (window_size.height - ((shadow_extents.bottom.floor() as i32) - border).max(0))
        .clamp(top, window_size.height);
    if left >= right || top >= bottom {
        return PixelRegion::new();
    }
    PixelRegion::from_rect(PixelRect::new(left, top, right - left, bottom - top))
}

/// Normalizes dirty rects to canonical debanded [`PixelRegion`] rectangles
/// clipped to `surface_size` for partial-damage `XPutImage` / XFixes damage
/// notifications.
pub fn normalize_damage_region(dirty_rects: &[PixelRect], surface_size: PixelSize) -> PixelRegion {
    if surface_size.width <= 0 || surface_size.height <= 0 {
        return PixelRegion::new();
    }
    let bounds = PixelRect::from_size(surface_size);
    if dirty_rects.is_empty() {
        return PixelRegion::from_rect(bounds);
    }
    let mut region = PixelRegion::from_rects(dirty_rects);
    region.intersect_rect(bounds);
    region
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stack_path_handles_up_to_16_debanded_rects_and_heap_handles_more() {
        let small = PixelRegion::from_rects(&[
            PixelRect::new(0, 0, 20, 20),
            PixelRect::new(100, 50, 30, 40),
        ]);
        with_wire_x_rects(&small, |rects| {
            assert_eq!(
                rects,
                &[
                    WireXRect {
                        x: 0,
                        y: 0,
                        width: 20,
                        height: 20
                    },
                    WireXRect {
                        x: 100,
                        y: 50,
                        width: 30,
                        height: 40
                    },
                ]
            );
        });

        let many_input: Vec<PixelRect> = (0..24)
            .map(|i| PixelRect::new(i * 30, i * 30, 10, 10))
            .collect();
        let many = PixelRegion::from_rects(&many_input);
        with_wire_x_rects(&many, |rects| {
            assert_eq!(rects.len(), 24);
            assert_eq!(rects[23].x, 23 * 30);
            assert_eq!(rects[23].y, 23 * 30);
        });
    }

    #[test]
    fn csd_input_region_clips_outer_shadow_for_xfixes_click_through() {
        let region = build_csd_input_region(
            PixelSize::new(640, 480),
            Thickness::uniform(16.0),
            4,
        );
        assert_eq!(
            region.rects().collect::<Vec<_>>(),
            vec![PixelRect::new(12, 12, 616, 456)]
        );
        assert!(!region.contains_xy(4, 4));
        assert!(region.contains_xy(14, 14));
    }
}
