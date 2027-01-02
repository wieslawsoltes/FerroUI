//! Browser pooled `<canvas>` overlay slice provider positioned in CSS device
//! pixels above hosted DOM `HTMLElement`s (`<iframe>`, `<video>`, DOM inputs)
//! (#2502).
//!
//! The canvas of the view lies over its native elements, so none of these tiles is needed there
//! (#2672): an element is placed below the canvas and shows through the place its host clears in
//! the scene, and the pointer goes to it in the region [`set_native_regions`] is given. The tiles
//! are bookkeeping for a view without an element of its own, which has no native controls either;
//! nothing is drawn into them.
//!
//! [`set_native_regions`]: INativeOverlaySurfaceProvider::set_native_regions

use crate::interop::{native_control_host_helper, JsObject};
use ferroui_rendering_contracts::platform::IDrawingContextImpl;
use ferroui_rendering_contracts::rendering::composition::{
    INativeOverlaySurface, INativeOverlaySurfaceProvider, OverlayTilePlan,
};
use ferroui_rendering_contracts::{PixelPoint, PixelRect, PixelRegion};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Base CSS `z-index` for overlay `<canvas>` tiles stacked above `nativeHost`.
pub const BROWSER_OVERLAY_BASE_Z_INDEX: i32 = 1000;

/// GPU/Canvas context mode used to render pooled browser overlay `<canvas>` tiles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowserOverlayGraphicsMode {
    /// Shared `GPUDevice` / secondary WebGPU `<canvas>` context.
    WebGpuSharedDevice,
    /// Secondary WebGL2 context.
    WebGl2,
    /// Lightweight 2D canvas fallback.
    Canvas2D,
}

/// Exact CSS positioning & DOM style properties for a pooled overlay `<canvas>`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BrowserOverlayCanvasStyle {
    /// CSS `left` in logical CSS pixels (`device_px / dpr`).
    pub css_left: f64,
    /// CSS `top` in logical CSS pixels.
    pub css_top: f64,
    /// CSS `width` in logical CSS pixels.
    pub css_width: f64,
    /// CSS `height` in logical CSS pixels.
    pub css_height: f64,
    /// Backing canvas buffer `width` in device pixels.
    pub backing_width: u32,
    /// Backing canvas buffer `height` in device pixels.
    pub backing_height: u32,
    /// CSS `z-index` ordered strictly above hosted DOM elements.
    pub z_index: i32,
    /// Container uses `pointer-events: none` unless dynamically capturing a hit.
    pub container_pointer_events_none: bool,
    pub visible: bool,
}

/// Computes CSS device-pixel placement for an overlay `<canvas>` tile.
pub fn browser_overlay_canvas_style(
    bounds: PixelRect,
    device_pixel_ratio: f64,
    above_host_z_order: u32,
    visible: bool,
) -> BrowserOverlayCanvasStyle {
    let dpr = if device_pixel_ratio.is_finite() && device_pixel_ratio > 0.0 {
        device_pixel_ratio.max(0.25)
    } else {
        1.0
    };
    let bw = bounds.width.max(1) as u32;
    let bh = bounds.height.max(1) as u32;
    let z_offset = (above_host_z_order.min(i32::MAX as u32 - 1) as i32) + 1;
    BrowserOverlayCanvasStyle {
        css_left: f64::from(bounds.x) / dpr,
        css_top: f64::from(bounds.y) / dpr,
        css_width: f64::from(bw) / dpr,
        css_height: f64::from(bh) / dpr,
        backing_width: bw,
        backing_height: bh,
        z_index: BROWSER_OVERLAY_BASE_Z_INDEX.saturating_add(z_offset),
        container_pointer_events_none: true,
        visible,
    }
}

/// Pooled browser `<canvas>` overlay tile.
pub struct BrowserOverlayCanvasTile {
    tile_index: Cell<u32>,
    above_host_z_order: Cell<u32>,
    mode: BrowserOverlayGraphicsMode,
    bounds: Cell<PixelRect>,
    dpr: Cell<f64>,
    visible: Cell<bool>,
    disposed: Cell<bool>,
    hit_test_region: RefCell<PixelRegion>,
    last_dirty_region: RefCell<PixelRegion>,
}

impl BrowserOverlayCanvasTile {
    fn new(tile_index: u32, mode: BrowserOverlayGraphicsMode) -> Self {
        Self {
            tile_index: Cell::new(tile_index),
            above_host_z_order: Cell::new(0),
            mode,
            bounds: Cell::new(PixelRect::default()),
            dpr: Cell::new(1.0),
            visible: Cell::new(false),
            disposed: Cell::new(false),
            hit_test_region: RefCell::new(PixelRegion::new()),
            last_dirty_region: RefCell::new(PixelRegion::new()),
        }
    }

    fn apply_plan(&self, plan: &OverlayTilePlan, dpr: f64) {
        let clamped_dpr = if dpr.is_finite() && dpr > 0.0 {
            dpr.max(0.25)
        } else {
            1.0
        };
        self.tile_index.set(plan.tile_index);
        self.above_host_z_order.set(plan.above_host_z_order);
        self.bounds.set(plan.bounds);
        self.dpr.set(clamped_dpr);
        *self.hit_test_region.borrow_mut() = plan.hit_test_region.clone();
        self.disposed.set(false);
        self.visible.set(true);
    }

    pub fn graphics_mode(&self) -> BrowserOverlayGraphicsMode {
        self.mode
    }

    pub fn style(&self) -> BrowserOverlayCanvasStyle {
        browser_overlay_canvas_style(
            self.bounds.get(),
            self.dpr.get(),
            self.above_host_z_order.get(),
            self.is_visible(),
        )
    }

    pub fn is_visible(&self) -> bool {
        self.visible.get() && !self.disposed.get()
    }

    #[inline]
    pub fn contains_device_pixel(&self, pt: PixelPoint) -> bool {
        self.is_visible() && self.hit_test_region.borrow().contains_point(pt)
    }
}

impl INativeOverlaySurface for BrowserOverlayCanvasTile {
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

/// Pooled browser `INativeOverlaySurfaceProvider` (#2502).
pub struct BrowserOverlaySurfaceProvider {
    mode: BrowserOverlayGraphicsMode,
    max_tiles: usize,
    pool: RefCell<Vec<Rc<BrowserOverlayCanvasTile>>>,
    active_count: Cell<usize>,
    dpr: Cell<f64>,
    /// The element of the view its native controls are placed in.
    native_host: RefCell<Option<JsObject>>,
}

/// The rectangles of `region` as left, top, width and height in CSS pixels.
fn css_rectangles(region: &PixelRegion, device_pixel_ratio: f64) -> Vec<f64> {
    let dpr = if device_pixel_ratio.is_finite() && device_pixel_ratio > 0.0 { device_pixel_ratio } else { 1.0 };
    region.rects().flat_map(|rect| [rect.x, rect.y, rect.width, rect.height].map(|value| f64::from(value) / dpr)).collect()
}

impl BrowserOverlaySurfaceProvider {
    /// Gives the provider the element of the view its native controls are placed in. They lie
    /// below the canvas from then on.
    pub(crate) fn set_native_host(&self, element: Option<JsObject>) {
        *self.native_host.borrow_mut() = element;
    }

    pub fn new(mode: BrowserOverlayGraphicsMode) -> Rc<Self> {
        Rc::new(Self {
            mode,
            max_tiles: 4,
            pool: RefCell::new(Vec::new()),
            active_count: Cell::new(0),
            dpr: Cell::new(1.0),
            native_host: RefCell::new(None),
        })
    }

    pub fn graphics_mode(&self) -> BrowserOverlayGraphicsMode {
        self.mode
    }

    pub fn active_tile_count(&self) -> usize {
        self.active_count.get()
    }

    /// Evaluates whether a DOM pointer event at CSS coordinates `(css_x, css_y)`
    /// should be captured by an overlay canvas (`pointer-events: auto`) or
    /// passed through (`pointer-events: none`) to hosted `<iframe>` / DOM views.
    pub fn should_capture_css_pointer(&self, css_x: f64, css_y: f64) -> bool {
        if !css_x.is_finite() || !css_y.is_finite() {
            return false;
        }
        let dpr = self.dpr.get();
        self.overlay_contains_point(PixelPoint::new(
            (css_x * dpr).floor() as i32,
            (css_y * dpr).floor() as i32,
        ))
    }
}

impl INativeOverlaySurfaceProvider for BrowserOverlaySurfaceProvider {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn max_overlay_tiles(&self) -> usize {
        self.max_tiles
    }

    fn sync_overlay_tiles(&self, tiles: &[OverlayTilePlan], render_scaling: f64) {
        let dpr = if render_scaling.is_finite() && render_scaling > 0.0 {
            render_scaling.max(0.25)
        } else {
            1.0
        };
        self.dpr.set(dpr);

        let mut pool = self.pool.borrow_mut();
        let active = tiles.len().min(self.max_tiles);
        while pool.len() < active {
            let next_id = pool.len() as u32;
            pool.push(Rc::new(BrowserOverlayCanvasTile::new(
                next_id,
                self.mode,
            )));
        }
        for (slot_idx, plan) in tiles.iter().take(active).enumerate() {
            pool[slot_idx].apply_plan(plan, dpr);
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
            .any(|tile| tile.contains_device_pixel(window_pixel_point))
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
        if let Some(host) = self.native_host.borrow().as_ref() {
            native_control_host_helper::set_input_region(host, &css_rectangles(interactive, render_scaling));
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
    fn regions_are_handed_to_the_page_in_css_pixels() {
        let mut region = PixelRegion::from_rect(PixelRect::new(20, 40, 400, 300));
        region.difference_with(&PixelRegion::from_rect(PixelRect::new(20, 40, 400, 100)));
        assert_eq!(vec![10.0, 70.0, 200.0, 100.0], css_rectangles(&region, 2.0));
        assert!(css_rectangles(&PixelRegion::new(), 2.0).is_empty());
        assert_eq!(vec![20.0, 140.0, 400.0, 200.0], css_rectangles(&region, 0.0));
    }

    #[test]
    fn browser_overlay_provider_computes_css_device_pixels_and_passes_through_dom() {
        let provider = BrowserOverlaySurfaceProvider::new(BrowserOverlayGraphicsMode::WebGpuSharedDevice);
        let planner = OverlaySlicePlanner::new(4);
        let dom_iframe = NativeHostSliceEntry {
            host_id: 1,
            bounds: PixelRect::new(0, 0, 1600, 900),
            z_order: 1,
            visible: true,
        };
        let badge = OverlayVisualCandidate {
            visual_id: 7,
            z_order: 5,
            painted_region: PixelRegion::from_rect(PixelRect::new(1400, 40, 160, 60)),
            hit_test_visible: true,
            is_modal_scrim: false,
        };
        let plan = planner.plan_frame(&[dom_iframe], &[badge]);
        provider.sync_overlay_tiles(&plan.tiles, 2.0);

        assert_eq!(provider.active_tile_count(), 1);
        // CSS pixel inside badge (700..780, 20..50) -> captured by overlay.
        assert!(provider.should_capture_css_pointer(740.0, 35.0));
        // CSS pixel over iframe center -> passes through to DOM!
        assert!(!provider.should_capture_css_pointer(400.0, 225.0));
    }
}
