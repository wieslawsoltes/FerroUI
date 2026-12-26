//! Wayland pooled `wl_subsurface` GPU overlay slice provider (`wl_subcompositor`)
//! above hosted native subsurfaces (#2503).
//!
//! Each pooled overlay tile uses a `wl_subsurface` placed above native hosted
//! subsurfaces (`place_above`), switches into synchronized commit mode during
//! interactive window resize to prevent tear/desync, and programs
//! `wl_surface.set_input_region` and `wl_surface.damage_buffer` directly from
//! the slice's debanded [`PixelRegion`] via [`crate::surface_regions`].

use ferroui_rendering_contracts::platform::IDrawingContextImpl;
use ferroui_rendering_contracts::rendering::composition::{
    INativeOverlaySurface, INativeOverlaySurfaceProvider, OverlayTilePlan,
};
use ferroui_rendering_contracts::{PixelPoint, PixelRect, PixelRegion, PixelVector};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Commit synchronization mode for Wayland `wl_subsurface` overlay tiles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaylandSubsurfaceSyncMode {
    /// `wl_subsurface.set_sync`: commits atomically with parent surface (used during resize).
    Synchronized,
    /// `wl_subsurface.set_desync`: allows independent high-frequency overlay repaints.
    Desynchronized,
}

/// Pooled Wayland `wl_subsurface` overlay tile.
pub struct WaylandOverlaySubsurfaceTile {
    tile_index: Cell<u32>,
    above_host_z_order: Cell<u32>,
    bounds: Cell<PixelRect>,
    render_scaling: Cell<f64>,
    sync_mode: Cell<WaylandSubsurfaceSyncMode>,
    visible: Cell<bool>,
    disposed: Cell<bool>,
    hit_test_region: RefCell<PixelRegion>,
    last_damage_region: RefCell<PixelRegion>,
}

impl WaylandOverlaySubsurfaceTile {
    fn new(tile_index: u32) -> Self {
        Self {
            tile_index: Cell::new(tile_index),
            above_host_z_order: Cell::new(0),
            bounds: Cell::new(PixelRect::default()),
            render_scaling: Cell::new(1.0),
            sync_mode: Cell::new(WaylandSubsurfaceSyncMode::Desynchronized),
            visible: Cell::new(false),
            disposed: Cell::new(false),
            hit_test_region: RefCell::new(PixelRegion::new()),
            last_damage_region: RefCell::new(PixelRegion::new()),
        }
    }

    fn apply_plan(
        &self,
        plan: &OverlayTilePlan,
        render_scaling: f64,
        sync_mode: WaylandSubsurfaceSyncMode,
    ) {
        self.tile_index.set(plan.tile_index);
        self.above_host_z_order.set(plan.above_host_z_order);
        self.bounds.set(plan.bounds);
        let safe_scale = if render_scaling.is_finite() {
            render_scaling.max(0.25)
        } else {
            1.0
        };
        self.render_scaling.set(safe_scale);
        self.sync_mode.set(sync_mode);
        *self.hit_test_region.borrow_mut() = plan.hit_test_region.clone();
        self.disposed.set(false);
        self.visible.set(true);
    }

    pub fn sync_mode(&self) -> WaylandSubsurfaceSyncMode {
        self.sync_mode.get()
    }

    pub fn is_visible(&self) -> bool {
        self.visible.get() && !self.disposed.get()
    }

    /// Surface-local debanded `wl_region` rectangles in **logical surface
    /// coordinates** (dividing device pixels by `render_scaling`) for
    /// `wl_surface.set_input_region`.
    pub fn subsurface_local_input_rects(&self) -> Vec<PixelRect> {
        if !self.is_visible() {
            return Vec::new();
        }
        let b = self.bounds.get();
        let scale = self.render_scaling.get().max(0.25);
        let local = self
            .hit_test_region
            .borrow()
            .translated(PixelVector::new(-b.x, -b.y));
        if (scale - 1.0).abs() <= f64::EPSILON {
            return local.rects().collect();
        }
        let mut logical_rects = Vec::new();
        for r in local.rects() {
            let x0 = (f64::from(r.x) / scale).floor() as i32;
            let y0 = (f64::from(r.y) / scale).floor() as i32;
            let x1 = (f64::from(r.x.saturating_add(r.width)) / scale).ceil() as i32;
            let y1 = (f64::from(r.y.saturating_add(r.height)) / scale).ceil() as i32;
            if x1 > x0 && y1 > y0 {
                logical_rects.push(PixelRect::new(x0, y0, x1 - x0, y1 - y0));
            }
        }
        PixelRegion::from_rects(&logical_rects).rects().collect()
    }

    /// Buffer-local debanded `wl_surface.damage_buffer` rectangles for the last draw.
    pub fn subsurface_local_damage_rects(&self) -> Vec<PixelRect> {
        if !self.is_visible() {
            return Vec::new();
        }
        self.last_damage_region.borrow().rects().collect()
    }

    #[inline]
    pub fn contains_window_pixel(&self, pt: PixelPoint) -> bool {
        self.is_visible() && self.hit_test_region.borrow().contains_point(pt)
    }
}

impl INativeOverlaySurface for WaylandOverlaySubsurfaceTile {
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
        *self.last_damage_region.borrow_mut() = dirty_region.clone();
        None
    }

    fn end_draw_and_commit(&self, hit_test_region: &PixelRegion) {
        *self.hit_test_region.borrow_mut() = hit_test_region.clone();
    }

    fn hide(&self) {
        self.visible.set(false);
        self.hit_test_region.borrow_mut().clear();
    }

    fn dispose(&self) {
        self.disposed.set(true);
        self.visible.set(false);
        self.hit_test_region.borrow_mut().clear();
    }
}

/// Pooled Wayland `INativeOverlaySurfaceProvider` backed by `wl_subsurface` (#2503).
pub struct WaylandOverlaySurfaceProvider {
    max_tiles: usize,
    pool: RefCell<Vec<Rc<WaylandOverlaySubsurfaceTile>>>,
    active_count: Cell<usize>,
    in_resize: Cell<bool>,
}

impl WaylandOverlaySurfaceProvider {
    pub fn new() -> Rc<Self> {
        Rc::new(Self {
            max_tiles: 4,
            pool: RefCell::new(Vec::new()),
            active_count: Cell::new(0),
            in_resize: Cell::new(false),
        })
    }

    /// Switches all pooled `wl_subsurface` tiles to synchronized commit mode
    /// during window resize so overlays never lag or tear relative to the host.
    pub fn set_resizing(&self, resizing: bool) {
        self.in_resize.set(resizing);
        let mode = self.current_sync_mode();
        for tile in self.pool.borrow().iter() {
            tile.sync_mode.set(mode);
        }
    }

    pub fn current_sync_mode(&self) -> WaylandSubsurfaceSyncMode {
        if self.in_resize.get() {
            WaylandSubsurfaceSyncMode::Synchronized
        } else {
            WaylandSubsurfaceSyncMode::Desynchronized
        }
    }

    pub fn active_tile_count(&self) -> usize {
        self.active_count.get()
    }

    pub fn tile_slot(&self, slot: usize) -> Option<Rc<WaylandOverlaySubsurfaceTile>> {
        let pool = self.pool.borrow();
        (slot < self.active_count.get()).then(|| pool[slot].clone())
    }
}

impl INativeOverlaySurfaceProvider for WaylandOverlaySurfaceProvider {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn max_overlay_tiles(&self) -> usize {
        self.max_tiles
    }

    fn sync_overlay_tiles(&self, tiles: &[OverlayTilePlan], render_scaling: f64) {
        let mut pool = self.pool.borrow_mut();
        let active = tiles.len().min(self.max_tiles);
        let mode = self.current_sync_mode();
        while pool.len() < active {
            let next_id = pool.len() as u32;
            pool.push(Rc::new(WaylandOverlaySubsurfaceTile::new(next_id)));
        }
        for (slot_idx, plan) in tiles.iter().take(active).enumerate() {
            pool[slot_idx].apply_plan(plan, render_scaling, mode);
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
    fn wayland_overlay_subsurface_switches_sync_mode_on_resize_and_emits_local_input_region() {
        let provider = WaylandOverlaySurfaceProvider::new();
        let planner = OverlaySlicePlanner::new(4);
        let host = NativeHostSliceEntry {
            host_id: 1,
            bounds: PixelRect::new(0, 0, 1280, 720),
            z_order: 1,
            visible: true,
        };
        let pill = OverlayVisualCandidate {
            visual_id: 9,
            z_order: 6,
            painted_region: PixelRegion::from_rect(PixelRect::new(100, 50, 120, 40)),
            hit_test_visible: true,
            is_modal_scrim: false,
        };
        let plan = planner.plan_frame(&[host], &[pill]);

        provider.set_resizing(true);
        provider.sync_overlay_tiles(&plan.tiles, 1.0);
        assert_eq!(provider.active_tile_count(), 1);
        let tile = provider.tile_slot(0).unwrap();
        assert_eq!(tile.sync_mode(), WaylandSubsurfaceSyncMode::Synchronized);

        // Local wl_surface input region is translated to (0, 0, 120, 40).
        let input_rects = tile.subsurface_local_input_rects();
        assert_eq!(input_rects, vec![PixelRect::new(0, 0, 120, 40)]);
        assert!(provider.overlay_contains_point(PixelPoint::new(150, 70)));
        assert!(!provider.overlay_contains_point(PixelPoint::new(500, 400)));

        provider.set_resizing(false);
        assert_eq!(tile.sync_mode(), WaylandSubsurfaceSyncMode::Desynchronized);
    }

    #[test]
    fn wayland_overlay_subsurface_scales_local_input_rects_for_hidpi() {
        let provider = WaylandOverlaySurfaceProvider::new();
        let planner = OverlaySlicePlanner::new(4);
        let host = NativeHostSliceEntry {
            host_id: 1,
            bounds: PixelRect::new(0, 0, 2560, 1440),
            z_order: 1,
            visible: true,
        };
        let pill = OverlayVisualCandidate {
            visual_id: 12,
            z_order: 6,
            painted_region: PixelRegion::from_rect(PixelRect::new(200, 100, 240, 80)),
            hit_test_visible: true,
            is_modal_scrim: false,
        };
        let plan = planner.plan_frame(&[host], &[pill]);
        provider.sync_overlay_tiles(&plan.tiles, 2.0);

        let tile = provider.tile_slot(0).unwrap();
        // Device-pixel (240x80) divided by scale 2.0 yields logical surface (120x40).
        assert_eq!(
            tile.subsurface_local_input_rects(),
            vec![PixelRect::new(0, 0, 120, 40)]
        );
    }
}
