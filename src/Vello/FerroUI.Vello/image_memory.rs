//! State-of-the-art image memory management for `FerroUI.Vello`:
//! - Viewport-Transition S3-FIFO (`VtS3FifoPolicy`) for Hybrid (`wgpu`), GPU (`vello`),
//!   and WebGL2 image texture caches: active-frame & scene-pinned images are protected;
//!   inactive textures stay strictly below GPUI's 64 MiB cache on every platform
//!   (`32 / 16 / 12 MiB` for Hybrid/WebGL2, `16 / 8 / 6 MiB` for GPU compute), with a 25%
//!   Small FIFO scan absorber that prevents forward virtualized scroll pollution.
//! - Adaptive 2D Shelf Texture Atlas (`ShelfAtlas`) with `576x576` / `1088x1088` 256-byte
//!   row-aligned pages and 1px extruded halos on all 4 sides (satisfying `#2323` edge-pad
//!   sampling at zero per-tile CPU buffer copy and >88.5% packing density for `2^k` tiles).
//! - Lossless QOI codec (`qoi_encode_if_smaller` / `qoi_decode`) for background CPU backing
//!   compaction of GPU-uploaded `ImmutableBitmap`s.
//! - Pure-CPU separable pre-filtered resampler (`resample_rgba_premul`) eliminating
//!   `VelloCpuSceneSink` / `RenderContext` overhead from `scale_image` & `decode_to_width`.

use ferroui_rendering_contracts::media::imaging::BitmapInterpolationMode;
use std::collections::{HashMap, VecDeque};

/// 1px extruded border halo on every side of each atlas tile (prevents bilinear edge bleed
/// AND satisfies `vello_gpu_shaders 0.3` `Extend::Pad` +1 far-edge sampling `#2323`).
#[allow(dead_code)]
pub(crate) const ATLAS_HALO: u32 = 1;
/// Maximum tile dimension packed into a 2D shelf atlas page (`<= 512px`).
#[allow(dead_code)]
pub(crate) const ATLAS_TILE_MAX_DIM: u32 = 512;
/// Small initial atlas page dimension (`576 * 4 = 2304 = 9 * 256` bytes/row, ~1.3 MiB).
#[allow(dead_code)]
pub(crate) const ATLAS_SMALL_PAGE_DIM: u32 = 576;
/// Full atlas page dimension (`1088 * 4 = 4352 = 17 * 256` bytes/row, ~4.5 MiB; packs
/// `2x2` 512px, `4x4` 256px, `8x8` 128px tiles including 1px halos at >=88.5% density).
#[allow(dead_code)]
pub(crate) const ATLAS_LARGE_PAGE_DIM: u32 = 1088;

/// High-bit tag for shelf-atlas page `TextureId`s (`0x4000_0000_0000_0000`, bit 62 set, bit 63
/// clear): strictly disjoint from `peniko::Blob::id()` (`< 2^62`) and `VelloDeviceTexture` /
/// `VelloWebGlTexture` (`>= 2^63`).
#[allow(dead_code)]
pub(crate) const ATLAS_PAGE_TEXTURE_ID_BASE: u64 = 1u64 << 62;

/// Hybrid & WebGL2 inactive Small FIFO cap (25% of inactive budget).
#[cfg(target_family = "wasm")]
#[allow(dead_code)]
pub(crate) const INACTIVE_SMALL_MAX_BYTES: u64 = 3 * 1024 * 1024;
#[cfg(all(not(target_family = "wasm"), any(target_os = "ios", target_os = "android")))]
#[allow(dead_code)]
pub(crate) const INACTIVE_SMALL_MAX_BYTES: u64 = 4 * 1024 * 1024;
#[cfg(not(any(target_family = "wasm", target_os = "ios", target_os = "android")))]
#[allow(dead_code)]
pub(crate) const INACTIVE_SMALL_MAX_BYTES: u64 = 8 * 1024 * 1024;

/// Hybrid & WebGL2 inactive Main FIFO cap (75% of inactive budget).
#[cfg(target_family = "wasm")]
#[allow(dead_code)]
pub(crate) const INACTIVE_MAIN_MAX_BYTES: u64 = 9 * 1024 * 1024;
#[cfg(all(not(target_family = "wasm"), any(target_os = "ios", target_os = "android")))]
#[allow(dead_code)]
pub(crate) const INACTIVE_MAIN_MAX_BYTES: u64 = 12 * 1024 * 1024;
#[cfg(not(any(target_family = "wasm", target_os = "ios", target_os = "android")))]
#[allow(dead_code)]
pub(crate) const INACTIVE_MAIN_MAX_BYTES: u64 = 24 * 1024 * 1024;

/// Total Hybrid/WebGL2 inactive GPU texture budget (`32 / 16 / 12 MiB`), strictly below GPUI's
/// 64 MiB cache on every platform.
#[allow(dead_code)]
pub(crate) const INACTIVE_TOTAL_MAX_BYTES: u64 = INACTIVE_SMALL_MAX_BYTES + INACTIVE_MAIN_MAX_BYTES;

/// Tighter inactive GPU texture budgets for `VelloGpuSceneSink` (compute renderer maintains its
/// own internal image atlas in addition to external override textures).
#[allow(dead_code)]
pub(crate) const GPU_SINK_INACTIVE_SMALL_MAX_BYTES: u64 = INACTIVE_SMALL_MAX_BYTES / 2;
#[allow(dead_code)]
pub(crate) const GPU_SINK_INACTIVE_MAIN_MAX_BYTES: u64 = INACTIVE_MAIN_MAX_BYTES / 2;

/// Renders an inactive GPU image texture may stay cached before idle eviction (~3s at 60 fps).
#[allow(dead_code)]
pub(crate) const IDLE_EVICT_RENDERS: u64 = 180;

/// Ghost queue capacity (0 GPU bytes; tracks evicted Small keys for back-scroll promotion).
const GHOST_MAX_ENTRIES: usize = 256;

/// Minimum raw CPU byte size before background QOI compaction is considered.
#[allow(dead_code)]
pub(crate) const COLD_COMPACT_MIN_BYTES: usize = 64 * 1024;

// ---------------------------------------------------------------------------
// Viewport-Transition S3-FIFO Eviction Policy (keyed by `peniko::Blob::id()`)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum QueueKind {
    Active,
    Small,
    Main,
}

struct PolicyEntry {
    bytes: u64,
    queue: QueueKind,
    freq: u8,
    last_used_render: u64,
    ghost_revisit: bool,
}

#[allow(dead_code)]
pub(crate) struct VtS3FifoPolicy {
    entries: HashMap<u64, PolicyEntry>,
    active_ids: Vec<u64>,
    small_queue: VecDeque<u64>,
    main_queue: VecDeque<u64>,
    ghost_queue: VecDeque<u64>,
    ghost_set: HashMap<u64, ()>,
    small_bytes: u64,
    main_bytes: u64,
    small_cap: u64,
    main_cap: u64,
}

#[allow(dead_code)]
impl VtS3FifoPolicy {
    pub(crate) fn new(small_cap: u64, main_cap: u64) -> Self {
        Self {
            entries: HashMap::new(),
            active_ids: Vec::new(),
            small_queue: VecDeque::new(),
            main_queue: VecDeque::new(),
            ghost_queue: VecDeque::new(),
            ghost_set: HashMap::new(),
            small_bytes: 0,
            main_bytes: 0,
            small_cap,
            main_cap,
        }
    }

    pub(crate) fn inactive_bytes(&self) -> u64 {
        self.small_bytes.saturating_add(self.main_bytes)
    }

    /// Marks `id` active during `render_count` (moving it out of Small/Main if inactive).
    pub(crate) fn touch_active(&mut self, id: u64, bytes: u64, render_count: u64) {
        if let Some(entry) = self.entries.get_mut(&id) {
            let old_bytes = entry.bytes;
            entry.bytes = bytes;
            match entry.queue {
                QueueKind::Active => {
                    entry.last_used_render = render_count;
                }
                QueueKind::Small => {
                    self.small_bytes = self.small_bytes.saturating_sub(old_bytes);
                    entry.queue = QueueKind::Active;
                    entry.freq = entry.freq.saturating_add(1).min(3);
                    entry.last_used_render = render_count;
                    self.active_ids.push(id);
                }
                QueueKind::Main => {
                    self.main_bytes = self.main_bytes.saturating_sub(old_bytes);
                    entry.queue = QueueKind::Active;
                    entry.freq = entry.freq.saturating_add(1).min(3);
                    entry.last_used_render = render_count;
                    self.active_ids.push(id);
                }
            }
            return;
        }
        let ghost_revisit = self.ghost_set.remove(&id).is_some();
        self.entries.insert(
            id,
            PolicyEntry {
                bytes,
                queue: QueueKind::Active,
                freq: 0,
                last_used_render: render_count,
                ghost_revisit,
            },
        );
        self.active_ids.push(id);
    }

    /// Removes `id` from policy tracking (e.g. deterministic bitmap disposal).
    pub(crate) fn remove(&mut self, id: u64) {
        if let Some(entry) = self.entries.remove(&id) {
            match entry.queue {
                QueueKind::Active => {}
                QueueKind::Small => {
                    self.small_bytes = self.small_bytes.saturating_sub(entry.bytes);
                }
                QueueKind::Main => {
                    self.main_bytes = self.main_bytes.saturating_sub(entry.bytes);
                }
            }
        }
        self.ghost_set.remove(&id);
    }

    pub(crate) fn clear(&mut self) {
        self.entries.clear();
        self.active_ids.clear();
        self.small_queue.clear();
        self.main_queue.clear();
        self.ghost_queue.clear();
        self.ghost_set.clear();
        self.small_bytes = 0;
        self.main_bytes = 0;
    }

    /// Transitions entries not used in `render_count` (and not pinned by any live scene) from
    /// Active into Small/Main, then enforces Small, Main, and idle budgets.
    pub(crate) fn end_render_and_collect_evictions(
        &mut self,
        render_count: u64,
        is_pinned: impl Fn(u64) -> bool,
        evicted_out: &mut Vec<u64>,
    ) {
        let mut still_active = Vec::with_capacity(self.active_ids.len());
        let old_active = std::mem::take(&mut self.active_ids);
        for id in old_active {
            let Some(entry) = self.entries.get_mut(&id) else {
                continue;
            };
            if entry.queue != QueueKind::Active {
                continue;
            }
            if entry.last_used_render >= render_count || is_pinned(id) {
                still_active.push(id);
                continue;
            }
            if entry.ghost_revisit || entry.freq > 0 {
                entry.queue = QueueKind::Main;
                entry.ghost_revisit = false;
                self.main_bytes = self.main_bytes.saturating_add(entry.bytes);
                self.main_queue.push_back(id);
            } else {
                entry.queue = QueueKind::Small;
                self.small_bytes = self.small_bytes.saturating_add(entry.bytes);
                self.small_queue.push_back(id);
            }
        }
        self.active_ids = still_active;

        // 1. Enforce Small FIFO cap (one-hit scan absorber).
        while self.small_bytes > self.small_cap {
            let Some(id) = self.small_queue.pop_front() else {
                self.small_bytes = 0;
                break;
            };
            let Some(entry) = self.entries.get_mut(&id) else {
                continue;
            };
            if entry.queue != QueueKind::Small {
                continue;
            }
            if is_pinned(id) {
                self.small_bytes = self.small_bytes.saturating_sub(entry.bytes);
                entry.queue = QueueKind::Active;
                self.active_ids.push(id);
                continue;
            }
            let bytes = entry.bytes;
            self.small_bytes = self.small_bytes.saturating_sub(bytes);
            if entry.freq > 0 {
                entry.freq = entry.freq.saturating_sub(1);
                entry.queue = QueueKind::Main;
                self.main_bytes = self.main_bytes.saturating_add(bytes);
                self.main_queue.push_back(id);
            } else {
                self.entries.remove(&id);
                self.record_ghost(id);
                evicted_out.push(id);
            }
        }

        // 2. Enforce Main FIFO cap (frequency-gated clock).
        while self.main_bytes > self.main_cap {
            let Some(id) = self.main_queue.pop_front() else {
                self.main_bytes = 0;
                break;
            };
            let Some(entry) = self.entries.get_mut(&id) else {
                continue;
            };
            if entry.queue != QueueKind::Main {
                continue;
            }
            if is_pinned(id) {
                self.main_bytes = self.main_bytes.saturating_sub(entry.bytes);
                entry.queue = QueueKind::Active;
                self.active_ids.push(id);
                continue;
            }
            if entry.freq > 0 {
                entry.freq -= 1;
                self.main_queue.push_back(id);
            } else {
                let bytes = entry.bytes;
                self.main_bytes = self.main_bytes.saturating_sub(bytes);
                self.entries.remove(&id);
                evicted_out.push(id);
            }
        }

        // 3. Bounded idle lifetime eviction (~3s at 60 fps).
        self.evict_idle(render_count, &is_pinned, evicted_out);
    }

    fn evict_idle(&mut self, render_count: u64, is_pinned: &impl Fn(u64) -> bool, evicted_out: &mut Vec<u64>) {
        let mut s_remaining = self.small_queue.len();
        while s_remaining > 0 {
            s_remaining -= 1;
            let Some(id) = self.small_queue.pop_front() else {
                break;
            };
            let Some(entry) = self.entries.get(&id) else {
                continue;
            };
            if entry.queue != QueueKind::Small {
                continue;
            }
            if !is_pinned(id) && render_count.saturating_sub(entry.last_used_render) >= IDLE_EVICT_RENDERS {
                let bytes = entry.bytes;
                self.small_bytes = self.small_bytes.saturating_sub(bytes);
                self.entries.remove(&id);
                self.record_ghost(id);
                evicted_out.push(id);
            } else {
                self.small_queue.push_back(id);
            }
        }

        let mut m_remaining = self.main_queue.len();
        while m_remaining > 0 {
            m_remaining -= 1;
            let Some(id) = self.main_queue.pop_front() else {
                break;
            };
            let Some(entry) = self.entries.get(&id) else {
                continue;
            };
            if entry.queue != QueueKind::Main {
                continue;
            }
            if !is_pinned(id) && render_count.saturating_sub(entry.last_used_render) >= IDLE_EVICT_RENDERS {
                let bytes = entry.bytes;
                self.main_bytes = self.main_bytes.saturating_sub(bytes);
                self.entries.remove(&id);
                evicted_out.push(id);
            } else {
                self.main_queue.push_back(id);
            }
        }
    }

    fn record_ghost(&mut self, id: u64) {
        if self.ghost_set.contains_key(&id) {
            return;
        }
        while self.ghost_queue.len() >= GHOST_MAX_ENTRIES {
            if let Some(old) = self.ghost_queue.pop_front() {
                self.ghost_set.remove(&old);
            }
        }
        self.ghost_queue.push_back(id);
        self.ghost_set.insert(id, ());
    }
}

// ---------------------------------------------------------------------------
// Adaptive 2D Shelf Texture Atlas with 1px Extruded Border Halos
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) struct AtlasAlloc {
    pub page_id: u64,
    pub shelf_idx: usize,
    /// Inner pixel origin (after the 1px left/top extruded halo).
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[allow(dead_code)]
impl AtlasAlloc {
    /// Returns the `TextureId` raw value for this atlas page (disjoint from Blob & DeviceTexture IDs).
    #[inline]
    pub(crate) fn page_texture_id(&self) -> u64 {
        ATLAS_PAGE_TEXTURE_ID_BASE | self.page_id
    }
}

struct AtlasShelf {
    y: u32,
    height: u32,
    next_x: u32,
    /// Coalesced freed horizontal `(slot_x, slot_w)` spans inside this shelf.
    free_spans: Vec<(u32, u32)>,
}

impl AtlasShelf {
    #[inline]
    fn can_fit(&self, slot_w: u32, page_dim: u32) -> bool {
        self.free_spans.iter().any(|&(_, w)| w >= slot_w)
            || self.next_x.saturating_add(slot_w) <= page_dim
    }

    fn try_alloc(&mut self, slot_w: u32, page_dim: u32) -> Option<u32> {
        let mut best: Option<(usize, u32)> = None;
        for (idx, &(_, w)) in self.free_spans.iter().enumerate() {
            if w >= slot_w && best.is_none_or(|(_, bw)| w < bw) {
                best = Some((idx, w));
            }
        }
        if let Some((idx, span_w)) = best {
            let (x, _) = self.free_spans[idx];
            if span_w == slot_w {
                self.free_spans.remove(idx);
            } else {
                self.free_spans[idx] = (x + slot_w, span_w - slot_w);
            }
            return Some(x);
        }
        if self.next_x.saturating_add(slot_w) <= page_dim {
            let x = self.next_x;
            self.next_x += slot_w;
            return Some(x);
        }
        None
    }

    fn free_span(&mut self, x: u32, w: u32) {
        self.free_spans.push((x, w));
        use ferroui_system::collections::SharedSort;
        self.free_spans.sort_shared_by_key(|&(sx, _)| sx);
        let mut write = 0usize;
        for i in 0..self.free_spans.len() {
            let span = self.free_spans[i];
            if write > 0 {
                let prev = &mut self.free_spans[write - 1];
                if prev.0 + prev.1 == span.0 {
                    prev.1 += span.1;
                    continue;
                }
            }
            self.free_spans[write] = span;
            write += 1;
        }
        self.free_spans.truncate(write);
        while let Some(&(sx, sw)) = self.free_spans.last() {
            if sx + sw == self.next_x {
                self.next_x = sx;
                self.free_spans.pop();
            } else {
                break;
            }
        }
    }
}

struct AtlasPage {
    page_id: u64,
    dim: u32,
    shelves: Vec<AtlasShelf>,
    next_y: u32,
    live_count: usize,
}

impl AtlasPage {
    fn new(page_id: u64, dim: u32) -> Self {
        Self { page_id, dim, shelves: Vec::new(), next_y: 0, live_count: 0 }
    }

    fn try_allocate(&mut self, width: u32, height: u32) -> Option<AtlasAlloc> {
        let slot_w = width.checked_add(2 * ATLAS_HALO)?;
        let slot_h = height.checked_add(2 * ATLAS_HALO)?;
        if slot_w > self.dim || slot_h > self.dim {
            return None;
        }

        // Best-height-fit shelf (within 2x vertical slack to minimize waste).
        let mut best_idx = None;
        let mut best_slack = u32::MAX;
        for (idx, shelf) in self.shelves.iter().enumerate() {
            if slot_h <= shelf.height && shelf.height <= slot_h.saturating_mul(2) && shelf.can_fit(slot_w, self.dim) {
                let slack = shelf.height - slot_h;
                if slack < best_slack {
                    best_slack = slack;
                    best_idx = Some(idx);
                }
            }
        }
        if let Some(idx) = best_idx {
            let shelf = &mut self.shelves[idx];
            if let Some(slot_x) = shelf.try_alloc(slot_w, self.dim) {
                let x = slot_x + ATLAS_HALO;
                let y = shelf.y + ATLAS_HALO;
                self.live_count += 1;
                return Some(AtlasAlloc { page_id: self.page_id, shelf_idx: idx, x, y, width, height });
            }
        }

        // Open a new shelf if vertical space remains.
        if self.next_y + slot_h <= self.dim {
            let y = self.next_y;
            self.next_y += slot_h;
            let shelf_idx = self.shelves.len();
            self.shelves.push(AtlasShelf { y, height: slot_h, next_x: slot_w, free_spans: Vec::new() });
            self.live_count += 1;
            return Some(AtlasAlloc {
                page_id: self.page_id,
                shelf_idx,
                x: ATLAS_HALO,
                y: y + ATLAS_HALO,
                width,
                height,
            });
        }

        None
    }
}

#[allow(dead_code)]
pub(crate) struct ShelfAtlas {
    pages: HashMap<u64, AtlasPage>,
    page_order: Vec<u64>,
    next_page_id: u64,
}

#[allow(dead_code)]
impl ShelfAtlas {
    pub(crate) fn new() -> Self {
        Self { pages: HashMap::new(), page_order: Vec::new(), next_page_id: 1 }
    }

    #[inline]
    pub(crate) fn can_pack(width: u32, height: u32, max_texture_dim: u32) -> bool {
        width > 0
            && height > 0
            && width <= ATLAS_TILE_MAX_DIM
            && height <= ATLAS_TILE_MAX_DIM
            && max_texture_dim >= ATLAS_SMALL_PAGE_DIM
            && width + 2 * ATLAS_HALO <= max_texture_dim
            && height + 2 * ATLAS_HALO <= max_texture_dim
    }

    /// Allocates a tile slot, returning `(alloc, Some(new_page_dim))` if a new GPU page must be
    /// created with `alloc.page_id`.
    pub(crate) fn allocate(&mut self, width: u32, height: u32, max_texture_dim: u32) -> Option<(AtlasAlloc, Option<u32>)> {
        if !Self::can_pack(width, height, max_texture_dim) {
            return None;
        }
        for &page_id in &self.page_order {
            if let Some(page) = self.pages.get_mut(&page_id) {
                if let Some(alloc) = page.try_allocate(width, height) {
                    return Some((alloc, None));
                }
            }
        }
        let dim = if self.pages.is_empty()
            && width + 2 * ATLAS_HALO <= ATLAS_SMALL_PAGE_DIM
            && height + 2 * ATLAS_HALO <= ATLAS_SMALL_PAGE_DIM
        {
            ATLAS_SMALL_PAGE_DIM
        } else if max_texture_dim >= ATLAS_LARGE_PAGE_DIM {
            ATLAS_LARGE_PAGE_DIM
        } else {
            ATLAS_SMALL_PAGE_DIM
        };
        let page_id = self.next_page_id;
        self.next_page_id = self.next_page_id.wrapping_add(1).max(1);
        let mut page = AtlasPage::new(page_id, dim);
        let alloc = page.try_allocate(width, height)?;
        self.pages.insert(page_id, page);
        self.page_order.push(page_id);
        Some((alloc, Some(dim)))
    }

    /// Releases a previously allocated tile, coalescing its horizontal span for reuse and
    /// returning `Some(page_id)` when that page is now completely empty.
    pub(crate) fn free(&mut self, alloc: AtlasAlloc) -> Option<u64> {
        let page = self.pages.get_mut(&alloc.page_id)?;
        if let Some(shelf) = page.shelves.get_mut(alloc.shelf_idx) {
            let slot_x = alloc.x.saturating_sub(ATLAS_HALO);
            let slot_w = alloc.width.saturating_add(2 * ATLAS_HALO);
            shelf.free_span(slot_x, slot_w);
        }
        page.live_count = page.live_count.saturating_sub(1);
        if page.live_count == 0 {
            self.pages.remove(&alloc.page_id);
            self.page_order.retain(|&id| id != alloc.page_id);
            Some(alloc.page_id)
        } else {
            None
        }
    }

    pub(crate) fn page_count(&self) -> usize {
        self.pages.len()
    }

    pub(crate) fn total_bytes(&self) -> u64 {
        self.pages.values().map(|p| u64::from(p.dim) * u64::from(p.dim) * 4).sum()
    }

    pub(crate) fn clear(&mut self) {
        self.pages.clear();
        self.page_order.clear();
    }
}

// ---------------------------------------------------------------------------
// Lossless QOI Codec (Zero Dependencies, 0 ms Render-Thread Background Compaction)
// ---------------------------------------------------------------------------

const QOI_OP_INDEX: u8 = 0x00;
const QOI_OP_DIFF: u8 = 0x40;
const QOI_OP_LUMA: u8 = 0x80;
const QOI_OP_RUN: u8 = 0xC0;
const QOI_OP_RGB: u8 = 0xFE;
const QOI_OP_RGBA: u8 = 0xFF;

#[inline]
fn qoi_hash(p: [u8; 4]) -> usize {
    (usize::from(p[0]) * 3 + usize::from(p[1]) * 5 + usize::from(p[2]) * 7 + usize::from(p[3]) * 11) & 63
}

/// Encodes 4-byte-per-pixel RGBA8/BGRA8 data using lossless QOI, returning `Some(bytes)` only
/// when the compressed output is at most 75% of the raw byte length.
pub(crate) fn qoi_encode_if_smaller(raw: &[u8]) -> Option<Vec<u8>> {
    if raw.len() < 4 || raw.len() % 4 != 0 {
        return None;
    }
    let max_accepted = (raw.len() * 3) / 4;
    let mut out = Vec::with_capacity((raw.len() / 3).min(max_accepted).max(64));
    let mut index = [[0u8; 4]; 64];
    let mut prev = [0u8, 0u8, 0u8, 255u8];
    let mut run: u8 = 0;

    let pixel_count = raw.len() / 4;
    for (i, chunk) in raw.chunks_exact(4).enumerate() {
        let px = [chunk[0], chunk[1], chunk[2], chunk[3]];
        if px == prev {
            run += 1;
            if run == 62 || i + 1 == pixel_count {
                out.push(QOI_OP_RUN | (run - 1));
                run = 0;
            }
            continue;
        }
        if run > 0 {
            out.push(QOI_OP_RUN | (run - 1));
            run = 0;
        }
        let hash = qoi_hash(px);
        if index[hash] == px {
            out.push(QOI_OP_INDEX | (hash as u8));
        } else {
            index[hash] = px;
            if px[3] == prev[3] {
                let vr = px[0].wrapping_sub(prev[0]) as i8;
                let vg = px[1].wrapping_sub(prev[1]) as i8;
                let vb = px[2].wrapping_sub(prev[2]) as i8;
                let vg_r = vr.wrapping_sub(vg);
                let vg_b = vb.wrapping_sub(vg);
                if (-2..=1).contains(&vr) && (-2..=1).contains(&vg) && (-2..=1).contains(&vb) {
                    out.push(QOI_OP_DIFF | (((vr + 2) as u8) << 4) | (((vg + 2) as u8) << 2) | ((vb + 2) as u8));
                } else if (-32..=31).contains(&vg) && (-8..=7).contains(&vg_r) && (-8..=7).contains(&vg_b) {
                    out.push(QOI_OP_LUMA | ((vg + 32) as u8));
                    out.push((((vg_r + 8) as u8) << 4) | ((vg_b + 8) as u8));
                } else {
                    out.push(QOI_OP_RGB);
                    out.extend_from_slice(&px[..3]);
                }
            } else {
                out.push(QOI_OP_RGBA);
                out.extend_from_slice(&px);
            }
        }
        prev = px;
        if out.len() > max_accepted {
            return None;
        }
    }
    if out.len() <= max_accepted {
        out.shrink_to_fit();
        Some(out)
    } else {
        None
    }
}

/// Decodes a QOI payload produced by [`qoi_encode_if_smaller`] back into `expected_len` raw bytes.
pub(crate) fn qoi_decode(encoded: &[u8], expected_len: usize) -> Option<Vec<u8>> {
    if expected_len % 4 != 0 {
        return None;
    }
    let mut out = vec![0u8; expected_len];
    let mut index = [[0u8; 4]; 64];
    let mut px = [0u8, 0u8, 0u8, 255u8];
    let mut pos = 0usize;
    let mut run: usize = 0;

    for dst in out.chunks_exact_mut(4) {
        if run > 0 {
            run -= 1;
            dst.copy_from_slice(&px);
            continue;
        }
        let b1 = *encoded.get(pos)?;
        pos += 1;
        if b1 == QOI_OP_RGB {
            px[0] = *encoded.get(pos)?;
            px[1] = *encoded.get(pos + 1)?;
            px[2] = *encoded.get(pos + 2)?;
            pos += 3;
        } else if b1 == QOI_OP_RGBA {
            px[0] = *encoded.get(pos)?;
            px[1] = *encoded.get(pos + 1)?;
            px[2] = *encoded.get(pos + 2)?;
            px[3] = *encoded.get(pos + 3)?;
            pos += 4;
        } else {
            match b1 & 0xC0 {
                QOI_OP_INDEX => {
                    px = index[(b1 & 0x3F) as usize];
                }
                QOI_OP_DIFF => {
                    px[0] = px[0].wrapping_add(((b1 >> 4) & 0x03).wrapping_sub(2));
                    px[1] = px[1].wrapping_add(((b1 >> 2) & 0x03).wrapping_sub(2));
                    px[2] = px[2].wrapping_add((b1 & 0x03).wrapping_sub(2));
                }
                QOI_OP_LUMA => {
                    let b2 = *encoded.get(pos)?;
                    pos += 1;
                    let vg = (b1 & 0x3F).wrapping_sub(32);
                    px[0] = px[0].wrapping_add(vg.wrapping_sub(8).wrapping_add((b2 >> 4) & 0x0F));
                    px[1] = px[1].wrapping_add(vg);
                    px[2] = px[2].wrapping_add(vg.wrapping_sub(8).wrapping_add(b2 & 0x0F));
                }
                QOI_OP_RUN => {
                    run = (b1 & 0x3F) as usize;
                }
                _ => unreachable!(),
            }
        }
        index[qoi_hash(px)] = px;
        dst.copy_from_slice(&px);
    }
    Some(out)
}

// ---------------------------------------------------------------------------
// Pure-CPU Separable Pre-Filtered Resampler (Zero RenderContext / GPU Overhead)
// ---------------------------------------------------------------------------

#[inline]
fn mitchell(x: f64) -> f64 {
    let ax = x.abs();
    if ax < 1.0 {
        ((7.0 / 6.0) * ax - 2.0) * ax * ax + (8.0 / 9.0)
    } else if ax < 2.0 {
        (((-7.0 / 18.0) * ax + 2.0) * ax - (10.0 / 3.0)) * ax + (16.0 / 9.0)
    } else {
        0.0
    }
}

#[inline]
fn tent(x: f64) -> f64 {
    (1.0 - x.abs()).max(0.0)
}

struct TapWeights {
    start: usize,
    weights: Vec<f32>,
}

fn build_taps(src_len: usize, dst_len: usize, cubic: bool, prefilter: bool) -> Vec<TapWeights> {
    let scale = dst_len as f64 / src_len as f64;
    let inv_scale = 1.0 / scale;
    let filter_scale = if prefilter && scale < 1.0 { inv_scale } else { 1.0 };
    let base_radius = if cubic { 2.0 } else { 1.0 };
    let support = base_radius * filter_scale;

    let mut taps = Vec::with_capacity(dst_len);
    for dst in 0..dst_len {
        let center = (dst as f64 + 0.5) * inv_scale - 0.5;
        let left = (center - support).floor().max(0.0) as usize;
        let right = (center + support).ceil().min((src_len - 1) as f64) as usize;
        let mut weights = Vec::with_capacity(right - left + 1);
        let mut sum = 0.0f64;
        for src in left..=right {
            let d = (src as f64 - center) / filter_scale;
            let w = if cubic { mitchell(d) } else { tent(d) };
            weights.push(w as f32);
            sum += w;
        }
        if sum.abs() > 1e-12 {
            let inv = (1.0 / sum) as f32;
            for w in &mut weights {
                *w *= inv;
            }
        } else if !weights.is_empty() {
            weights[0] = 1.0;
        }
        taps.push(TapWeights { start: left, weights });
    }
    taps
}

/// Pure-CPU separable pre-filtered premultiplied RGBA8 resampler used by `scale_image` so
/// `ImmutableBitmap::resized` and `decode_bitmap_to_size` allocate zero `VelloCpuSceneSink`
/// / `RenderContext` buffers or worker threads.
pub(crate) fn resample_rgba_premul(
    src: &[u8],
    src_w: usize,
    src_h: usize,
    dst_w: usize,
    dst_h: usize,
    mode: BitmapInterpolationMode,
) -> Vec<u8> {
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
        return Vec::new();
    }
    if src_w == dst_w && src_h == dst_h {
        return src[..src_w * src_h * 4].to_vec();
    }
    if mode == BitmapInterpolationMode::None {
        let mut out = vec![0u8; dst_w * dst_h * 4];
        for y in 0..dst_h {
            let sy = ((y as f64 + 0.5) * src_h as f64 / dst_h as f64).floor().clamp(0.0, (src_h - 1) as f64) as usize;
            let src_row = &src[sy * src_w * 4..(sy + 1) * src_w * 4];
            let dst_row = &mut out[y * dst_w * 4..(y + 1) * dst_w * 4];
            for x in 0..dst_w {
                let sx = ((x as f64 + 0.5) * src_w as f64 / dst_w as f64).floor().clamp(0.0, (src_w - 1) as f64) as usize;
                dst_row[x * 4..x * 4 + 4].copy_from_slice(&src_row[sx * 4..sx * 4 + 4]);
            }
        }
        return out;
    }

    let cubic = matches!(mode, BitmapInterpolationMode::HighQuality | BitmapInterpolationMode::Unspecified);
    let prefilter = mode != BitmapInterpolationMode::LowQuality;
    let x_taps = build_taps(src_w, dst_w, cubic, prefilter);
    let y_taps = build_taps(src_h, dst_h, cubic, prefilter);

    // Horizontal pass: `src_h x dst_w` in f32 premultiplied channels.
    let mut horiz = vec![0.0f32; src_h * dst_w * 4];
    for y in 0..src_h {
        let src_row = &src[y * src_w * 4..(y + 1) * src_w * 4];
        let h_row = &mut horiz[y * dst_w * 4..(y + 1) * dst_w * 4];
        for (x, tap) in x_taps.iter().enumerate() {
            let mut acc = [0.0f32; 4];
            for (k, &w) in tap.weights.iter().enumerate() {
                let idx = (tap.start + k) * 4;
                acc[0] += src_row[idx] as f32 * w;
                acc[1] += src_row[idx + 1] as f32 * w;
                acc[2] += src_row[idx + 2] as f32 * w;
                acc[3] += src_row[idx + 3] as f32 * w;
            }
            let out_idx = x * 4;
            h_row[out_idx..out_idx + 4].copy_from_slice(&acc);
        }
    }

    // Vertical pass: `dst_h x dst_w` -> u8 premultiplied RGBA8 (clamped so RGB <= A).
    let mut out = vec![0u8; dst_w * dst_h * 4];
    for (y, tap) in y_taps.iter().enumerate() {
        let dst_row = &mut out[y * dst_w * 4..(y + 1) * dst_w * 4];
        for x in 0..dst_w {
            let mut acc = [0.0f32; 4];
            for (k, &w) in tap.weights.iter().enumerate() {
                let idx = ((tap.start + k) * dst_w + x) * 4;
                acc[0] += horiz[idx] * w;
                acc[1] += horiz[idx + 1] * w;
                acc[2] += horiz[idx + 2] * w;
                acc[3] += horiz[idx + 3] * w;
            }
            let a = acc[3].round().clamp(0.0, 255.0) as u8;
            let r = acc[0].round().clamp(0.0, f32::from(a)) as u8;
            let g = acc[1].round().clamp(0.0, f32::from(a)) as u8;
            let b = acc[2].round().clamp(0.0, f32::from(a)) as u8;
            let idx = x * 4;
            dst_row[idx] = r;
            dst_row[idx + 1] = g;
            dst_row[idx + 2] = b;
            dst_row[idx + 3] = a;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vello_vt_s3_fifo_forward_scan_bounded_by_small_cap() {
        let mut policy = VtS3FifoPolicy::new(4 * 1024 * 1024, 12 * 1024 * 1024);
        let mut evicted = Vec::new();
        for render in 1..=64u64 {
            policy.touch_active(render, 1024 * 1024, render);
            evicted.clear();
            policy.end_render_and_collect_evictions(render, |_| false, &mut evicted);
            assert!(policy.inactive_bytes() <= 4 * 1024 * 1024);
        }
    }

    #[test]
    fn vello_vt_s3_fifo_pinned_entries_never_evicted() {
        let mut policy = VtS3FifoPolicy::new(1024 * 1024, 2 * 1024 * 1024);
        policy.touch_active(10, 2 * 1024 * 1024, 1);
        let mut evicted = Vec::new();
        policy.end_render_and_collect_evictions(2, |id| id == 10, &mut evicted);
        assert!(evicted.is_empty(), "pinned scene entry must not be evicted");
    }

    #[test]
    fn vello_shelf_atlas_packs_power_of_two_tiles_and_frees_empty_page() {
        let mut atlas = ShelfAtlas::new();
        let mut allocs = Vec::new();
        for _ in 0..4 {
            let (alloc, _) = atlas.allocate(256, 256, 4096).expect("256x256 fits in 576x576");
            allocs.push(alloc);
        }
        assert_eq!(atlas.page_count(), 1, "4x 256x256 with 1px halos pack into one 576x576 page");
        assert!(allocs[0].page_texture_id() >= ATLAS_PAGE_TEXTURE_ID_BASE);
        assert!(allocs[0].page_texture_id() < (1u64 << 63));
        // Free two tiles on the same page and reallocate 32 replacements: coalesced free_spans
        // must keep everything packed in the single 576x576 page with zero extra page growth.
        for _ in 0..16 {
            let freed_a = allocs.remove(0);
            let freed_b = allocs.remove(0);
            assert!(atlas.free(freed_a).is_none());
            assert!(atlas.free(freed_b).is_none());
            let (re_a, new_a) = atlas.allocate(256, 256, 4096).expect("reuses freed slot A");
            let (re_b, new_b) = atlas.allocate(256, 256, 4096).expect("reuses freed slot B");
            assert!(new_a.is_none() && new_b.is_none(), "must reuse freed spans instead of growing pages");
            assert_eq!(atlas.page_count(), 1);
            allocs.push(re_a);
            allocs.push(re_b);
        }
        for (idx, alloc) in allocs.into_iter().enumerate() {
            let freed = atlas.free(alloc);
            if idx < 3 {
                assert!(freed.is_none());
            } else {
                assert!(freed.is_some());
            }
        }
        assert_eq!(atlas.page_count(), 0);
        assert_eq!(atlas.total_bytes(), 0);
    }

    #[test]
    fn vello_qoi_roundtrip_and_cpu_resampler_preserve_quality() {
        let mut raw = vec![0u8; 64 * 64 * 4];
        for y in 0..64 {
            for x in 0..64 {
                let i = (y * 64 + x) * 4;
                raw[i] = ((x / 8) * 32) as u8;
                raw[i + 1] = ((y / 8) * 32) as u8;
                raw[i + 2] = 180;
                raw[i + 3] = 255;
            }
        }
        let enc = qoi_encode_if_smaller(&raw).expect("structured tile compresses well");
        assert!(enc.len() * 4 <= raw.len() * 3);
        let dec = qoi_decode(&enc, raw.len()).expect("qoi decode");
        assert_eq!(dec, raw);

        let solid = vec![200u8, 100, 50, 255].repeat(32 * 32);
        let down = resample_rgba_premul(&solid, 32, 32, 16, 16, BitmapInterpolationMode::HighQuality);
        assert_eq!(down.len(), 16 * 16 * 4);
        assert_eq!(&down[0..4], &[200, 100, 50, 255]);
    }
}
