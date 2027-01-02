//! Unified headless spatial canvas controller coordinating camera physics, R-Tree culling,
//! LOD virtualization plans, grid/object snapping, multi-selection, item dragging, and minimap
//! navigation.
//!
//! Works with or without the `ferroui` feature enabled, so applications can run deterministic
//! tests, simulations, or model-layer projections without a windowing host, or bind directly
//! to `SpatialCanvas` and `SpatialMinimap`.

use crate::camera::{CameraPhysics, CameraPhysicsConfig, CameraPose, CameraStepResult, SpatialCamera};
use crate::geometry::{
    LayerId, ScreenPoint, ScreenRect, ScreenSize, SpatialId, WorldPoint, WorldRect, WorldVec,
};
use crate::grid::GridConfig;
use crate::lod::LodPolicy;
use crate::selection::{
    compute_alignment_moves, MarqueeMode, MarqueeSession, ResizeHandle, SelectionMode,
    SelectionModel, SelectionModifierScheme, SpatialAlignMode,
};
use crate::snapping::{SnapConfig, SnapContext, SnapEngine, SnapGuide};
use crate::spatial_index::{
    CullingContext, CullingEngine, CullingStats, SpatialIndex, SpatialItem, VirtualizationPlan,
};
use rustc_hash::FxHashSet;

/// An atomic undoable item move committed by an interactive drag or alignment action.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemMoveRecord {
    pub id: SpatialId,
    pub old_origin: WorldPoint,
    pub new_origin: WorldPoint,
}

/// An atomic undoable item resize committed by an interactive handle drag.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemResizeRecord {
    pub id: SpatialId,
    pub old_bounds: WorldRect,
    pub new_bounds: WorldRect,
}

/// Active multi-item drag gesture with rollback support.
#[derive(Clone, Debug)]
pub struct ItemDragSession {
    pub start_world: WorldPoint,
    pub original_union: WorldRect,
    pub originals: Vec<(SpatialId, WorldRect)>,
    pub dragged_ids: FxHashSet<SpatialId>,
    pub moved: bool,
    pub active_guides: Vec<SnapGuide>,
}

/// Active 8-handle single or proportional multi-item resize gesture with rollback support.
#[derive(Clone, Debug)]
pub struct ItemResizeSession {
    pub handle: ResizeHandle,
    pub start_world: WorldPoint,
    pub original_union: WorldRect,
    pub current_union: WorldRect,
    pub originals: Vec<(SpatialId, WorldRect)>,
    pub resized_ids: FxHashSet<SpatialId>,
    pub min_size: f64,
    pub resized: bool,
    pub active_guides: Vec<SnapGuide>,
}

/// Minimap coordinate mapping between world content bounds and minimap viewport DIPs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MinimapProjection {
    pub world_bounds: WorldRect,
    pub map_rect: ScreenRect,
    pub scale_x: f64,
    pub scale_y: f64,
}

impl MinimapProjection {
    /// Computes an aspect-preserving minimap projection covering all items + current viewport.
    pub fn compute(
        content_bounds: Option<WorldRect>,
        visible_world: WorldRect,
        map_rect: ScreenRect,
        padding_world: f64,
    ) -> Option<Self> {
        if map_rect.width <= 1.0 || map_rect.height <= 1.0 {
            return None;
        }
        let mut world = match content_bounds {
            Some(cb) => cb.union(visible_world),
            None => {
                if visible_world.is_empty() {
                    WorldRect::new(-250.0, -250.0, 500.0, 500.0)
                } else {
                    visible_world
                }
            }
        };
        let pad = padding_world.max(0.0);
        world = world.inflate(pad, pad);
        if world.width < 100.0 {
            let extra = (100.0 - world.width) * 0.5;
            world = world.inflate(extra, 0.0);
        }
        if world.height < 100.0 {
            let extra = (100.0 - world.height) * 0.5;
            world = world.inflate(0.0, extra);
        }

        // Preserve world aspect ratio centered inside `map_rect`.
        let scale = (map_rect.width / world.width).min(map_rect.height / world.height);
        let used_w = world.width * scale;
        let used_h = world.height * scale;
        let fitted = ScreenRect::new(
            map_rect.x + (map_rect.width - used_w) * 0.5,
            map_rect.y + (map_rect.height - used_h) * 0.5,
            used_w,
            used_h,
        );

        Some(Self {
            world_bounds: world,
            map_rect: fitted,
            scale_x: scale,
            scale_y: scale,
        })
    }

    #[inline]
    pub fn world_to_map(&self, p: WorldPoint) -> ScreenPoint {
        ScreenPoint::new(
            self.map_rect.x + (p.x - self.world_bounds.x) * self.scale_x,
            self.map_rect.y + (p.y - self.world_bounds.y) * self.scale_y,
        )
    }

    #[inline]
    pub fn world_rect_to_map(&self, r: WorldRect) -> ScreenRect {
        let tl = self.world_to_map(r.origin());
        ScreenRect::new(
            tl.x,
            tl.y,
            (r.width * self.scale_x).max(2.0),
            (r.height * self.scale_y).max(2.0),
        )
    }

    #[inline]
    pub fn map_to_world(&self, p: ScreenPoint) -> WorldPoint {
        let tx = ((p.x - self.map_rect.x) / self.map_rect.width.max(1e-6)).clamp(0.0, 1.0);
        let ty = ((p.y - self.map_rect.y) / self.map_rect.height.max(1e-6)).clamp(0.0, 1.0);
        WorldPoint::new(
            self.world_bounds.x + tx * self.world_bounds.width,
            self.world_bounds.y + ty * self.world_bounds.height,
        )
    }
}

/// Unified controller owning camera, physics, R-Tree index, LOD culler, grid/snap configuration,
/// selection model, hover state, and active gestures.
#[derive(Clone, Debug)]
pub struct SpatialCanvasController {
    pub camera: SpatialCamera,
    pub physics: CameraPhysics,
    pub index: SpatialIndex,
    pub lod_policy: LodPolicy,
    pub grid: GridConfig,
    pub snap: SnapConfig,
    pub selection: SelectionModel,
    pub marquee_mode: MarqueeMode,
    pub modifier_scheme: SelectionModifierScheme,
    pub viewport: ScreenSize,
    pub dpi_scale: f64,
    pub last_pointer_screen: Option<ScreenPoint>,
    hovered_item: Option<SpatialId>,
    culler: CullingEngine,
    plan: VirtualizationPlan,
    marquee: Option<MarqueeSession>,
    item_drag: Option<ItemDragSession>,
    item_resize: Option<ItemResizeSession>,
    pinned_ids: FxHashSet<SpatialId>,
    camera_revision: u64,
    plan_dirty: bool,
}

impl Default for SpatialCanvasController {
    fn default() -> Self {
        Self::new()
    }
}

impl SpatialCanvasController {
    pub fn new() -> Self {
        Self {
            camera: SpatialCamera::default(),
            physics: CameraPhysics::new(CameraPhysicsConfig::default()),
            index: SpatialIndex::new(),
            lod_policy: LodPolicy::default(),
            grid: GridConfig::default(),
            snap: SnapConfig::default(),
            selection: SelectionModel::new(),
            marquee_mode: MarqueeMode::Directional,
            modifier_scheme: SelectionModifierScheme::CadGrasshopper,
            viewport: ScreenSize::ZERO,
            dpi_scale: 1.0,
            last_pointer_screen: None,
            hovered_item: None,
            culler: CullingEngine::new(),
            plan: VirtualizationPlan::default(),
            marquee: None,
            item_drag: None,
            item_resize: None,
            pinned_ids: FxHashSet::default(),
            camera_revision: 0,
            plan_dirty: true,
        }
    }

    #[inline]
    pub fn camera_revision(&self) -> u64 {
        self.camera_revision
    }

    #[inline]
    pub fn mark_camera_changed(&mut self) {
        self.camera_revision = self.camera_revision.wrapping_add(1);
        self.plan_dirty = true;
    }

    #[inline]
    pub fn mark_plan_dirty(&mut self) {
        self.plan_dirty = true;
    }

    #[inline]
    pub fn set_viewport(&mut self, viewport: ScreenSize, dpi_scale: f64) {
        let dpi = if dpi_scale.is_finite() && dpi_scale > 0.0 {
            dpi_scale
        } else {
            1.0
        };
        if self.viewport != viewport || (self.dpi_scale - dpi).abs() > 1e-6 {
            self.viewport = viewport;
            self.dpi_scale = dpi;
            self.plan_dirty = true;
        }
    }

    /// Pins an item so its native FerroUI visual is never unmounted (e.g. focused editor).
    pub fn pin_item(&mut self, id: SpatialId) {
        if self.pinned_ids.insert(id) {
            self.plan_dirty = true;
        }
    }

    /// Releases a previously pinned item.
    pub fn unpin_item(&mut self, id: SpatialId) {
        if self.pinned_ids.remove(&id) {
            self.plan_dirty = true;
        }
    }

    #[inline]
    pub fn pinned_ids(&self) -> &FxHashSet<SpatialId> {
        &self.pinned_ids
    }

    /// Inserts or updates an item in the spatial index and marks culling dirty.
    pub fn insert_item(&mut self, item: SpatialItem) {
        self.index.insert(item);
        self.plan_dirty = true;
    }

    /// Bulk-loads a large scene using STR R-Tree packing.
    pub fn bulk_load_items(&mut self, items: impl IntoIterator<Item = SpatialItem>) {
        self.index.bulk_load(items);
        self.selection.prune_missing(&self.index);
        if let Some(hid) = self.hovered_item {
            if self.index.get(hid).is_none() {
                self.hovered_item = None;
            }
        }
        self.culler.clear_history();
        self.plan_dirty = true;
    }

    /// Removes an item from the index and selection.
    pub fn remove_item(&mut self, id: SpatialId) -> Option<SpatialItem> {
        let removed = self.index.remove(id);
        if removed.is_some() {
            self.selection.prune_missing(&self.index);
            self.pinned_ids.remove(&id);
            if self.hovered_item == Some(id) {
                self.hovered_item = None;
            }
            self.plan_dirty = true;
        }
        removed
    }

    /// Updates an item's bounds dynamically.
    pub fn set_item_bounds(&mut self, id: SpatialId, bounds: WorldRect) -> bool {
        if self.index.update_bounds(id, bounds) {
            self.plan_dirty = true;
            true
        } else {
            false
        }
    }

    // ---- Layers & Z-Order ----

    /// Shows or hides all items on `layer`. Hiding deselects items belonging to that layer.
    pub fn set_layer_visible(&mut self, layer: LayerId, visible: bool) -> bool {
        let was = self.index.is_layer_visible(layer);
        if was == visible {
            return false;
        }
        self.index.set_layer_visible(layer, visible);
        if !visible {
            self.deselect_layer(layer);
        }
        self.plan_dirty = true;
        true
    }

    #[inline]
    pub fn is_layer_visible(&self, layer: LayerId) -> bool {
        self.index.is_layer_visible(layer)
    }

    /// Locks or unlocks `layer` (locked layers remain visible & snappable, but cannot be
    /// selected, dragged, or resized). Locking deselects items belonging to that layer.
    pub fn set_layer_locked(&mut self, layer: LayerId, locked: bool) -> bool {
        let was = self.index.is_layer_locked(layer);
        if was == locked {
            return false;
        }
        self.index.set_layer_locked(layer, locked);
        if locked {
            self.deselect_layer(layer);
        }
        self.plan_dirty = true;
        true
    }

    #[inline]
    pub fn is_layer_locked(&self, layer: LayerId) -> bool {
        self.index.is_layer_locked(layer)
    }

    fn deselect_layer(&mut self, layer: LayerId) {
        let remaining: Vec<SpatialId> = self
            .selection
            .iter()
            .filter(|&id| self.index.get(id).is_some_and(|it| it.layer != layer))
            .collect();
        self.selection.set_from_iter(remaining);
        if let Some(hid) = self.hovered_item {
            if self.index.get(hid).is_some_and(|it| it.layer == layer) {
                self.hovered_item = None;
            }
        }
    }

    /// Moves all currently selected movable items to the top of the z-order stack,
    /// preserving their relative ordering.
    pub fn bring_selection_to_front(&mut self) -> bool {
        let ids: Vec<SpatialId> = self
            .selection
            .iter()
            .filter(|&id| self.index.get(id).is_some_and(|it| self.index.is_item_movable(it)))
            .collect();
        let changed = self.index.bring_to_front(&ids) > 0;
        if changed {
            self.plan_dirty = true;
        }
        changed
    }

    /// Moves all currently selected movable items to the bottom of the z-order stack,
    /// preserving their relative ordering.
    pub fn send_selection_to_back(&mut self) -> bool {
        let ids: Vec<SpatialId> = self
            .selection
            .iter()
            .filter(|&id| self.index.get(id).is_some_and(|it| self.index.is_item_movable(it)))
            .collect();
        let changed = self.index.send_to_back(&ids) > 0;
        if changed {
            self.plan_dirty = true;
        }
        changed
    }

    /// Steps selected movable items one z-index layer forward.
    pub fn bring_selection_forward(&mut self) -> bool {
        let ids: Vec<SpatialId> = self
            .selection
            .iter()
            .filter(|&id| self.index.get(id).is_some_and(|it| self.index.is_item_movable(it)))
            .collect();
        let changed = self.index.bring_forward(&ids) > 0;
        if changed {
            self.plan_dirty = true;
        }
        changed
    }

    /// Steps selected movable items one z-index layer backward.
    pub fn send_selection_backward(&mut self) -> bool {
        let ids: Vec<SpatialId> = self
            .selection
            .iter()
            .filter(|&id| self.index.get(id).is_some_and(|it| self.index.is_item_movable(it)))
            .collect();
        let changed = self.index.send_backward(&ids) > 0;
        if changed {
            self.plan_dirty = true;
        }
        changed
    }

    // ---- Hover Tracking ----

    #[inline]
    pub fn hovered_item(&self) -> Option<SpatialId> {
        self.hovered_item
    }

    /// Updates [`Self::hovered_item`] from a viewport screen point. Returns `true` if changed.
    pub fn update_hover(&mut self, screen: ScreenPoint) -> bool {
        let world = self.camera.screen_to_world(screen, self.viewport);
        let hit = self.index.hit_test(world, true);
        if self.hovered_item != hit {
            self.hovered_item = hit;
            true
        } else {
            false
        }
    }

    /// Clears [`Self::hovered_item`]. Returns `true` if an item was hovered.
    pub fn clear_hover(&mut self) -> bool {
        self.hovered_item.take().is_some()
    }

    /// Computes viewport-edge auto-panning deltas `(dx_dip, dy_dip)` when `screen` approaches or
    /// exits the viewport border during active drag, resize, or marquee gestures.
    pub fn compute_edge_auto_pan(
        &self,
        screen: ScreenPoint,
        edge_margin_px: f64,
        max_speed_px_per_sec: f64,
        dt_secs: f64,
    ) -> (f64, f64) {
        if self.viewport.is_empty()
            || !edge_margin_px.is_finite()
            || edge_margin_px <= 0.0
            || !max_speed_px_per_sec.is_finite()
            || max_speed_px_per_sec <= 0.0
            || !dt_secs.is_finite()
            || dt_secs <= 0.0
        {
            return (0.0, 0.0);
        }
        let m = edge_margin_px.min(self.viewport.width * 0.25).min(self.viewport.height * 0.25);
        if m <= 1.0 {
            return (0.0, 0.0);
        }
        let dx = if screen.x < m {
            let t = ((m - screen.x) / m).clamp(0.0, 2.0);
            t * t * max_speed_px_per_sec * dt_secs
        } else if screen.x > self.viewport.width - m {
            let t = ((screen.x - (self.viewport.width - m)) / m).clamp(0.0, 2.0);
            -t * t * max_speed_px_per_sec * dt_secs
        } else {
            0.0
        };
        let dy = if screen.y < m {
            let t = ((m - screen.y) / m).clamp(0.0, 2.0);
            t * t * max_speed_px_per_sec * dt_secs
        } else if screen.y > self.viewport.height - m {
            let t = ((screen.y - (self.viewport.height - m)) / m).clamp(0.0, 2.0);
            -t * t * max_speed_px_per_sec * dt_secs
        } else {
            0.0
        };
        (dx, dy)
    }

    /// Recomputes the virtualized culling & LOD plan if dirty or forced.
    pub fn update_virtualization_plan(
        &mut self,
        currently_mounted: &FxHashSet<SpatialId>,
        force: bool,
    ) -> &VirtualizationPlan {
        if self.plan_dirty || force {
            self.culler.compute_plan(
                CullingContext {
                    index: &self.index,
                    camera: &self.camera,
                    viewport: self.viewport,
                    policy: &self.lod_policy,
                    currently_mounted,
                    pinned_ids: &self.pinned_ids,
                },
                &mut self.plan,
            );
            self.plan_dirty = false;
        }
        &self.plan
    }

    #[inline]
    pub fn last_plan(&self) -> &VirtualizationPlan {
        &self.plan
    }

    #[inline]
    pub fn stats(&self) -> CullingStats {
        self.plan.stats
    }

    /// Advances camera physics by `dt_secs`.
    pub fn step_physics(&mut self, dt_secs: f64) -> CameraStepResult {
        let result = self.physics.step(&mut self.camera, self.viewport, dt_secs);
        if result.changed {
            self.mark_camera_changed();
        }
        result
    }

    /// Zooms smoothly (or immediately if physics is disabled) around `anchor`.
    pub fn zoom_wheel(&mut self, wheel_delta: f64, anchor: ScreenPoint) {
        self.physics
            .zoom_wheel(&mut self.camera, wheel_delta, anchor, self.viewport);
        self.mark_camera_changed();
    }

    /// Pans the camera by `(dx, dy)` viewport DIPs.
    pub fn pan_by_screen(&mut self, dx: f64, dy: f64) {
        self.camera.pan_by_screen(dx, dy);
        self.mark_camera_changed();
    }

    /// Animates (or jumps, if physics is disabled) the camera to frame all visible content.
    pub fn fit_all(&mut self, padding_px: f64, max_fit_zoom: Option<f64>) {
        let target = match self.index.content_bounds() {
            Some(bounds) => self
                .camera
                .compute_fit_pose(bounds, self.viewport, padding_px, max_fit_zoom),
            None => CameraPose::default(),
        };
        self.physics.fly_to(&mut self.camera, target);
        self.mark_camera_changed();
    }

    /// Animates the camera to frame the current selection (falls back to `fit_all` if empty).
    pub fn fit_selection(&mut self, padding_px: f64, max_fit_zoom: Option<f64>) {
        match self.selection.bounds(&self.index) {
            Some(bounds) => {
                let target = self.camera.compute_fit_pose(
                    bounds,
                    self.viewport,
                    padding_px,
                    max_fit_zoom,
                );
                self.physics.fly_to(&mut self.camera, target);
                self.mark_camera_changed();
            }
            None => self.fit_all(padding_px, max_fit_zoom),
        }
    }

    /// Resets zoom to 100% around viewport center.
    pub fn reset_zoom(&mut self) {
        let target = CameraPose {
            center: self.camera.center,
            zoom: self.camera.clamp_zoom(1.0),
            rotation: 0.0,
        };
        self.physics.fly_to(&mut self.camera, target);
        self.mark_camera_changed();
    }

    // ---- Marquee & Selection ----

    #[inline]
    pub fn active_marquee(&self) -> Option<&MarqueeSession> {
        self.marquee.as_ref()
    }

    pub fn begin_marquee(
        &mut self,
        start_screen: ScreenPoint,
        selection_mode: SelectionMode,
    ) {
        self.physics.stop();
        let session = MarqueeSession::begin(
            start_screen,
            &self.camera,
            self.viewport,
            selection_mode,
            self.marquee_mode,
            &self.selection,
        );
        if selection_mode == SelectionMode::Replace {
            self.selection.clear();
        }
        self.marquee = Some(session);
    }

    pub fn update_marquee(&mut self, current_screen: ScreenPoint) -> bool {
        let Some(marquee) = self.marquee.as_mut() else {
            return false;
        };
        marquee.update(
            current_screen,
            &self.camera,
            self.viewport,
            &self.index,
            &mut self.selection,
        )
    }

    pub fn finish_marquee(&mut self) -> bool {
        self.marquee.take().is_some()
    }

    pub fn cancel_marquee(&mut self) -> bool {
        if let Some(marquee) = self.marquee.take() {
            marquee.cancel(&mut self.selection);
            true
        } else {
            false
        }
    }

    // ---- Multi-item Dragging with Live Grid + Smart Guide Snapping ----

    #[inline]
    pub fn active_drag(&self) -> Option<&ItemDragSession> {
        self.item_drag.as_ref()
    }

    #[inline]
    pub fn active_resize(&self) -> Option<&ItemResizeSession> {
        self.item_resize.as_ref()
    }

    #[inline]
    pub fn active_snap_guides(&self) -> &[SnapGuide] {
        if let Some(d) = self.item_drag.as_ref() {
            d.active_guides.as_slice()
        } else if let Some(r) = self.item_resize.as_ref() {
            r.active_guides.as_slice()
        } else {
            &[]
        }
    }

    /// Starts dragging all currently selected movable items anchored at `start_world`.
    pub fn begin_item_drag(&mut self, start_world: WorldPoint) -> bool {
        let originals: Vec<(SpatialId, WorldRect)> = self
            .selection
            .iter()
            .filter_map(|id| {
                let item = self.index.get(id)?;
                self.index.is_item_movable(item).then_some((id, item.bounds))
            })
            .collect();
        if originals.is_empty() {
            return false;
        }
        let mut union = originals[0].1;
        let mut dragged_ids = FxHashSet::default();
        for &(id, bounds) in &originals {
            union = union.union(bounds);
            dragged_ids.insert(id);
        }
        self.physics.stop();
        self.item_drag = Some(ItemDragSession {
            start_world,
            original_union: union,
            originals,
            dragged_ids,
            moved: false,
            active_guides: Vec::new(),
        });
        true
    }

    /// Updates an active multi-item drag to `current_world`, applying grid/object/origin snapping
    /// and optional angle constraint while preserving relative layout across all selected items.
    pub fn update_item_drag(&mut self, current_world: WorldPoint, constrain_angle: bool) -> bool {
        let Some(drag) = self.item_drag.as_mut() else {
            return false;
        };
        let raw_delta = current_world - drag.start_world;
        let snap_res = SnapEngine::snap_drag_bounds(
            drag.original_union,
            raw_delta,
            &SnapContext {
                config: &self.snap,
                grid: &self.grid,
                camera: &self.camera,
                viewport: self.viewport,
                index: &self.index,
                excluded_ids: &drag.dragged_ids,
            },
            constrain_angle,
        );
        drag.active_guides = snap_res.guides;
        if snap_res.delta.length_squared() > 1e-12 {
            drag.moved = true;
        }
        let mut changed = false;
        for &(id, orig_bounds) in &drag.originals {
            if self.index.update_bounds(id, orig_bounds.translate(snap_res.delta)) {
                changed = true;
            }
        }
        if changed {
            self.plan_dirty = true;
        }
        changed
    }

    /// Commits an active item drag and returns the atomic move records for host undo history.
    pub fn finish_item_drag(&mut self) -> Vec<ItemMoveRecord> {
        let Some(drag) = self.item_drag.take() else {
            return Vec::new();
        };
        if !drag.moved {
            return Vec::new();
        }
        drag.originals
            .into_iter()
            .filter_map(|(id, orig)| {
                let current = self.index.get(id)?.bounds;
                if orig.origin().distance_squared(current.origin()) > 1e-12 {
                    Some(ItemMoveRecord {
                        id,
                        old_origin: orig.origin(),
                        new_origin: current.origin(),
                    })
                } else {
                    None
                }
            })
            .collect()
    }

    /// Cancels an active item drag and restores every item to its exact starting bounds.
    pub fn cancel_item_drag(&mut self) -> bool {
        let Some(drag) = self.item_drag.take() else {
            return false;
        };
        for (id, orig) in drag.originals {
            self.index.update_bounds(id, orig);
        }
        self.plan_dirty = true;
        true
    }

    // ---- Interactive 8-Handle Single & Proportional Multi-Item Resize ----

    /// Begins an interactive 8-handle resize session over all selected movable items.
    pub fn begin_item_resize(
        &mut self,
        handle: ResizeHandle,
        start_world: WorldPoint,
        min_size: f64,
    ) -> bool {
        let originals: Vec<(SpatialId, WorldRect)> = self
            .selection
            .iter()
            .filter_map(|id| {
                let item = self.index.get(id)?;
                self.index.is_item_movable(item).then_some((id, item.bounds))
            })
            .collect();
        if originals.is_empty() {
            return false;
        }
        let mut union = originals[0].1;
        let mut resized_ids = FxHashSet::default();
        for &(id, bounds) in &originals {
            union = union.union(bounds);
            resized_ids.insert(id);
        }
        self.physics.stop();
        self.item_resize = Some(ItemResizeSession {
            handle,
            start_world,
            original_union: union,
            current_union: union,
            originals,
            resized_ids,
            min_size: min_size.max(1e-3),
            resized: false,
            active_guides: Vec::new(),
        });
        true
    }

    /// Updates an active resize gesture to `current_world`, applying optional aspect lock (`Shift`),
    /// center scaling (`Alt`), minimum size clamping, and smart edge/grid snapping.
    pub fn update_item_resize(
        &mut self,
        current_world: WorldPoint,
        keep_aspect: bool,
        from_center: bool,
    ) -> bool {
        let Some(session) = self.item_resize.as_mut() else {
            return false;
        };
        let raw_delta = current_world - session.start_world;
        let candidate = ResizeHandle::compute_resized_rect(
            session.original_union,
            session.handle,
            raw_delta,
            keep_aspect,
            from_center,
            session.min_size,
        );
        let (snapped, guides) = SnapEngine::snap_resize_bounds(
            session.original_union,
            candidate,
            session.handle,
            &SnapContext {
                config: &self.snap,
                grid: &self.grid,
                camera: &self.camera,
                viewport: self.viewport,
                index: &self.index,
                excluded_ids: &session.resized_ids,
            },
            keep_aspect,
            from_center,
            session.min_size,
        );
        session.active_guides = guides;
        session.current_union = snapped;

        let mut changed = false;
        if session.originals.len() == 1 {
            let (id, orig) = session.originals[0];
            if bounds_differ(orig, snapped) {
                session.resized = true;
            }
            if self.index.update_bounds(id, snapped) {
                changed = true;
            }
        } else {
            let orig_u = session.original_union;
            let sx = if orig_u.width > 1e-6 {
                snapped.width / orig_u.width
            } else {
                1.0
            };
            let sy = if orig_u.height > 1e-6 {
                snapped.height / orig_u.height
            } else {
                1.0
            };
            for &(id, orig) in &session.originals {
                let nx = snapped.x + (orig.x - orig_u.x) * sx;
                let ny = snapped.y + (orig.y - orig_u.y) * sy;
                let min_w = session.min_size.min(orig.width).max(1e-3);
                let min_h = session.min_size.min(orig.height).max(1e-3);
                let nb = WorldRect::new(nx, ny, (orig.width * sx).max(min_w), (orig.height * sy).max(min_h));
                if bounds_differ(orig, nb) {
                    session.resized = true;
                }
                if self.index.update_bounds(id, nb) {
                    changed = true;
                }
            }
        }
        if changed {
            self.plan_dirty = true;
        }
        changed
    }

    /// Commits an active item resize and returns atomic resize records for host undo history.
    pub fn finish_item_resize(&mut self) -> Vec<ItemResizeRecord> {
        let Some(session) = self.item_resize.take() else {
            return Vec::new();
        };
        if !session.resized {
            return Vec::new();
        }
        session
            .originals
            .into_iter()
            .filter_map(|(id, orig)| {
                let current = self.index.get(id)?.bounds;
                bounds_differ(orig, current).then_some(ItemResizeRecord {
                    id,
                    old_bounds: orig,
                    new_bounds: current,
                })
            })
            .collect()
    }

    /// Cancels an active item resize and restores every item to its exact starting bounds.
    pub fn cancel_item_resize(&mut self) -> bool {
        let Some(session) = self.item_resize.take() else {
            return false;
        };
        for (id, orig) in session.originals {
            self.index.update_bounds(id, orig);
        }
        self.plan_dirty = true;
        true
    }

    /// Aligns or distributes currently selected movable items and returns the applied move records.
    pub fn align_selection(&mut self, mode: SpatialAlignMode) -> Vec<ItemMoveRecord> {
        let moves = compute_alignment_moves(&self.index, &self.selection, mode);
        let mut records = Vec::with_capacity(moves.len());
        for (id, new_origin) in moves {
            if let Some(item) = self.index.get(id) {
                let old_origin = item.bounds.origin();
                let new_bounds = WorldRect::new(
                    new_origin.x,
                    new_origin.y,
                    item.bounds.width,
                    item.bounds.height,
                );
                if self.index.update_bounds(id, new_bounds) {
                    records.push(ItemMoveRecord {
                        id,
                        old_origin,
                        new_origin,
                    });
                }
            }
        }
        if !records.is_empty() {
            self.plan_dirty = true;
        }
        records
    }

    /// Nudges all selected movable items by `delta` (e.g. keyboard arrows).
    pub fn nudge_selection(&mut self, delta: WorldVec) -> Vec<ItemMoveRecord> {
        let mut records = Vec::new();
        let ids = self.selection.to_vec();
        for id in ids {
            if let Some(item) = self.index.get(id) {
                if !self.index.is_item_movable(item) {
                    continue;
                }
                let old_origin = item.bounds.origin();
                let new_bounds = item.bounds.translate(delta);
                if self.index.update_bounds(id, new_bounds) {
                    records.push(ItemMoveRecord {
                        id,
                        old_origin,
                        new_origin: new_bounds.origin(),
                    });
                }
            }
        }
        if !records.is_empty() {
            self.plan_dirty = true;
        }
        records
    }

    /// Computes the current minimap projection for a minimap rectangle of `map_rect`.
    pub fn minimap_projection(&self, map_rect: ScreenRect) -> Option<MinimapProjection> {
        let visible = self.camera.visible_world_bounds(self.viewport);
        MinimapProjection::compute(self.index.content_bounds(), visible, map_rect, 120.0)
    }

    /// Centers the camera on a minimap screen point (for interactive minimap click/drag).
    pub fn jump_from_minimap(&mut self, map_point: ScreenPoint, map_rect: ScreenRect) -> bool {
        let Some(proj) = self.minimap_projection(map_rect) else {
            return false;
        };
        let world = proj.map_to_world(map_point);
        self.physics.stop();
        self.camera.center = world;
        self.mark_camera_changed();
        true
    }
}

#[inline]
fn bounds_differ(a: WorldRect, b: WorldRect) -> bool {
    (a.x - b.x).abs() > 1e-9
        || (a.y - b.y).abs() > 1e-9
        || (a.width - b.width).abs() > 1e-9
        || (a.height - b.height).abs() > 1e-9
}
