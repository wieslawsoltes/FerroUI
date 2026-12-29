//! Android `SurfaceControl` / `AHardwareBuffer` (API 29+) and translucent
//! `TextureView` fallback GPU overlay surface provider above hosted Android
//! `View`s (#2502).
//!
//! Aligned with the FerroUI Android `AHardwareBuffer` pipeline, pooled
//! transparent overlay surfaces stack above hosted Android views inside
//! `FerroView`'s root `FrameLayout`, forwarding `dispatchTouchEvent` straight
//! to the underlying Android `View` wherever the exact slice [`PixelRegion`]
//! does not contain the touch coordinates.

use ferroui_rendering_contracts::platform::IDrawingContextImpl;
use ferroui_rendering_contracts::rendering::composition::{
    INativeOverlaySurface, INativeOverlaySurfaceProvider, OverlayTilePlan,
};
use ferroui_rendering_contracts::{PixelPoint, PixelRect, PixelRegion};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Minimum Android SDK level supporting `ASurfaceControl` + `AHardwareBuffer`
/// transaction compositing (`Build.VERSION_CODES.Q`, API 29).
pub const ANDROID_SURFACE_CONTROL_MIN_API: i32 = 29;

/// Backing Android overlay presentation mechanism.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AndroidOverlayBackend {
    /// Zero-copy `ASurfaceControl` + `AHardwareBuffer` swapchain (API 29+).
    SurfaceControlHardwareBuffer,
    /// Pooled translucent `TextureView` (`setOpaque(false)`) fallback (API < 29).
    TranslucentTextureView,
}

/// Selects the optimal Android overlay backend for the device SDK level.
#[inline]
pub const fn select_android_overlay_backend(api_level: i32) -> AndroidOverlayBackend {
    if api_level >= ANDROID_SURFACE_CONTROL_MIN_API {
        AndroidOverlayBackend::SurfaceControlHardwareBuffer
    } else {
        AndroidOverlayBackend::TranslucentTextureView
    }
}

/// Device-pixel `FrameLayout.LayoutParams` and `SurfaceControl` transaction state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AndroidOverlayLayoutParams {
    pub left_margin: i32,
    pub top_margin: i32,
    pub width: i32,
    pub height: i32,
    pub z_order: i32,
    pub visible: bool,
    pub backend: AndroidOverlayBackend,
}

/// Pooled Android overlay surface tile.
pub struct AndroidOverlaySurfaceTile {
    tile_index: Cell<u32>,
    above_host_z_order: Cell<u32>,
    backend: AndroidOverlayBackend,
    bounds: Cell<PixelRect>,
    visible: Cell<bool>,
    disposed: Cell<bool>,
    hit_test_region: RefCell<PixelRegion>,
    last_dirty_region: RefCell<PixelRegion>,
    transaction_generation: Cell<u64>,
}

impl AndroidOverlaySurfaceTile {
    fn new(tile_index: u32, backend: AndroidOverlayBackend) -> Self {
        Self {
            tile_index: Cell::new(tile_index),
            above_host_z_order: Cell::new(0),
            backend,
            bounds: Cell::new(PixelRect::default()),
            visible: Cell::new(false),
            disposed: Cell::new(false),
            hit_test_region: RefCell::new(PixelRegion::new()),
            last_dirty_region: RefCell::new(PixelRegion::new()),
            transaction_generation: Cell::new(0),
        }
    }

    fn apply_plan(&self, plan: &OverlayTilePlan) {
        self.tile_index.set(plan.tile_index);
        self.above_host_z_order.set(plan.above_host_z_order);
        self.bounds.set(plan.bounds);
        *self.hit_test_region.borrow_mut() = plan.hit_test_region.clone();
        self.disposed.set(false);
        self.visible.set(true);
        self.transaction_generation.set(self.transaction_generation.get() + 1);
    }

    pub fn layout_params(&self) -> AndroidOverlayLayoutParams {
        let b = self.bounds.get();
        let z_clamped = self.above_host_z_order.get().min(i32::MAX as u32 - 1) as i32;
        AndroidOverlayLayoutParams {
            left_margin: b.x,
            top_margin: b.y,
            width: b.width.max(1),
            height: b.height.max(1),
            z_order: z_clamped + 1,
            visible: self.is_visible(),
            backend: self.backend,
        }
    }

    pub fn is_visible(&self) -> bool {
        self.visible.get() && !self.disposed.get()
    }

    #[inline]
    pub fn contains_touch_pixel(&self, pt: PixelPoint) -> bool {
        self.is_visible() && self.hit_test_region.borrow().contains_point(pt)
    }
}

impl INativeOverlaySurface for AndroidOverlaySurfaceTile {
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
        self.transaction_generation.set(self.transaction_generation.get() + 1);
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

/// Pooled Android `INativeOverlaySurfaceProvider` managing `SurfaceControl` /
/// `AHardwareBuffer` or `TextureView` overlay slices above hosted Android Views (#2502).
pub struct AndroidOverlaySurfaceProvider {
    backend: AndroidOverlayBackend,
    max_tiles: usize,
    pool: RefCell<Vec<Rc<AndroidOverlaySurfaceTile>>>,
    active_count: Cell<usize>,
}

impl AndroidOverlaySurfaceProvider {
    pub fn for_api_level(api_level: i32) -> Rc<Self> {
        Rc::new(Self {
            backend: select_android_overlay_backend(api_level),
            max_tiles: 4,
            pool: RefCell::new(Vec::new()),
            active_count: Cell::new(0),
        })
    }

    pub fn backend(&self) -> AndroidOverlayBackend {
        self.backend
    }

    pub fn active_tile_count(&self) -> usize {
        self.active_count.get()
    }

    /// Evaluates Android `ViewGroup::dispatchTouchEvent` in device pixels.
    /// Returns `true` when a FerroUI overlay intercepts the touch, `false` to
    /// pass straight through to the underlying native Android `View`.
    #[inline]
    pub fn should_intercept_touch(&self, x_px: f32, y_px: f32) -> bool {
        if !x_px.is_finite() || !y_px.is_finite() {
            return false;
        }
        self.overlay_contains_point(PixelPoint::new(x_px.floor() as i32, y_px.floor() as i32))
    }
}

impl INativeOverlaySurfaceProvider for AndroidOverlaySurfaceProvider {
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
            pool.push(Rc::new(AndroidOverlaySurfaceTile::new(
                next_id,
                self.backend,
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
            .any(|tile| tile.contains_touch_pixel(window_pixel_point))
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
    fn android_overlay_selects_surface_control_on_api29_and_routes_touches() {
        assert_eq!(
            select_android_overlay_backend(34),
            AndroidOverlayBackend::SurfaceControlHardwareBuffer
        );
        assert_eq!(
            select_android_overlay_backend(28),
            AndroidOverlayBackend::TranslucentTextureView
        );

        let provider = AndroidOverlaySurfaceProvider::for_api_level(34);
        let planner = OverlaySlicePlanner::new(4);
        let host = NativeHostSliceEntry {
            host_id: 1,
            bounds: PixelRect::new(0, 0, 1080, 2400),
            z_order: 1,
            visible: true,
        };
        let pill = OverlayVisualCandidate {
            visual_id: 10,
            z_order: 8,
            painted_region: PixelRegion::from_rect(PixelRect::new(40, 80, 200, 64)),
            hit_test_visible: true,
            is_modal_scrim: false,
        };
        let plan = planner.plan_frame(&[host], &[pill]);
        provider.sync_overlay_tiles(&plan.tiles, 2.75);

        assert_eq!(provider.active_tile_count(), 1);
        assert!(provider.should_intercept_touch(120.0, 110.0));
        assert!(!provider.should_intercept_touch(500.0, 1200.0));
    }
}
