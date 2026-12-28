//! Selective GPU subtree surface cache (`#821`, Modernization Track 5).
//!
//! Caches static `ServerCompositionVisual` subtrees whose recorded complexity exceeds
//! [`MIN_SUBTREE_PRIMITIVES`] and that have remained clean for at least [`MIN_SETTLED_FRAMES`]
//! consecutive frames inside a hard-capped 64 MiB LRU texture pool ([`MAX_SUBTREE_CACHE_BYTES`]).
//!
//! When an intersecting dirty rectangle forces a repaint over an otherwise unchanged complex
//! subtree (e.g., dense background chrome, cards, or charts behind an animated overlay), blitting
//! the cached GPU layer avoids replaying all descendant visuals and commands.

use crate::platform::{IDrawingContextImpl, IDrawingContextLayerImpl, LtrbRect};
use crate::{PixelSize, Rect};
use rustc_hash::FxHashMap;

/// Hard memory ceiling for cached offscreen subtree textures (64 MiB).
pub const MAX_SUBTREE_CACHE_BYTES: usize = 64 * 1024 * 1024;

/// Minimum consecutive clean frames before promoting a subtree to a cached surface.
pub const MIN_SETTLED_FRAMES: u64 = 3;

/// Minimum estimated primitive count for a subtree to justify an offscreen surface allocation.
pub const MIN_SUBTREE_PRIMITIVES: usize = 64;

/// Maximum single cached surface side in device pixels (avoids giant textures pinning the budget).
pub const MAX_CACHED_SURFACE_SIDE: i32 = 2048;

/// Cache key identifying a visual subtree (visual pointer identity + device scale bits).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SubtreeCacheKey {
    pub visual_id: usize,
    pub scale_bits: u64,
}

/// Eligibility tracking record for a candidate subtree.
#[derive(Clone, Copy, Debug, Default)]
struct CandidateState {
    clean_frames: u64,
    last_seen_frame: u64,
    primitive_estimate: usize,
}

struct CachedSubtreeEntry {
    layer: std::rc::Rc<dyn IDrawingContextLayerImpl>,
    bounds: LtrbRect,
    pixel_size: PixelSize,
    bytes: usize,
    last_used_frame: u64,
}

/// Diagnostics snapshot for tests and telemetry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SubtreeSurfaceCacheStats {
    pub cached_entries: usize,
    pub cached_bytes: usize,
    pub hits: u64,
    pub misses: u64,
    pub evictions: u64,
}

/// Hard-capped LRU pool of offscreen GPU surfaces for settled static visual subtrees (`#821`).
pub struct SubtreeSurfaceCache {
    max_bytes: usize,
    used_bytes: usize,
    current_frame: u64,
    entries: FxHashMap<SubtreeCacheKey, CachedSubtreeEntry>,
    candidates: FxHashMap<SubtreeCacheKey, CandidateState>,
    hits: u64,
    misses: u64,
    evictions: u64,
}

impl Default for SubtreeSurfaceCache {
    fn default() -> Self {
        Self::new(MAX_SUBTREE_CACHE_BYTES)
    }
}

impl SubtreeSurfaceCache {
    pub fn new(max_bytes: usize) -> Self {
        Self {
            max_bytes,
            used_bytes: 0,
            current_frame: 0,
            entries: FxHashMap::default(),
            candidates: FxHashMap::default(),
            hits: 0,
            misses: 0,
            evictions: 0,
        }
    }

    /// Advances the frame counter at the start of a compositor render pass.
    #[inline]
    pub fn begin_frame(&mut self) {
        self.current_frame = self.current_frame.wrapping_add(1);
    }

    #[inline]
    pub fn current_frame(&self) -> u64 {
        self.current_frame
    }

    #[inline]
    pub fn used_bytes(&self) -> usize {
        self.used_bytes
    }

    #[inline]
    pub fn max_bytes(&self) -> usize {
        self.max_bytes
    }

    pub fn stats(&self) -> SubtreeSurfaceCacheStats {
        SubtreeSurfaceCacheStats {
            cached_entries: self.entries.len(),
            cached_bytes: self.used_bytes,
            hits: self.hits,
            misses: self.misses,
            evictions: self.evictions,
        }
    }

    /// Marks `key` as dirty (invalidating any cached surface and resetting its settled counter).
    pub fn invalidate(&mut self, key: SubtreeCacheKey) {
        if let Some(entry) = self.entries.remove(&key) {
            self.used_bytes = self.used_bytes.saturating_sub(entry.bytes);
            entry.layer.dispose();
        }
        self.candidates.remove(&key);
    }

    /// Invalidates all entries belonging to `visual_id` across all scale factors.
    pub fn invalidate_visual(&mut self, visual_id: usize) {
        let keys: Vec<SubtreeCacheKey> =
            self.entries.keys().copied().filter(|k| k.visual_id == visual_id).collect();
        for key in keys {
            self.invalidate(key);
        }
        self.candidates.retain(|k, _| k.visual_id != visual_id);
    }

    /// Records a clean frame observation for `key` with `primitive_estimate`.
    /// Returns `true` when the subtree is eligible for surface caching (`>= MIN_SETTLED_FRAMES`
    /// clean frames and `>= MIN_SUBTREE_PRIMITIVES` primitives).
    pub fn note_clean_observation(
        &mut self,
        key: SubtreeCacheKey,
        primitive_estimate: usize,
        pixel_size: PixelSize,
    ) -> bool {
        if primitive_estimate < MIN_SUBTREE_PRIMITIVES
            || pixel_size.width <= 0
            || pixel_size.height <= 0
            || pixel_size.width > MAX_CACHED_SURFACE_SIDE
            || pixel_size.height > MAX_CACHED_SURFACE_SIDE
        {
            return false;
        }
        let estimated_bytes = Self::surface_bytes(pixel_size);
        if estimated_bytes > self.max_bytes {
            return false;
        }
        let frame = self.current_frame;
        let state = self.candidates.entry(key).or_default();
        if state.last_seen_frame != frame {
            state.clean_frames = state.clean_frames.saturating_add(1);
            state.last_seen_frame = frame;
        }
        state.primitive_estimate = primitive_estimate;
        state.clean_frames >= MIN_SETTLED_FRAMES
    }

    /// Attempts to draw a cached surface for `key` whose `bounds` and `pixel_size` match.
    /// Returns `true` on cache hit (and blits the cached surface onto `canvas`).
    pub fn try_draw(
        &mut self,
        key: SubtreeCacheKey,
        bounds: LtrbRect,
        pixel_size: PixelSize,
        canvas: &mut dyn IDrawingContextImpl,
    ) -> bool {
        if let Some(entry) = self.entries.get_mut(&key) {
            if !entry.layer.is_corrupted() && entry.bounds == bounds && entry.pixel_size == pixel_size {
                entry.last_used_frame = self.current_frame;
                self.hits += 1;
                let src = Rect::new(0.0, 0.0, pixel_size.width as f64, pixel_size.height as f64);
                let dst = bounds.to_rect();
                canvas.draw_bitmap(&*entry.layer, 1.0, src, dst);
                return true;
            }
        }
        self.misses += 1;
        false
    }

    /// Inserts or replaces a rendered offscreen surface for `key`, evicting oldest-used LRU entries
    /// first so resident bytes never exceed [`max_bytes`](Self::max_bytes).
    pub fn insert(
        &mut self,
        key: SubtreeCacheKey,
        bounds: LtrbRect,
        pixel_size: PixelSize,
        layer: std::rc::Rc<dyn IDrawingContextLayerImpl>,
    ) -> bool {
        let bytes = Self::surface_bytes(pixel_size);
        if bytes == 0 || bytes > self.max_bytes {
            layer.dispose();
            return false;
        }
        if let Some(old) = self.entries.remove(&key) {
            self.used_bytes = self.used_bytes.saturating_sub(old.bytes);
            old.layer.dispose();
        }
        self.evict_to_fit(bytes);
        self.used_bytes += bytes;
        self.entries.insert(
            key,
            CachedSubtreeEntry { layer, bounds, pixel_size, bytes, last_used_frame: self.current_frame },
        );
        true
    }

    /// Evicts entries untouched for at least `max_idle_frames` (called on `#889` idle rest or
    /// memory pressure). Returns the number of evicted surfaces.
    pub fn trim_inactive(&mut self, max_idle_frames: u64) -> usize {
        let current = self.current_frame;
        let stale: Vec<SubtreeCacheKey> = self
            .entries
            .iter()
            .filter(|(_, e)| current.saturating_sub(e.last_used_frame) >= max_idle_frames)
            .map(|(k, _)| *k)
            .collect();
        let count = stale.len();
        for key in stale {
            if let Some(entry) = self.entries.remove(&key) {
                self.used_bytes = self.used_bytes.saturating_sub(entry.bytes);
                entry.layer.dispose();
                self.evictions += 1;
            }
        }
        self.candidates.retain(|_, c| current.saturating_sub(c.last_seen_frame) < max_idle_frames.max(60));
        count
    }

    /// Releases every cached surface (e.g., device lost or critical memory pressure).
    pub fn clear(&mut self) {
        for (_, entry) in self.entries.drain() {
            entry.layer.dispose();
        }
        self.used_bytes = 0;
        self.candidates.clear();
    }

    fn evict_to_fit(&mut self, incoming_bytes: usize) {
        while self.used_bytes.saturating_add(incoming_bytes) > self.max_bytes {
            let Some((oldest_key, _)) = self
                .entries
                .iter()
                .min_by_key(|(_, e)| e.last_used_frame)
                .map(|(k, e)| (*k, e.last_used_frame))
            else {
                break;
            };
            if let Some(evicted) = self.entries.remove(&oldest_key) {
                self.used_bytes = self.used_bytes.saturating_sub(evicted.bytes);
                evicted.layer.dispose();
                self.evictions += 1;
            }
        }
    }

    #[inline]
    pub fn surface_bytes(size: PixelSize) -> usize {
        (size.width.max(0) as usize)
            .saturating_mul(size.height.max(0) as usize)
            .saturating_mul(4)
    }
}

impl Drop for SubtreeSurfaceCache {
    fn drop(&mut self) {
        self.clear();
    }
}

/// Computes the 8-bit vertical band visibility bitmask for `world_bounds` against horizontal
/// pixel strips `bands` (`#1364`). Bit `k` is set iff `world_bounds` overlaps `[top, bottom)` of
/// strip `k`.
#[inline]
pub fn compute_band_mask(world_bounds: LtrbRect, bands: &[(i32, i32)]) -> u8 {
    let mut mask = 0u8;
    let count = bands.len().min(8);
    for (idx, &(top, bottom)) in bands[..count].iter().enumerate() {
        if world_bounds.bottom > top as f64 && world_bounds.top < bottom as f64 {
            mask |= 1u8 << idx;
        }
    }
    mask
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rendering::testing::{DrawingLog, MockDrawingContextImpl};

    #[test]
    fn subtree_cache_promotes_after_three_clean_frames_and_enforces_lru_cap() {
        // Budget for 2 surfaces of 64x64 RGBA8 (16 KiB each = 32 KiB total).
        let mut cache = SubtreeSurfaceCache::new(32 * 1024);
        let size = PixelSize::new(64, 64);
        let bounds = LtrbRect::new(0.0, 0.0, 64.0, 64.0);
        let k1 = SubtreeCacheKey { visual_id: 1, scale_bits: 1.0f64.to_bits() };
        let k2 = SubtreeCacheKey { visual_id: 2, scale_bits: 1.0f64.to_bits() };
        let k3 = SubtreeCacheKey { visual_id: 3, scale_bits: 1.0f64.to_bits() };

        // Below threshold (< 64 primitives) never promotes.
        cache.begin_frame();
        assert!(!cache.note_clean_observation(k1, 16, size));

        // 3 consecutive clean frames with >= 64 primitives promotes.
        assert!(!cache.note_clean_observation(k1, 64, size));
        cache.begin_frame();
        assert!(!cache.note_clean_observation(k1, 64, size));
        cache.begin_frame();
        assert!(cache.note_clean_observation(k1, 64, size));

        let log = DrawingLog::new();
        let mut ctx = MockDrawingContextImpl::new(log.clone());
        let l1 = ctx.create_layer(size);
        let l2 = ctx.create_layer(size);
        let l3 = ctx.create_layer(size);

        assert!(cache.insert(k1, bounds, size, l1));
        cache.begin_frame();
        assert!(cache.insert(k2, bounds, size, l2));
        assert_eq!(cache.used_bytes(), 32 * 1024);

        // Touch k1 so k2 becomes LRU.
        cache.begin_frame();
        assert!(cache.try_draw(k1, bounds, size, &mut ctx));
        assert_eq!(cache.stats().hits, 1);

        // Inserting k3 evicts k2 (LRU), keeping k1 and k3 within 32 KiB cap.
        cache.begin_frame();
        assert!(cache.insert(k3, bounds, size, l3));
        assert_eq!(cache.used_bytes(), 32 * 1024);
        assert_eq!(cache.stats().evictions, 1);
        assert!(cache.try_draw(k1, bounds, size, &mut ctx));
        assert!(!cache.try_draw(k2, bounds, size, &mut ctx));
    }

    #[test]
    fn compute_band_mask_maps_world_y_ranges_to_8_bit_strips() {
        let bands = [(0, 250), (250, 500), (500, 750), (750, 1000)];
        assert_eq!(compute_band_mask(LtrbRect::new(0.0, 10.0, 100.0, 120.0), &bands), 0b0001);
        assert_eq!(compute_band_mask(LtrbRect::new(0.0, 200.0, 100.0, 300.0), &bands), 0b0011);
        assert_eq!(compute_band_mask(LtrbRect::new(0.0, 500.0, 100.0, 1000.0), &bands), 0b1100);
        assert_eq!(compute_band_mask(LtrbRect::new(0.0, 1000.0, 100.0, 1200.0), &bands), 0);
    }
}
