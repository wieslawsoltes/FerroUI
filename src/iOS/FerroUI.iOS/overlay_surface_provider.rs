//! iOS UIKit pooled `FerroOverlayUIView` (`CAMetalLayer` / `CALayer`) overlay
//! surface provider above hosted `UIView`s (`WKWebView`, `MKMapView`,
//! `AVPlayerViewController`) (#2501).
//!
//! Each pooled overlay slot is positioned in UIKit points
//! (`bounds / contentsScale`) with `isOpaque = NO`, `contentsScale = render_scaling`,
//! and overrides `pointInside:withEvent:` / `hitTest:withEvent:` using the
//! slice's exact [`PixelRegion`] so touches outside painted FerroUI widgets
//! pass straight through natively to the hosted `UIView`.
//!
//! The view of a top-level draws over its native views, so none of these tiles is needed there
//! (#2672): a native view is placed below the view of the top-level, whose layer is not opaque then,
//! and shows through the place its host clears in the scene. `hitTest:withEvent:` of the view gives
//! the touches to it in the region [`set_native_regions`] is given.
//!
//! [`set_native_regions`]: INativeOverlaySurfaceProvider::set_native_regions

use ferroui_rendering_contracts::platform::IDrawingContextImpl;
use ferroui_rendering_contracts::rendering::composition::{
    INativeOverlaySurface, INativeOverlaySurfaceProvider, OverlayTilePlan,
};
use ferroui_rendering_contracts::{PixelPoint, PixelRect, PixelRegion, Rect};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Core Animation layer backing each `FerroOverlayUIView` on iOS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IosOverlayLayerKind {
    /// Transparent `CAMetalLayer` for Vello / Skia Metal / ProGPU.
    CaMetalLayer,
    /// Transparent `CALayer` for Quartz Core Graphics.
    CaLayer,
}

/// UIKit layout metrics for a pooled `FerroOverlayUIView` tile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IosOverlayViewMetrics {
    pub frame_points: Rect,
    pub contents_scale: f64,
    pub drawable_pixels: (u32, u32),
    pub is_opaque: bool,
    pub user_interaction_enabled: bool,
}

/// Computes UIKit `CGRect` frame and `contentsScale` from a device-pixel tile.
pub fn ios_overlay_view_metrics(
    bounds: PixelRect,
    render_scaling: f64,
    has_hit_test_region: bool,
) -> IosOverlayViewMetrics {
    let scale = if render_scaling.is_finite() && render_scaling > 0.0 {
        render_scaling.max(0.25)
    } else {
        1.0
    };
    let w_px = bounds.width.max(1) as u32;
    let h_px = bounds.height.max(1) as u32;
    IosOverlayViewMetrics {
        frame_points: Rect::new(
            f64::from(bounds.x) / scale,
            f64::from(bounds.y) / scale,
            f64::from(w_px) / scale,
            f64::from(h_px) / scale,
        ),
        contents_scale: scale,
        drawable_pixels: (w_px, h_px),
        is_opaque: false,
        user_interaction_enabled: has_hit_test_region,
    }
}

/// A pooled `FerroOverlayUIView` subview slot stacked above hosted `UIView`s.
pub struct FerroOverlayUIViewSlot {
    tile_index: Cell<u32>,
    above_host_z_order: Cell<u32>,
    layer_kind: IosOverlayLayerKind,
    bounds: Cell<PixelRect>,
    render_scaling: Cell<f64>,
    visible: Cell<bool>,
    disposed: Cell<bool>,
    hit_test_region: RefCell<PixelRegion>,
    last_dirty_region: RefCell<PixelRegion>,
    recycle_count: Cell<u64>,
}

impl FerroOverlayUIViewSlot {
    fn new(tile_index: u32, layer_kind: IosOverlayLayerKind) -> Self {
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
        let scale = if render_scaling.is_finite() && render_scaling > 0.0 {
            render_scaling.max(0.25)
        } else {
            1.0
        };
        self.tile_index.set(plan.tile_index);
        self.above_host_z_order.set(plan.above_host_z_order);
        self.bounds.set(plan.bounds);
        self.render_scaling.set(scale);
        *self.hit_test_region.borrow_mut() = plan.hit_test_region.clone();
        self.disposed.set(false);
        self.visible.set(true);
        if was_visible {
            self.recycle_count.set(self.recycle_count.get() + 1);
        }
    }

    pub fn layer_kind(&self) -> IosOverlayLayerKind {
        self.layer_kind
    }

    pub fn metrics(&self) -> IosOverlayViewMetrics {
        ios_overlay_view_metrics(
            self.bounds.get(),
            self.render_scaling.get(),
            !self.hit_test_region.borrow().is_empty(),
        )
    }

    pub fn is_visible(&self) -> bool {
        self.visible.get() && !self.disposed.get()
    }

    pub fn recycle_count(&self) -> u64 {
        self.recycle_count.get()
    }

    /// Mirrors `UIView::pointInside:withEvent:` in view-local UIKit points.
    pub fn point_inside_local_points(&self, local_x_pts: f64, local_y_pts: f64) -> bool {
        if !self.is_visible() || !local_x_pts.is_finite() || !local_y_pts.is_finite() {
            return false;
        }
        let scale = self.render_scaling.get();
        let b = self.bounds.get();
        let win_x = b.x.saturating_add((local_x_pts * scale).floor() as i32);
        let win_y = b.y.saturating_add((local_y_pts * scale).floor() as i32);
        self.hit_test_region.borrow().contains_xy(win_x, win_y)
    }

    /// Evaluates window-pixel hit-testing against this slot's exact `PixelRegion`.
    #[inline]
    pub fn contains_window_pixel(&self, pt: PixelPoint) -> bool {
        self.is_visible() && self.hit_test_region.borrow().contains_point(pt)
    }
}

impl INativeOverlaySurface for FerroOverlayUIViewSlot {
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

/// Who gets the rectangles where the touches go to the native views, in points.
type NativeViews = Rc<dyn Fn(Vec<Rect>)>;

/// The rectangles of `region` in points of the view.
fn point_rectangles(region: &PixelRegion, render_scaling: f64) -> Vec<Rect> {
    let scale = if render_scaling.is_finite() && render_scaling > 0.0 { render_scaling } else { 1.0 };
    let points = |pixels: i32| f64::from(pixels) / scale;
    region.rects().map(|rect| Rect::new(points(rect.x), points(rect.y), points(rect.width), points(rect.height))).collect()
}

/// Pooled iOS UIKit `INativeOverlaySurfaceProvider` (#2501).
pub struct IosOverlaySurfaceProvider {
    layer_kind: IosOverlayLayerKind,
    max_tiles: usize,
    pool: RefCell<Vec<Rc<FerroOverlayUIViewSlot>>>,
    active_count: Cell<usize>,
    render_scaling: Cell<f64>,
    /// The view of the top-level, when there is one.
    native_views: RefCell<Option<NativeViews>>,
}

impl IosOverlaySurfaceProvider {
    /// Gives the provider the view of the top-level. The native views lie below it from then on.
    #[cfg(any(target_os = "ios", test))]
    pub(crate) fn set_native_views(&self, native_views: NativeViews) {
        *self.native_views.borrow_mut() = Some(native_views);
    }

    pub fn new(layer_kind: IosOverlayLayerKind) -> Rc<Self> {
        Rc::new(Self {
            layer_kind,
            max_tiles: 4,
            pool: RefCell::new(Vec::new()),
            active_count: Cell::new(0),
            render_scaling: Cell::new(1.0),
            native_views: RefCell::new(None),
        })
    }

    pub fn active_tile_count(&self) -> usize {
        self.active_count.get()
    }

    pub fn pooled_slot_count(&self) -> usize {
        self.pool.borrow().len()
    }

    /// Queries UIKit `hitTest:withEvent:` in top-level logical points.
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

impl INativeOverlaySurfaceProvider for IosOverlaySurfaceProvider {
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
            pool.push(Rc::new(FerroOverlayUIViewSlot::new(next_id, self.layer_kind)));
        }
        for (slot_idx, tile_plan) in tiles.iter().take(active).enumerate() {
            pool[slot_idx].apply_plan(tile_plan, scale);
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

    fn draws_over_native_hosts(&self) -> bool {
        self.native_views.borrow().is_some()
    }

    fn set_native_regions(&self, _shown: &PixelRegion, interactive: &PixelRegion, render_scaling: f64) {
        let native_views = self.native_views.borrow().clone();
        if let Some(native_views) = native_views {
            native_views(point_rectangles(interactive, render_scaling));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_rendering_contracts::rendering::composition::{
        NativeHostSliceEntry, OverlaySlicePlanner, OverlayVisualCandidate,
    };

    // The native views lie below the view of the top-level (#2672).
    #[test]
    fn the_touches_of_the_native_views_are_handed_to_the_view_in_points() {
        let provider = IosOverlaySurfaceProvider::new(IosOverlayLayerKind::CaMetalLayer);
        // Without a view there is nothing to draw over.
        assert!(!provider.draws_over_native_hosts());

        let told = Rc::new(RefCell::new(Vec::new()));
        let log = told.clone();
        provider.set_native_views(Rc::new(move |rectangles| log.borrow_mut().push(rectangles)));
        assert!(provider.draws_over_native_hosts());

        // A menu covers the upper part of the native view.
        let shown = PixelRegion::from_rect(PixelRect::new(30, 60, 600, 450));
        let mut interactive = shown.clone();
        interactive.difference_with(&PixelRegion::from_rect(PixelRect::new(30, 60, 600, 150)));
        provider.set_native_regions(&shown, &interactive, 3.0);
        assert_eq!(vec![vec![Rect::new(10.0, 70.0, 200.0, 100.0)]], told.take());

        // The last native view has left.
        provider.set_native_regions(&PixelRegion::new(), &PixelRegion::new(), 3.0);
        assert_eq!(vec![Vec::<Rect>::new()], told.take());
    }

    #[test]
    fn ios_overlay_provider_scales_3x_and_routes_point_inside_natively() {
        let provider = IosOverlaySurfaceProvider::new(IosOverlayLayerKind::CaMetalLayer);
        let planner = OverlaySlicePlanner::new(4);
        let host = NativeHostSliceEntry {
            host_id: 1,
            bounds: PixelRect::new(0, 0, 1179, 2556),
            z_order: 1,
            visible: true,
        };
        let fab = OverlayVisualCandidate {
            visual_id: 2,
            z_order: 5,
            painted_region: PixelRegion::from_rect(PixelRect::new(960, 2280, 168, 168)),
            hit_test_visible: true,
            is_modal_scrim: false,
        };
        let plan = planner.plan_frame(&[host], &[fab]);
        provider.sync_overlay_tiles(&plan.tiles, 3.0);

        assert_eq!(provider.active_tile_count(), 1);
        // 3x Super Retina point inside FAB (320..376, 760..816) -> hits overlay.
        assert!(provider.hit_test_points(340.0, 780.0));
        // Touch on WKWebView above FAB -> passes straight through to UIView!
        assert!(!provider.hit_test_points(200.0, 400.0));
    }
}
