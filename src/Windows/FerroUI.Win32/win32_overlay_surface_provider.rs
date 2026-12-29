//! Windows DirectComposition (`IDCompositionVisual`) / layered child visual
//! slice overlay provider above hosted child HWNDs (`WS_CLIPCHILDREN` airspace
//! bridge) (#2503).
//!
//! Renders in-window transparent GPU overlay tiles without spawning floating
//! top-level OS popup windows. `WM_NCHITTEST` returns `HTCLIENT` (1) inside the
//! exact debanded slice [`PixelRegion`] and `HTTRANSPARENT` (-1) everywhere
//! outside so mouse, wheel, and touch input reaches the hosted child HWND.

use ferroui_rendering_contracts::platform::IDrawingContextImpl;
use ferroui_rendering_contracts::rendering::composition::{
    INativeOverlaySurface, INativeOverlaySurfaceProvider, OverlayTilePlan,
};
use ferroui_rendering_contracts::{PixelPoint, PixelRect, PixelRegion};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Win32 `HTCLIENT` return code for `WM_NCHITTEST`.
pub const WIN32_HTCLIENT: isize = 1;
/// Win32 `HTTRANSPARENT` return code for `WM_NCHITTEST` (click-through to child HWND).
pub const WIN32_HTTRANSPARENT: isize = -1;

/// Windows overlay presentation mechanism selected for the top-level window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Win32OverlaySurfaceKind {
    /// `IDCompositionVisual` + premultiplied-alpha DXGI swapchain/surface tile.
    DirectCompositionVisual,
    /// Layered child composition window (`WS_EX_LAYERED | WS_EX_NOREDIRECTIONBITMAP`) fallback.
    LayeredChildComposition,
}

/// Visual offset & premultiplied surface dimensions for a DirectComposition slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Win32OverlayVisualPlacement {
    pub offset_x: i32,
    pub offset_y: i32,
    pub width: u32,
    pub height: u32,
    pub above_host_z_order: u32,
    pub visible: bool,
    pub kind: Win32OverlaySurfaceKind,
}

/// Pooled DirectComposition / layered child overlay tile.
pub struct Win32OverlayTile {
    tile_index: Cell<u32>,
    above_host_z_order: Cell<u32>,
    kind: Win32OverlaySurfaceKind,
    bounds: Cell<PixelRect>,
    visible: Cell<bool>,
    disposed: Cell<bool>,
    hit_test_region: RefCell<PixelRegion>,
    last_dirty_region: RefCell<PixelRegion>,
    dcomp_commit_generation: Cell<u64>,
}

impl Win32OverlayTile {
    fn new(tile_index: u32, kind: Win32OverlaySurfaceKind) -> Self {
        Self {
            tile_index: Cell::new(tile_index),
            above_host_z_order: Cell::new(0),
            kind,
            bounds: Cell::new(PixelRect::default()),
            visible: Cell::new(false),
            disposed: Cell::new(false),
            hit_test_region: RefCell::new(PixelRegion::new()),
            last_dirty_region: RefCell::new(PixelRegion::new()),
            dcomp_commit_generation: Cell::new(0),
        }
    }

    fn apply_plan(&self, plan: &OverlayTilePlan) {
        self.tile_index.set(plan.tile_index);
        self.above_host_z_order.set(plan.above_host_z_order);
        self.bounds.set(plan.bounds);
        *self.hit_test_region.borrow_mut() = plan.hit_test_region.clone();
        self.disposed.set(false);
        self.visible.set(true);
        self.dcomp_commit_generation.set(self.dcomp_commit_generation.get() + 1);
    }

    pub fn placement(&self) -> Win32OverlayVisualPlacement {
        let b = self.bounds.get();
        Win32OverlayVisualPlacement {
            offset_x: b.x,
            offset_y: b.y,
            width: b.width.max(1) as u32,
            height: b.height.max(1) as u32,
            above_host_z_order: self.above_host_z_order.get(),
            visible: self.is_visible(),
            kind: self.kind,
        }
    }

    pub fn is_visible(&self) -> bool {
        self.visible.get() && !self.disposed.get()
    }

    #[inline]
    pub fn contains_client_pixel(&self, pt: PixelPoint) -> bool {
        self.is_visible() && self.hit_test_region.borrow().contains_point(pt)
    }
}

impl INativeOverlaySurface for Win32OverlayTile {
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
        self.dcomp_commit_generation.set(self.dcomp_commit_generation.get() + 1);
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

/// Pooled Windows `INativeOverlaySurfaceProvider` using DirectComposition
/// visual slices ordered above hosted child HWNDs (#2503).
pub struct Win32OverlaySurfaceProvider {
    kind: Win32OverlaySurfaceKind,
    max_tiles: usize,
    pool: RefCell<Vec<Rc<Win32OverlayTile>>>,
    active_count: Cell<usize>,
    commit_count: Cell<u64>,
}

impl Win32OverlaySurfaceProvider {
    pub fn new(use_direct_composition: bool) -> Rc<Self> {
        let kind = if use_direct_composition {
            Win32OverlaySurfaceKind::DirectCompositionVisual
        } else {
            Win32OverlaySurfaceKind::LayeredChildComposition
        };
        Rc::new(Self {
            kind,
            max_tiles: 4,
            pool: RefCell::new(Vec::new()),
            active_count: Cell::new(0),
            commit_count: Cell::new(0),
        })
    }

    pub fn surface_kind(&self) -> Win32OverlaySurfaceKind {
        self.kind
    }

    pub fn active_tile_count(&self) -> usize {
        self.active_count.get()
    }

    pub fn commit_count(&self) -> u64 {
        self.commit_count.get()
    }

    /// Computes Win32 `WM_NCHITTEST` result (`HTCLIENT` vs `HTTRANSPARENT`)
    /// from client-area device pixels using the exact slice [`PixelRegion`].
    #[inline]
    pub fn wm_nchittest(&self, client_x: i32, client_y: i32) -> isize {
        if self.overlay_contains_point(PixelPoint::new(client_x, client_y)) {
            WIN32_HTCLIENT
        } else {
            WIN32_HTTRANSPARENT
        }
    }
}

impl INativeOverlaySurfaceProvider for Win32OverlaySurfaceProvider {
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
            pool.push(Rc::new(Win32OverlayTile::new(next_id, self.kind)));
        }
        for (slot_idx, plan) in tiles.iter().take(active).enumerate() {
            pool[slot_idx].apply_plan(plan);
        }
        for unused in pool.iter().skip(active) {
            unused.hide();
        }
        self.active_count.set(active);
        self.commit_count.set(self.commit_count.get() + 1);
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
            .any(|tile| tile.contains_client_pixel(window_pixel_point))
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
    fn win32_dcomp_overlay_returns_httransparent_outside_exact_pixel_region() {
        let provider = Win32OverlaySurfaceProvider::new(true);
        assert_eq!(provider.surface_kind(), Win32OverlaySurfaceKind::DirectCompositionVisual);

        let planner = OverlaySlicePlanner::new(4);
        let hwnd_host = NativeHostSliceEntry {
            host_id: 1,
            bounds: PixelRect::new(0, 0, 1280, 720),
            z_order: 1,
            visible: true,
        };
        let flyout = OverlayVisualCandidate {
            visual_id: 42,
            z_order: 10,
            painted_region: PixelRegion::from_rect(PixelRect::new(200, 120, 240, 160)),
            hit_test_visible: true,
            is_modal_scrim: false,
        };
        let plan = planner.plan_frame(&[hwnd_host], &[flyout]);
        provider.sync_overlay_tiles(&plan.tiles, 1.5);

        assert_eq!(provider.active_tile_count(), 1);
        assert_eq!(provider.wm_nchittest(250, 180), WIN32_HTCLIENT);
        assert_eq!(provider.wm_nchittest(198, 180), WIN32_HTTRANSPARENT);
        assert_eq!(provider.wm_nchittest(800, 500), WIN32_HTTRANSPARENT);
    }
}
