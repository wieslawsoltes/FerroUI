//! Dynamic R-Tree spatial index and virtualized frustum culling engine.
//!
//! Designed for unbounded infinite canvases with 100,000+ heterogeneous items (from 1px PCB
//! vias to 100,000px artboards). Supports Sort-Tile-Recursive (STR) bulk loading, fast
//! incremental insert/update/remove, O(log N + K) frustum queries, front-to-back z-ordered
//! hit-testing, and hysteresis-aware virtualized visual culling.

use crate::camera::SpatialCamera;
use crate::geometry::{ColorRgba, LayerId, ScreenSize, SpatialId, WorldPoint, WorldRect, WorldVec};
use crate::lod::{LodLevel, LodOverride, LodPolicy, LodTracker};
use bitflags::bitflags;
use rustc_hash::{FxHashMap, FxHashSet};
use smallvec::SmallVec;

bitflags! {
    /// Behavioral flags for an item hosted on the spatial canvas.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub struct SpatialItemFlags: u32 {
        /// Item participates in rendering and hit-testing.
        const VISIBLE      = 1 << 0;
        /// Item can be selected via click or marquee.
        const SELECTABLE   = 1 << 1;
        /// Item can be dragged or nudged interactively.
        const MOVABLE      = 1 << 2;
        /// Item is locked against interactive mutation (overrides `MOVABLE`).
        const LOCKED       = 1 << 3;
        /// Item edges and center act as smart-guide snap targets for other dragged items.
        const SNAP_TARGET  = 1 << 4;
        /// Pin this item's visual (never unmounted by virtualization while flag is set).
        const PIN_VISUAL   = 1 << 5;
        /// Default interactive spatial item.
        const DEFAULT_INTERACTIVE = Self::VISIBLE.bits()
            | Self::SELECTABLE.bits()
            | Self::MOVABLE.bits()
            | Self::SNAP_TARGET.bits();
    }
}

impl Default for SpatialItemFlags {
    fn default() -> Self {
        Self::DEFAULT_INTERACTIVE
    }
}

/// Visual styling metadata for ProGPU batched LOD 0 (`Dot`), LOD 1 (`Simplified`), and minimap
/// rendering when a full native FerroUI `Control` is not mounted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpatialProxyStyle {
    pub fill: ColorRgba,
    pub border: ColorRgba,
    pub border_width: f32,
    pub corner_radius: f32,
    pub opacity: f32,
    /// Optional subtle elevation drop shadow rendered in ProGPU's analytic shadow batch.
    pub shadow_blur: f32,
    pub shadow_offset_y: f32,
    pub shadow_color: ColorRgba,
}

impl Default for SpatialProxyStyle {
    fn default() -> Self {
        Self {
            fill: ColorRgba::rgba(46, 52, 64, 235),
            border: ColorRgba::rgba(110, 124, 148, 220),
            border_width: 1.0,
            corner_radius: 6.0,
            opacity: 1.0,
            shadow_blur: 0.0,
            shadow_offset_y: 0.0,
            shadow_color: ColorRgba::TRANSPARENT,
        }
    }
}

/// Record describing an item stored inside [`SpatialIndex`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpatialItem {
    pub id: SpatialId,
    pub bounds: WorldRect,
    pub z_index: i32,
    pub layer: LayerId,
    pub flags: SpatialItemFlags,
    pub lod_override: LodOverride,
    pub proxy_style: SpatialProxyStyle,
    /// Application-defined recycling bucket key for `SpatialVisualPool`.
    pub visual_bucket: u64,
    /// Application-defined opaque tag (e.g. node kind, PCB footprint category).
    pub tag: u64,
    /// Monotonic insertion sequence used as deterministic painter's-order tie-breaker.
    pub(crate) order: u64,
}

impl SpatialItem {
    pub fn new(id: SpatialId, bounds: WorldRect) -> Self {
        Self {
            id,
            bounds,
            z_index: 0,
            layer: LayerId::DEFAULT,
            flags: SpatialItemFlags::DEFAULT_INTERACTIVE,
            lod_override: LodOverride::Auto,
            proxy_style: SpatialProxyStyle::default(),
            visual_bucket: 0,
            tag: 0,
            order: 0,
        }
    }

    #[inline]
    pub fn with_z_index(mut self, z_index: i32) -> Self {
        self.z_index = z_index;
        self
    }

    #[inline]
    pub fn with_layer(mut self, layer: LayerId) -> Self {
        self.layer = layer;
        self
    }

    #[inline]
    pub fn with_flags(mut self, flags: SpatialItemFlags) -> Self {
        self.flags = flags;
        self
    }

    #[inline]
    pub fn with_lod_override(mut self, lod_override: LodOverride) -> Self {
        self.lod_override = lod_override;
        self
    }

    #[inline]
    pub fn with_proxy_style(mut self, style: SpatialProxyStyle) -> Self {
        self.proxy_style = style;
        self
    }

    #[inline]
    pub fn with_visual_bucket(mut self, bucket: u64) -> Self {
        self.visual_bucket = bucket;
        self
    }

    #[inline]
    pub fn with_tag(mut self, tag: u64) -> Self {
        self.tag = tag;
        self
    }

    #[inline]
    pub fn is_visible(&self) -> bool {
        self.flags.contains(SpatialItemFlags::VISIBLE)
    }

    #[inline]
    pub fn is_selectable(&self) -> bool {
        self.is_visible() && self.flags.contains(SpatialItemFlags::SELECTABLE)
    }

    #[inline]
    pub fn is_movable(&self) -> bool {
        self.is_visible()
            && self.flags.contains(SpatialItemFlags::MOVABLE)
            && !self.flags.contains(SpatialItemFlags::LOCKED)
    }

    #[inline]
    pub fn painter_sort_key(&self) -> (u32, i32, u64) {
        (self.layer.0, self.z_index, self.order)
    }
}

// =============================================================================
// Arena-allocated Dynamic R-Tree (M = 16, STR bulk load + dynamic maintenance)
// =============================================================================

const RTREE_MAX_ENTRIES: usize = 16;
const RTREE_MIN_ENTRIES: usize = 6;
const NO_NODE: u32 = u32::MAX;

#[derive(Clone, Copy, Debug)]
struct RTreeEntry {
    bounds: WorldRect,
    /// Leaf: item slot index in `SpatialIndex::slots`. Internal: child node index in `nodes`.
    child_or_slot: u32,
}

#[derive(Clone, Debug)]
struct RTreeNode {
    is_leaf: bool,
    parent: u32,
    bounds: WorldRect,
    entries: SmallVec<[RTreeEntry; RTREE_MAX_ENTRIES + 1]>,
}

impl RTreeNode {
    fn recompute_bounds(&mut self) {
        if let Some(first) = self.entries.first() {
            let mut b = first.bounds;
            for e in &self.entries[1..] {
                b = b.union(e.bounds);
            }
            self.bounds = b;
        } else {
            self.bounds = WorldRect::ZERO;
        }
    }
}

/// High-performance dynamic R-Tree spatial index with O(1) ID lookup, STR bulk-loading,
/// layer visibility filtering, and O(log N + K) frustum/hit-test queries.
#[derive(Clone, Debug)]
pub struct SpatialIndex {
    slots: Vec<Option<SpatialItem>>,
    free_slots: Vec<u32>,
    id_to_slot: FxHashMap<SpatialId, u32>,
    /// Maps slot index -> R-Tree leaf node index containing it (for O(1) bounds update/removal).
    slot_to_leaf: Vec<u32>,
    nodes: Vec<RTreeNode>,
    free_nodes: Vec<u32>,
    root: u32,
    hidden_layers: FxHashSet<LayerId>,
    locked_layers: FxHashSet<LayerId>,
    cached_content_bounds: std::cell::Cell<Option<(u64, Option<WorldRect>)>>,
    next_order: u64,
    revision: u64,
}

impl Default for SpatialIndex {
    fn default() -> Self {
        Self::new()
    }
}

impl SpatialIndex {
    pub fn new() -> Self {
        Self {
            slots: Vec::new(),
            free_slots: Vec::new(),
            id_to_slot: FxHashMap::default(),
            slot_to_leaf: Vec::new(),
            nodes: Vec::new(),
            free_nodes: Vec::new(),
            root: NO_NODE,
            hidden_layers: FxHashSet::default(),
            locked_layers: FxHashSet::default(),
            cached_content_bounds: std::cell::Cell::new(None),
            next_order: 1,
            revision: 0,
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.id_to_slot.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.id_to_slot.is_empty()
    }

    #[inline]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Shows or hides an entire logical layer in O(1) without modifying individual items.
    pub fn set_layer_visible(&mut self, layer: LayerId, visible: bool) {
        let changed = if visible {
            self.hidden_layers.remove(&layer)
        } else {
            self.hidden_layers.insert(layer)
        };
        if changed {
            self.revision = self.revision.wrapping_add(1);
        }
    }

    #[inline]
    pub fn is_layer_visible(&self, layer: LayerId) -> bool {
        !self.hidden_layers.contains(&layer)
    }

    /// Locks or unlocks an entire logical layer in O(1). Locked layers remain visible and
    /// snappable as reference guides, but cannot be selected, dragged, or resized.
    pub fn set_layer_locked(&mut self, layer: LayerId, locked: bool) {
        let changed = if locked {
            self.locked_layers.insert(layer)
        } else {
            self.locked_layers.remove(&layer)
        };
        if changed {
            self.revision = self.revision.wrapping_add(1);
        }
    }

    #[inline]
    pub fn is_layer_locked(&self, layer: LayerId) -> bool {
        self.locked_layers.contains(&layer)
    }

    /// Returns whether `item` is currently interactive for selection (visible, selectable,
    /// unlocked item AND visible, unlocked layer).
    #[inline]
    pub fn is_item_selectable(&self, item: &SpatialItem) -> bool {
        item.is_selectable()
            && self.is_layer_visible(item.layer)
            && !self.is_layer_locked(item.layer)
    }

    /// Returns whether `item` can currently be moved or resized.
    #[inline]
    pub fn is_item_movable(&self, item: &SpatialItem) -> bool {
        item.is_movable()
            && self.is_layer_visible(item.layer)
            && !self.is_layer_locked(item.layer)
    }

    #[inline]
    pub fn get(&self, id: SpatialId) -> Option<&SpatialItem> {
        let &slot = self.id_to_slot.get(&id)?;
        self.slots.get(slot as usize)?.as_ref()
    }

    /// Iterates over all stored items (unordered).
    pub fn iter(&self) -> impl Iterator<Item = &SpatialItem> {
        self.slots.iter().filter_map(Option::as_ref)
    }

    /// Computes the tight union bounding box of all visible items, cached by index `revision`
    /// so repeated minimap/overview frames run in O(1).
    pub fn content_bounds(&self) -> Option<WorldRect> {
        if self.is_empty() {
            return None;
        }
        if let Some((rev, cached)) = self.cached_content_bounds.get() {
            if rev == self.revision {
                return cached;
            }
        }
        let mut acc: Option<WorldRect> = None;
        for item in self.iter() {
            if !item.is_visible() || !self.is_layer_visible(item.layer) {
                continue;
            }
            acc = Some(match acc {
                Some(b) => b.union(item.bounds),
                None => item.bounds,
            });
        }
        self.cached_content_bounds.set(Some((self.revision, acc)));
        acc
    }

    /// Raises `ids` above all other items in their respective layers by assigning z-indices
    /// strictly greater than the current maximum z-index in each layer. Returns modified count.
    pub fn bring_to_front(&mut self, ids: &[SpatialId]) -> usize {
        if ids.is_empty() {
            return 0;
        }
        let id_set: FxHashSet<SpatialId> = ids.iter().copied().collect();
        let mut max_z_by_layer: FxHashMap<LayerId, i32> = FxHashMap::default();
        for item in self.iter() {
            if id_set.contains(&item.id) {
                continue;
            }
            max_z_by_layer
                .entry(item.layer)
                .and_modify(|z| *z = (*z).max(item.z_index))
                .or_insert(item.z_index);
        }
        let mut ordered: Vec<(SpatialId, LayerId, i32, u64)> = ids
            .iter()
            .filter_map(|&id| {
                let it = self.get(id)?;
                Some((id, it.layer, it.z_index, it.order))
            })
            .collect();
        ordered.sort_unstable_by_key(|&(_, _, z, ord)| (z, ord));

        let mut changed = 0usize;
        for (id, layer, _, _) in ordered {
            let next_z = max_z_by_layer
                .get(&layer)
                .map_or(1, |&m| m.saturating_add(1));
            max_z_by_layer.insert(layer, next_z);
            let next_ord = self.next_order;
            self.next_order = self.next_order.wrapping_add(1);
            if let Some(&slot) = self.id_to_slot.get(&id) {
                if let Some(item) = self.slots[slot as usize].as_mut() {
                    if item.z_index != next_z || item.order != next_ord {
                        item.z_index = next_z;
                        item.order = next_ord;
                        changed += 1;
                    }
                }
            }
        }
        if changed > 0 {
            self.revision = self.revision.wrapping_add(1);
        }
        changed
    }

    /// Lowers `ids` beneath all other items in their respective layers. Returns modified count.
    pub fn send_to_back(&mut self, ids: &[SpatialId]) -> usize {
        if ids.is_empty() {
            return 0;
        }
        let id_set: FxHashSet<SpatialId> = ids.iter().copied().collect();
        let mut min_z_by_layer: FxHashMap<LayerId, i32> = FxHashMap::default();
        for item in self.iter() {
            if id_set.contains(&item.id) {
                continue;
            }
            min_z_by_layer
                .entry(item.layer)
                .and_modify(|z| *z = (*z).min(item.z_index))
                .or_insert(item.z_index);
        }
        let mut ordered: Vec<(SpatialId, LayerId, i32, u64)> = ids
            .iter()
            .filter_map(|&id| {
                let it = self.get(id)?;
                Some((id, it.layer, it.z_index, it.order))
            })
            .collect();
        // Process from top down so relative order among moved items is preserved at the bottom.
        ordered.sort_unstable_by_key(|&(_, _, z, ord)| std::cmp::Reverse((z, ord)));

        let mut changed = 0usize;
        for (id, layer, _, _) in ordered {
            let next_z = min_z_by_layer
                .get(&layer)
                .map_or(-1, |&m| m.saturating_sub(1));
            min_z_by_layer.insert(layer, next_z);
            if let Some(&slot) = self.id_to_slot.get(&id) {
                if let Some(item) = self.slots[slot as usize].as_mut() {
                    if item.z_index != next_z {
                        item.z_index = next_z;
                        changed += 1;
                    }
                }
            }
        }
        if changed > 0 {
            self.revision = self.revision.wrapping_add(1);
        }
        changed
    }

    /// Steps each item's `z_index` up by `+1`.
    pub fn bring_forward(&mut self, ids: &[SpatialId]) -> usize {
        let mut changed = 0usize;
        for &id in ids {
            if let Some(&slot) = self.id_to_slot.get(&id) {
                if let Some(item) = self.slots[slot as usize].as_mut() {
                    let next = item.z_index.saturating_add(1);
                    if next != item.z_index {
                        item.z_index = next;
                        changed += 1;
                    }
                }
            }
        }
        if changed > 0 {
            self.revision = self.revision.wrapping_add(1);
        }
        changed
    }

    /// Steps each item's `z_index` down by `-1`.
    pub fn send_backward(&mut self, ids: &[SpatialId]) -> usize {
        let mut changed = 0usize;
        for &id in ids {
            if let Some(&slot) = self.id_to_slot.get(&id) {
                if let Some(item) = self.slots[slot as usize].as_mut() {
                    let next = item.z_index.saturating_sub(1);
                    if next != item.z_index {
                        item.z_index = next;
                        changed += 1;
                    }
                }
            }
        }
        if changed > 0 {
            self.revision = self.revision.wrapping_add(1);
        }
        changed
    }

    /// Clears all items and resets the tree while preserving allocated capacity.
    pub fn clear(&mut self) {
        self.slots.clear();
        self.free_slots.clear();
        self.id_to_slot.clear();
        self.slot_to_leaf.clear();
        self.nodes.clear();
        self.free_nodes.clear();
        self.root = NO_NODE;
        self.revision = self.revision.wrapping_add(1);
    }

    /// Inserts or replaces an item in the spatial index.
    pub fn insert(&mut self, mut item: SpatialItem) {
        if self.id_to_slot.contains_key(&item.id) {
            self.remove(item.id);
        }
        item.order = self.next_order;
        self.next_order = self.next_order.wrapping_add(1);
        let bounds = item.bounds;
        let id = item.id;
        let slot = if let Some(free) = self.free_slots.pop() {
            self.slots[free as usize] = Some(item);
            self.slot_to_leaf[free as usize] = NO_NODE;
            free
        } else {
            let idx = self.slots.len() as u32;
            self.slots.push(Some(item));
            self.slot_to_leaf.push(NO_NODE);
            idx
        };
        self.id_to_slot.insert(id, slot);
        self.rtree_insert_slot(slot, bounds);
        self.revision = self.revision.wrapping_add(1);
    }

    /// Replaces the entire index with `items` using Sort-Tile-Recursive (STR) bulk packing.
    ///
    /// Produces near-optimal tree balance and tight bounding boxes for 100,000+ items.
    pub fn bulk_load(&mut self, items: impl IntoIterator<Item = SpatialItem>) {
        self.clear();
        let mut entries: Vec<RTreeEntry> = Vec::new();
        for mut item in items {
            if self.id_to_slot.contains_key(&item.id) {
                continue;
            }
            item.order = self.next_order;
            self.next_order = self.next_order.wrapping_add(1);
            let slot = self.slots.len() as u32;
            let bounds = item.bounds;
            self.id_to_slot.insert(item.id, slot);
            self.slots.push(Some(item));
            self.slot_to_leaf.push(NO_NODE);
            entries.push(RTreeEntry {
                bounds,
                child_or_slot: slot,
            });
        }
        if entries.is_empty() {
            return;
        }
        self.root = self.str_build_level(entries, true);
        self.revision = self.revision.wrapping_add(1);
    }

    /// Updates an item's world bounds dynamically. Fast in-place update when staying inside its
    /// leaf bounding box; otherwise updates ancestors or reinserts cleanly.
    pub fn update_bounds(&mut self, id: SpatialId, new_bounds: WorldRect) -> bool {
        let Some(&slot) = self.id_to_slot.get(&id) else {
            return false;
        };
        let Some(item) = self.slots[slot as usize].as_mut() else {
            return false;
        };
        if item.bounds == new_bounds {
            return false;
        }
        item.bounds = new_bounds;
        let leaf_idx = self.slot_to_leaf[slot as usize];
        if leaf_idx != NO_NODE {
            let leaf_bounds = self.nodes[leaf_idx as usize].bounds;
            // Fast path: if new_bounds stays inside leaf_bounds, just update the entry in place.
            if leaf_bounds.contains_rect(new_bounds) {
                if let Some(entry) = self.nodes[leaf_idx as usize]
                    .entries
                    .iter_mut()
                    .find(|e| e.child_or_slot == slot)
                {
                    entry.bounds = new_bounds;
                    self.revision = self.revision.wrapping_add(1);
                    return true;
                }
            }
            // Remove entry from leaf and reinsert to keep tree overlap minimal.
            self.rtree_remove_slot_from_leaf(slot, leaf_idx);
            self.rtree_insert_slot(slot, new_bounds);
        }
        self.revision = self.revision.wrapping_add(1);
        true
    }

    /// Updates non-geometric item metadata (flags, z-index, layer, proxy style, LOD override)
    /// without touching the R-Tree topology.
    pub fn update_item_meta(&mut self, id: SpatialId, f: impl FnOnce(&mut SpatialItem)) -> bool {
        let Some(&slot) = self.id_to_slot.get(&id) else {
            return false;
        };
        let Some(item) = self.slots[slot as usize].as_mut() else {
            return false;
        };
        let old_bounds = item.bounds;
        f(item);
        let new_bounds = item.bounds;
        if new_bounds != old_bounds {
            item.bounds = old_bounds;
            self.update_bounds(id, new_bounds);
        } else {
            self.revision = self.revision.wrapping_add(1);
        }
        true
    }

    /// Translates a batch of items by `delta`.
    pub fn translate_items(&mut self, ids: &[SpatialId], delta: WorldVec) -> usize {
        if delta.x == 0.0 && delta.y == 0.0 {
            return 0;
        }
        let mut moved = 0usize;
        for &id in ids {
            if let Some(bounds) = self.get(id).map(|it| it.bounds) {
                if self.update_bounds(id, bounds.translate(delta)) {
                    moved += 1;
                }
            }
        }
        moved
    }

    /// Removes an item from the index and returns it if present.
    pub fn remove(&mut self, id: SpatialId) -> Option<SpatialItem> {
        let slot = self.id_to_slot.remove(&id)?;
        let leaf_idx = self.slot_to_leaf[slot as usize];
        if leaf_idx != NO_NODE {
            self.rtree_remove_slot_from_leaf(slot, leaf_idx);
        }
        self.slot_to_leaf[slot as usize] = NO_NODE;
        let removed = self.slots[slot as usize].take();
        self.free_slots.push(slot);
        self.revision = self.revision.wrapping_add(1);
        removed
    }

    /// Queries all visible items whose bounds intersect `rect` (in O(log N + K)).
    #[optimize(speed)]
    pub fn query_rect(&self, rect: WorldRect, out: &mut Vec<SpatialId>) {
        if self.root == NO_NODE {
            return;
        }
        let mut stack: SmallVec<[u32; 64]> = SmallVec::new();
        stack.push(self.root);
        while let Some(node_idx) = stack.pop() {
            let node = &self.nodes[node_idx as usize];
            if !node.bounds.intersects(rect) {
                continue;
            }
            if node.is_leaf {
                for entry in &node.entries {
                    if entry.bounds.intersects(rect) {
                        if let Some(item) = &self.slots[entry.child_or_slot as usize] {
                            if item.is_visible() && self.is_layer_visible(item.layer) {
                                out.push(item.id);
                            }
                        }
                    }
                }
            } else {
                for entry in &node.entries {
                    if entry.bounds.intersects(rect) {
                        stack.push(entry.child_or_slot);
                    }
                }
            }
        }
    }

    /// Queries all visible items completely contained inside `rect`.
    #[optimize(speed)]
    pub fn query_contained(&self, rect: WorldRect, out: &mut Vec<SpatialId>) {
        if self.root == NO_NODE {
            return;
        }
        let mut stack: SmallVec<[u32; 64]> = SmallVec::new();
        stack.push(self.root);
        while let Some(node_idx) = stack.pop() {
            let node = &self.nodes[node_idx as usize];
            if !node.bounds.intersects(rect) {
                continue;
            }
            if node.is_leaf {
                for entry in &node.entries {
                    if rect.contains_rect(entry.bounds) {
                        if let Some(item) = &self.slots[entry.child_or_slot as usize] {
                            if item.is_visible() && self.is_layer_visible(item.layer) {
                                out.push(item.id);
                            }
                        }
                    }
                }
            } else {
                for entry in &node.entries {
                    if entry.bounds.intersects(rect) {
                        stack.push(entry.child_or_slot);
                    }
                }
            }
        }
    }

    /// Queries all visible items matching a directional or fixed marquee (`crossing == true`
    /// selects intersecting items; `crossing == false` selects strictly contained items).
    pub fn query_marquee(
        &self,
        rect: WorldRect,
        crossing: bool,
        selectable_only: bool,
        out: &mut Vec<SpatialId>,
    ) {
        let start_len = out.len();
        if crossing {
            self.query_rect(rect, out);
        } else {
            self.query_contained(rect, out);
        }
        if selectable_only {
            let mut i = start_len;
            while i < out.len() {
                if self.get(out[i]).is_some_and(|it| self.is_item_selectable(it)) {
                    i += 1;
                } else {
                    out.swap_remove(i);
                }
            }
        }
    }

    /// Returns the topmost visible item under `point` according to `(layer, z_index, order)`.
    #[optimize(speed)]
    pub fn hit_test(&self, point: WorldPoint, selectable_only: bool) -> Option<SpatialId> {
        if self.root == NO_NODE {
            return None;
        }
        let mut best: Option<((u32, i32, u64), SpatialId)> = None;
        let mut stack: SmallVec<[u32; 64]> = SmallVec::new();
        stack.push(self.root);
        while let Some(node_idx) = stack.pop() {
            let node = &self.nodes[node_idx as usize];
            if !node.bounds.contains_point(point) {
                continue;
            }
            if node.is_leaf {
                for entry in &node.entries {
                    if entry.bounds.contains_point(point) {
                        if let Some(item) = &self.slots[entry.child_or_slot as usize] {
                            let ok = if selectable_only {
                                self.is_item_selectable(item)
                            } else {
                                item.is_visible() && self.is_layer_visible(item.layer)
                            };
                            if ok {
                                let key = item.painter_sort_key();
                                if best.is_none_or(|(best_key, _)| key > best_key) {
                                    best = Some((key, item.id));
                                }
                            }
                        }
                    }
                }
            } else {
                for entry in &node.entries {
                    if entry.bounds.contains_point(point) {
                        stack.push(entry.child_or_slot);
                    }
                }
            }
        }
        best.map(|(_, id)| id)
    }

    /// Returns all visible items containing `point`, ordered front-to-back (topmost first).
    pub fn hit_test_all(&self, point: WorldPoint) -> Vec<SpatialId> {
        let mut hits: Vec<((u32, i32, u64), SpatialId)> = Vec::new();
        if self.root == NO_NODE {
            return Vec::new();
        }
        let mut stack: SmallVec<[u32; 64]> = SmallVec::new();
        stack.push(self.root);
        while let Some(node_idx) = stack.pop() {
            let node = &self.nodes[node_idx as usize];
            if !node.bounds.contains_point(point) {
                continue;
            }
            if node.is_leaf {
                for entry in &node.entries {
                    if entry.bounds.contains_point(point) {
                        if let Some(item) = &self.slots[entry.child_or_slot as usize] {
                            if item.is_visible() && self.is_layer_visible(item.layer) {
                                hits.push((item.painter_sort_key(), item.id));
                            }
                        }
                    }
                }
            } else {
                for entry in &node.entries {
                    if entry.bounds.contains_point(point) {
                        stack.push(entry.child_or_slot);
                    }
                }
            }
        }
        hits.sort_unstable_by_key(|a| std::cmp::Reverse(a.0));
        hits.into_iter().map(|(_, id)| id).collect()
    }

    // ---- Internal R-Tree implementation ----

    fn alloc_node(&mut self, is_leaf: bool, parent: u32) -> u32 {
        let node = RTreeNode {
            is_leaf,
            parent,
            bounds: WorldRect::ZERO,
            entries: SmallVec::new(),
        };
        if let Some(idx) = self.free_nodes.pop() {
            self.nodes[idx as usize] = node;
            idx
        } else {
            let idx = self.nodes.len() as u32;
            self.nodes.push(node);
            idx
        }
    }

    fn str_build_level(&mut self, mut entries: Vec<RTreeEntry>, is_leaf: bool) -> u32 {
        if entries.len() <= RTREE_MAX_ENTRIES {
            let node_idx = self.alloc_node(is_leaf, NO_NODE);
            let mut bounds = entries[0].bounds;
            for entry in &entries {
                bounds = bounds.union(entry.bounds);
                if is_leaf {
                    self.slot_to_leaf[entry.child_or_slot as usize] = node_idx;
                } else {
                    self.nodes[entry.child_or_slot as usize].parent = node_idx;
                }
            }
            let node = &mut self.nodes[node_idx as usize];
            node.bounds = bounds;
            node.entries.extend(entries);
            return node_idx;
        }

        let leaf_count = entries.len().div_ceil(RTREE_MAX_ENTRIES);
        let slice_count = (leaf_count as f64).sqrt().ceil().max(1.0) as usize;
        let slice_capacity = slice_count * RTREE_MAX_ENTRIES;

        // Sort by center X, then sort each vertical strip by center Y.
        entries.sort_unstable_by(|a, b| {
            a.bounds
                .center()
                .x
                .total_cmp(&b.bounds.center().x)
        });

        let mut parent_entries = Vec::with_capacity(leaf_count);
        let mut cursor = 0;
        while cursor < entries.len() {
            let end = (cursor + slice_capacity).min(entries.len());
            entries[cursor..end].sort_unstable_by(|a, b| {
                a.bounds
                    .center()
                    .y
                    .total_cmp(&b.bounds.center().y)
            });
            let mut chunk_start = cursor;
            while chunk_start < end {
                let chunk_end = (chunk_start + RTREE_MAX_ENTRIES).min(end);
                let node_idx = self.alloc_node(is_leaf, NO_NODE);
                let mut bounds = entries[chunk_start].bounds;
                for entry in &entries[chunk_start..chunk_end] {
                    bounds = bounds.union(entry.bounds);
                    if is_leaf {
                        self.slot_to_leaf[entry.child_or_slot as usize] = node_idx;
                    } else {
                        self.nodes[entry.child_or_slot as usize].parent = node_idx;
                    }
                }
                {
                    let node = &mut self.nodes[node_idx as usize];
                    node.bounds = bounds;
                    node.entries.extend_from_slice(&entries[chunk_start..chunk_end]);
                }
                parent_entries.push(RTreeEntry {
                    bounds,
                    child_or_slot: node_idx,
                });
                chunk_start = chunk_end;
            }
            cursor = end;
        }

        self.str_build_level(parent_entries, false)
    }

    fn rtree_insert_slot(&mut self, slot: u32, bounds: WorldRect) {
        if self.root == NO_NODE {
            let leaf = self.alloc_node(true, NO_NODE);
            self.nodes[leaf as usize].bounds = bounds;
            self.nodes[leaf as usize].entries.push(RTreeEntry {
                bounds,
                child_or_slot: slot,
            });
            self.slot_to_leaf[slot as usize] = leaf;
            self.root = leaf;
            return;
        }

        // Choose leaf with minimum area enlargement (tie-break: smallest area).
        let mut cur = self.root;
        while !self.nodes[cur as usize].is_leaf {
            let node = &self.nodes[cur as usize];
            let mut best_child = node.entries[0].child_or_slot;
            let mut best_enlarge = f64::INFINITY;
            let mut best_area = f64::INFINITY;
            for entry in &node.entries {
                let area = entry.bounds.area();
                let enlarge = entry.bounds.union(bounds).area() - area;
                if enlarge < best_enlarge || (enlarge == best_enlarge && area < best_area) {
                    best_enlarge = enlarge;
                    best_area = area;
                    best_child = entry.child_or_slot;
                }
            }
            cur = best_child;
        }

        self.nodes[cur as usize].entries.push(RTreeEntry {
            bounds,
            child_or_slot: slot,
        });
        self.slot_to_leaf[slot as usize] = cur;
        self.nodes[cur as usize].bounds = if self.nodes[cur as usize].entries.len() == 1 {
            bounds
        } else {
            self.nodes[cur as usize].bounds.union(bounds)
        };

        if self.nodes[cur as usize].entries.len() > RTREE_MAX_ENTRIES {
            self.split_and_propagate(cur);
        } else {
            self.propagate_bounds_up(cur);
        }
    }

    fn split_and_propagate(&mut self, mut node_idx: u32) {
        loop {
            let is_leaf = self.nodes[node_idx as usize].is_leaf;
            let parent = self.nodes[node_idx as usize].parent;
            let mut entries = std::mem::take(&mut self.nodes[node_idx as usize].entries);

            // Split along the axis (X or Y) minimizing total bounding-box perimeter.
            let split_x = best_axis_split(&entries, true);
            let split_y = best_axis_split(&entries, false);
            let use_x = split_x.1 <= split_y.1;
            let split_at = if use_x { split_x.0 } else { split_y.0 };
            entries.sort_unstable_by(|a, b| {
                let ca = if use_x { a.bounds.center().x } else { a.bounds.center().y };
                let cb = if use_x { b.bounds.center().x } else { b.bounds.center().y };
                ca.total_cmp(&cb)
            });
            let right_entries: SmallVec<[RTreeEntry; RTREE_MAX_ENTRIES + 1]> =
                entries.drain(split_at..).collect();

            let sibling_idx = self.alloc_node(is_leaf, parent);
            for entry in &entries {
                if is_leaf {
                    self.slot_to_leaf[entry.child_or_slot as usize] = node_idx;
                } else {
                    self.nodes[entry.child_or_slot as usize].parent = node_idx;
                }
            }
            for entry in &right_entries {
                if is_leaf {
                    self.slot_to_leaf[entry.child_or_slot as usize] = sibling_idx;
                } else {
                    self.nodes[entry.child_or_slot as usize].parent = sibling_idx;
                }
            }

            {
                let left = &mut self.nodes[node_idx as usize];
                left.entries = entries;
                left.recompute_bounds();
            }
            {
                let right = &mut self.nodes[sibling_idx as usize];
                right.entries = right_entries;
                right.recompute_bounds();
            }
            let left_bounds = self.nodes[node_idx as usize].bounds;
            let right_bounds = self.nodes[sibling_idx as usize].bounds;

            if parent == NO_NODE {
                let new_root = self.alloc_node(false, NO_NODE);
                self.nodes[node_idx as usize].parent = new_root;
                self.nodes[sibling_idx as usize].parent = new_root;
                let root_node = &mut self.nodes[new_root as usize];
                root_node.entries.push(RTreeEntry {
                    bounds: left_bounds,
                    child_or_slot: node_idx,
                });
                root_node.entries.push(RTreeEntry {
                    bounds: right_bounds,
                    child_or_slot: sibling_idx,
                });
                root_node.bounds = left_bounds.union(right_bounds);
                self.root = new_root;
                return;
            }

            {
                let parent_node = &mut self.nodes[parent as usize];
                if let Some(entry) = parent_node
                    .entries
                    .iter_mut()
                    .find(|e| e.child_or_slot == node_idx)
                {
                    entry.bounds = left_bounds;
                }
                parent_node.entries.push(RTreeEntry {
                    bounds: right_bounds,
                    child_or_slot: sibling_idx,
                });
                parent_node.recompute_bounds();
            }

            if self.nodes[parent as usize].entries.len() > RTREE_MAX_ENTRIES {
                node_idx = parent;
            } else {
                self.propagate_bounds_up(parent);
                return;
            }
        }
    }

    fn propagate_bounds_up(&mut self, mut node_idx: u32) {
        loop {
            let parent = self.nodes[node_idx as usize].parent;
            if parent == NO_NODE {
                return;
            }
            let child_bounds = self.nodes[node_idx as usize].bounds;
            let parent_node = &mut self.nodes[parent as usize];
            if let Some(entry) = parent_node
                .entries
                .iter_mut()
                .find(|e| e.child_or_slot == node_idx)
            {
                entry.bounds = child_bounds;
            }
            parent_node.recompute_bounds();
            node_idx = parent;
        }
    }

    fn rtree_remove_slot_from_leaf(&mut self, slot: u32, leaf_idx: u32) {
        let leaf = &mut self.nodes[leaf_idx as usize];
        if let Some(pos) = leaf.entries.iter().position(|e| e.child_or_slot == slot) {
            leaf.entries.swap_remove(pos);
        }
        leaf.recompute_bounds();

        // Prune empty nodes upward; avoid costly full reinsertion unless empty.
        let mut cur = leaf_idx;
        while self.nodes[cur as usize].entries.is_empty() {
            let parent = self.nodes[cur as usize].parent;
            self.free_nodes.push(cur);
            if parent == NO_NODE {
                self.root = NO_NODE;
                return;
            }
            let pnode = &mut self.nodes[parent as usize];
            if let Some(pos) = pnode.entries.iter().position(|e| e.child_or_slot == cur) {
                pnode.entries.swap_remove(pos);
            }
            pnode.recompute_bounds();
            cur = parent;
        }

        // Collapse any chain of single-child non-leaf root nodes.
        while cur == self.root
            && !self.nodes[cur as usize].is_leaf
            && self.nodes[cur as usize].entries.len() == 1
        {
            let only_child = self.nodes[cur as usize].entries[0].child_or_slot;
            self.nodes[only_child as usize].parent = NO_NODE;
            self.free_nodes.push(cur);
            self.root = only_child;
            cur = only_child;
        }
        if cur == self.root {
            return;
        }

        self.propagate_bounds_up(cur);
    }
}

fn best_axis_split(entries: &[RTreeEntry], sort_x: bool) -> (usize, f64) {
    let mut order: SmallVec<[usize; RTREE_MAX_ENTRIES + 1]> = (0..entries.len()).collect();
    order.sort_unstable_by(|&ia, &ib| {
        let ca = if sort_x {
            entries[ia].bounds.center().x
        } else {
            entries[ia].bounds.center().y
        };
        let cb = if sort_x {
            entries[ib].bounds.center().x
        } else {
            entries[ib].bounds.center().y
        };
        ca.total_cmp(&cb)
    });

    let n = entries.len();
    let min_split = RTREE_MIN_ENTRIES.min(n / 2).max(1);
    let max_split = n - min_split;
    let mut best_idx = min_split;
    let mut best_cost = f64::INFINITY;

    for split in min_split..=max_split {
        let mut left = entries[order[0]].bounds;
        for &i in &order[1..split] {
            left = left.union(entries[i].bounds);
        }
        let mut right = entries[order[split]].bounds;
        for &i in &order[split + 1..] {
            right = right.union(entries[i].bounds);
        }
        let cost = left.perimeter() + right.perimeter();
        if cost < best_cost {
            best_cost = cost;
            best_idx = split;
        }
    }
    (best_idx, best_cost)
}

// =============================================================================
// Virtualized Visual Culling Engine
// =============================================================================

/// One classified visible item in a [`VirtualizationPlan`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VisibleSpatialEntry {
    pub id: SpatialId,
    pub lod: LodLevel,
    pub bounds: WorldRect,
    pub z_index: i32,
    pub layer: LayerId,
    pub proxy_style: SpatialProxyStyle,
    pub visual_bucket: u64,
    pub in_viewport: bool,
}

/// Telemetry counters produced by each culling pass (for HUD, diagnostics, and benchmarks).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CullingStats {
    pub total_items: usize,
    pub visible_count: usize,
    pub culled_count: usize,
    pub dot_count: usize,
    pub simplified_count: usize,
    pub detailed_count: usize,
    pub full_count: usize,
    pub mounted_visual_count: usize,
    pub deferred_mount_count: usize,
    pub recycled_pool_count: usize,
}

/// Output of one virtualized culling pass for a viewport frame.
#[derive(Clone, Debug, Default)]
pub struct VirtualizationPlan {
    /// Exact world bounds intersecting the viewport.
    pub visible_world: WorldRect,
    /// Expanded world bounds including the preload margin.
    pub preload_world: WorldRect,
    /// Expanded world bounds including preload + hysteresis retention margin.
    pub retain_world: WorldRect,
    /// Painter-ordered LOD 0 (`Dot`) and LOD 1 (`Simplified`) entries rendered via ProGPU batches.
    pub proxy_entries: Vec<VisibleSpatialEntry>,
    /// Painter-ordered LOD 2 (`Detailed`) entries rendered via custom vector/detail pass.
    pub detailed_entries: Vec<VisibleSpatialEntry>,
    /// Painter-ordered LOD 3 (`Full`) and pinned entries hosted as real FerroUI visuals.
    pub mounted_entries: Vec<VisibleSpatialEntry>,
    /// Telemetry summary for this frame.
    pub stats: CullingStats,
}

/// Borrowed frame inputs passed to [`CullingEngine::compute_plan`].
#[derive(Clone, Copy)]
pub struct CullingContext<'a> {
    pub index: &'a SpatialIndex,
    pub camera: &'a SpatialCamera,
    pub viewport: ScreenSize,
    pub policy: &'a LodPolicy,
    pub currently_mounted: &'a FxHashSet<SpatialId>,
    pub pinned_ids: &'a FxHashSet<SpatialId>,
}

/// Reusable scratch state for zero-churn per-frame spatial culling and LOD classification.
#[derive(Clone, Debug, Default)]
pub struct CullingEngine {
    lod_tracker: LodTracker,
    scratch_ids: Vec<SpatialId>,
    scratch_sort: Vec<((u32, i32, u64), VisibleSpatialEntry)>,
}

impl CullingEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn lod_tracker(&self) -> &LodTracker {
        &self.lod_tracker
    }

    pub fn clear_history(&mut self) {
        self.lod_tracker.clear();
    }

    /// Executes a full O(log N + K) frustum query and LOD classification pass.
    ///
    /// - `currently_mounted`: set of item IDs that currently own a mounted native FerroUI visual;
    ///   they use the wider `retain_world` band so edge panning never causes mount/unmount thrash.
    /// - `pinned_ids`: items that must stay at `LodLevel::Full` regardless of zoom/frustum
    ///   (e.g. focused text editors or active drags).
    #[optimize(speed)]
    pub fn compute_plan(&mut self, ctx: CullingContext<'_>, out: &mut VirtualizationPlan) {
        let CullingContext {
            index,
            camera,
            viewport,
            policy,
            currently_mounted,
            pinned_ids,
        } = ctx;
        out.proxy_entries.clear();
        out.detailed_entries.clear();
        out.mounted_entries.clear();

        let visible_world = camera.visible_world_bounds(viewport);
        let preload_world = camera.visible_world_bounds_padded(viewport, policy.preload_margin_px);
        let retain_world = camera.visible_world_bounds_padded(
            viewport,
            policy.preload_margin_px + policy.retain_hysteresis_px,
        );
        out.visible_world = visible_world;
        out.preload_world = preload_world;
        out.retain_world = retain_world;

        self.scratch_ids.clear();
        self.scratch_sort.clear();

        if !viewport.is_empty() {
            index.query_rect(retain_world, &mut self.scratch_ids);
        }

        // Ensure pinned items stay present even if panned offscreen.
        for &id in pinned_ids {
            if !self.scratch_ids.contains(&id) {
                self.scratch_ids.push(id);
            }
        }

        let mut seen = FxHashSet::default();
        let mut dot_count = 0usize;
        let mut simplified_count = 0usize;
        let mut detailed_count = 0usize;
        let mut full_count = 0usize;

        for &id in &self.scratch_ids {
            if !seen.insert(id) {
                continue;
            }
            let Some(item) = index.get(id) else {
                self.lod_tracker.mark_culled(id);
                continue;
            };
            if !item.is_visible() || !index.is_layer_visible(item.layer) {
                self.lod_tracker.mark_culled(id);
                continue;
            }

            let is_pinned = pinned_ids.contains(&id)
                || item.flags.contains(SpatialItemFlags::PIN_VISUAL)
                || matches!(item.lod_override, LodOverride::AlwaysMounted);
            let in_viewport = item.bounds.intersects(visible_world);
            let in_preload = in_viewport || item.bounds.intersects(preload_world);
            let was_mounted = currently_mounted.contains(&id);

            // Items in the outer hysteresis ring stay alive only if already mounted or pinned.
            if !in_preload && !was_mounted && !is_pinned {
                self.lod_tracker.mark_culled(id);
                continue;
            }

            let effective_override = if is_pinned {
                LodOverride::AlwaysMounted
            } else {
                item.lod_override
            };

            let lod = self.lod_tracker.update(
                id,
                item.bounds,
                camera.zoom,
                effective_override,
                policy,
            );

            // Proxy/Detailed items outside the actual viewport don't need GPU batch emission.
            if !in_viewport && !lod.requires_mounted_visual() && !is_pinned {
                continue;
            }

            let entry = VisibleSpatialEntry {
                id,
                lod,
                bounds: item.bounds,
                z_index: item.z_index,
                layer: item.layer,
                proxy_style: item.proxy_style,
                visual_bucket: item.visual_bucket,
                in_viewport,
            };
            self.scratch_sort.push((item.painter_sort_key(), entry));
        }

        // Drop LOD hysteresis history for items no longer in the retain band.
        self.lod_tracker.retain_ids(|id| seen.contains(&id));

        // Deterministic painter's order.
        self.scratch_sort.sort_unstable_by_key(|(key, _)| *key);

        let mut new_mounts_this_frame = 0usize;
        let mut deferred_mount_count = 0usize;
        let budget = policy.max_mounts_per_frame;

        for &(_, mut entry) in &self.scratch_sort {
            match entry.lod {
                LodLevel::Culled => {}
                LodLevel::Dot => {
                    dot_count += 1;
                    out.proxy_entries.push(entry);
                }
                LodLevel::Simplified => {
                    simplified_count += 1;
                    out.proxy_entries.push(entry);
                }
                LodLevel::Detailed => {
                    detailed_count += 1;
                    out.detailed_entries.push(entry);
                }
                LodLevel::Full => {
                    let already_mounted = currently_mounted.contains(&entry.id);
                    let is_pinned = pinned_ids.contains(&entry.id)
                        || index.get(entry.id).is_some_and(|it| {
                            it.flags.contains(SpatialItemFlags::PIN_VISUAL)
                                || matches!(it.lod_override, LodOverride::AlwaysMounted)
                        });
                    if !already_mounted && !is_pinned && budget > 0 && new_mounts_this_frame >= budget
                    {
                        // Paced fallback: render as a simplified GPU proxy for this frame so
                        // frame time stays flat while native visuals stream in!
                        entry.lod = LodLevel::Simplified;
                        simplified_count += 1;
                        deferred_mount_count += 1;
                        if entry.in_viewport {
                            out.proxy_entries.push(entry);
                        }
                    } else {
                        if !already_mounted && !is_pinned {
                            new_mounts_this_frame += 1;
                        }
                        full_count += 1;
                        out.mounted_entries.push(entry);
                    }
                }
            }
        }

        let visible_count = dot_count + simplified_count + detailed_count + full_count;
        out.stats = CullingStats {
            total_items: index.len(),
            visible_count,
            culled_count: index.len().saturating_sub(visible_count),
            dot_count,
            simplified_count,
            detailed_count,
            full_count,
            mounted_visual_count: out.mounted_entries.len(),
            deferred_mount_count,
            recycled_pool_count: 0,
        };
    }
}
