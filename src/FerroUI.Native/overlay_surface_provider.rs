//! macOS AppKit pooled `CAMetalLayer` / `CALayer` overlay surface provider
//! above live `NativeControlHost` `NSView`s (#2501).
//!
//! The view of a top-level draws over its native views, so none of these tiles is needed there
//! (#2672): a native view is placed below the view of the top-level, whose layer has no background,
//! and shows through the place its host clears in the scene. `NSView::hitTest:` of the top-level
//! gives the pointer to it in the region [`set_native_regions`] is given. The tiles are bookkeeping
//! for a top-level without a native host; nothing is drawn into them.
//!
//! [`set_native_regions`]: INativeOverlaySurfaceProvider::set_native_regions

use crate::interop::{FrnRect, IFrnNativeControlHost};
use ferroui_microcom::ComPtr;
use ferroui_rendering_contracts::platform::IDrawingContextImpl;
use ferroui_rendering_contracts::rendering::composition::{
    INativeOverlaySurface, INativeOverlaySurfaceProvider, OverlayTilePlan,
};
use ferroui_rendering_contracts::{PixelPoint, PixelRect, PixelRegion, Rect};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Backing Core Animation layer type selected for macOS overlay tiles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MacOverlayLayerKind {
    /// Transparent `CAMetalLayer` (`isOpaque = NO`) for Vello / Skia Metal / ProGPU.
    CaMetalLayer,
    /// Transparent `CALayer` (`isOpaque = NO`) for Quartz Core Graphics.
    CaLayer,
}

/// AppKit point-space geometry derived from a device-pixel [`PixelRect`] tile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MacOverlayFrameMetrics {
    /// Position & size in AppKit points (`device_px / contents_scale`).
    pub frame_points: Rect,
    /// Backing `CALayer.contentsScale`.
    pub contents_scale: f64,
    /// Backing drawable pixel size `(width, height)`.
    pub backing_pixels: (u32, u32),
    /// Always `false` so transparent regions reveal the hosted `NSView`.
    pub is_opaque: bool,
}

/// Converts a device-pixel overlay tile rectangle into AppKit point metrics.
pub fn mac_overlay_frame_metrics(bounds: PixelRect, render_scaling: f64) -> MacOverlayFrameMetrics {
    let scale = if render_scaling.is_finite() && render_scaling > 0.0 {
        render_scaling
    } else {
        1.0
    };
    let w_px = bounds.width.max(1) as u32;
    let h_px = bounds.height.max(1) as u32;
    MacOverlayFrameMetrics {
        frame_points: Rect::new(
            f64::from(bounds.x) / scale,
            f64::from(bounds.y) / scale,
            f64::from(w_px) / scale,
            f64::from(h_px) / scale,
        ),
        contents_scale: scale,
        backing_pixels: (w_px, h_px),
        is_opaque: false,
    }
}

/// A pooled macOS layer-hosting overlay `NSView` / `CAMetalLayer` tile.
pub struct MacOverlayTile {
    tile_index: Cell<u32>,
    above_host_z_order: Cell<u32>,
    layer_kind: MacOverlayLayerKind,
    bounds: Cell<PixelRect>,
    render_scaling: Cell<f64>,
    visible: Cell<bool>,
    disposed: Cell<bool>,
    hit_test_region: RefCell<PixelRegion>,
    last_dirty_region: RefCell<PixelRegion>,
    recycle_count: Cell<u64>,
}

impl MacOverlayTile {
    fn new(tile_index: u32, layer_kind: MacOverlayLayerKind) -> Self {
        Self {
            tile_index: Cell::new(tile_index),
            above_host_z_order: Cell::new(0),
            layer_kind,
            bounds: Cell::new(PixelRect::default()),
            render_scaling: Cell::new(1.0),
            visible: Cell::new(false),
            disposed: Cell::new(false),
            hit_test_region: RefCell::new(PixelRegion::new()),
            last_dirty_region: RefCell::new(PixelRegion::new()),
            recycle_count: Cell::new(0),
        }
    }

    fn apply_plan(&self, plan: &OverlayTilePlan, render_scaling: f64) {
        let was_visible = self.visible.get();
        self.tile_index.set(plan.tile_index);
        self.above_host_z_order.set(plan.above_host_z_order);
        self.bounds.set(plan.bounds);
        self.render_scaling.set(render_scaling.max(0.25));
        *self.hit_test_region.borrow_mut() = plan.hit_test_region.clone();
        self.disposed.set(false);
        self.visible.set(true);
        if was_visible {
            self.recycle_count.set(self.recycle_count.get() + 1);
        }
    }

    /// AppKit point-space metrics for positioning the pooled `NSView` & `CAMetalLayer`.
    pub fn frame_metrics(&self) -> MacOverlayFrameMetrics {
        mac_overlay_frame_metrics(self.bounds.get(), self.render_scaling.get())
    }

    /// Backing Core Animation layer kind (`CAMetalLayer` or `CALayer`).
    pub fn layer_kind(&self) -> MacOverlayLayerKind {
        self.layer_kind
    }

    /// Whether this pooled tile is currently visible above hosted `NSView`s.
    pub fn is_visible(&self) -> bool {
        self.visible.get() && !self.disposed.get()
    }

    /// Number of times this pooled `NSView`/layer slot was recycled without view churn.
    pub fn recycle_count(&self) -> u64 {
        self.recycle_count.get()
    }

    /// Evaluates AppKit `NSView::hitTest:` in top-level device pixels.
    #[inline]
    pub fn hit_test_pixel(&self, pt: PixelPoint) -> bool {
        self.is_visible() && self.hit_test_region.borrow().contains_point(pt)
    }

    /// Evaluates AppKit `NSView::hitTest:` in top-level logical points.
    #[inline]
    pub fn hit_test_point(&self, x_pts: f64, y_pts: f64) -> bool {
        if !x_pts.is_finite() || !y_pts.is_finite() {
            return false;
        }
        let scale = self.render_scaling.get();
        self.hit_test_pixel(PixelPoint::new(
            (x_pts * scale).floor() as i32,
            (y_pts * scale).floor() as i32,
        ))
    }
}

impl INativeOverlaySurface for MacOverlayTile {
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
        // GPU drawing context is attached by the active Metal/Quartz render target.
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

/// Pooled macOS AppKit `INativeOverlaySurfaceProvider` synchronizing overlay
/// `NSView` / `CAMetalLayer` tiles inside `CATransaction` batches (#2501).
pub struct MacOverlaySurfaceProvider {
    layer_kind: MacOverlayLayerKind,
    max_tiles: usize,
    pool: RefCell<Vec<Rc<MacOverlayTile>>>,
    active_count: Cell<usize>,
    catransaction_commits: Cell<u64>,
    render_scaling: Cell<f64>,
    /// The native views of the top-level.
    native_host: RefCell<Option<ComPtr<IFrnNativeControlHost>>>,
}

/// The rectangles of `region` in points of the view.
fn point_rectangles(region: &PixelRegion, render_scaling: f64) -> Vec<FrnRect> {
    let scale = if render_scaling.is_finite() && render_scaling > 0.0 { render_scaling } else { 1.0 };
    let points = |pixels: i32| f64::from(pixels) / scale;
    region
        .rects()
        .map(|rect| FrnRect { x: points(rect.x), y: points(rect.y), width: points(rect.width), height: points(rect.height) })
        .collect()
}

impl MacOverlaySurfaceProvider {
    /// Gives the provider the host of the native views of the top-level. They lie below its view
    /// from then on.
    pub(crate) fn set_native_host(&self, host: Option<ComPtr<IFrnNativeControlHost>>) {
        *self.native_host.borrow_mut() = host;
    }

    pub fn new(layer_kind: MacOverlayLayerKind) -> Rc<Self> {
        Rc::new(Self {
            layer_kind,
            max_tiles: 4,
            pool: RefCell::new(Vec::new()),
            active_count: Cell::new(0),
            catransaction_commits: Cell::new(0),
            render_scaling: Cell::new(1.0),
            native_host: RefCell::new(None),
        })
    }

    /// Number of synchronized `CATransaction` presentation batches committed.
    pub fn catransaction_commits(&self) -> u64 {
        self.catransaction_commits.get()
    }

    /// Number of currently visible pooled overlay tiles.
    pub fn active_tile_count(&self) -> usize {
        self.active_count.get()
    }

    /// Total pooled overlay slots retained for recycling across frames.
    pub fn pooled_slot_count(&self) -> usize {
        self.pool.borrow().len()
    }

    /// Synchronous AppKit point-coordinate hit-test for `NSView::hitTest:`.
    pub fn hit_test_points(&self, x_pts: f64, y_pts: f64) -> bool {
        if !x_pts.is_finite() || !y_pts.is_finite() {
            return false;
        }
        let scale = self.render_scaling.get();
        self.overlay_contains_point(PixelPoint::new(
            (x_pts * scale).floor() as i32,
            (y_pts * scale).floor() as i32,
        ))
    }
}

impl INativeOverlaySurfaceProvider for MacOverlaySurfaceProvider {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn max_overlay_tiles(&self) -> usize {
        self.max_tiles
    }

    fn sync_overlay_tiles(&self, tiles: &[OverlayTilePlan], render_scaling: f64) {
        let scale = if render_scaling.is_finite() && render_scaling > 0.0 {
            render_scaling.max(0.25)
        } else {
            1.0
        };
        self.render_scaling.set(scale);

        let mut pool = self.pool.borrow_mut();
        let active = tiles.len().min(self.max_tiles);
        while pool.len() < active {
            let next_id = pool.len() as u32;
            pool.push(Rc::new(MacOverlayTile::new(next_id, self.layer_kind)));
        }
        for (slot_idx, tile_plan) in tiles.iter().take(active).enumerate() {
            pool[slot_idx].apply_plan(tile_plan, scale);
        }
        for unused in pool.iter().skip(active) {
            unused.hide();
        }
        self.active_count.set(active);
        // Commit frame layout changes atomically within a CATransaction batch.
        self.catransaction_commits.set(self.catransaction_commits.get() + 1);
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
            .any(|tile| tile.hit_test_pixel(window_pixel_point))
    }

    fn dispose_all_overlays(&self) {
        let mut pool = self.pool.borrow_mut();
        for tile in pool.iter() {
            tile.dispose();
        }
        pool.clear();
        self.active_count.set(0);
    }

    fn draws_over_native_hosts(&self) -> bool {
        self.native_host.borrow().is_some()
    }

    fn set_native_regions(&self, _shown: &PixelRegion, interactive: &PixelRegion, render_scaling: f64) {
        let host = self.native_host.borrow().clone();
        if let Some(host) = host {
            let mut rects = point_rectangles(interactive, render_scaling);
            // SAFETY: the native side copies `count` rectangles before it returns.
            unsafe { host.set_input_region(rects.as_mut_ptr(), rects.len() as i32) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_rendering_contracts::rendering::composition::{
        NativeHostSliceEntry, OverlaySlicePlanner, OverlayVisualCandidate,
    };

    #[test]
    fn mac_overlay_provider_pools_metal_layers_and_passes_through_outside_pixel_region() {
        let provider = MacOverlaySurfaceProvider::new(MacOverlayLayerKind::CaMetalLayer);
        let planner = OverlaySlicePlanner::new(provider.max_overlay_tiles());
        let host = NativeHostSliceEntry {
            host_id: 1,
            bounds: PixelRect::new(0, 0, 1280, 720),
            z_order: 1,
            visible: true,
        };
        let corner_a = OverlayVisualCandidate {
            visual_id: 10,
            z_order: 5,
            painted_region: PixelRegion::from_rect(PixelRect::new(20, 20, 100, 40)),
            hit_test_visible: true,
            is_modal_scrim: false,
        };
        let corner_b = OverlayVisualCandidate {
            visual_id: 11,
            z_order: 6,
            painted_region: PixelRegion::from_rect(PixelRect::new(1160, 640, 80, 40)),
            hit_test_visible: true,
            is_modal_scrim: false,
        };
        let plan = planner.plan_frame(&[host], &[corner_a, corner_b]);
        provider.sync_overlay_tiles(&plan.tiles, 2.0);
        assert_eq!(provider.active_tile_count(), 2);
        assert_eq!(provider.pooled_slot_count(), 2);
        assert_eq!(provider.catransaction_commits(), 1);

        // Retinal 2x scaling maps (20, 20, 100, 40) px to (10, 10, 50, 20) AppKit points.
        assert!(provider.hit_test_points(25.0, 15.0));
        // Click over the WKWebView center passes straight through!
        assert!(!provider.hit_test_points(320.0, 180.0));

        // Second frame recycles the same pooled NSView/CAMetalLayer slots without churn.
        provider.sync_overlay_tiles(&plan.tiles, 2.0);
        assert_eq!(provider.pooled_slot_count(), 2);
        assert_eq!(provider.catransaction_commits(), 2);

        // Shrinking to 0 tiles hides slots without destroying the pool until dispose.
        provider.sync_overlay_tiles(&[], 2.0);
        assert_eq!(provider.active_tile_count(), 0);
        assert_eq!(provider.pooled_slot_count(), 2);
        assert!(!provider.hit_test_points(25.0, 15.0));
    }
}
