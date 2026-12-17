//! Spatial R-tree draw-order assignment ([`BoundsOrderIndex`]) and coalesced primitive
//! accumulation ([`PrimitiveBatchAccumulator`]) for `ServerCompositor` (Modernization Track 4).
//!
//! Modeled on GPUI's `BoundsTree`: non-overlapping primitives from adjacent controls/tiles
//! receive compatible `DrawOrder`s and coalesce into contiguous [`UiPrimitiveBatch`] slices,
//! while overlapping primitives strictly increment past the maximum intersecting order to
//! preserve 100% pixel-identical painter's order.

use crate::media::{IBrush, IPen};
use crate::platform::{IDrawingContextImpl, IGlyphRunImpl, LtrbRect, SharedBitmapImpl};
use crate::rendering::composition::drawing::{
    CompositionPaintedBrush, DrawBitmapPayload, DrawGlyphRunPayload, DrawRectanglePayload, RenderDataOpcode,
    RenderDataReader, RenderDataStream,
};
use crate::rendering::primitive_batch::{
    color_to_rgba_f32, glyph_run_font_key, matrix_to_affine_f32, PaddedBool32, UiGlyphRunHeader, UiGlyphRunItem,
    UiPrimitiveBatch, UiQuad, UiShadow, UiSpriteHeader, UiSpriteItem, UI_PRIMITIVE_HAS_CLIP, UI_QUAD_HAS_BORDER,
    UI_QUAD_HAS_CLIP, UI_QUAD_HAS_FILL, UI_QUAD_IS_ROUNDED,
};
use crate::{Matrix, Rect, RoundedRect};
use std::rc::Rc;
use std::sync::Arc;

const MAX_LEAF_ENTRIES: usize = 16;
const MAX_CHILDREN: usize = 4;

#[derive(Clone, Copy, Debug)]
struct LeafEntry {
    bounds: LtrbRect,
    order: u32,
}

impl LeafEntry {
    const EMPTY: Self = Self { bounds: LtrbRect::new(0.0, 0.0, 0.0, 0.0), order: 0 };
}

#[derive(Clone, Copy, Debug)]
enum NodeKind {
    Leaf { entries: [LeafEntry; MAX_LEAF_ENTRIES + 1], len: u8 },
    Internal { children: [u32; MAX_CHILDREN + 1], len: u8 },
}

#[derive(Clone, Copy, Debug)]
struct BoundsNode {
    bounds: LtrbRect,
    max_order: u32,
    kind: NodeKind,
}

/// R-tree spatial index tracking maximum assigned draw order per bounding region.
///
/// Reused across frames via [`clear`](Self::clear) to retain vector capacity with zero steady-state
/// heap allocations.
#[derive(Default)]
pub struct BoundsOrderIndex {
    nodes: Vec<BoundsNode>,
    root: Option<usize>,
    /// Reusable traversal stack for branch-and-bound queries and inserts.
    stack: Vec<usize>,
    /// Reusable ancestor path during insertion.
    insert_path: Vec<usize>,
    /// Highest draw order assigned in the current batch.
    max_order: u32,
}

impl BoundsOrderIndex {
    pub fn new() -> Self {
        Self::default()
    }

    #[inline]
    pub fn clear(&mut self) {
        self.nodes.clear();
        self.root = None;
        self.stack.clear();
        self.insert_path.clear();
        self.max_order = 0;
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.root.is_none()
    }

    #[inline]
    pub fn max_order(&self) -> u32 {
        self.max_order
    }

    /// Queries the maximum draw order among all previously inserted bounds intersecting `bounds`,
    /// assigns `order = max_intersecting + 1`, inserts `(bounds, order)`, and returns `order`.
    pub fn insert(&mut self, bounds: LtrbRect) -> u32 {
        let Some(root_idx) = self.root else {
            let mut entries = [LeafEntry::EMPTY; MAX_LEAF_ENTRIES + 1];
            entries[0] = LeafEntry { bounds, order: 1 };
            self.nodes.push(BoundsNode { bounds, max_order: 1, kind: NodeKind::Leaf { entries, len: 1 } });
            self.root = Some(0);
            self.max_order = 1;
            return 1;
        };

        let max_intersecting = self.query_max_order(root_idx, bounds);
        let order = max_intersecting.saturating_add(1);
        self.insert_entry(root_idx, LeafEntry { bounds, order });
        if order > self.max_order {
            self.max_order = order;
        }
        order
    }

    /// Branch-and-bound query returning the highest `order` of any entry intersecting `query`.
    fn query_max_order(&mut self, root_idx: usize, query: LtrbRect) -> u32 {
        let mut best = 0u32;
        self.stack.clear();
        self.stack.push(root_idx);
        while let Some(idx) = self.stack.pop() {
            let node = &self.nodes[idx];
            if node.max_order <= best || !rects_overlap(node.bounds, query) {
                continue;
            }
            match &node.kind {
                NodeKind::Leaf { entries, len } => {
                    for entry in &entries[..*len as usize] {
                        if entry.order > best && rects_overlap(entry.bounds, query) {
                            best = entry.order;
                        }
                    }
                }
                NodeKind::Internal { children, len } => {
                    for &child_u32 in &children[..*len as usize] {
                        let child = child_u32 as usize;
                        let c = &self.nodes[child];
                        if c.max_order > best && rects_overlap(c.bounds, query) {
                            self.stack.push(child);
                        }
                    }
                }
            }
        }
        best
    }

    fn insert_entry(&mut self, root_idx: usize, entry: LeafEntry) {
        self.insert_path.clear();
        let mut current = root_idx;
        loop {
            self.insert_path.push(current);
            match &self.nodes[current].kind {
                NodeKind::Leaf { .. } => break,
                NodeKind::Internal { children, len } => {
                    let count = *len as usize;
                    let mut best_child = children[0] as usize;
                    let mut best_enlargement = f64::INFINITY;
                    let mut best_area = f64::INFINITY;
                    for &child_u32 in &children[..count] {
                        let child = child_u32 as usize;
                        let cb = self.nodes[child].bounds;
                        let united = cb.union(entry.bounds);
                        let area = rect_area(cb);
                        let enlargement = rect_area(united) - area;
                        if enlargement < best_enlargement
                            || (enlargement == best_enlargement && area < best_area)
                        {
                            best_enlargement = enlargement;
                            best_area = area;
                            best_child = child;
                        }
                    }
                    current = best_child;
                }
            }
        }

        // Insert into leaf and split upward if needed.
        let need_leaf_split = {
            let node = &mut self.nodes[current];
            if let NodeKind::Leaf { ref mut entries, ref mut len } = node.kind {
                let n = *len as usize;
                entries[n] = entry;
                *len = (n + 1) as u8;
                node.bounds = node.bounds.union(entry.bounds);
                node.max_order = node.max_order.max(entry.order);
                (n + 1) > MAX_LEAF_ENTRIES
            } else {
                false
            }
        };
        let mut split_child: Option<usize> = need_leaf_split.then(|| self.split_leaf(current));

        // Propagate bounds, max_order, and any splits up the ancestor chain.
        self.insert_path.pop();
        while let Some(parent_idx) = self.insert_path.pop() {
            if let Some(new_child) = split_child.take() {
                let new_bounds = self.nodes[new_child].bounds;
                let new_order = self.nodes[new_child].max_order;
                let need_split = {
                    let parent = &mut self.nodes[parent_idx];
                    if let NodeKind::Internal { ref mut children, ref mut len } = parent.kind {
                        let n = *len as usize;
                        children[n] = new_child as u32;
                        *len = (n + 1) as u8;
                        parent.bounds = parent.bounds.union(new_bounds);
                        parent.max_order = parent.max_order.max(new_order);
                        (n + 1) > MAX_CHILDREN
                    } else {
                        false
                    }
                };
                if need_split {
                    split_child = Some(self.split_internal(parent_idx));
                }
            } else {
                let p = &mut self.nodes[parent_idx];
                p.bounds = p.bounds.union(entry.bounds);
                p.max_order = p.max_order.max(entry.order);
            }
        }

        if let Some(new_sibling) = split_child {
            let old_root = root_idx;
            let bounds = self.nodes[old_root].bounds.union(self.nodes[new_sibling].bounds);
            let max_order = self.nodes[old_root].max_order.max(self.nodes[new_sibling].max_order);
            let new_root = self.nodes.len();
            let mut children = [0u32; MAX_CHILDREN + 1];
            children[0] = old_root as u32;
            children[1] = new_sibling as u32;
            self.nodes.push(BoundsNode {
                bounds,
                max_order,
                kind: NodeKind::Internal { children, len: 2 },
            });
            self.root = Some(new_root);
        }
    }

    fn split_leaf(&mut self, leaf_idx: usize) -> usize {
        let (mut all, count) = match self.nodes[leaf_idx].kind {
            NodeKind::Leaf { entries, len } => (entries, len as usize),
            _ => unreachable!(),
        };
        let parent_bounds = self.nodes[leaf_idx].bounds;
        let split_x = (parent_bounds.right - parent_bounds.left) >= (parent_bounds.bottom - parent_bounds.top);
        all[..count].sort_unstable_by(|a, b| {
            let ka = if split_x { a.bounds.left + a.bounds.right } else { a.bounds.top + a.bounds.bottom };
            let kb = if split_x { b.bounds.left + b.bounds.right } else { b.bounds.top + b.bounds.bottom };
            ka.total_cmp(&kb)
        });
        let mid = count / 2;
        let right_count = count - mid;
        let mut right_entries = [LeafEntry::EMPTY; MAX_LEAF_ENTRIES + 1];
        right_entries[..right_count].copy_from_slice(&all[mid..count]);

        let (left_bounds, left_max) = summarize_leaf(&all[..mid]);
        let (right_bounds, right_max) = summarize_leaf(&right_entries[..right_count]);

        self.nodes[leaf_idx] = BoundsNode {
            bounds: left_bounds,
            max_order: left_max,
            kind: NodeKind::Leaf { entries: all, len: mid as u8 },
        };
        let new_idx = self.nodes.len();
        self.nodes.push(BoundsNode {
            bounds: right_bounds,
            max_order: right_max,
            kind: NodeKind::Leaf { entries: right_entries, len: right_count as u8 },
        });
        new_idx
    }

    fn split_internal(&mut self, node_idx: usize) -> usize {
        let (mut all, count) = match self.nodes[node_idx].kind {
            NodeKind::Internal { children, len } => (children, len as usize),
            _ => unreachable!(),
        };
        let parent_bounds = self.nodes[node_idx].bounds;
        let split_x = (parent_bounds.right - parent_bounds.left) >= (parent_bounds.bottom - parent_bounds.top);
        all[..count].sort_unstable_by(|&a, &b| {
            let ba = self.nodes[a as usize].bounds;
            let bb = self.nodes[b as usize].bounds;
            let ka = if split_x { ba.left + ba.right } else { ba.top + ba.bottom };
            let kb = if split_x { bb.left + bb.right } else { bb.top + bb.bottom };
            ka.total_cmp(&kb)
        });
        let mid = count / 2;
        let right_count = count - mid;
        let mut right_children = [0u32; MAX_CHILDREN + 1];
        right_children[..right_count].copy_from_slice(&all[mid..count]);

        let (left_bounds, left_max) = self.summarize_internal(&all[..mid]);
        let (right_bounds, right_max) = self.summarize_internal(&right_children[..right_count]);

        self.nodes[node_idx] = BoundsNode {
            bounds: left_bounds,
            max_order: left_max,
            kind: NodeKind::Internal { children: all, len: mid as u8 },
        };
        let new_idx = self.nodes.len();
        self.nodes.push(BoundsNode {
            bounds: right_bounds,
            max_order: right_max,
            kind: NodeKind::Internal { children: right_children, len: right_count as u8 },
        });
        new_idx
    }

    fn summarize_internal(&self, children: &[u32]) -> (LtrbRect, u32) {
        let first = &self.nodes[children[0] as usize];
        let mut bounds = first.bounds;
        let mut max_order = first.max_order;
        for &child in &children[1..] {
            let node = &self.nodes[child as usize];
            bounds = bounds.union(node.bounds);
            max_order = max_order.max(node.max_order);
        }
        (bounds, max_order)
    }
}

#[inline]
fn rects_overlap(a: LtrbRect, b: LtrbRect) -> bool {
    a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top
}

#[inline]
fn rect_area(r: LtrbRect) -> f64 {
    (r.right - r.left).max(0.0) * (r.bottom - r.top).max(0.0)
}

fn summarize_leaf(entries: &[LeafEntry]) -> (LtrbRect, u32) {
    let mut bounds = entries[0].bounds;
    let mut max_order = entries[0].order;
    for entry in &entries[1..] {
        bounds = bounds.union(entry.bounds);
        max_order = max_order.max(entry.order);
    }
    (bounds, max_order)
}

const KIND_SHADOW: u8 = 0;
const KIND_QUAD: u8 = 1;
const KIND_SPRITE: u8 = 2;
const KIND_GLYPH_RUN: u8 = 3;

struct StoredGlyphRun {
    header: UiGlyphRunHeader,
    foreground: Option<Rc<dyn IBrush>>,
    glyph_run: Arc<dyn IGlyphRunImpl>,
    transform: Matrix,
    local_clip: Option<Rect>,
    font_key: u64,
}

struct StoredSprite {
    header: UiSpriteHeader,
    bitmap: Arc<SharedBitmapImpl>,
    source_rect: Rect,
    dest_rect: Rect,
    opacity: f64,
    transform: Matrix,
    local_clip: Option<Rect>,
    texture_key: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct SortKey {
    draw_order: u32,
    kind: u8,
    group_key: u64,
    bucket_index: u32,
}

/// Accumulates simple affine UI primitives from adjacent visuals, assigns spatial draw orders via
/// [`BoundsOrderIndex`], and flushes coalesced [`UiPrimitiveBatch`] slices to [`IDrawingContextImpl`].
#[derive(Default)]
pub struct PrimitiveBatchAccumulator {
    bounds_index: BoundsOrderIndex,
    quads: Vec<UiQuad>,
    shadows: Vec<UiShadow>,
    glyph_runs: Vec<StoredGlyphRun>,
    sprites: Vec<StoredSprite>,
    // Scratch buffers retained across flushes to avoid per-frame allocations.
    sort_keys: Vec<SortKey>,
    sorted_quads: Vec<UiQuad>,
    sorted_shadows: Vec<UiShadow>,
    sorted_glyph_indices: Vec<usize>,
    sorted_sprite_indices: Vec<usize>,
    last_flushed_batches: usize,
    last_flushed_primitives: usize,
}

impl PrimitiveBatchAccumulator {
    pub fn new() -> Self {
        Self::default()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.quads.is_empty() && self.shadows.is_empty() && self.glyph_runs.is_empty() && self.sprites.is_empty()
    }

    #[inline]
    pub fn total_primitives(&self) -> usize {
        self.quads.len() + self.shadows.len() + self.glyph_runs.len() + self.sprites.len()
    }

    #[inline]
    pub fn last_flushed_batches(&self) -> usize {
        self.last_flushed_batches
    }

    #[inline]
    pub fn last_flushed_primitives(&self) -> usize {
        self.last_flushed_primitives
    }

    pub fn clear(&mut self) {
        self.bounds_index.clear();
        self.quads.clear();
        self.shadows.clear();
        self.glyph_runs.clear();
        self.sprites.clear();
        self.sort_keys.clear();
        self.sorted_quads.clear();
        self.sorted_shadows.clear();
        self.sorted_glyph_indices.clear();
        self.sorted_sprite_indices.clear();
    }

    /// Shrinks scratch storage after bursty frames.
    pub fn shrink_if_oversized(&mut self) {
        const MAX_CAP: usize = 2048;
        if self.quads.capacity() > MAX_CAP {
            self.quads.shrink_to(256);
        }
        if self.shadows.capacity() > MAX_CAP {
            self.shadows.shrink_to(128);
        }
        if self.glyph_runs.capacity() > MAX_CAP {
            self.glyph_runs.shrink_to(256);
        }
        if self.sprites.capacity() > MAX_CAP {
            self.sprites.shrink_to(128);
        }
        if self.sort_keys.capacity() > MAX_CAP {
            self.sort_keys.shrink_to(256);
        }
        if self.sorted_quads.capacity() > MAX_CAP {
            self.sorted_quads.shrink_to(256);
        }
        if self.sorted_shadows.capacity() > MAX_CAP {
            self.sorted_shadows.shrink_to(128);
        }
    }

    /// Attempts to flatten all operations of `stream` into coalesced UI primitives.
    ///
    /// Returns `true` if the entire stream was accepted (possibly culled if empty/outside
    /// `world_clip`). Returns `false` without mutating the accumulator if the stream contains any
    /// non-batchable operation (gradients, paths, masks, effects, inset shadows, push/pop scopes,
    /// painted brushes, perspective transforms).
    pub fn try_accumulate_stream(
        &mut self,
        stream: &RenderDataStream,
        item_transform: Matrix,
        local_clip: Option<Rect>,
        world_clip: LtrbRect,
    ) -> bool {
        if stream.max_depth() != 0 || item_transform.contains_perspective() {
            return false;
        }
        let opcodes = stream.opcodes();
        if opcodes.is_empty() {
            return true;
        }
        if !Self::can_batch_stream(stream) {
            return false;
        }

        let effective_world_clip = match local_clip {
            Some(clip_rect) => world_clip.intersect_or_empty(LtrbRect::from_rect(clip_rect).transform_to_aabb(item_transform)),
            None => world_clip,
        };
        if effective_world_clip.is_zero_size() {
            return true;
        }

        let clip_bounds = match local_clip {
            Some(r) => [r.x as f32, r.y as f32, r.width as f32, r.height as f32],
            None => [0.0; 4],
        };
        let affine = matrix_to_affine_f32(item_transform);
        let resources = stream.resources_table();
        let mut reader = RenderDataReader::new(opcodes);

        while !reader.is_at_end() {
            match reader.peek::<RenderDataOpcode>() {
                RenderDataOpcode::DrawRectangle => {
                    let p = reader.read_payload::<DrawRectanglePayload>();
                    let shadows = RenderDataStream::read_box_shadows_from(&mut reader, p.box_shadow_count);
                    let rrect = p.rect;
                    let rect = rrect.rect;
                    let radii = [
                        rrect.radii_top_left.x as f32,
                        rrect.radii_top_right.x as f32,
                        rrect.radii_bottom_right.x as f32,
                        rrect.radii_bottom_left.x as f32,
                    ];

                    // Outset box shadows paint behind the rectangle fill/border.
                    for shadow in shadows.iter() {
                        let shadow_local = shadow.transform_bounds(rect);
                        let shadow_world = LtrbRect::from_rect(shadow_local).transform_to_aabb(item_transform);
                        let clipped = shadow_world.intersect_or_empty(effective_world_clip);
                        if clipped.is_zero_size() {
                            continue;
                        }
                        let draw_order = self.bounds_index.insert(clipped);
                        let flags = if local_clip.is_some() { UI_PRIMITIVE_HAS_CLIP } else { 0 };
                        self.shadows.push(UiShadow {
                            bounds: [rect.x as f32, rect.y as f32, rect.width as f32, rect.height as f32],
                            corner_radii: radii,
                            color_rgba: color_to_rgba_f32(shadow.color, 1.0),
                            clip_bounds,
                            transform: affine,
                            offset: [shadow.offset_x as f32, shadow.offset_y as f32],
                            blur_radius: shadow.blur as f32,
                            spread: shadow.spread as f32,
                            draw_order,
                            is_inset: PaddedBool32::from_bool(shadow.is_inset),
                            flags,
                            _pad: 0,
                        });
                    }

                    let brush = resources.brush(p.server_brush);
                    let pen = resources.pen(p.server_pen);
                    if brush.is_some() || pen.is_some() {
                        let pad = pen.map_or(0.0, |pen| pen.thickness() * 0.5);
                        let local_aabb = LtrbRect::new(
                            rect.x - pad,
                            rect.y - pad,
                            rect.x + rect.width + pad,
                            rect.y + rect.height + pad,
                        );
                        let world_aabb = local_aabb.transform_to_aabb(item_transform);
                        let clipped = world_aabb.intersect_or_empty(effective_world_clip);
                        if !clipped.is_zero_size() {
                            let draw_order = self.bounds_index.insert(clipped);
                            let mut flags = 0u32;
                            if local_clip.is_some() {
                                flags |= UI_QUAD_HAS_CLIP;
                            }
                            if rrect.is_rounded() {
                                flags |= UI_QUAD_IS_ROUNDED;
                            }
                            let fill_rgba = if let Some(b) = brush {
                                flags |= UI_QUAD_HAS_FILL;
                                solid_brush_rgba(b).expect("pre-validated solid fill brush")
                            } else {
                                [0.0; 4]
                            };
                            let (border_rgba, border_width) = if let Some(pen) = pen {
                                let (rgba, width) = solid_pen_rgba_width(pen).expect("pre-validated solid pen");
                                flags |= UI_QUAD_HAS_BORDER;
                                (rgba, width)
                            } else {
                                ([0.0; 4], 0.0)
                            };
                            self.quads.push(UiQuad {
                                bounds: [rect.x as f32, rect.y as f32, rect.width as f32, rect.height as f32],
                                corner_radii: radii,
                                fill_rgba,
                                border_rgba,
                                clip_bounds,
                                transform: affine,
                                border_width,
                                opacity: 1.0,
                                draw_order,
                                flags,
                            });
                        }
                    }
                }
                RenderDataOpcode::DrawGlyphRun => {
                    let p = reader.read_payload::<DrawGlyphRunPayload>();
                    let Some(glyph_run) = resources.glyph_run(p.glyph_run) else { continue };
                    let bounds = glyph_run.bounds();
                    let world_aabb = LtrbRect::from_rect(bounds).transform_to_aabb(item_transform);
                    let clipped = world_aabb.intersect_or_empty(effective_world_clip);
                    if clipped.is_zero_size() {
                        continue;
                    }
                    let draw_order = self.bounds_index.insert(clipped);
                    let foreground = resources.brush_rc(p.server_brush);
                    let color_rgba = foreground
                        .as_deref()
                        .and_then(solid_brush_rgba)
                        .unwrap_or([0.0, 0.0, 0.0, 1.0]);
                    let font_key = glyph_run_font_key(&**glyph_run);
                    let flags = if local_clip.is_some() { UI_PRIMITIVE_HAS_CLIP } else { 0 };
                    self.glyph_runs.push(StoredGlyphRun {
                        header: UiGlyphRunHeader {
                            bounds: [bounds.x as f32, bounds.y as f32, bounds.width as f32, bounds.height as f32],
                            color_rgba,
                            clip_bounds,
                            transform: affine,
                            font_size: glyph_run.font_rendering_em_size() as f32,
                            draw_order,
                            flags,
                            _pad: 0,
                        },
                        foreground,
                        glyph_run: glyph_run.clone(),
                        transform: item_transform,
                        local_clip,
                        font_key,
                    });
                }
                RenderDataOpcode::DrawBitmap => {
                    let p = reader.read_payload::<DrawBitmapPayload>();
                    let Some(bitmap) = resources.bitmap(p.bitmap) else { continue };
                    let world_aabb = LtrbRect::from_rect(p.dest_rect).transform_to_aabb(item_transform);
                    let clipped = world_aabb.intersect_or_empty(effective_world_clip);
                    if clipped.is_zero_size() {
                        continue;
                    }
                    let draw_order = self.bounds_index.insert(clipped);
                    let texture_key = Arc::as_ptr(&bitmap) as *const () as usize as u64;
                    let flags = if local_clip.is_some() { UI_PRIMITIVE_HAS_CLIP } else { 0 };
                    self.sprites.push(StoredSprite {
                        header: UiSpriteHeader {
                            source_rect: [
                                p.source_rect.x as f32,
                                p.source_rect.y as f32,
                                p.source_rect.width as f32,
                                p.source_rect.height as f32,
                            ],
                            dest_rect: [
                                p.dest_rect.x as f32,
                                p.dest_rect.y as f32,
                                p.dest_rect.width as f32,
                                p.dest_rect.height as f32,
                            ],
                            clip_bounds,
                            transform: affine,
                            opacity: p.opacity as f32,
                            draw_order,
                            flags,
                            _pad: 0,
                        },
                        bitmap,
                        source_rect: p.source_rect,
                        dest_rect: p.dest_rect,
                        opacity: p.opacity,
                        transform: item_transform,
                        local_clip,
                        texture_key,
                    });
                }
                _ => unreachable!("stream pre-validated by can_batch_stream"),
            }
        }

        true
    }

    /// Pre-validates that every opcode and resource in `stream` can be represented losslessly as
    /// coalesced UI primitives without falling back mid-stream.
    fn can_batch_stream(stream: &RenderDataStream) -> bool {
        let resources = stream.resources_table();
        let mut reader = RenderDataReader::new(stream.opcodes());
        while !reader.is_at_end() {
            match reader.peek::<RenderDataOpcode>() {
                RenderDataOpcode::DrawRectangle => {
                    let p = reader.read_payload::<DrawRectanglePayload>();
                    let shadows = RenderDataStream::read_box_shadows_from(&mut reader, p.box_shadow_count);
                    if !has_circular_corners(p.rect) {
                        return false;
                    }
                    if shadows.iter().any(|s| s.is_inset) {
                        return false;
                    }
                    if let Some(brush) = resources.brush(p.server_brush) {
                        if is_painted_brush(brush) || solid_brush_rgba(brush).is_none() {
                            return false;
                        }
                    }
                    if let Some(pen) = resources.pen(p.server_pen) {
                        if solid_pen_rgba_width(pen).is_none() {
                            return false;
                        }
                    }
                }
                RenderDataOpcode::DrawGlyphRun => {
                    let p = reader.read_payload::<DrawGlyphRunPayload>();
                    if let Some(brush) = resources.brush(p.server_brush) {
                        if is_painted_brush(brush) {
                            return false;
                        }
                    }
                }
                RenderDataOpcode::DrawBitmap => {
                    let _ = reader.read_payload::<DrawBitmapPayload>();
                }
                _ => return false,
            }
        }
        true
    }

    /// Sorts accumulated primitives by `(draw_order, kind, group_key)`, coalesces contiguous runs
    /// into [`UiPrimitiveBatch`] slices, and submits them to `canvas`.
    pub fn flush_to(&mut self, canvas: &mut dyn IDrawingContextImpl) {
        if self.is_empty() {
            return;
        }
        let total = self.total_primitives();
        self.sort_keys.clear();
        self.sort_keys.reserve(total);

        for (i, s) in self.shadows.iter().enumerate() {
            self.sort_keys.push(SortKey {
                draw_order: s.draw_order,
                kind: KIND_SHADOW,
                group_key: 0,
                bucket_index: i as u32,
            });
        }
        for (i, q) in self.quads.iter().enumerate() {
            self.sort_keys.push(SortKey {
                draw_order: q.draw_order,
                kind: KIND_QUAD,
                group_key: 0,
                bucket_index: i as u32,
            });
        }
        for (i, sp) in self.sprites.iter().enumerate() {
            self.sort_keys.push(SortKey {
                draw_order: sp.header.draw_order,
                kind: KIND_SPRITE,
                group_key: sp.texture_key,
                bucket_index: i as u32,
            });
        }
        for (i, g) in self.glyph_runs.iter().enumerate() {
            self.sort_keys.push(SortKey {
                draw_order: g.header.draw_order,
                kind: KIND_GLYPH_RUN,
                group_key: g.font_key,
                bucket_index: i as u32,
            });
        }

        // Fast already-sorted check (modeled on GPUI `Scene::finish()`).
        let already_sorted = self.sort_keys.windows(2).all(|w| w[0] <= w[1]);
        if !already_sorted {
            self.sort_keys.sort_unstable();
        }

        // Permute into contiguous per-kind sorted storage and record batch spans.
        self.sorted_shadows.clear();
        self.sorted_quads.clear();
        self.sorted_glyph_indices.clear();
        self.sorted_sprite_indices.clear();

        enum BatchSpan {
            Shadows(std::ops::Range<usize>),
            Quads(std::ops::Range<usize>),
            GlyphRuns(u64, std::ops::Range<usize>),
            Sprites(u64, std::ops::Range<usize>),
        }

        let mut spans: Vec<BatchSpan> = Vec::with_capacity(16);
        let mut cursor = 0usize;
        while cursor < self.sort_keys.len() {
            let first = self.sort_keys[cursor];
            let kind = first.kind;
            let group_key = first.group_key;
            let mut end = cursor + 1;
            // Consecutive entries of the same `(kind, group_key)` in sorted `draw_order`
            // without any intervening different kind coalesce into one GPU batch while
            // preserving their exact painter's order.
            while end < self.sort_keys.len()
                && self.sort_keys[end].kind == kind
                && (kind == KIND_QUAD || kind == KIND_SHADOW || self.sort_keys[end].group_key == group_key)
            {
                end += 1;
            }

            match kind {
                KIND_SHADOW => {
                    let start = self.sorted_shadows.len();
                    for k in &self.sort_keys[cursor..end] {
                        self.sorted_shadows.push(self.shadows[k.bucket_index as usize]);
                    }
                    spans.push(BatchSpan::Shadows(start..self.sorted_shadows.len()));
                }
                KIND_QUAD => {
                    let start = self.sorted_quads.len();
                    for k in &self.sort_keys[cursor..end] {
                        self.sorted_quads.push(self.quads[k.bucket_index as usize]);
                    }
                    spans.push(BatchSpan::Quads(start..self.sorted_quads.len()));
                }
                KIND_GLYPH_RUN => {
                    let start = self.sorted_glyph_indices.len();
                    for k in &self.sort_keys[cursor..end] {
                        self.sorted_glyph_indices.push(k.bucket_index as usize);
                    }
                    spans.push(BatchSpan::GlyphRuns(group_key, start..self.sorted_glyph_indices.len()));
                }
                KIND_SPRITE => {
                    let start = self.sorted_sprite_indices.len();
                    for k in &self.sort_keys[cursor..end] {
                        self.sorted_sprite_indices.push(k.bucket_index as usize);
                    }
                    spans.push(BatchSpan::Sprites(group_key, start..self.sorted_sprite_indices.len()));
                }
                _ => unreachable!(),
            }
            cursor = end;
        }

        // Materialize borrowed glyph & sprite slices for `draw_primitive_batches`.
        let glyph_items: Vec<UiGlyphRunItem<'_>> = self
            .sorted_glyph_indices
            .iter()
            .map(|&idx| {
                let g = &self.glyph_runs[idx];
                UiGlyphRunItem {
                    header: g.header,
                    foreground: g.foreground.as_deref(),
                    glyph_run: &*g.glyph_run,
                    transform: g.transform,
                    local_clip: g.local_clip,
                    font_key: g.font_key,
                }
            })
            .collect();

        let sprite_items: Vec<UiSpriteItem<'_>> = self
            .sorted_sprite_indices
            .iter()
            .map(|&idx| {
                let sp = &self.sprites[idx];
                UiSpriteItem {
                    header: sp.header,
                    bitmap: &*sp.bitmap,
                    source_rect: sp.source_rect,
                    dest_rect: sp.dest_rect,
                    opacity: sp.opacity,
                    transform: sp.transform,
                    local_clip: sp.local_clip,
                    texture_key: sp.texture_key,
                }
            })
            .collect();

        let mut batches: Vec<UiPrimitiveBatch<'_>> = Vec::with_capacity(spans.len());
        for span in spans {
            match span {
                BatchSpan::Shadows(range) => batches.push(UiPrimitiveBatch::Shadows(&self.sorted_shadows[range])),
                BatchSpan::Quads(range) => batches.push(UiPrimitiveBatch::Quads(&self.sorted_quads[range])),
                BatchSpan::GlyphRuns(font_key, range) => {
                    batches.push(UiPrimitiveBatch::GlyphRuns { font_key, items: &glyph_items[range] });
                }
                BatchSpan::Sprites(texture_key, range) => {
                    batches.push(UiPrimitiveBatch::Sprites { texture_key, items: &sprite_items[range] });
                }
            }
        }

        self.last_flushed_batches = batches.len();
        self.last_flushed_primitives = total;
        canvas.draw_primitive_batches(&batches);

        drop(batches);
        drop(glyph_items);
        drop(sprite_items);
        self.clear();
    }
}

#[inline]
fn is_painted_brush(brush: &dyn IBrush) -> bool {
    brush.as_any().is::<CompositionPaintedBrush>()
}

#[inline]
fn has_circular_corners(rrect: RoundedRect) -> bool {
    (rrect.radii_top_left.x - rrect.radii_top_left.y).abs() <= 1e-6
        && (rrect.radii_top_right.x - rrect.radii_top_right.y).abs() <= 1e-6
        && (rrect.radii_bottom_right.x - rrect.radii_bottom_right.y).abs() <= 1e-6
        && (rrect.radii_bottom_left.x - rrect.radii_bottom_left.y).abs() <= 1e-6
}

#[inline]
fn solid_brush_rgba(brush: &dyn IBrush) -> Option<[f32; 4]> {
    let solid = brush.as_solid_color_brush()?;
    if brush.transform().is_some() || brush.relative_transform().is_some() {
        return None;
    }
    Some(color_to_rgba_f32(solid.color(), brush.opacity()))
}

#[inline]
fn solid_pen_rgba_width(pen: &dyn IPen) -> Option<([f32; 4], f32)> {
    if pen.dash_style().is_some() {
        return None;
    }
    let brush = pen.brush()?;
    if is_painted_brush(&*brush) {
        return None;
    }
    let rgba = solid_brush_rgba(&*brush)?;
    Some((rgba, pen.thickness() as f32))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::immutable::ImmutableSolidColorBrush;
    use crate::media::{BoxShadow, BoxShadows, Colors};
    use crate::platform::{IDrawingContextImpl, IGlyphRunImpl};
    use crate::rendering::composition::drawing::RenderDataResource;
    use crate::rendering::testing::{DrawingLog, MockDrawingContextImpl, MockGlyphRunImpl};
    use crate::{Point, RoundedRect};
    use std::any::{Any, TypeId};

    struct BatchRecordingContext {
        inner: MockDrawingContextImpl,
        batch_calls: usize,
        batch_sizes: Vec<(&'static str, usize)>,
        quad_orders: Vec<u32>,
    }

    impl BatchRecordingContext {
        fn new(log: DrawingLog) -> Self {
            let mut inner = MockDrawingContextImpl::new(log);
            inner.log_transforms = false;
            Self { inner, batch_calls: 0, batch_sizes: Vec::new(), quad_orders: Vec::new() }
        }
    }

    impl IDrawingContextImpl for BatchRecordingContext {
        fn transform(&self) -> Matrix { self.inner.transform() }
        fn set_transform(&mut self, value: Matrix) { self.inner.set_transform(value); }
        fn clear(&mut self, color: crate::media::Color) { self.inner.clear(color); }
        fn draw_color(&mut self, color: crate::media::Color, blend: crate::media::imaging::BitmapBlendingMode) {
            self.inner.draw_color(color, blend);
        }
        fn draw_bitmap(&mut self, source: &dyn crate::platform::IBitmapImpl, opacity: f64, source_rect: Rect, dest_rect: Rect) {
            self.inner.draw_bitmap(source, opacity, source_rect, dest_rect);
        }
        fn draw_bitmap_with_mask(&mut self, source: &dyn crate::platform::IBitmapImpl, mask: &dyn IBrush, mask_rect: Rect, dest_rect: Rect) {
            self.inner.draw_bitmap_with_mask(source, mask, mask_rect, dest_rect);
        }
        fn draw_line(&mut self, pen: Option<&dyn IPen>, p1: Point, p2: Point) { self.inner.draw_line(pen, p1, p2); }
        fn draw_geometry(&mut self, brush: Option<&dyn IBrush>, pen: Option<&dyn IPen>, geometry: &dyn crate::platform::IGeometryImpl) {
            self.inner.draw_geometry(brush, pen, geometry);
        }
        fn draw_rectangle(&mut self, brush: Option<&dyn IBrush>, pen: Option<&dyn IPen>, rect: RoundedRect, box_shadows: &BoxShadows) {
            self.inner.draw_rectangle(brush, pen, rect, box_shadows);
        }
        fn draw_region(&mut self, brush: Option<&dyn IBrush>, pen: Option<&dyn IPen>, region: &dyn crate::platform::IPlatformRenderInterfaceRegion) {
            self.inner.draw_region(brush, pen, region);
        }
        fn draw_ellipse(&mut self, brush: Option<&dyn IBrush>, pen: Option<&dyn IPen>, rect: Rect) {
            self.inner.draw_ellipse(brush, pen, rect);
        }
        fn draw_glyph_run(&mut self, foreground: Option<&dyn IBrush>, glyph_run: &dyn IGlyphRunImpl) {
            self.inner.draw_glyph_run(foreground, glyph_run);
        }
        fn create_layer(&mut self, size: crate::PixelSize) -> Rc<dyn crate::platform::IDrawingContextLayerImpl> {
            self.inner.create_layer(size)
        }
        fn push_clip(&mut self, clip: Rect) { self.inner.push_clip(clip); }
        fn push_clip_rounded(&mut self, clip: RoundedRect) { self.inner.push_clip_rounded(clip); }
        fn push_clip_region(&mut self, region: &dyn crate::platform::IPlatformRenderInterfaceRegion) {
            self.inner.push_clip_region(region);
        }
        fn pop_clip(&mut self) { self.inner.pop_clip(); }
        fn push_layer(&mut self, bounds: Rect) { self.inner.push_layer(bounds); }
        fn pop_layer(&mut self) { self.inner.pop_layer(); }
        fn push_opacity(&mut self, opacity: f64, bounds: Option<Rect>) { self.inner.push_opacity(opacity, bounds); }
        fn pop_opacity(&mut self) { self.inner.pop_opacity(); }
        fn push_opacity_mask(&mut self, mask: &dyn IBrush, bounds: Rect) { self.inner.push_opacity_mask(mask, bounds); }
        fn pop_opacity_mask(&mut self) { self.inner.pop_opacity_mask(); }
        fn push_geometry_clip(&mut self, clip: &dyn crate::platform::IGeometryImpl) { self.inner.push_geometry_clip(clip); }
        fn pop_geometry_clip(&mut self) { self.inner.pop_geometry_clip(); }
        fn push_render_options(&mut self, render_options: crate::media::RenderOptions) { self.inner.push_render_options(render_options); }
        fn pop_render_options(&mut self) { self.inner.pop_render_options(); }
        fn push_text_options(&mut self, text_options: crate::media::TextOptions) { self.inner.push_text_options(text_options); }
        fn pop_text_options(&mut self) { self.inner.pop_text_options(); }
        fn get_feature(&mut self, feature_type: TypeId) -> Option<Rc<dyn Any>> { self.inner.get_feature(feature_type) }
        fn prefers_primitive_batches(&self) -> bool { true }
        fn draw_primitive_batches(&mut self, batches: &[UiPrimitiveBatch<'_>]) {
            self.batch_calls += 1;
            for b in batches {
                match b {
                    UiPrimitiveBatch::Quads(q) => {
                        self.batch_sizes.push(("quads", q.len()));
                        self.quad_orders.extend(q.iter().map(|item| item.draw_order));
                    }
                    UiPrimitiveBatch::Shadows(s) => self.batch_sizes.push(("shadows", s.len())),
                    UiPrimitiveBatch::GlyphRuns { items, .. } => self.batch_sizes.push(("glyphs", items.len())),
                    UiPrimitiveBatch::Sprites { items, .. } => self.batch_sizes.push(("sprites", items.len())),
                }
            }
            crate::rendering::replay_primitive_batches_default(&mut self.inner, batches);
        }
        fn as_any_mut(&mut self) -> &mut dyn Any { self }
        fn dispose(&mut self) { self.inner.dispose(); }
    }

    #[test]
    fn disjoint_tiles_share_draw_order_and_coalesce_into_two_batches() {
        let mut acc = PrimitiveBatchAccumulator::new();
        let bg: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(Colors::RED));
        let fg: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(Colors::BLUE));
        let world_clip = LtrbRect::new(0.0, 0.0, 2000.0, 2000.0);

        for i in 0..100 {
            let x = (i % 10) as f64 * 100.0;
            let y = (i / 10) as f64 * 50.0;
            let mut stream = RenderDataStream::new();
            stream.draw_rectangle(
                Some(RenderDataResource::Brush(bg.clone())),
                None,
                None,
                RoundedRect::from_rect(Rect::new(0.0, 0.0, 90.0, 40.0)),
                &BoxShadows::default(),
            );
            let glyph: Arc<dyn IGlyphRunImpl> = MockGlyphRunImpl::new(Rect::new(4.0, 4.0, 50.0, 14.0));
            stream.draw_glyph_run(Some(RenderDataResource::Brush(fg.clone())), Some(glyph));
            assert!(acc.try_accumulate_stream(&stream, Matrix::create_translation(x, y), None, world_clip));
        }

        let log = DrawingLog::new();
        let mut ctx = BatchRecordingContext::new(log.clone());
        acc.flush_to(&mut ctx);

        assert_eq!(ctx.batch_calls, 1);
        assert_eq!(ctx.batch_sizes, vec![("quads", 100), ("glyphs", 100)]);
        assert!(ctx.quad_orders.iter().all(|&o| o == 1), "all 100 disjoint tile backgrounds share order 1");
        assert_eq!(acc.last_flushed_batches(), 2);
        assert_eq!(acc.last_flushed_primitives(), 200);
        assert_eq!(log.entries().len(), 200);
    }

    #[test]
    fn overlapping_primitives_preserve_strict_painters_order() {
        let mut index = BoundsOrderIndex::new();
        let o1 = index.insert(LtrbRect::new(0.0, 0.0, 100.0, 100.0));
        let o2 = index.insert(LtrbRect::new(50.0, 50.0, 150.0, 150.0));
        let o3 = index.insert(LtrbRect::new(200.0, 0.0, 300.0, 100.0)); // disjoint!
        let o4 = index.insert(LtrbRect::new(75.0, 75.0, 125.0, 125.0)); // overlaps o1 and o2!
        assert_eq!((o1, o2, o3, o4), (1, 2, 1, 3));

        // Outset shadow behind quad on overlapping bounds preserves shadow-before-quad order.
        let mut acc = PrimitiveBatchAccumulator::new();
        let bg: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(Colors::GREEN));
        let mut stream = RenderDataStream::new();
        let shadows = BoxShadows::new(BoxShadow {
            offset_x: 0.0,
            offset_y: 4.0,
            blur: 8.0,
            spread: 0.0,
            color: Colors::BLACK,
            is_inset: false,
        });
        stream.draw_rectangle(
            Some(RenderDataResource::Brush(bg)),
            None,
            None,
            RoundedRect::from_rect(Rect::new(10.0, 10.0, 80.0, 40.0)),
            &shadows,
        );
        assert!(acc.try_accumulate_stream(&stream, Matrix::IDENTITY, None, LtrbRect::new(0.0, 0.0, 200.0, 200.0)));
        let log = DrawingLog::new();
        let mut ctx = BatchRecordingContext::new(log);
        acc.flush_to(&mut ctx);
        assert_eq!(ctx.batch_sizes, vec![("shadows", 1), ("quads", 1)]);
        assert_eq!(ctx.quad_orders, vec![2]);
    }

    #[test]
    fn viewport_culling_and_non_batchable_fallback() {
        let mut acc = PrimitiveBatchAccumulator::new();
        let bg: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(Colors::RED));

        // Completely outside viewport clip -> accepted and culled at zero cost.
        let mut culled = RenderDataStream::new();
        culled.draw_rectangle(
            Some(RenderDataResource::Brush(bg.clone())),
            None,
            None,
            RoundedRect::from_rect(Rect::new(500.0, 500.0, 40.0, 40.0)),
            &BoxShadows::default(),
        );
        assert!(acc.try_accumulate_stream(&culled, Matrix::IDENTITY, None, LtrbRect::new(0.0, 0.0, 100.0, 100.0)));
        assert!(acc.is_empty());

        // Stream with inset shadow or push_clip falls back cleanly without mutating accumulator.
        let mut inset_stream = RenderDataStream::new();
        inset_stream.draw_rectangle(
            Some(RenderDataResource::Brush(bg)),
            None,
            None,
            RoundedRect::from_rect(Rect::new(0.0, 0.0, 50.0, 50.0)),
            &BoxShadows::new(BoxShadow { is_inset: true, ..BoxShadow::default() }),
        );
        assert!(!acc.try_accumulate_stream(&inset_stream, Matrix::IDENTITY, None, LtrbRect::new(0.0, 0.0, 100.0, 100.0)));
        assert!(acc.is_empty());
    }
}
