//! Platform-agnostic `NativeControlHost` overlay slice planner, Z-layer merger,
//! tile minimizer, GPU overlay surface provider contract, and exact
//! [`PixelRegion`] input/accessibility router (#2499, #2500).
//!
//! # Zero-Cost Demand Rooting (#2118, `docs/binary-size.md`)
//! Applications that do not instantiate `NativeControlHost` never activate an
//! overlay planner, so `samples/HelloWorld` pays +0 B for overlay machinery.

use crate::platform::{IDrawingContextImpl, LtrbPixelRect};
use crate::{PixelPoint, PixelRect, PixelRegion};
use ferroui_system::collections::SharedSort;
use rustc_hash::FxHashMap;
use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

/// Rendering strategy when in-tree FerroUI visuals paint above a visible
/// [`NativeControlHost`] in Z-order (#2499).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum NativeOverlayMode {
    /// Traditional airspace: hosted OS view sits above FerroUI's main surface
    /// and clips/occludes in-tree visuals painted after it.
    AirspaceClipped,
    /// What is painted after the host shows above it and takes its input. Where the main surface
    /// can lie over native views ([`INativeOverlaySurfaceProvider::draws_over_native_hosts`]) the
    /// view is placed below the surface and the host clears its place in the scene; elsewhere the
    /// visuals that intersect a preceding native host are planned into minimal tiles for the
    /// pooled overlay surfaces of the platform.
    #[default]
    SlicedGpuOverlay,
}

/// A visible embedded native OS view participating in frame Z-order slicing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeHostSliceEntry {
    pub host_id: u64,
    pub bounds: PixelRect,
    pub z_order: u32,
    pub visible: bool,
}

/// A candidate visual painted after at least one native control host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OverlayVisualCandidate {
    pub visual_id: u64,
    pub z_order: u32,
    pub painted_region: PixelRegion,
    pub hit_test_visible: bool,
    pub is_modal_scrim: bool,
}

/// A minimized, tightly bounded transparent GPU overlay tile allocated above
/// one or more native hosts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OverlayTilePlan {
    pub tile_index: u32,
    pub layer_index: u32,
    /// Highest native host Z-order that this tile must stack above.
    pub above_host_z_order: u32,
    /// Tight device-pixel bounds of the pooled GPU overlay surface.
    pub bounds: PixelRect,
    /// Exact debanded painted coverage inside `bounds`.
    pub painted_region: PixelRegion,
    /// Exact debanded hit-testable coverage inside `bounds` for pointer/touch
    /// pass-through (#2500).
    pub hit_test_region: PixelRegion,
    /// Exact debanded coverage of modal scrim visuals inside this tile (only
    /// points inside `scrim_region` return `ModalScrimBlocked`).
    pub scrim_region: PixelRegion,
    /// Ordered IDs of visuals drawn into this tile.
    pub visual_ids: Vec<u64>,
    /// True if this tile includes an active modal scrim blocking underlying
    /// native host input.
    pub blocks_native_input: bool,
}

/// Deterministic output of [`OverlaySlicePlanner::plan_frame`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OverlayFramePlan {
    /// Post-host visuals whose painted region did NOT intersect any preceding
    /// native host, folded back onto the base GPU surface (zero overlay pass).
    pub base_folded_visual_ids: Vec<u64>,
    /// Minimal disjoint pooled GPU overlay tiles ordered bottom-to-top.
    pub tiles: Vec<OverlayTilePlan>,
    /// Area in pixels of naive single-AABB overlay backing surfaces across layers.
    pub unminimized_aabb_pixels: u64,
    /// Actual area in pixels of minimized split tile backing surfaces.
    pub minimized_tile_pixels: u64,
    /// Percentage of transparent overlay pixels saved by tile minimization (`0.0..=100.0`).
    pub saved_pixel_percent: f64,
}

impl OverlayFramePlan {
    /// Returns `true` when zero overlay GPU surfaces are required this frame.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.tiles.is_empty()
    }
}

/// Two-stage Flutter `DlRegion`-class overlay slice planner (#2499).
///
/// - **Stage 1 (Slice pruning & Z-merging)**: folds non-overlapping post-host
///   visuals back onto the base surface and merges non-conflicting overlay
///   slices across interleaved native hosts into shared layers.
/// - **Stage 2 (Overlay tile minimization)**: partitions widely separated
///   clusters (e.g., top-left back button + bottom-right FAB over a fullscreen
///   map) into up to `max_tiles_per_layer` disjoint tight tiles whenever
///   splitting saves >50% transparent pixel area over a single AABB.
#[derive(Clone, Debug)]
pub struct OverlaySlicePlanner {
    mode: NativeOverlayMode,
    max_tiles_per_layer: usize,
    viewport_bounds: PixelRect,
}

impl Default for OverlaySlicePlanner {
    fn default() -> Self {
        Self::new(4)
    }
}

impl OverlaySlicePlanner {
    /// Creates a new planner capping split tiles per Z-layer at `max_tiles_per_layer`.
    pub fn new(max_tiles_per_layer: usize) -> Self {
        Self {
            mode: NativeOverlayMode::SlicedGpuOverlay,
            max_tiles_per_layer: max_tiles_per_layer.max(1),
            viewport_bounds: PixelRect::new(0, 0, i32::MAX / 2, i32::MAX / 2),
        }
    }

    pub fn mode(&self) -> NativeOverlayMode {
        self.mode
    }

    pub fn set_mode(&mut self, mode: NativeOverlayMode) {
        self.mode = mode;
    }

    pub fn max_tiles_per_layer(&self) -> usize {
        self.max_tiles_per_layer
    }

    pub fn set_viewport_bounds(&mut self, viewport: PixelRect) {
        self.viewport_bounds = viewport;
    }

    /// Computes the minimal overlay tile plan for the current frame.
    ///
    /// Fast-path bypass: when `hosts` has no visible entries or mode is
    /// [`NativeOverlayMode::AirspaceClipped`], returns an empty overlay plan
    /// with zero GPU overlays allocated.
    pub fn plan_frame(
        &self,
        hosts: &[NativeHostSliceEntry],
        post_host_visuals: &[OverlayVisualCandidate],
    ) -> OverlayFramePlan {
        let mut plan = OverlayFramePlan::default();
        if self.mode == NativeOverlayMode::AirspaceClipped || hosts.is_empty() || post_host_visuals.is_empty() {
            plan.base_folded_visual_ids
                .extend(post_host_visuals.iter().map(|v| v.visual_id));
            return plan;
        }

        // Collect visible hosts sorted by Z-order.
        let mut visible_hosts: Vec<&NativeHostSliceEntry> = hosts
            .iter()
            .filter(|h| h.visible && h.bounds.width > 0 && h.bounds.height > 0)
            .collect();
        if visible_hosts.is_empty() {
            plan.base_folded_visual_ids
                .extend(post_host_visuals.iter().map(|v| v.visual_id));
            return plan;
        }
        visible_hosts.sort_shared_by_key(|h| h.z_order);

        // Precompute cumulative host union regions by Z-order prefix so Stage 1
        // intersection checks run in O(1) lookup.
        let mut prefix_host_regions: Vec<(u32, PixelRegion)> = Vec::with_capacity(visible_hosts.len());
        let mut running_hosts = PixelRegion::new();
        for host in &visible_hosts {
            let mut clipped_host = host.bounds.intersect(self.viewport_bounds);
            if clipped_host.width <= 0 || clipped_host.height <= 0 {
                clipped_host = PixelRect::default();
            }
            running_hosts.add_rect(clipped_host);
            prefix_host_regions.push((host.z_order, running_hosts.clone()));
        }

        // Sort candidate visuals by paint Z-order.
        let mut visuals: Vec<&OverlayVisualCandidate> = post_host_visuals.iter().collect();
        visuals.sort_shared_by_key(|v| v.z_order);

        struct LayerAccum {
            above_host_z: u32,
            max_visual_z: u32,
            painted_region: PixelRegion,
            hit_test_region: PixelRegion,
            scrim_region: PixelRegion,
            entries: Vec<(u64, PixelRegion, bool, bool)>,
            blocks_native_input: bool,
        }

        let mut layers: Vec<LayerAccum> = Vec::new();
        // Union of every visual already promoted to an overlay layer in lower Z-order.
        // Any later higher-Z visual overlapping an already-promoted overlay visual
        // MUST also promote so it never folds behind the overlay onto the base surface.
        let mut promoted_overlay_region = PixelRegion::new();

        // Stage 1: Slice pruning & Z-merging.
        for vis in visuals {
            let mut vis_region = vis.painted_region.clone();
            vis_region.intersect_rect(self.viewport_bounds);
            if vis_region.is_empty() {
                continue;
            }

            // Find all hosts strictly below `vis.z_order`.
            let preceding_idx = prefix_host_regions.partition_point(|(hz, _)| *hz < vis.z_order);
            let intersects_preceding_host = if preceding_idx > 0 {
                let (_, ref preceding_region) = prefix_host_regions[preceding_idx - 1];
                vis_region.intersects_region(preceding_region)
            } else {
                false
            };
            let intersects_promoted_overlay =
                !promoted_overlay_region.is_empty() && vis_region.intersects_region(&promoted_overlay_region);

            // Prune: fold back onto base GPU surface ONLY when `vis_region`
            // intersects neither a preceding native host nor a lower-Z promoted overlay.
            if !intersects_preceding_host && !intersects_promoted_overlay {
                plan.base_folded_visual_ids.push(vis.visual_id);
                continue;
            }

            // Determine the minimum required host stack Z: highest preceding
            // intersected host, or the highest overlapping promoted layer's host Z.
            let mut required_host_z = 0u32;
            for host in visible_hosts.iter().rev() {
                if host.z_order < vis.z_order && vis_region.intersects_rect(host.bounds) {
                    required_host_z = host.z_order;
                    break;
                }
            }
            for layer in &layers {
                if vis_region.intersects_region(&layer.painted_region) {
                    required_host_z = required_host_z.max(layer.above_host_z);
                }
            }

            // Try to merge into an existing overlay layer whenever neither an
            // intermediate native host nor a higher-Z overlapping overlay layer
            // creates a Z-order conflict.
            let mut merged_into = None;
            for idx in 0..layers.len() {
                let layer_above = layers[idx].above_host_z;
                let conflict_with_later_host = visible_hosts.iter().any(|h| {
                    h.z_order > layer_above
                        && h.z_order <= required_host_z
                        && layers[idx].painted_region.intersects_rect(h.bounds)
                });
                let conflict_with_vis_below = visible_hosts.iter().any(|h| {
                    h.z_order > required_host_z
                        && h.z_order <= layer_above
                        && vis_region.intersects_rect(h.bounds)
                });
                let target_host_z = layer_above.max(required_host_z);
                let conflict_with_higher_layer = layers.iter().enumerate().any(|(other_idx, other)| {
                    other_idx != idx
                        && (other.above_host_z > target_host_z
                            || (other.above_host_z == target_host_z && other_idx > idx))
                        && vis_region.intersects_region(&other.painted_region)
                });
                if !conflict_with_later_host && !conflict_with_vis_below && !conflict_with_higher_layer {
                    let layer = &mut layers[idx];
                    layer.above_host_z = target_host_z;
                    layer.max_visual_z = layer.max_visual_z.max(vis.z_order);
                    layer.painted_region.union_with(&vis_region);
                    if vis.hit_test_visible || vis.is_modal_scrim {
                        layer.hit_test_region.union_with(&vis_region);
                    }
                    if vis.is_modal_scrim {
                        layer.scrim_region.union_with(&vis_region);
                    }
                    layer.blocks_native_input |= vis.is_modal_scrim;
                    layer.entries.push((
                        vis.visual_id,
                        vis_region.clone(),
                        vis.hit_test_visible,
                        vis.is_modal_scrim,
                    ));
                    merged_into = Some(idx);
                    break;
                }
            }

            if merged_into.is_none() {
                let hit_test_region = if vis.hit_test_visible || vis.is_modal_scrim {
                    vis_region.clone()
                } else {
                    PixelRegion::new()
                };
                let scrim_region = if vis.is_modal_scrim {
                    vis_region.clone()
                } else {
                    PixelRegion::new()
                };
                layers.push(LayerAccum {
                    above_host_z: required_host_z,
                    max_visual_z: vis.z_order,
                    painted_region: vis_region.clone(),
                    hit_test_region,
                    scrim_region,
                    entries: vec![(
                        vis.visual_id,
                        vis_region.clone(),
                        vis.hit_test_visible,
                        vis.is_modal_scrim,
                    )],
                    blocks_native_input: vis.is_modal_scrim,
                });
            }
            promoted_overlay_region.union_with(&vis_region);
        }

        // Keep layers ordered bottom-to-top by the native host Z they stack above.
        layers.sort_shared_by_key(|l| (l.above_host_z, l.max_visual_z));

        // Stage 2: Overlay layer minimization (split widely separated clusters
        // into tight disjoint sub-surface tiles whenever splitting saves >50%
        // transparent pixel area over a single AABB, respecting the global tile
        // budget across Z-layers so providers never silently drop tiles).
        let layer_count = layers.len();
        let total_budget = self.max_tiles_per_layer.max(layer_count);
        let mut remaining_budget = total_budget;
        let mut next_tile_index = 0u32;
        for (layer_idx, layer) in layers.into_iter().enumerate() {
            let full_bounds = layer.painted_region.bounds();
            let aabb_area = rect_area_u64(full_bounds);
            plan.unminimized_aabb_pixels = plan.unminimized_aabb_pixels.saturating_add(aabb_area);

            let layers_after = layer_count - layer_idx - 1;
            let layer_cap = remaining_budget
                .saturating_sub(layers_after)
                .clamp(1, self.max_tiles_per_layer);
            let tile_rects = minimize_layer_tiles(&layer.painted_region, layer_cap);
            remaining_budget = remaining_budget.saturating_sub(tile_rects.len());

            for tile_ltrb in tile_rects {
                let tile_bounds = PixelRect::new(
                    tile_ltrb.left,
                    tile_ltrb.top,
                    tile_ltrb.right.saturating_sub(tile_ltrb.left).max(0),
                    tile_ltrb.bottom.saturating_sub(tile_ltrb.top).max(0),
                );
                plan.minimized_tile_pixels = plan
                    .minimized_tile_pixels
                    .saturating_add(rect_area_u64(tile_ltrb));

                let mut tile_painted = layer.painted_region.clone();
                tile_painted.intersect_rect(tile_bounds);
                let mut tile_hit = layer.hit_test_region.clone();
                tile_hit.intersect_rect(tile_bounds);
                let mut tile_scrim = layer.scrim_region.clone();
                tile_scrim.intersect_rect(tile_bounds);

                let mut visual_ids = Vec::new();
                for (vid, vreg, _, _) in &layer.entries {
                    if vreg.intersects_rect(tile_bounds) {
                        visual_ids.push(*vid);
                    }
                }
                let blocks_native = !tile_scrim.is_empty();

                plan.tiles.push(OverlayTilePlan {
                    tile_index: next_tile_index,
                    layer_index: layer_idx as u32,
                    above_host_z_order: layer.above_host_z,
                    bounds: tile_bounds,
                    painted_region: tile_painted,
                    hit_test_region: tile_hit,
                    scrim_region: tile_scrim,
                    visual_ids,
                    blocks_native_input: blocks_native,
                });
                next_tile_index += 1;
            }
        }

        if plan.unminimized_aabb_pixels > 0 && plan.minimized_tile_pixels < plan.unminimized_aabb_pixels {
            let saved = plan.unminimized_aabb_pixels - plan.minimized_tile_pixels;
            plan.saved_pixel_percent = (saved as f64 / plan.unminimized_aabb_pixels as f64) * 100.0;
        }
        plan
    }
}

#[inline]
fn rect_area_u64(r: LtrbPixelRect) -> u64 {
    if r.left >= r.right || r.top >= r.bottom {
        return 0;
    }
    ((i64::from(r.right) - i64::from(r.left)) as u64)
        .saturating_mul((i64::from(r.bottom) - i64::from(r.top)) as u64)
}

/// Splits `region` into up to `max_tiles` disjoint bounding boxes when doing so
/// saves strictly more than 50% area compared to the single enclosing AABB.
fn minimize_layer_tiles(region: &PixelRegion, max_tiles: usize) -> Vec<LtrbPixelRect> {
    if region.is_empty() {
        return Vec::new();
    }
    let full = region.bounds();
    if max_tiles <= 1 || region.is_rect() {
        return vec![full];
    }

    let full_area = rect_area_u64(full);
    let mut clusters = Vec::new();
    region.collect_budgeted_rects(max_tiles, &mut clusters);

    // Merge any overlapping cluster boxes so every tile surface is strictly disjoint.
    loop {
        let mut merged_any = false;
        'merge: for i in 0..clusters.len() {
            for j in (i + 1)..clusters.len() {
                let a = clusters[i];
                let b = clusters[j];
                if a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom {
                    clusters[i] = a.union(b);
                    clusters.swap_remove(j);
                    merged_any = true;
                    break 'merge;
                }
            }
        }
        if !merged_any {
            break;
        }
    }

    if clusters.len() <= 1 {
        return vec![full];
    }

    let split_area: u64 = clusters
        .iter()
        .map(|r| rect_area_u64(*r))
        .fold(0u64, u64::saturating_add);
    // Keep split tiles only when splitting saves >50% transparent pixel area
    // compared to a single full AABB surface (#2499 Stage 2).
    if split_area.saturating_mul(2) < full_area {
        clusters.sort_unstable_by(|a, b| a.top.cmp(&b.top).then_with(|| a.left.cmp(&b.left)));
        clusters
    } else {
        vec![full]
    }
}

// --- Platform GPU Overlay Surface Provider Contract (#2499) -----------------

/// A pooled platform GPU overlay surface corresponding to one [`OverlayTilePlan`].
pub trait INativeOverlaySurface {
    /// Tile identifier assigned by the compositor slice planner.
    fn tile_index(&self) -> u32;

    /// Current device-pixel bounds of the overlay surface within the top-level.
    fn bounds(&self) -> PixelRect;

    /// Begins GPU drawing into this overlay tile (clipped/cleared to `dirty_region`
    /// in tile-local coordinates). Returns `None` if the surface is not ready.
    fn begin_draw(
        &self,
        dirty_region: &PixelRegion,
    ) -> Option<Box<dyn IDrawingContextImpl>>;

    /// Presents/commits the tile and installs its updated hit-test [`PixelRegion`]
    /// on the native windowing layer.
    fn end_draw_and_commit(&self, hit_test_region: &PixelRegion);

    /// Hides this pooled tile without destroying its underlying OS view/texture.
    fn hide(&self);

    /// Releases native GPU and windowing resources.
    fn dispose(&self);
}

/// Platform feature (exposed via `IOptionalFeatureProvider` on each backend's
/// `TopLevelImpl` / `WindowImpl`) supplying pooled GPU overlay layers above
/// live [`NativeControlHost`] views (#2499, #2501, #2502, #2503).
pub trait INativeOverlaySurfaceProvider {
    /// Lets callers recover the concrete provider type.
    fn as_any(&self) -> &dyn Any;

    /// Maximum number of concurrent pooled overlay tiles recommended on this
    /// platform (default: 4).
    fn max_overlay_tiles(&self) -> usize {
        4
    }

    /// Synchronizes pooled OS overlay views/layers/subsurfaces/canvases to match
    /// `tiles` (positioned in window device pixels at `render_scaling`) and
    /// hides any unused pooled tiles.
    fn sync_overlay_tiles(&self, tiles: &[OverlayTilePlan], render_scaling: f64);

    /// Returns the active pooled overlay surface for `tile_index`, if allocated.
    fn overlay_surface(&self, tile_index: u32) -> Option<Rc<dyn INativeOverlaySurface>>;

    /// Synchronously checks whether `window_pixel_point` hits a painted,
    /// hit-testable FerroUI overlay widget (used by platform `hitTest:`,
    /// `pointInside:withEvent:`, `dispatchTouchEvent`, `WM_NCHITTEST`, etc.).
    fn overlay_contains_point(&self, window_pixel_point: PixelPoint) -> bool;

    /// Disposes all pooled overlay surfaces and views.
    fn dispose_all_overlays(&self);

    /// Whether the main surface of the top level lies over its native hosts: a native view is
    /// placed below the surface and shows where its host clears the scene, so what is painted
    /// after the host is drawn over the view by the main surface itself and no tile is needed.
    /// The default is `false`: the native views lie above the surface.
    fn draws_over_native_hosts(&self) -> bool {
        false
    }

    /// Where the native views below the main surface show, and the part of it where the pointer
    /// goes to them: the rest of the top level takes its pointer input itself. In device pixels
    /// of the top level; called when one of the regions changes, with empty ones when the last
    /// native view leaves. Only for a provider that draws over native hosts.
    fn set_native_regions(&self, shown: &PixelRegion, interactive: &PixelRegion, render_scaling: f64) {
        let _ = (shown, interactive, render_scaling);
    }
}

// --- Overlay Input, Capture, Hover & Accessibility Router (#2500) -----------

/// Result of routing a pointer or touch point through active overlay tiles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayHitTestResult {
    /// Point missed all overlay hit-test regions; pass through to native host.
    PassThroughToNative,
    /// Point hit an interactive FerroUI overlay widget in `tile_index`.
    OverlayWidget { tile_index: u32, layer_index: u32 },
    /// Point hit an active modal scrim blocking interaction with underlying native hosts.
    ModalScrimBlocked { tile_index: u32, layer_index: u32 },
}

/// Hover boundary transition reported when pointer movement crosses between an
/// overlay widget and the underlying hosted OS view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayHoverTransition {
    StayedNative,
    EnteredOverlay { tile_index: u32 },
    StayedOverlay { tile_index: u32 },
    LeftOverlayToNative { previous_tile_index: u32 },
}

/// Z-ordered accessibility sibling entry combining hosted native views and
/// FerroUI overlay automation peers (#2500).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OverlayAccessibilityNode {
    pub id: u64,
    pub z_order: u32,
    pub is_native_host: bool,
    pub bounds: PixelRect,
}

/// Committed per-frame overlay hit-test & input arbitration state (#2500).
///
/// Windowing backends query [`Self::overlay_contains_point`] synchronously from
/// OS hit-test hooks (`NSView::hitTest:`, `UIView::pointInside:withEvent:`,
/// `View::dispatchTouchEvent`, `WM_NCHITTEST`), while the FerroUI input layer
/// updates committed tiles after each composition frame and tracks pointer
/// capture, hover transitions, and multi-touch ownership.
pub struct OverlayInputRouter {
    committed_tiles: RefCell<Vec<OverlayTilePlan>>,
    /// Active pointer/touch captures: `pointer_id -> tile_index`.
    captured_pointers: RefCell<FxHashMap<u64, u32>>,
    /// Active multi-touch ownership: `touch_id -> bool` (`true` = owned by FerroUI overlay).
    touch_owners: RefCell<FxHashMap<u64, bool>>,
    /// Last hover tile per pointer (`pointer_id -> Option<tile_index>`).
    hover_state: RefCell<FxHashMap<u64, Option<u32>>>,
    /// Optional visual-tree refinement callback distinguishing rounded/shaped
    /// widget interiors from transparent padding inside a tile's [`PixelRegion`].
    visual_hit_refiner: RefCell<Option<Rc<dyn Fn(PixelPoint) -> bool>>>,
}

impl Default for OverlayInputRouter {
    fn default() -> Self {
        Self::new()
    }
}

impl OverlayInputRouter {
    pub fn new() -> Self {
        Self {
            committed_tiles: RefCell::new(Vec::new()),
            captured_pointers: RefCell::new(FxHashMap::default()),
            touch_owners: RefCell::new(FxHashMap::default()),
            hover_state: RefCell::new(FxHashMap::default()),
            visual_hit_refiner: RefCell::new(None),
        }
    }

    /// Installs an optional visual-tree hit-test refiner called when a point
    /// falls inside an overlay tile's [`PixelRegion`]. Returning `false` passes
    /// transparent rounded-corner or margin pixels through to the native view.
    pub fn set_visual_hit_refiner(&self, refiner: Option<Rc<dyn Fn(PixelPoint) -> bool>>) {
        *self.visual_hit_refiner.borrow_mut() = refiner;
    }

    /// Commits the latest frame's overlay tile plans atomically for synchronous
    /// OS hit-testing.
    pub fn commit_tiles(&self, tiles: &[OverlayTilePlan]) {
        let mut committed = self.committed_tiles.borrow_mut();
        committed.clear();
        committed.extend_from_slice(tiles);
    }

    /// Clears all committed tiles (e.g., when no native controls are visible).
    pub fn clear(&self) {
        self.committed_tiles.borrow_mut().clear();
        self.captured_pointers.borrow_mut().clear();
        self.touch_owners.borrow_mut().clear();
        self.hover_state.borrow_mut().clear();
    }

    /// Returns a snapshot of the committed overlay tiles.
    pub fn committed_tiles(&self) -> Vec<OverlayTilePlan> {
        self.committed_tiles.borrow().clone()
    }

    /// Evaluates exact [`PixelRegion`] hit-testing top-to-bottom across active
    /// overlay tiles, honoring per-scrim regions and optional visual-tree refinement
    /// without holding any `RefCell` borrow across user callbacks.
    pub fn hit_test_point(&self, window_pixel_point: PixelPoint) -> OverlayHitTestResult {
        let tiles = self.committed_tiles.borrow().clone();
        let refiner = self.visual_hit_refiner.borrow().clone();
        // Walk top-to-bottom (reverse tile order).
        for tile in tiles.iter().rev() {
            if !tile.hit_test_region.contains_point(window_pixel_point) {
                continue;
            }
            if tile.scrim_region.contains_point(window_pixel_point) {
                return OverlayHitTestResult::ModalScrimBlocked {
                    tile_index: tile.tile_index,
                    layer_index: tile.layer_index,
                };
            }
            if let Some(ref refine) = refiner {
                if !refine(window_pixel_point) {
                    continue;
                }
            }
            return OverlayHitTestResult::OverlayWidget {
                tile_index: tile.tile_index,
                layer_index: tile.layer_index,
            };
        }
        OverlayHitTestResult::PassThroughToNative
    }

    /// Synchronous OS hit-test query (`true` = FerroUI overlay intercepts event,
    /// `false` = pass straight through to the underlying native OS view).
    #[inline]
    pub fn overlay_contains_point(&self, window_pixel_point: PixelPoint) -> bool {
        !matches!(
            self.hit_test_point(window_pixel_point),
            OverlayHitTestResult::PassThroughToNative
        )
    }

    /// Captures `pointer_id` to `tile_index` so subsequent pointer moves/up
    /// remain routed to FerroUI even when crossing over native host bounds.
    pub fn capture_pointer(&self, pointer_id: u64, tile_index: u32) {
        self.captured_pointers.borrow_mut().insert(pointer_id, tile_index);
    }

    /// Releases pointer capture for `pointer_id`.
    pub fn release_pointer(&self, pointer_id: u64) {
        self.captured_pointers.borrow_mut().remove(&pointer_id);
    }

    /// Routes a pointer event taking active capture into account.
    pub fn route_pointer(&self, pointer_id: u64, pt: PixelPoint) -> OverlayHitTestResult {
        if let Some(&tile_index) = self.captured_pointers.borrow().get(&pointer_id) {
            let layer_index = self
                .committed_tiles
                .borrow()
                .iter()
                .find(|t| t.tile_index == tile_index)
                .map_or(0, |t| t.layer_index);
            return OverlayHitTestResult::OverlayWidget {
                tile_index,
                layer_index,
            };
        }
        self.hit_test_point(pt)
    }

    /// Tracks hover enter/leave transitions across overlay/native boundaries.
    pub fn update_hover(&self, pointer_id: u64, pt: PixelPoint) -> OverlayHoverTransition {
        let now_tile = match self.route_pointer(pointer_id, pt) {
            OverlayHitTestResult::PassThroughToNative => None,
            OverlayHitTestResult::OverlayWidget { tile_index, .. }
            | OverlayHitTestResult::ModalScrimBlocked { tile_index, .. } => Some(tile_index),
        };
        let prev_tile = self.hover_state.borrow_mut().insert(pointer_id, now_tile).flatten();
        match (prev_tile, now_tile) {
            (None, None) => OverlayHoverTransition::StayedNative,
            (None, Some(tile_index)) => OverlayHoverTransition::EnteredOverlay { tile_index },
            (Some(_), Some(tile_index)) => OverlayHoverTransition::StayedOverlay { tile_index },
            (Some(previous_tile_index), None) => {
                OverlayHoverTransition::LeftOverlayToNative { previous_tile_index }
            }
        }
    }

    /// Arbitrates multi-touch pointer down (`touch_id`) so each finger is bound
    /// to either the FerroUI overlay or the underlying native control for its
    /// lifetime. Returns `true` if claimed by a FerroUI overlay.
    pub fn begin_touch(&self, touch_id: u64, pt: PixelPoint) -> bool {
        let claimed = self.overlay_contains_point(pt);
        self.touch_owners.borrow_mut().insert(touch_id, claimed);
        claimed
    }

    /// Returns `true` if an active touch belongs to the FerroUI overlay.
    pub fn is_touch_owned_by_overlay(&self, touch_id: u64) -> bool {
        self.touch_owners.borrow().get(&touch_id).copied().unwrap_or(false)
    }

    /// Ends multi-touch tracking for `touch_id`.
    pub fn end_touch(&self, touch_id: u64) {
        self.touch_owners.borrow_mut().remove(&touch_id);
    }

    /// Produces the Z-ordered accessibility sibling sequence combining hosted
    /// native control accessibility elements and overlay `AutomationPeer`s,
    /// ordered back-to-front (and hit-testable front-to-back in reverse).
    pub fn resolve_accessibility_order(
        hosts: &[NativeHostSliceEntry],
        overlay_nodes: &[OverlayAccessibilityNode],
    ) -> Vec<OverlayAccessibilityNode> {
        let mut combined: Vec<OverlayAccessibilityNode> =
            Vec::with_capacity(hosts.len() + overlay_nodes.len());
        for host in hosts.iter().filter(|h| h.visible) {
            combined.push(OverlayAccessibilityNode {
                id: host.host_id,
                z_order: host.z_order,
                is_native_host: true,
                bounds: host.bounds,
            });
        }
        combined.extend(overlay_nodes.iter().cloned());
        combined.sort_shared_by_key(|n| (n.z_order, !n.is_native_host, n.id));
        combined
    }
}

/// Demand-rooted per-top-level overlay coordinator instantiated ONLY when a
/// [`NativeControlHost`] attaches, ensuring applications without
/// `NativeControlHost` (such as `samples/HelloWorld`) link +0 B of overlay
/// slicing machinery (#2499, #2500, #2118).
pub struct OverlayTargetCoordinator {
    planner: RefCell<OverlaySlicePlanner>,
    input_router: Rc<OverlayInputRouter>,
    hosts: RefCell<Vec<NativeHostSliceEntry>>,
    provider: RefCell<Option<Rc<dyn INativeOverlaySurfaceProvider>>>,
    last_plan: RefCell<OverlayFramePlan>,
}

impl Default for OverlayTargetCoordinator {
    fn default() -> Self {
        Self::new(4)
    }
}

impl OverlayTargetCoordinator {
    pub fn new(max_tiles_per_layer: usize) -> Self {
        Self {
            planner: RefCell::new(OverlaySlicePlanner::new(max_tiles_per_layer)),
            input_router: Rc::new(OverlayInputRouter::new()),
            hosts: RefCell::new(Vec::new()),
            provider: RefCell::new(None),
            last_plan: RefCell::new(OverlayFramePlan::default()),
        }
    }

    pub fn set_provider(&self, provider: Option<Rc<dyn INativeOverlaySurfaceProvider>>) {
        if let Some(ref p) = provider {
            let max_tiles = p.max_overlay_tiles().max(1);
            let mut planner = self.planner.borrow_mut();
            let mode = planner.mode();
            let viewport = planner.viewport_bounds;
            let mut next = OverlaySlicePlanner::new(max_tiles);
            next.set_mode(mode);
            next.set_viewport_bounds(viewport);
            *planner = next;
        }
        let previous = self.provider.replace(provider);
        if let Some(old_provider) = previous {
            old_provider.dispose_all_overlays();
        }
    }

    pub fn provider(&self) -> Option<Rc<dyn INativeOverlaySurfaceProvider>> {
        self.provider.borrow().clone()
    }

    pub fn input_router(&self) -> &Rc<OverlayInputRouter> {
        &self.input_router
    }

    pub fn set_mode(&self, mode: NativeOverlayMode) {
        self.planner.borrow_mut().set_mode(mode);
    }

    pub fn mode(&self) -> NativeOverlayMode {
        self.planner.borrow().mode()
    }

    /// Registers or updates a visible/hidden native host entry.
    pub fn upsert_host(&self, entry: NativeHostSliceEntry) {
        let mut hosts = self.hosts.borrow_mut();
        if let Some(existing) = hosts.iter_mut().find(|h| h.host_id == entry.host_id) {
            *existing = entry;
        } else {
            hosts.push(entry);
        }
    }

    /// Removes a detached native host entry without holding `RefCell` borrows
    /// across platform provider calls.
    pub fn remove_host(&self, host_id: u64) {
        let empty = {
            let mut hosts = self.hosts.borrow_mut();
            hosts.retain(|h| h.host_id != host_id);
            hosts.is_empty()
        };
        if empty {
            self.input_router.clear();
            *self.last_plan.borrow_mut() = OverlayFramePlan::default();
            let provider = self.provider.borrow().clone();
            if let Some(provider) = provider {
                provider.sync_overlay_tiles(&[], 1.0);
            }
        }
    }

    /// Snapshot of currently tracked native host entries.
    pub fn hosts(&self) -> Vec<NativeHostSliceEntry> {
        self.hosts.borrow().clone()
    }

    /// Plans the current frame's minimal overlay tiles, synchronizes the
    /// platform [`INativeOverlaySurfaceProvider`] if attached, and commits the
    /// exact hit-test [`PixelRegion`]s into [`OverlayInputRouter`].
    pub fn plan_and_sync(
        &self,
        viewport: PixelRect,
        post_host_visuals: &[OverlayVisualCandidate],
        render_scaling: f64,
    ) -> OverlayFramePlan {
        let plan = {
            let mut planner = self.planner.borrow_mut();
            planner.set_viewport_bounds(viewport);
            let hosts = self.hosts.borrow().clone();
            planner.plan_frame(&hosts, post_host_visuals)
        };
        self.input_router.commit_tiles(&plan.tiles);
        *self.last_plan.borrow_mut() = plan.clone();
        let provider = self.provider.borrow().clone();
        if let Some(provider) = provider {
            provider.sync_overlay_tiles(&plan.tiles, render_scaling);
        }
        plan
    }

    /// Returns the most recently committed [`OverlayFramePlan`].
    pub fn last_plan(&self) -> OverlayFramePlan {
        self.last_plan.borrow().clone()
    }

    /// Synchronous pointer/touch hit-test against committed overlay tiles.
    #[inline]
    pub fn overlay_contains_point(&self, window_pixel_point: PixelPoint) -> bool {
        self.input_router.overlay_contains_point(window_pixel_point)
    }

    /// Disposes all pooled native overlay surfaces.
    pub fn dispose(&self) {
        self.hosts.borrow_mut().clear();
        self.input_router.clear();
        if let Some(provider) = self.provider.borrow_mut().take() {
            provider.dispose_all_overlays();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_hosts_and_non_overlapping_post_host_ui_allocate_zero_overlays() {
        let planner = OverlaySlicePlanner::new(4);
        let vis = OverlayVisualCandidate {
            visual_id: 1,
            z_order: 10,
            painted_region: PixelRegion::from_rect(PixelRect::new(10, 10, 80, 30)),
            hit_test_visible: true,
            is_modal_scrim: false,
        };

        // 0 hosts -> fast-path bypass, 0 overlays.
        let plan0 = planner.plan_frame(&[], std::slice::from_ref(&vis));
        assert!(plan0.is_empty());
        assert_eq!(plan0.base_folded_visual_ids, vec![1]);

        // 1 host at (400, 400, 300, 200) does NOT intersect visual at (10, 10, 80, 30) -> folded back!
        let host = NativeHostSliceEntry {
            host_id: 100,
            bounds: PixelRect::new(400, 400, 300, 200),
            z_order: 5,
            visible: true,
        };
        let plan_disjoint = planner.plan_frame(&[host], &[vis]);
        assert!(plan_disjoint.is_empty());
        assert_eq!(plan_disjoint.base_folded_visual_ids, vec![1]);
    }

    #[test]
    fn two_corner_buttons_over_fullscreen_host_split_into_two_tiny_tiles() {
        let planner = OverlaySlicePlanner::new(4);
        let host = NativeHostSliceEntry {
            host_id: 1,
            bounds: PixelRect::new(0, 0, 1280, 720),
            z_order: 1,
            visible: true,
        };
        let back_btn = OverlayVisualCandidate {
            visual_id: 10,
            z_order: 5,
            painted_region: PixelRegion::from_rect(PixelRect::new(16, 16, 80, 36)),
            hit_test_visible: true,
            is_modal_scrim: false,
        };
        let fab_btn = OverlayVisualCandidate {
            visual_id: 11,
            z_order: 6,
            painted_region: PixelRegion::from_rect(PixelRect::new(1200, 640, 56, 56)),
            hit_test_visible: true,
            is_modal_scrim: false,
        };

        let plan = planner.plan_frame(&[host], &[back_btn, fab_btn]);
        assert!(plan.base_folded_visual_ids.is_empty());
        assert_eq!(plan.tiles.len(), 2, "corner buttons must split into 2 tiny tiles");
        assert_eq!(plan.tiles[0].bounds, PixelRect::new(16, 16, 80, 36));
        assert_eq!(plan.tiles[1].bounds, PixelRect::new(1200, 640, 56, 56));
        // Saved pixel percentage must be >98% vs. a single fullscreen AABB!
        assert!(
            plan.saved_pixel_percent > 98.0,
            "expected >98% pixel savings, got {:.2}%",
            plan.saved_pixel_percent
        );
    }

    #[test]
    fn three_interleaved_native_hosts_merge_non_conflicting_overlays() {
        let planner = OverlaySlicePlanner::new(4);
        let hosts = [
            NativeHostSliceEntry {
                host_id: 1,
                bounds: PixelRect::new(0, 0, 400, 400),
                z_order: 1,
                visible: true,
            },
            NativeHostSliceEntry {
                host_id: 2,
                bounds: PixelRect::new(500, 0, 400, 400),
                z_order: 10,
                visible: true,
            },
            NativeHostSliceEntry {
                host_id: 3,
                bounds: PixelRect::new(0, 500, 400, 400),
                z_order: 20,
                visible: true,
            },
        ];
        // Badge 1 sits over Host 1 (z=5), Badge 2 sits over Host 2 (z=15),
        // Badge 3 sits over Host 3 (z=25). Because Hosts 1/2/3 are spatially
        // disjoint, all three badges merge into ONE overlay layer (split into
        // 3 tight tiles) rather than allocating 3 separate full Z-layers!
        let visuals = [
            OverlayVisualCandidate {
                visual_id: 101,
                z_order: 5,
                painted_region: PixelRegion::from_rect(PixelRect::new(20, 20, 60, 24)),
                hit_test_visible: true,
                is_modal_scrim: false,
            },
            OverlayVisualCandidate {
                visual_id: 102,
                z_order: 15,
                painted_region: PixelRegion::from_rect(PixelRect::new(520, 20, 60, 24)),
                hit_test_visible: true,
                is_modal_scrim: false,
            },
            OverlayVisualCandidate {
                visual_id: 103,
                z_order: 25,
                painted_region: PixelRegion::from_rect(PixelRect::new(20, 520, 60, 24)),
                hit_test_visible: true,
                is_modal_scrim: false,
            },
        ];

        let plan = planner.plan_frame(&hosts, &visuals);
        assert_eq!(plan.tiles.len(), 3);
        assert!(
            plan.tiles.iter().all(|t| t.layer_index == 0),
            "non-conflicting interleaved overlays should merge into layer 0"
        );
    }

    #[test]
    fn overlay_input_router_hits_button_passes_through_2px_outside_and_blocks_scrim() {
        let planner = OverlaySlicePlanner::new(4);
        let router = OverlayInputRouter::new();
        let host = NativeHostSliceEntry {
            host_id: 1,
            bounds: PixelRect::new(0, 0, 800, 600),
            z_order: 1,
            visible: true,
        };
        let button = OverlayVisualCandidate {
            visual_id: 50,
            z_order: 10,
            painted_region: PixelRegion::from_rect(PixelRect::new(100, 100, 120, 40)),
            hit_test_visible: true,
            is_modal_scrim: false,
        };
        let plan = planner.plan_frame(&[host.clone()], &[button.clone()]);
        router.commit_tiles(&plan.tiles);

        // Rounded corner refiner: excludes a 4px corner square at (100..104, 100..104).
        router.set_visual_hit_refiner(Some(Rc::new(|pt| !(pt.x < 104 && pt.y < 104))));

        // Inside button -> hits FerroUI overlay widget!
        assert!(matches!(
            router.hit_test_point(PixelPoint::new(150, 120)),
            OverlayHitTestResult::OverlayWidget { tile_index: 0, .. }
        ));
        assert!(router.overlay_contains_point(PixelPoint::new(150, 120)));

        // 2 px outside button -> passes straight through to native view!
        assert_eq!(
            router.hit_test_point(PixelPoint::new(98, 120)),
            OverlayHitTestResult::PassThroughToNative
        );
        assert!(!router.overlay_contains_point(PixelPoint::new(98, 120)));

        // Inside rounded corner transparent margin -> passes through!
        assert_eq!(
            router.hit_test_point(PixelPoint::new(101, 101)),
            OverlayHitTestResult::PassThroughToNative
        );

        // Hover enter / leave transitions across native <-> overlay boundary.
        assert_eq!(
            router.update_hover(1, PixelPoint::new(50, 50)),
            OverlayHoverTransition::StayedNative
        );
        assert_eq!(
            router.update_hover(1, PixelPoint::new(150, 120)),
            OverlayHoverTransition::EnteredOverlay { tile_index: 0 }
        );
        assert_eq!(
            router.update_hover(1, PixelPoint::new(50, 50)),
            OverlayHoverTransition::LeftOverlayToNative { previous_tile_index: 0 }
        );

        // Pointer capture keeps drag routed to overlay even over native area.
        router.capture_pointer(7, 0);
        assert!(matches!(
            router.route_pointer(7, PixelPoint::new(10, 10)),
            OverlayHitTestResult::OverlayWidget { tile_index: 0, .. }
        ));
        router.release_pointer(7);
        assert_eq!(
            router.route_pointer(7, PixelPoint::new(10, 10)),
            OverlayHitTestResult::PassThroughToNative
        );

        // Multi-touch arbitration: finger 1 on button (overlay), finger 2 on map (native).
        assert!(router.begin_touch(1, PixelPoint::new(150, 120)));
        assert!(!router.begin_touch(2, PixelPoint::new(400, 400)));
        assert!(router.is_touch_owned_by_overlay(1));
        assert!(!router.is_touch_owned_by_overlay(2));
        router.end_touch(1);
        router.end_touch(2);

        // Modal scrim intercepts all touches over the native host.
        let scrim = OverlayVisualCandidate {
            visual_id: 99,
            z_order: 20,
            painted_region: PixelRegion::from_rect(PixelRect::new(0, 0, 800, 600)),
            hit_test_visible: true,
            is_modal_scrim: true,
        };
        let scrim_plan = planner.plan_frame(&[host], &[button, scrim]);
        router.commit_tiles(&scrim_plan.tiles);
        assert!(matches!(
            router.hit_test_point(PixelPoint::new(400, 400)),
            OverlayHitTestResult::ModalScrimBlocked { .. }
        ));
    }

    #[test]
    fn accessibility_siblings_preserve_z_order_between_native_host_and_overlays() {
        let host = NativeHostSliceEntry {
            host_id: 1,
            bounds: PixelRect::new(0, 0, 800, 600),
            z_order: 5,
            visible: true,
        };
        let overlay = OverlayAccessibilityNode {
            id: 20,
            z_order: 15,
            is_native_host: false,
            bounds: PixelRect::new(20, 20, 80, 32),
        };
        let ordered = OverlayInputRouter::resolve_accessibility_order(&[host], &[overlay]);
        assert_eq!(ordered.len(), 2);
        assert!(ordered[0].is_native_host);
        assert!(!ordered[1].is_native_host);
        assert_eq!(ordered[1].id, 20);
    }

    #[test]
    fn base_folding_promotes_higher_z_visual_overlapping_promoted_overlay() {
        let planner = OverlaySlicePlanner::new(4);
        let host = NativeHostSliceEntry {
            host_id: 1,
            bounds: PixelRect::new(0, 0, 100, 100),
            z_order: 1,
            visible: true,
        };
        // Vis A (z=5) overlaps the native host on [50..150] -> promoted to overlay.
        let vis_a = OverlayVisualCandidate {
            visual_id: 10,
            z_order: 5,
            painted_region: PixelRegion::from_rect(PixelRect::new(50, 0, 100, 100)),
            hit_test_visible: true,
            is_modal_scrim: false,
        };
        // Vis B (z=10) does NOT touch the host, only [110..150] which overlaps Vis A!
        // Folding Vis B back to the base surface would paint it underneath Vis A.
        let vis_b = OverlayVisualCandidate {
            visual_id: 11,
            z_order: 10,
            painted_region: PixelRegion::from_rect(PixelRect::new(110, 0, 40, 100)),
            hit_test_visible: true,
            is_modal_scrim: false,
        };
        let plan = planner.plan_frame(&[host], &[vis_a, vis_b]);
        assert!(
            plan.base_folded_visual_ids.is_empty(),
            "higher-Z visual overlapping a promoted overlay must also promote: {:?}",
            plan.base_folded_visual_ids
        );
        let all_ids: Vec<u64> = plan
            .tiles
            .iter()
            .flat_map(|t| t.visual_ids.iter().copied())
            .collect();
        assert!(all_ids.contains(&10) && all_ids.contains(&11));
    }

    #[test]
    fn layer_merging_preserves_z_order_across_overlapping_layers() {
        let planner = OverlaySlicePlanner::new(4);
        // Host 1 (z=1) at [0..200], Host 2 (z=10) at [100..300].
        let hosts = [
            NativeHostSliceEntry {
                host_id: 1,
                bounds: PixelRect::new(0, 0, 200, 200),
                z_order: 1,
                visible: true,
            },
            NativeHostSliceEntry {
                host_id: 2,
                bounds: PixelRect::new(100, 0, 200, 200),
                z_order: 10,
                visible: true,
            },
        ];
        // Vis A (z=5) over Host 1, overlaps Host 2 at [120..180] -> Layer 0 (between Host 1 and Host 2).
        let vis_a = OverlayVisualCandidate {
            visual_id: 1,
            z_order: 5,
            painted_region: PixelRegion::from_rect(PixelRect::new(120, 0, 60, 60)),
            hit_test_visible: true,
            is_modal_scrim: false,
        };
        // Vis B (z=15) over Host 2 at [120..220] -> must sit above Host 2 -> Layer 1.
        let vis_b = OverlayVisualCandidate {
            visual_id: 2,
            z_order: 15,
            painted_region: PixelRegion::from_rect(PixelRect::new(120, 0, 100, 60)),
            hit_test_visible: true,
            is_modal_scrim: false,
        };
        // Vis C (z=20) at [180..220] overlaps Vis B (Layer 1) but not Host 2's lower overlap with Layer 0.
        // It must NOT merge down into Layer 0 beneath Vis B!
        let vis_c = OverlayVisualCandidate {
            visual_id: 3,
            z_order: 20,
            painted_region: PixelRegion::from_rect(PixelRect::new(180, 0, 40, 60)),
            hit_test_visible: true,
            is_modal_scrim: false,
        };
        let plan = planner.plan_frame(&hosts, &[vis_a, vis_b, vis_c]);
        let layer_of = |vid: u64| {
            plan.tiles
                .iter()
                .find(|t| t.visual_ids.contains(&vid))
                .expect("visual must be assigned to a tile")
                .layer_index
        };
        assert!(
            layer_of(3) >= layer_of(2),
            "Vis C (z=20) must not merge below Vis B (z=15): layer(C)={}, layer(B)={}",
            layer_of(3),
            layer_of(2)
        );
    }

    #[test]
    fn global_tile_budget_caps_total_tiles_across_multiple_z_layers() {
        let planner = OverlaySlicePlanner::new(2);
        let hosts = [
            NativeHostSliceEntry {
                host_id: 1,
                bounds: PixelRect::new(0, 0, 1000, 1000),
                z_order: 1,
                visible: true,
            },
            NativeHostSliceEntry {
                host_id: 2,
                bounds: PixelRect::new(0, 0, 1000, 1000),
                z_order: 10,
                visible: true,
            },
        ];
        // Two distant corners in Layer 0 (between Host 1 and Host 2) and two distant corners in Layer 1 (above Host 2).
        let visuals = [
            OverlayVisualCandidate {
                visual_id: 1,
                z_order: 5,
                painted_region: PixelRegion::from_rect(PixelRect::new(0, 0, 40, 40)),
                hit_test_visible: true,
                is_modal_scrim: false,
            },
            OverlayVisualCandidate {
                visual_id: 2,
                z_order: 6,
                painted_region: PixelRegion::from_rect(PixelRect::new(900, 900, 40, 40)),
                hit_test_visible: true,
                is_modal_scrim: false,
            },
            OverlayVisualCandidate {
                visual_id: 3,
                z_order: 15,
                painted_region: PixelRegion::from_rect(PixelRect::new(0, 900, 40, 40)),
                hit_test_visible: true,
                is_modal_scrim: false,
            },
            OverlayVisualCandidate {
                visual_id: 4,
                z_order: 16,
                painted_region: PixelRegion::from_rect(PixelRect::new(900, 0, 40, 40)),
                hit_test_visible: true,
                is_modal_scrim: false,
            },
        ];
        let plan = planner.plan_frame(&hosts, &visuals);
        assert!(
            plan.tiles.len() <= 2,
            "total tiles across all layers must not exceed global max_tiles=2, got {}",
            plan.tiles.len()
        );
    }

    #[test]
    fn partial_modal_scrim_preserves_hit_refinement_for_sibling_widget_in_same_tile() {
        let planner = OverlaySlicePlanner::new(1);
        let router = OverlayInputRouter::new();
        let host = NativeHostSliceEntry {
            host_id: 1,
            bounds: PixelRect::new(0, 0, 500, 500),
            z_order: 1,
            visible: true,
        };
        // Partial scrim on left half [0..100, 0..100], rounded button on right [120..200, 0..100].
        // With max_tiles=1 they share one tile.
        let scrim = OverlayVisualCandidate {
            visual_id: 1,
            z_order: 5,
            painted_region: PixelRegion::from_rect(PixelRect::new(0, 0, 100, 100)),
            hit_test_visible: true,
            is_modal_scrim: true,
        };
        let button = OverlayVisualCandidate {
            visual_id: 2,
            z_order: 6,
            painted_region: PixelRegion::from_rect(PixelRect::new(120, 0, 80, 100)),
            hit_test_visible: true,
            is_modal_scrim: false,
        };
        let plan = planner.plan_frame(&[host], &[scrim, button]);
        assert_eq!(plan.tiles.len(), 1);
        router.commit_tiles(&plan.tiles);
        // Transparent corner of button at x < 125 passes through.
        router.set_visual_hit_refiner(Some(Rc::new(|pt| pt.x >= 125)));

        // Inside scrim -> ModalScrimBlocked!
        assert!(matches!(
            router.hit_test_point(PixelPoint::new(50, 50)),
            OverlayHitTestResult::ModalScrimBlocked { .. }
        ));
        // Inside button's transparent corner -> refiner passes through!
        assert_eq!(
            router.hit_test_point(PixelPoint::new(122, 50)),
            OverlayHitTestResult::PassThroughToNative
        );
        // Inside button's solid body -> OverlayWidget!
        assert!(matches!(
            router.hit_test_point(PixelPoint::new(150, 50)),
            OverlayHitTestResult::OverlayWidget { .. }
        ));
    }
}
