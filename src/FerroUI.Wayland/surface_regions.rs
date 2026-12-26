//! Debanded [`PixelRegion`] helpers for Wayland surface damage, opaque hints,
//! and CSD input regions (#2498).
//!
//! Pure geometry builders live outside `#[cfg(target_os = "linux")]` so unit
//! tests verify exact debanded rectangle emission on every host OS; the
//! `wl_region` / `wl_surface` wire emitters compile on Linux.

use ferroui_rendering_contracts::{PixelRect, PixelRegion, PixelSize, Thickness};

/// Builds a canonical, clamped, non-overlapping buffer-damage [`PixelRegion`]
/// from a slice of dirty rectangles.
pub fn normalize_damage_region(dirty_rects: &[PixelRect], buffer_size: PixelSize) -> PixelRegion {
    if buffer_size.width <= 0 || buffer_size.height <= 0 {
        return PixelRegion::new();
    }
    let bounds = PixelRect::from_size(buffer_size);
    if dirty_rects.is_empty() {
        return PixelRegion::from_rect(bounds);
    }
    let mut region = PixelRegion::from_rects(dirty_rects);
    region.intersect_rect(bounds);
    region
}

/// Computes the interactive input [`PixelRegion`] for a client-side decorated
/// (CSD) Wayland surface in logical surface coordinates: the client area plus
/// `resize_border` logical pixels around it, excluding decorative outer drop
/// shadows outside the resize border.
pub fn build_csd_input_region(
    surface_size: PixelSize,
    shadow_extents: Thickness,
    resize_border: i32,
) -> PixelRegion {
    if surface_size.width <= 0 || surface_size.height <= 0 {
        return PixelRegion::new();
    }
    let border = resize_border.max(0);
    let left = (shadow_extents.left.floor() as i32)
        .saturating_sub(border)
        .clamp(0, surface_size.width);
    let top = (shadow_extents.top.floor() as i32)
        .saturating_sub(border)
        .clamp(0, surface_size.height);
    let right_inset = (shadow_extents.right.floor() as i32).saturating_sub(border).max(0);
    let bottom_inset = (shadow_extents.bottom.floor() as i32).saturating_sub(border).max(0);
    let right = surface_size
        .width
        .saturating_sub(right_inset)
        .clamp(left, surface_size.width);
    let bottom = surface_size
        .height
        .saturating_sub(bottom_inset)
        .clamp(top, surface_size.height);

    if left >= right || top >= bottom {
        return PixelRegion::new();
    }
    PixelRegion::from_rect(PixelRect::new(left, top, right - left, bottom - top))
}

/// Computes the conservative opaque [`PixelRegion`] for a CSD Wayland surface
/// in logical surface coordinates: the client rect inside `shadow_extents` with
/// the four `corner_radius` corner squares subtracted so the compositor blends
/// rounded corners and outer shadows cleanly while skipping blending on the
/// opaque interior.
pub fn build_csd_opaque_region(
    surface_size: PixelSize,
    shadow_extents: Thickness,
    corner_radius: i32,
) -> PixelRegion {
    if surface_size.width <= 0 || surface_size.height <= 0 {
        return PixelRegion::new();
    }
    let left = (shadow_extents.left.ceil() as i32).clamp(0, surface_size.width);
    let top = (shadow_extents.top.ceil() as i32).clamp(0, surface_size.height);
    let right_inset = (shadow_extents.right.ceil() as i32).max(0);
    let bottom_inset = (shadow_extents.bottom.ceil() as i32).max(0);
    let right = surface_size
        .width
        .saturating_sub(right_inset)
        .clamp(left, surface_size.width);
    let bottom = surface_size
        .height
        .saturating_sub(bottom_inset)
        .clamp(top, surface_size.height);

    let width = right - left;
    let height = bottom - top;
    if width <= 0 || height <= 0 {
        return PixelRegion::new();
    }

    let r = corner_radius.max(0).min(width / 2).min(height / 2);
    if r == 0 {
        return PixelRegion::from_rect(PixelRect::new(left, top, width, height));
    }

    // Build client rect and subtract the 4 corner cutouts to yield up to 3
    // strictly disjoint debanded horizontal strips (top inset, full middle,
    // bottom inset).
    let mut region = PixelRegion::from_rect(PixelRect::new(left, top, width, height));
    region.difference_rect(PixelRect::new(left, top, r, r));
    region.difference_rect(PixelRect::new(right - r, top, r, r));
    region.difference_rect(PixelRect::new(left, bottom - r, r, r));
    region.difference_rect(PixelRect::new(right - r, bottom - r, r, r));
    region
}

/// Emits debanded [`PixelRegion`] rectangles as `wl_surface.damage_buffer`
/// requests (falling back to full buffer damage if `region` is `None`).
#[cfg(target_os = "linux")]
pub fn emit_damage_buffer_region(
    wl_surface: &wayland_client::protocol::wl_surface::WlSurface,
    region: Option<&PixelRegion>,
    buffer_size: PixelSize,
) {
    match region {
        Some(region) if !region.is_empty() => {
            for rect in region.rects() {
                let clipped = rect.intersect(PixelRect::from_size(buffer_size));
                if clipped.width > 0 && clipped.height > 0 {
                    wl_surface.damage_buffer(clipped.x, clipped.y, clipped.width, clipped.height);
                }
            }
        }
        Some(_) => {}
        None => {
            if buffer_size.width > 0 && buffer_size.height > 0 {
                wl_surface.damage_buffer(0, 0, buffer_size.width, buffer_size.height);
            }
        }
    }
}

/// Creates a `wl_region` populated with the minimal debanded rectangles of
/// `region`. Caller is responsible for destroying the returned `WlRegion` after
/// passing it to `set_input_region` or `set_opaque_region`.
#[cfg(target_os = "linux")]
pub fn create_wl_region<D>(
    compositor: &wayland_client::protocol::wl_compositor::WlCompositor,
    qh: &wayland_client::QueueHandle<D>,
    region: &PixelRegion,
) -> wayland_client::protocol::wl_region::WlRegion
where
    D: wayland_client::Dispatch<wayland_client::protocol::wl_region::WlRegion, ()> + 'static,
{
    let wl_region = compositor.create_region(qh, ());
    for rect in region.rects() {
        if rect.width > 0 && rect.height > 0 {
            wl_region.add(rect.x, rect.y, rect.width, rect.height);
        }
    }
    wl_region
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csd_input_region_excludes_outer_shadow_but_keeps_resize_border() {
        let region = build_csd_input_region(
            PixelSize::new(840, 640),
            Thickness::uniform(20.0),
            6,
        );
        assert!(region.is_rect());
        assert_eq!(region.rects().collect::<Vec<_>>(), vec![PixelRect::new(14, 14, 812, 612)]);
        // Outer shadow pixel (5, 5) clicks through!
        assert!(!region.contains_xy(5, 5));
        // Resize border pixel (15, 15) hits!
        assert!(region.contains_xy(15, 15));
    }

    #[test]
    fn csd_opaque_region_subtracts_rounded_corners_into_three_disjoint_bands() {
        let region = build_csd_opaque_region(
            PixelSize::new(440, 340),
            Thickness::uniform(20.0),
            8,
        );
        let rects: Vec<PixelRect> = region.rects().collect();
        assert_eq!(
            rects,
            vec![
                PixelRect::new(28, 20, 384, 8),
                PixelRect::new(20, 28, 400, 284),
                PixelRect::new(28, 312, 384, 8),
            ]
        );
        // Rounded corner pixel (22, 22) is excluded from opaque region.
        assert!(!region.contains_xy(22, 22));
        // Interior pixel (200, 150) is opaque.
        assert!(region.contains_xy(200, 150));
    }

    #[test]
    fn damage_region_clips_and_debands_overlapping_rects() {
        let region = normalize_damage_region(
            &[
                PixelRect::new(-10, -10, 50, 50),
                PixelRect::new(20, 0, 30, 40),
                PixelRect::new(900, 700, 200, 200),
            ],
            PixelSize::new(1000, 800),
        );
        let rects: Vec<PixelRect> = region.rects().collect();
        assert_eq!(
            rects,
            vec![
                PixelRect::new(0, 0, 50, 40),
                PixelRect::new(900, 700, 100, 100),
            ]
        );
    }
}
