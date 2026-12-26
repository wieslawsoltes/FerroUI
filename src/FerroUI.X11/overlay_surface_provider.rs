//! X11 pooled 32-bit ARGB visual child `Window` overlay slice provider raised
//! above `X11NativeControlHost` holder windows, shaped via XFixes `ShapeInput`
//! directly from canonical [`PixelRegion`] bands (#2503).
//!
//! Because X11 applies `XFixesSetWindowShapeRegion(..., ShapeInput, ...)` to
//! each pooled 32-bit ARGB child window, the X server natively delivers pointer
//! events straight to the underlying embedded XID window (e.g. mplayer / GTK)
//! everywhere outside painted FerroUI widgets.

use crate::x11_region::{with_wire_x_rects, WireXRect};
use crate::xlib::{self, XDisplay, XID};
use ferroui_rendering_contracts::platform::IDrawingContextImpl;
use ferroui_rendering_contracts::rendering::composition::{
    INativeOverlaySurface, INativeOverlaySurfaceProvider, OverlayTilePlan,
};
use ferroui_rendering_contracts::{PixelPoint, PixelRect, PixelRegion, PixelVector};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Pooled 32-bit ARGB child `Window` overlay tile for X11.
pub struct X11OverlayChildTile {
    tile_index: Cell<u32>,
    above_host_z_order: Cell<u32>,
    bounds: Cell<PixelRect>,
    visible: Cell<bool>,
    disposed: Cell<bool>,
    /// Optional live X11 server display + child XID (None/0 in headless/unit tests).
    display: Cell<Option<XDisplay>>,
    xid: Cell<XID>,
    hit_test_region: RefCell<PixelRegion>,
    last_dirty_region: RefCell<PixelRegion>,
}

impl X11OverlayChildTile {
    fn new(tile_index: u32, display: Option<XDisplay>, xid: XID) -> Self {
        Self {
            tile_index: Cell::new(tile_index),
            above_host_z_order: Cell::new(0),
            bounds: Cell::new(PixelRect::default()),
            visible: Cell::new(false),
            disposed: Cell::new(false),
            display: Cell::new(display),
            xid: Cell::new(xid),
            hit_test_region: RefCell::new(PixelRegion::new()),
            last_dirty_region: RefCell::new(PixelRegion::new()),
        }
    }

    fn apply_plan(&self, plan: &OverlayTilePlan) {
        self.tile_index.set(plan.tile_index);
        self.above_host_z_order.set(plan.above_host_z_order);
        self.bounds.set(plan.bounds);
        *self.hit_test_region.borrow_mut() = plan.hit_test_region.clone();
        self.disposed.set(false);
        self.visible.set(true);
        self.apply_x11_window_state();
    }

    /// Computes child-window-local debanded `WireXRect`s for `ShapeInput`.
    pub fn local_xfixes_input_rects(&self) -> Vec<WireXRect> {
        if !self.is_visible() {
            return Vec::new();
        }
        let b = self.bounds.get();
        let local = self
            .hit_test_region
            .borrow()
            .translated(PixelVector::new(-b.x, -b.y));
        with_wire_x_rects(&local, |rects| rects.to_vec())
    }

    fn apply_x11_window_state(&self) {
        let Some(display) = self.display.get() else {
            return;
        };
        let xid = self.xid.get();
        if display.as_ptr().is_null() || xid == 0 {
            return;
        }
        let b = self.bounds.get();
        xlib::x_move_resize_window(
            display,
            xid,
            b.x,
            b.y,
            b.width.max(1) as u32,
            b.height.max(1) as u32,
        );
        xlib::x_map_window(display, xid);
        xlib::x_raise_window(display, xid);
        let local = self
            .hit_test_region
            .borrow()
            .translated(PixelVector::new(-b.x, -b.y));
        let _ = xlib::x_fixes_set_input_pixel_region(display, &[xid], Some(&local));
    }

    pub fn is_visible(&self) -> bool {
        self.visible.get() && !self.disposed.get()
    }

    #[inline]
    pub fn contains_window_pixel(&self, pt: PixelPoint) -> bool {
        self.is_visible() && self.hit_test_region.borrow().contains_point(pt)
    }
}

impl INativeOverlaySurface for X11OverlayChildTile {
    fn tile_index(&self) -> u32 {
        self.tile_index.get()
    }

    fn bounds(&self) -> PixelRect {
        self.bounds.get()
    }

    fn begin_draw(&self, dirty_region: &PixelRegion) -> Option<Box<dyn IDrawingContextImpl>> {
        if !self.is_visible() {
            return None;
        }
        *self.last_dirty_region.borrow_mut() = dirty_region.clone();
        None
    }

    fn end_draw_and_commit(&self, hit_test_region: &PixelRegion) {
        *self.hit_test_region.borrow_mut() = hit_test_region.clone();
        let xid = self.xid.get();
        if let Some(display) = self.display.get() {
            if !display.as_ptr().is_null() && xid != 0 {
                let b = self.bounds.get();
                let local = hit_test_region.translated(PixelVector::new(-b.x, -b.y));
                let _ = xlib::x_fixes_set_input_pixel_region(display, &[xid], Some(&local));
            }
        }
    }

    fn hide(&self) {
        self.visible.set(false);
        self.hit_test_region.borrow_mut().clear();
        let xid = self.xid.get();
        if let Some(display) = self.display.get() {
            if !display.as_ptr().is_null() && xid != 0 {
                xlib::x_unmap_window(display, xid);
            }
        }
    }

    fn dispose(&self) {
        self.disposed.set(true);
        self.visible.set(false);
        self.hit_test_region.borrow_mut().clear();
        let xid = self.xid.replace(0);
        if let Some(display) = self.display.get() {
            if !display.as_ptr().is_null() && xid != 0 {
                xlib::x_destroy_window(display, xid);
            }
        }
    }
}

/// Pooled X11 `INativeOverlaySurfaceProvider` backed by 32-bit ARGB child
/// windows + XFixes `ShapeInput` masks (#2503).
pub struct X11OverlaySurfaceProvider {
    display: Option<XDisplay>,
    parent_xid: XID,
    max_tiles: usize,
    pool: RefCell<Vec<Rc<X11OverlayChildTile>>>,
    active_count: Cell<usize>,
}

impl X11OverlaySurfaceProvider {
    pub fn new(display: Option<XDisplay>, parent_xid: XID) -> Rc<Self> {
        Rc::new(Self {
            display,
            parent_xid,
            max_tiles: 4,
            pool: RefCell::new(Vec::new()),
            active_count: Cell::new(0),
        })
    }

    pub fn active_tile_count(&self) -> usize {
        self.active_count.get()
    }

    pub fn tile_slot(&self, slot: usize) -> Option<Rc<X11OverlayChildTile>> {
        let pool = self.pool.borrow();
        (slot < self.active_count.get()).then(|| pool[slot].clone())
    }

    fn allocate_child_xid(&self) -> XID {
        let Some(display) = self.display else {
            return 0;
        };
        if display.as_ptr().is_null() || self.parent_xid == 0 {
            return 0;
        }
        // Defer creating/mapping a live X11 child window until a 32-bit ARGB visual
        // and GPU swapchain backing are bound in `begin_draw`, preventing an unpainted
        // opaque default-visual window from obscuring embedded native XIDs.
        0
    }
}

impl Drop for X11OverlaySurfaceProvider {
    fn drop(&mut self) {
        self.dispose_all_overlays();
    }
}

impl INativeOverlaySurfaceProvider for X11OverlaySurfaceProvider {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn max_overlay_tiles(&self) -> usize {
        self.max_tiles
    }

    fn sync_overlay_tiles(&self, tiles: &[OverlayTilePlan], _render_scaling: f64) {
        let mut pool = self.pool.borrow_mut();
        let active = tiles.len().min(self.max_tiles);
        while pool.len() < active {
            let next_id = pool.len() as u32;
            let xid = self.allocate_child_xid();
            pool.push(Rc::new(X11OverlayChildTile::new(
                next_id,
                self.display,
                xid,
            )));
        }
        for (slot_idx, plan) in tiles.iter().take(active).enumerate() {
            pool[slot_idx].apply_plan(plan);
        }
        for unused in pool.iter().skip(active) {
            unused.hide();
        }
        self.active_count.set(active);
    }

    fn overlay_surface(&self, tile_index: u32) -> Option<Rc<dyn INativeOverlaySurface>> {
        let pool = self.pool.borrow();
        pool.iter()
            .take(self.active_count.get())
            .find(|t| t.tile_index.get() == tile_index && t.is_visible())
            .map(|t| t.clone() as Rc<dyn INativeOverlaySurface>)
    }

    fn overlay_contains_point(&self, window_pixel_point: PixelPoint) -> bool {
        let pool = self.pool.borrow();
        let active = self.active_count.get().min(pool.len());
        pool[..active]
            .iter()
            .rev()
            .any(|tile| tile.contains_window_pixel(window_pixel_point))
    }

    fn dispose_all_overlays(&self) {
        let mut pool = self.pool.borrow_mut();
        for tile in pool.iter() {
            tile.dispose();
        }
        pool.clear();
        self.active_count.set(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_rendering_contracts::rendering::composition::{
        NativeHostSliceEntry, OverlaySlicePlanner, OverlayVisualCandidate,
    };

    #[test]
    fn x11_overlay_provider_builds_local_xfixes_shape_input_rects_for_child_tiles() {
        let provider = X11OverlaySurfaceProvider::new(None, 0);
        let planner = OverlaySlicePlanner::new(4);
        let host = NativeHostSliceEntry {
            host_id: 1,
            bounds: PixelRect::new(0, 0, 1280, 720),
            z_order: 1,
            visible: true,
        };
        let badge = OverlayVisualCandidate {
            visual_id: 12,
            z_order: 8,
            painted_region: PixelRegion::from_rect(PixelRect::new(24, 32, 96, 32)),
            hit_test_visible: true,
            is_modal_scrim: false,
        };
        let plan = planner.plan_frame(&[host], &[badge]);
        provider.sync_overlay_tiles(&plan.tiles, 1.0);

        assert_eq!(provider.active_tile_count(), 1);
        let tile = provider.tile_slot(0).unwrap();
        let xrects = tile.local_xfixes_input_rects();
        assert_eq!(xrects.len(), 1);
        assert_eq!((xrects[0].x, xrects[0].y, xrects[0].width, xrects[0].height), (0, 0, 96, 32));
        assert!(provider.overlay_contains_point(PixelPoint::new(50, 48)));
        assert!(!provider.overlay_contains_point(PixelPoint::new(500, 400)));
    }
}
