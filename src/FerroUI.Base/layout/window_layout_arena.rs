//! Flat per-window Structure-of-Arrays (SoA) layout arena (`WindowLayoutArena`).
//!
//! Moves hot layout state (`bounds`, `desired_size`, `previous_measure`, `measure_hold`,
//! `previous_arrange`, cached `LayoutConstraints`, packed 1-byte `dirty_and_mode_flags`,
//! and integer `LayoutLinks`) out of scattered heap-allocated `Visual`/`Layoutable` objects
//! into contiguous per-window vectors indexed by an 8-byte generational [`LayoutNodeId`].
//!
//! - Slot `arena_id = 0` serves detached elements (before window attachment or in standalone
//!   unit tests).
//! - Each [`LayoutManager`](super::LayoutManager) allocates a dedicated per-window arena
//!   (`arena_id >= 1`) that migrates nodes on visual-tree attachment and releases all column
//!   memory together when the window is disposed.

#![allow(dead_code)]

use super::{HorizontalAlignment, MeasureHold, VerticalAlignment};
use crate::styling::ContainerSizing;
use crate::{Rect, Size, Thickness};
use std::cell::UnsafeCell;

/// Sentinel index indicating an unallocated layout node or absent tree link.
pub(crate) const NO_LINK: u32 = u32::MAX;

/// Bit flags packed into the 1-byte `dirty_and_mode_flags` SoA column.
pub(crate) const FLAG_MEASURE_VALID: u8 = 1 << 0;
pub(crate) const FLAG_ARRANGE_VALID: u8 = 1 << 1;
pub(crate) const FLAG_SUBTREE_MEASURE_INVALID: u8 = 1 << 2;
pub(crate) const FLAG_MEASURING: u8 = 1 << 3;
pub(crate) const FLAG_ARRANGE_MOVED_ONLY: u8 = 1 << 4;
pub(crate) const FLAG_ATTACHING: u8 = 1 << 5;
pub(crate) const FLAG_HAS_VIEWPORT_LISTENER: u8 = 1 << 6;
/// In the byte of an element, which has nothing of the listeners: it is on the way to the root the
/// layout manager keeps (`LayoutManager::way`).
pub(crate) const FLAG_ON_WAY: u8 = 1 << 6;
/// The measure that has begun applies the styles of the element.
pub(crate) const FLAG_STYLING: u8 = 1 << 7;

/// Generational handle (8 bytes) indexing a node inside a [`WindowLayoutArena`].
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct LayoutNodeId {
    pub(crate) arena_id: u16,
    pub(crate) generation: u16,
    pub(crate) index: u32,
}

const _: () = {
    assert!(std::mem::size_of::<LayoutNodeId>() == 8);
};

impl LayoutNodeId {
    /// Sentinel value for a `Visual` that has not yet allocated a layout slot.
    pub(crate) const NONE: Self = Self { arena_id: 0, generation: 0, index: NO_LINK };

    #[inline(always)]
    pub(crate) const fn is_none(self) -> bool {
        self.index == NO_LINK
    }

    #[inline(always)]
    pub(crate) const fn is_some(self) -> bool {
        self.index != NO_LINK
    }
}

/// Flat integer tree links (16 bytes) enabling O(1) attach, O(1) detach, and L1-cache scans.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LayoutLinks {
    pub(crate) parent: u32,
    pub(crate) first_child: u32,
    pub(crate) prev_sibling: u32,
    pub(crate) next_sibling: u32,
}

impl Default for LayoutLinks {
    #[inline]
    fn default() -> Self {
        Self { parent: NO_LINK, first_child: NO_LINK, prev_sibling: NO_LINK, next_sibling: NO_LINK }
    }
}

/// Cached layout box constraints per node, kept contiguous in `WindowLayoutArena::box_constraints`.
///
/// Matches the `HotStamp` / `HotSizes` generation contract: any bit in `stamp_bits` is valid
/// only while `stamp_generation == value_generation` (and `value_generation != 0`).
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct LayoutConstraints {
    pub(crate) stamp_generation: u32,
    pub(crate) stamp_bits: u16,
    pub(crate) horizontal_alignment: HorizontalAlignment,
    pub(crate) vertical_alignment: VerticalAlignment,
    pub(crate) use_layout_rounding: bool,
    pub(crate) container_sizing: ContainerSizing,
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) min_width: f64,
    pub(crate) max_width: f64,
    pub(crate) min_height: f64,
    pub(crate) max_height: f64,
    pub(crate) margin: Thickness,
}

impl Default for LayoutConstraints {
    #[inline]
    fn default() -> Self {
        Self {
            stamp_generation: 0,
            stamp_bits: 0,
            horizontal_alignment: HorizontalAlignment::Stretch,
            vertical_alignment: VerticalAlignment::Stretch,
            use_layout_rounding: true,
            container_sizing: ContainerSizing::Normal,
            width: f64::NAN,
            height: f64::NAN,
            min_width: 0.0,
            max_width: f64::INFINITY,
            min_height: 0.0,
            max_height: f64::INFINITY,
            margin: Thickness::default(),
        }
    }
}

impl LayoutConstraints {
    pub(crate) const WIDTH: u16 = 1 << 0;
    pub(crate) const HEIGHT: u16 = 1 << 1;
    pub(crate) const MIN_WIDTH: u16 = 1 << 2;
    pub(crate) const MAX_WIDTH: u16 = 1 << 3;
    pub(crate) const MIN_HEIGHT: u16 = 1 << 4;
    pub(crate) const MAX_HEIGHT: u16 = 1 << 5;
    pub(crate) const MARGIN: u16 = 1 << 6;
    pub(crate) const HORIZONTAL_ALIGNMENT: u16 = 1 << 7;
    pub(crate) const VERTICAL_ALIGNMENT: u16 = 1 << 8;
    pub(crate) const USE_LAYOUT_ROUNDING: u16 = 1 << 9;
    pub(crate) const CONTAINER_SIZING: u16 = 1 << 10;
}

/// NaN sentinel encoding for absent `Size`, `Rect`, and `MeasureHold` values in flat SoA columns.
#[inline(always)]
const fn absent_size() -> Size {
    Size { width: f64::NAN, height: f64::NAN }
}

#[inline(always)]
const fn absent_rect() -> Rect {
    Rect { x: 0.0, y: 0.0, width: f64::NAN, height: f64::NAN }
}

#[inline(always)]
const fn absent_measure_hold() -> MeasureHold {
    MeasureHold { width: (f64::NAN, 0.0), height: (0.0, 0.0) }
}

#[inline(always)]
fn decode_size(size: Size) -> Option<Size> {
    if size.width.is_nan() { None } else { Some(size) }
}

#[inline(always)]
fn decode_rect(rect: Rect) -> Option<Rect> {
    if rect.width.is_nan() { None } else { Some(rect) }
}

#[inline(always)]
fn decode_measure_hold(hold: MeasureHold) -> Option<MeasureHold> {
    if hold.width.0.is_nan() { None } else { Some(hold) }
}

/// Structure-of-Arrays storage for all layout nodes belonging to one window (or the detached arena).
pub(crate) struct WindowLayoutArena {
    arena_id: u16,
    /// Packed 1-byte per-node layout state & mode flags.
    dirty_and_mode_flags: Vec<u8>,
    /// Generation counter per slot for dangling-handle safety.
    generations: Vec<u16>,
    /// Final arranged bounds (`Visual::bounds`).
    arranged_bounds: Vec<Rect>,
    /// Computed desired size (`Layoutable::desired_size`).
    desired_sizes: Vec<Size>,
    /// Previous measure available size (`width.is_nan()` means `None`).
    previous_measures: Vec<Size>,
    /// Measure hold range (`width.0.is_nan()` means `None`).
    measure_holds: Vec<MeasureHold>,
    /// Previous arrange rect (`width.is_nan()` means `None`).
    previous_arranges: Vec<Rect>,
    /// Cached hot size/margin/alignment constraints per node.
    box_constraints: Vec<LayoutConstraints>,
    /// Flat integer parent/child/sibling links.
    tree_links: Vec<LayoutLinks>,
    /// Sparse list of nodes with active `EffectiveViewportChanged` listeners.
    viewport_listeners: Vec<LayoutNodeId>,
    /// Recycled slot indices.
    free_list: Vec<u32>,
    /// Number of currently live slots.
    live_count: u32,
}

impl WindowLayoutArena {
    fn new(arena_id: u16) -> Self {
        Self {
            arena_id,
            dirty_and_mode_flags: Vec::new(),
            generations: Vec::new(),
            arranged_bounds: Vec::new(),
            desired_sizes: Vec::new(),
            previous_measures: Vec::new(),
            measure_holds: Vec::new(),
            previous_arranges: Vec::new(),
            box_constraints: Vec::new(),
            tree_links: Vec::new(),
            viewport_listeners: Vec::new(),
            free_list: Vec::new(),
            live_count: 0,
        }
    }

    #[inline]
    fn is_live(&self, id: LayoutNodeId) -> bool {
        let idx = id.index as usize;
        idx < self.generations.len() && self.generations[idx] == id.generation
    }

    fn alloc(&mut self) -> LayoutNodeId {
        if let Some(index) = self.free_list.pop() {
            let idx = index as usize;
            let gen = self.generations[idx].wrapping_add(1).max(1);
            self.generations[idx] = gen;
            self.dirty_and_mode_flags[idx] = 0;
            self.arranged_bounds[idx] = Rect::default();
            self.desired_sizes[idx] = Size::default();
            self.previous_measures[idx] = absent_size();
            self.measure_holds[idx] = absent_measure_hold();
            self.previous_arranges[idx] = absent_rect();
            self.box_constraints[idx] = LayoutConstraints::default();
            self.tree_links[idx] = LayoutLinks::default();
            self.live_count += 1;
            LayoutNodeId { arena_id: self.arena_id, generation: gen, index }
        } else {
            let index = self.generations.len() as u32;
            debug_assert!(index < NO_LINK, "WindowLayoutArena capacity overflow");
            let gen = 1u16;
            self.generations.push(gen);
            self.dirty_and_mode_flags.push(0);
            self.arranged_bounds.push(Rect::default());
            self.desired_sizes.push(Size::default());
            self.previous_measures.push(absent_size());
            self.measure_holds.push(absent_measure_hold());
            self.previous_arranges.push(absent_rect());
            self.box_constraints.push(LayoutConstraints::default());
            self.tree_links.push(LayoutLinks::default());
            self.live_count += 1;
            LayoutNodeId { arena_id: self.arena_id, generation: gen, index }
        }
    }

    fn free(&mut self, id: LayoutNodeId) {
        if !self.is_live(id) {
            return;
        }
        let idx = id.index as usize;
        if (self.dirty_and_mode_flags[idx] & FLAG_HAS_VIEWPORT_LISTENER) != 0 {
            self.viewport_listeners.retain(|&n| n != id);
        }
        self.unlink_index(id.index);
        // Advance generation so any stale handle is rejected immediately.
        self.generations[idx] = self.generations[idx].wrapping_add(1);
        self.dirty_and_mode_flags[idx] = 0;
        self.free_list.push(id.index);
        self.live_count = self.live_count.saturating_sub(1);
        // When an entire detached arena drains to zero after a burst, reclaim its storage.
        if self.live_count == 0 && self.generations.capacity() > 1024 {
            self.clear_and_shrink();
        }
    }

    fn clear_and_shrink(&mut self) {
        self.dirty_and_mode_flags.clear();
        self.dirty_and_mode_flags.shrink_to(256);
        self.generations.clear();
        self.generations.shrink_to(256);
        self.arranged_bounds.clear();
        self.arranged_bounds.shrink_to(256);
        self.desired_sizes.clear();
        self.desired_sizes.shrink_to(256);
        self.previous_measures.clear();
        self.previous_measures.shrink_to(256);
        self.measure_holds.clear();
        self.measure_holds.shrink_to(256);
        self.previous_arranges.clear();
        self.previous_arranges.shrink_to(256);
        self.box_constraints.clear();
        self.box_constraints.shrink_to(256);
        self.tree_links.clear();
        self.tree_links.shrink_to(256);
        self.viewport_listeners.clear();
        self.viewport_listeners.shrink_to(16);
        self.free_list.clear();
        self.free_list.shrink_to(256);
    }

    /// Links `child_idx` as a child of `parent_idx` in O(1) time.
    fn link_child(&mut self, parent_idx: u32, child_idx: u32) {
        let p = parent_idx as usize;
        let c = child_idx as usize;
        if p >= self.tree_links.len() || c >= self.tree_links.len() || p == c {
            return;
        }
        if self.tree_links[c].parent == parent_idx {
            return;
        }
        self.unlink_index(child_idx);
        let old_first = self.tree_links[p].first_child;
        self.tree_links[c].parent = parent_idx;
        self.tree_links[c].prev_sibling = NO_LINK;
        self.tree_links[c].next_sibling = old_first;
        if old_first != NO_LINK {
            self.tree_links[old_first as usize].prev_sibling = child_idx;
        }
        self.tree_links[p].first_child = child_idx;
    }

    /// Unlinks `child_idx` from its current parent in O(1) time.
    fn unlink_index(&mut self, child_idx: u32) {
        let c = child_idx as usize;
        if c >= self.tree_links.len() {
            return;
        }
        let links = self.tree_links[c];
        if links.parent == NO_LINK {
            return;
        }
        if links.prev_sibling != NO_LINK {
            self.tree_links[links.prev_sibling as usize].next_sibling = links.next_sibling;
        } else if (links.parent as usize) < self.tree_links.len()
            && self.tree_links[links.parent as usize].first_child == child_idx
        {
            self.tree_links[links.parent as usize].first_child = links.next_sibling;
        }
        if links.next_sibling != NO_LINK {
            self.tree_links[links.next_sibling as usize].prev_sibling = links.prev_sibling;
        }
        self.tree_links[c].parent = NO_LINK;
        self.tree_links[c].prev_sibling = NO_LINK;
        self.tree_links[c].next_sibling = NO_LINK;
    }

    /// Scans the dense 1-byte flag column to count nodes matching `mask == expected` (L1-cache scan).
    #[inline]
    #[cfg(test)]
    fn count_flags(&self, mask: u8, expected: u8) -> usize {
        self.dirty_and_mode_flags
            .iter()
            .zip(self.generations.iter())
            .filter(|(&flags, &gen)| gen != 0 && (flags & mask) == expected)
            .count()
    }
}

/// Snapshot of all per-node columns used during arena migration.
struct NodeSnapshot {
    flags: u8,
    bounds: Rect,
    desired_size: Size,
    previous_measure: Size,
    measure_hold: MeasureHold,
    previous_arrange: Rect,
    constraints: LayoutConstraints,
}

struct ArenaRegistry {
    arenas: Vec<Option<Box<WindowLayoutArena>>>,
    free_ids: Vec<u16>,
    cached_id: u16,
    cached_ptr: *mut WindowLayoutArena,
}

impl ArenaRegistry {
    const fn new() -> Self {
        Self { arenas: Vec::new(), free_ids: Vec::new(), cached_id: u16::MAX, cached_ptr: std::ptr::null_mut() }
    }

    fn ensure_detached_arena(&mut self) {
        if self.arenas.is_empty() {
            self.arenas.push(Some(Box::new(WindowLayoutArena::new(0))));
        }
    }

    #[inline(always)]
    fn get(&self, arena_id: u16) -> Option<&WindowLayoutArena> {
        if arena_id == self.cached_id && !self.cached_ptr.is_null() {
            // SAFETY: `cached_ptr` points to the live `Box<WindowLayoutArena>` for `cached_id`
            // and is invalidated whenever that arena is dropped.
            return Some(unsafe { &*self.cached_ptr });
        }
        self.arenas.get(arena_id as usize)?.as_deref()
    }

    #[inline(always)]
    fn get_mut(&mut self, arena_id: u16) -> Option<&mut WindowLayoutArena> {
        if arena_id == self.cached_id && !self.cached_ptr.is_null() {
            // SAFETY: `cached_ptr` points to the live `Box<WindowLayoutArena>` for `cached_id`.
            return Some(unsafe { &mut *self.cached_ptr });
        }
        let arena = self.arenas.get_mut(arena_id as usize)?.as_deref_mut()?;
        self.cached_id = arena_id;
        self.cached_ptr = arena as *mut WindowLayoutArena;
        Some(arena)
    }

    fn alloc_window_arena(&mut self) -> u16 {
        self.ensure_detached_arena();
        if let Some(id) = self.free_ids.pop() {
            let mut boxed = Box::new(WindowLayoutArena::new(id));
            self.cached_id = id;
            self.cached_ptr = &mut *boxed as *mut WindowLayoutArena;
            self.arenas[id as usize] = Some(boxed);
            id
        } else if self.arenas.len() < u16::MAX as usize {
            let id = self.arenas.len() as u16;
            let mut boxed = Box::new(WindowLayoutArena::new(id));
            self.cached_id = id;
            self.cached_ptr = &mut *boxed as *mut WindowLayoutArena;
            self.arenas.push(Some(boxed));
            id
        } else {
            // Fallback to shared detached arena if >65,534 simultaneous windows exist.
            0
        }
    }

    fn drop_window_arena(&mut self, arena_id: u16) {
        if arena_id == 0 {
            return;
        }
        if self.cached_id == arena_id {
            self.cached_id = u16::MAX;
            self.cached_ptr = std::ptr::null_mut();
        }
        if let Some(slot) = self.arenas.get_mut(arena_id as usize) {
            if slot.take().is_some() {
                self.free_ids.push(arena_id);
            }
        }
    }
}

crate::ferro_thread_local! {
    /// UI-thread arena table. All accesses are leaf operations that never invoke user callbacks
    /// while holding a mutable borrow, making reentrant aliasing impossible by construction.
    static LAYOUT_ARENAS: UnsafeCell<ArenaRegistry> = const { UnsafeCell::new(ArenaRegistry::new()) };
}

#[inline(always)]
fn with_registry<R>(f: impl FnOnce(&ArenaRegistry) -> R) -> R {
    LAYOUT_ARENAS.with(|cell| {
        // SAFETY: leaf read-only access; `f` never reenters `LAYOUT_ARENAS`.
        let reg = unsafe { &*cell.get() };
        f(reg)
    })
}

#[inline(always)]
fn with_registry_mut<R>(f: impl FnOnce(&mut ArenaRegistry) -> R) -> R {
    LAYOUT_ARENAS.with(|cell| {
        // SAFETY: leaf mutable access; `f` never reenters `LAYOUT_ARENAS`.
        let reg = unsafe { &mut *cell.get() };
        f(reg)
    })
}

/// Allocates a new dedicated per-window [`WindowLayoutArena`] owned by a `LayoutManager`.
pub(crate) fn alloc_window_arena() -> u16 {
    with_registry_mut(ArenaRegistry::alloc_window_arena)
}

/// Releases a per-window [`WindowLayoutArena`] when its `LayoutManager` is disposed or dropped.
pub(crate) fn drop_window_arena(arena_id: u16) {
    let _ = LAYOUT_ARENAS.try_with(|cell| {
        // SAFETY: leaf teardown; no callbacks run inside `drop_window_arena`.
        let reg = unsafe { &mut *cell.get() };
        reg.drop_window_arena(arena_id);
    });
}

/// Ensures `id` refers to a live slot in `target_arena_id` (0 for detached), migrating any
/// existing state if `id` previously lived in another arena.
pub(crate) fn ensure_node_in_arena(current: LayoutNodeId, target_arena_id: u16) -> LayoutNodeId {
    with_registry_mut(|reg| {
        reg.ensure_detached_arena();
        if current.is_some() && current.arena_id == target_arena_id {
            if reg.get(target_arena_id).is_some_and(|a| a.is_live(current)) {
                return current;
            }
        }
        let snapshot = if current.is_some() {
            reg.get_mut(current.arena_id).and_then(|old_arena| {
                if !old_arena.is_live(current) {
                    return None;
                }
                let idx = current.index as usize;
                let snap = NodeSnapshot {
                    flags: old_arena.dirty_and_mode_flags[idx] & !FLAG_HAS_VIEWPORT_LISTENER,
                    bounds: old_arena.arranged_bounds[idx],
                    desired_size: old_arena.desired_sizes[idx],
                    previous_measure: old_arena.previous_measures[idx],
                    measure_hold: old_arena.measure_holds[idx],
                    previous_arrange: old_arena.previous_arranges[idx],
                    constraints: old_arena.box_constraints[idx],
                };
                old_arena.free(current);
                Some(snap)
            })
        } else {
            None
        };

        let target_id = if reg.get(target_arena_id).is_some() { target_arena_id } else { 0 };
        let arena = reg.get_mut(target_id).expect("detached arena 0 always exists");
        let new_id = arena.alloc();
        if let Some(snap) = snapshot {
            let idx = new_id.index as usize;
            arena.dirty_and_mode_flags[idx] = snap.flags;
            arena.arranged_bounds[idx] = snap.bounds;
            arena.desired_sizes[idx] = snap.desired_size;
            arena.previous_measures[idx] = snap.previous_measure;
            arena.measure_holds[idx] = snap.measure_hold;
            arena.previous_arranges[idx] = snap.previous_arrange;
            arena.box_constraints[idx] = snap.constraints;
        }
        new_id
    })
}

/// Allocates a slot in arena `0` (detached) when `current` is `NONE` or stale.
#[inline]
pub(crate) fn ensure_node(current: LayoutNodeId) -> LayoutNodeId {
    if current.is_some() {
        let live = with_registry(|reg| reg.get(current.arena_id).is_some_and(|a| a.is_live(current)));
        if live {
            return current;
        }
    }
    ensure_node_in_arena(LayoutNodeId::NONE, 0)
}

/// Frees a layout node slot during `Visual::drop`. Safe during thread teardown.
#[inline]
pub(crate) fn free_node(id: LayoutNodeId) {
    if id.is_none() {
        return;
    }
    let _ = LAYOUT_ARENAS.try_with(|cell| {
        // SAFETY: leaf drop; no callbacks run inside `free`.
        let reg = unsafe { &mut *cell.get() };
        if let Some(arena) = reg.get_mut(id.arena_id) {
            arena.free(id);
        }
    });
}

/// Links `child` under `parent` in flat SoA `tree_links` when both live in the same arena.
#[inline]
pub(crate) fn link_child(parent: LayoutNodeId, child: LayoutNodeId) {
    if parent.is_none() || child.is_none() || parent.arena_id != child.arena_id {
        return;
    }
    with_registry_mut(|reg| {
        if let Some(arena) = reg.get_mut(parent.arena_id) {
            if arena.is_live(parent) && arena.is_live(child) {
                arena.link_child(parent.index, child.index);
            }
        }
    });
}

/// Unlinks `child` from its current parent in flat SoA `tree_links`.
#[inline]
pub(crate) fn unlink_child(child: LayoutNodeId) {
    if child.is_none() {
        return;
    }
    with_registry_mut(|reg| {
        if let Some(arena) = reg.get_mut(child.arena_id) {
            if arena.is_live(child) {
                arena.unlink_index(child.index);
            }
        }
    });
}

// --- Leaf SoA column accessors ----------------------------------------------------------------

#[inline]
pub(crate) fn get_bounds(id: LayoutNodeId) -> Rect {
    if id.is_none() {
        return Rect::default();
    }
    with_registry(|reg| {
        reg.get(id.arena_id)
            .filter(|a| a.is_live(id))
            .map_or_else(Rect::default, |a| a.arranged_bounds[id.index as usize])
    })
}

#[inline]
pub(crate) fn set_bounds(id: LayoutNodeId, value: Rect) {
    debug_assert!(id.is_some());
    with_registry_mut(|reg| {
        if let Some(arena) = reg.get_mut(id.arena_id).filter(|a| a.is_live(id)) {
            arena.arranged_bounds[id.index as usize] = value;
        }
    });
}

#[inline]
pub(crate) fn get_desired_size(id: LayoutNodeId) -> Size {
    if id.is_none() {
        return Size::default();
    }
    with_registry(|reg| {
        reg.get(id.arena_id)
            .filter(|a| a.is_live(id))
            .map_or_else(Size::default, |a| a.desired_sizes[id.index as usize])
    })
}

#[inline]
pub(crate) fn set_desired_size(id: LayoutNodeId, value: Size) {
    debug_assert!(id.is_some());
    with_registry_mut(|reg| {
        if let Some(arena) = reg.get_mut(id.arena_id).filter(|a| a.is_live(id)) {
            arena.desired_sizes[id.index as usize] = value;
        }
    });
}

#[inline]
pub(crate) fn get_flag(id: LayoutNodeId, mask: u8) -> bool {
    if id.is_none() {
        return false;
    }
    with_registry(|reg| {
        reg.get(id.arena_id)
            .filter(|a| a.is_live(id))
            .is_some_and(|a| (a.dirty_and_mode_flags[id.index as usize] & mask) != 0)
    })
}

#[inline]
pub(crate) fn set_flag(id: LayoutNodeId, mask: u8, value: bool) {
    debug_assert!(id.is_some());
    with_registry_mut(|reg| {
        if let Some(arena) = reg.get_mut(id.arena_id).filter(|a| a.is_live(id)) {
            let slot = &mut arena.dirty_and_mode_flags[id.index as usize];
            if value {
                *slot |= mask;
            } else {
                *slot &= !mask;
            }
        }
    });
}

#[inline]
pub(crate) fn replace_flag(id: LayoutNodeId, mask: u8, value: bool) -> bool {
    if id.is_none() {
        return false;
    }
    with_registry_mut(|reg| {
        if let Some(arena) = reg.get_mut(id.arena_id).filter(|a| a.is_live(id)) {
            let slot = &mut arena.dirty_and_mode_flags[id.index as usize];
            let prev = (*slot & mask) != 0;
            if value {
                *slot |= mask;
            } else {
                *slot &= !mask;
            }
            prev
        } else {
            false
        }
    })
}

#[inline]
pub(crate) fn get_previous_measure(id: LayoutNodeId) -> Option<Size> {
    if id.is_none() {
        return None;
    }
    with_registry(|reg| {
        reg.get(id.arena_id)
            .filter(|a| a.is_live(id))
            .and_then(|a| decode_size(a.previous_measures[id.index as usize]))
    })
}

#[inline]
pub(crate) fn set_previous_measure(id: LayoutNodeId, value: Option<Size>) {
    debug_assert!(id.is_some());
    with_registry_mut(|reg| {
        if let Some(arena) = reg.get_mut(id.arena_id).filter(|a| a.is_live(id)) {
            arena.previous_measures[id.index as usize] = value.unwrap_or_else(absent_size);
        }
    });
}

#[inline]
pub(crate) fn get_measure_hold(id: LayoutNodeId) -> Option<MeasureHold> {
    if id.is_none() {
        return None;
    }
    with_registry(|reg| {
        reg.get(id.arena_id)
            .filter(|a| a.is_live(id))
            .and_then(|a| decode_measure_hold(a.measure_holds[id.index as usize]))
    })
}

#[inline]
pub(crate) fn set_measure_hold(id: LayoutNodeId, value: Option<MeasureHold>) {
    debug_assert!(id.is_some());
    with_registry_mut(|reg| {
        if let Some(arena) = reg.get_mut(id.arena_id).filter(|a| a.is_live(id)) {
            arena.measure_holds[id.index as usize] = value.unwrap_or_else(absent_measure_hold);
        }
    });
}

#[inline]
pub(crate) fn get_previous_arrange(id: LayoutNodeId) -> Option<Rect> {
    if id.is_none() {
        return None;
    }
    with_registry(|reg| {
        reg.get(id.arena_id)
            .filter(|a| a.is_live(id))
            .and_then(|a| decode_rect(a.previous_arranges[id.index as usize]))
    })
}

#[inline]
pub(crate) fn set_previous_arrange(id: LayoutNodeId, value: Option<Rect>) {
    debug_assert!(id.is_some());
    with_registry_mut(|reg| {
        if let Some(arena) = reg.get_mut(id.arena_id).filter(|a| a.is_live(id)) {
            arena.previous_arranges[id.index as usize] = value.unwrap_or_else(absent_rect);
        }
    });
}

/// Fast-path single-lookup check for `Layoutable::measure`: returns `true` when the measure is
/// already valid and holds at `available_size` (updating `previous_measure` on a hold hit).
#[inline]
pub(crate) fn try_measure_fast_hit(id: LayoutNodeId, available_size: Size) -> bool {
    if id.is_none() {
        return false;
    }
    with_registry_mut(|reg| {
        let Some(arena) = reg.get_mut(id.arena_id).filter(|a| a.is_live(id)) else { return false };
        let idx = id.index as usize;
        if (arena.dirty_and_mode_flags[idx] & FLAG_MEASURE_VALID) == 0 {
            return false;
        }
        let prev = arena.previous_measures[idx];
        if prev == available_size {
            return true;
        }
        if !prev.width.is_nan() {
            let hold = arena.measure_holds[idx];
            if !hold.width.0.is_nan() && hold.contains(available_size) {
                arena.previous_measures[idx] = available_size;
                return true;
            }
        }
        false
    })
}

/// Fast-path single-lookup check for `Layoutable::arrange`: returns `true` when measure and
/// arrange are both valid and `previous_arrange == rect`.
#[inline]
pub(crate) fn try_arrange_fast_hit(id: LayoutNodeId, rect: Rect) -> bool {
    if id.is_none() {
        return false;
    }
    with_registry(|reg| {
        let Some(arena) = reg.get(id.arena_id).filter(|a| a.is_live(id)) else { return false };
        let idx = id.index as usize;
        const BOTH_VALID: u8 = FLAG_MEASURE_VALID | FLAG_ARRANGE_VALID;
        (arena.dirty_and_mode_flags[idx] & BOTH_VALID) == BOTH_VALID && arena.previous_arranges[idx] == rect
    })
}

/// Fast cached constraint read against `box_constraints` in `WindowLayoutArena`.
/// Returns `Some(value)` on a hot-stamp hit, or `None` when the caller should read from
/// `ValueStore` and write back via [`store_constraint`].
#[inline]
pub(crate) fn try_read_constraint<T: Copy>(
    id: LayoutNodeId,
    generation: u32,
    bit: u16,
    extract: impl FnOnce(&LayoutConstraints) -> T,
) -> Option<T> {
    if id.is_none() || generation == 0 {
        return None;
    }
    with_registry(|reg| {
        let arena = reg.get(id.arena_id).filter(|a| a.is_live(id))?;
        let c = &arena.box_constraints[id.index as usize];
        if c.stamp_generation == generation && (c.stamp_bits & bit) != 0 {
            Some(extract(c))
        } else {
            None
        }
    })
}

/// Stores a freshly read constraint value into `box_constraints`, advancing the stamp when
/// `generation` changed.
#[inline]
pub(crate) fn store_constraint(
    id: LayoutNodeId,
    generation: u32,
    bit: u16,
    write: impl FnOnce(&mut LayoutConstraints),
) {
    if id.is_none() || generation == 0 {
        return;
    }
    with_registry_mut(|reg| {
        if let Some(arena) = reg.get_mut(id.arena_id).filter(|a| a.is_live(id)) {
            let c = &mut arena.box_constraints[id.index as usize];
            if c.stamp_generation != generation {
                c.stamp_generation = generation;
                c.stamp_bits = 0;
            }
            write(c);
            c.stamp_bits |= bit;
        }
    });
}

// --- Sparse viewport listener registry --------------------------------------------------------

/// Records `id` in the arena's sparse `viewport_listeners` list and sets `FLAG_HAS_VIEWPORT_LISTENER`.
pub(crate) fn register_viewport_listener(arena_id: u16, id: LayoutNodeId) {
    with_registry_mut(|reg| {
        if let Some(arena) = reg.get_mut(arena_id) {
            if id.arena_id == arena_id && arena.is_live(id) {
                arena.dirty_and_mode_flags[id.index as usize] |= FLAG_HAS_VIEWPORT_LISTENER;
            }
            if !arena.viewport_listeners.contains(&id) {
                arena.viewport_listeners.push(id);
            }
        }
    });
}

/// Removes `id` from the arena's sparse `viewport_listeners` list and clears `FLAG_HAS_VIEWPORT_LISTENER`.
pub(crate) fn unregister_viewport_listener(arena_id: u16, id: LayoutNodeId) {
    with_registry_mut(|reg| {
        if let Some(arena) = reg.get_mut(arena_id) {
            if id.arena_id == arena_id && arena.is_live(id) {
                arena.dirty_and_mode_flags[id.index as usize] &= !FLAG_HAS_VIEWPORT_LISTENER;
            }
            arena.viewport_listeners.retain(|&n| n != id);
        }
    });
}

/// O(1) check whether any `EffectiveViewportChanged` listener is registered on `arena_id`.
#[inline]
pub(crate) fn has_viewport_listeners(arena_id: u16) -> bool {
    with_registry(|reg| reg.get(arena_id).is_some_and(|a| !a.viewport_listeners.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arena_alloc_migrate_link_and_free_roundtrip() {
        let detached = ensure_node(LayoutNodeId::NONE);
        assert_eq!(detached.arena_id, 0);
        set_bounds(detached, Rect::new(10.0, 20.0, 100.0, 50.0));
        set_desired_size(detached, Size::new(100.0, 50.0));
        set_flag(detached, FLAG_MEASURE_VALID | FLAG_ARRANGE_VALID, true);
        set_previous_measure(detached, Some(Size::new(200.0, 100.0)));
        set_previous_arrange(detached, Some(Rect::new(10.0, 20.0, 100.0, 50.0)));

        let win_arena = alloc_window_arena();
        assert!(win_arena >= 1);

        let migrated = ensure_node_in_arena(detached, win_arena);
        assert_eq!(migrated.arena_id, win_arena);
        assert_eq!(get_bounds(migrated), Rect::new(10.0, 20.0, 100.0, 50.0));
        assert_eq!(get_desired_size(migrated), Size::new(100.0, 50.0));
        assert!(try_measure_fast_hit(migrated, Size::new(200.0, 100.0)));
        assert!(try_arrange_fast_hit(migrated, Rect::new(10.0, 20.0, 100.0, 50.0)));

        // Old detached handle is now stale and returns defaults safely.
        assert_eq!(get_bounds(detached), Rect::default());

        // Linking and unlinking children in O(1).
        let c1 = ensure_node_in_arena(LayoutNodeId::NONE, win_arena);
        let c2 = ensure_node_in_arena(LayoutNodeId::NONE, win_arena);
        link_child(migrated, c1);
        link_child(migrated, c2);
        with_registry(|reg| {
            let a = reg.get(win_arena).unwrap();
            assert_eq!(a.tree_links[migrated.index as usize].first_child, c2.index);
            assert_eq!(a.tree_links[c2.index as usize].next_sibling, c1.index);
            assert_eq!(a.tree_links[c1.index as usize].prev_sibling, c2.index);
            assert_eq!(a.count_flags(FLAG_MEASURE_VALID, FLAG_MEASURE_VALID), 1);
        });
        unlink_child(c2);
        with_registry(|reg| {
            let a = reg.get(win_arena).unwrap();
            assert_eq!(a.tree_links[migrated.index as usize].first_child, c1.index);
            assert_eq!(a.tree_links[c1.index as usize].prev_sibling, NO_LINK);
        });

        // Viewport listeners registry.
        assert!(!has_viewport_listeners(win_arena));
        register_viewport_listener(win_arena, c1);
        assert!(has_viewport_listeners(win_arena));
        assert!(get_flag(c1, FLAG_HAS_VIEWPORT_LISTENER));
        unregister_viewport_listener(win_arena, c1);
        assert!(!has_viewport_listeners(win_arena));

        free_node(c1);
        free_node(c2);
        free_node(migrated);
        drop_window_arena(win_arena);
    }
}
