//! GPUI-inspired hard-capped LRU memory budgets for ProGPU caches (Modernization Track 5).
//!
//! Enforces:
//! - 64 MiB ceiling on inactive cached image textures (`MAX_INACTIVE_IMAGE_ATLAS_BYTES`),
//!   evicting oldest-first by `last_used_tick`.
//! - Standalone un-atlased handling for images larger than 512 px on either side
//!   (`STANDALONE_IMAGE_THRESHOLD_PX`), flagged to evict promptly on idle once unmounted.
//! - 32,768-entry generational LRU shelf cap on cached glyph outlines (`MAX_GLYPH_CACHE_ENTRIES`).
//! - `#889` idle burst compaction shrinking excess pooled scene builders and effect textures.

use std::collections::HashMap;
use std::hash::{BuildHasher, Hash};
use std::sync::atomic::{AtomicU64, Ordering};

/// Hard ceiling (64 MiB) on inactive uploaded bitmap/atlas GPU bytes.
#[allow(dead_code)]
pub(crate) const MAX_INACTIVE_IMAGE_ATLAS_BYTES: u64 = 64 * 1024 * 1024;

/// Images with either dimension strictly above 512 px are treated as standalone textures
/// that evict promptly when inactive instead of pinning atlas/cache residency.
#[allow(dead_code)]
pub(crate) const STANDALONE_IMAGE_THRESHOLD_PX: u32 = 512;

/// Hard entry ceiling for cached glyph outlines per variation instance (generational LRU).
pub(crate) const MAX_GLYPH_CACHE_ENTRIES: usize = 32_768;

/// Hard entry ceiling for decoded `sbix`/`CBDT` color bitmap glyphs per face.
pub(crate) const MAX_COLOR_BITMAP_GLYPH_ENTRIES: usize = 4_096;

/// Maximum pooled `SceneBuilder`s retained across idle ticks (`#889` burst compaction).
pub(crate) const IDLE_KEPT_SCENES: usize = 2;

/// Minimum tick age before an unreferenced standalone (`> 512 px`) texture is evicted on idle.
#[allow(dead_code)]
pub(crate) const IDLE_STANDALONE_AGE_TICKS: u64 = 2;

static GLYPH_GENERATION: AtomicU64 = AtomicU64::new(1);

/// Monotonic touch tick for generational LRU glyph outline entries.
#[inline]
pub(crate) fn next_glyph_generation() -> u64 {
    GLYPH_GENERATION.fetch_add(1, Ordering::Relaxed)
}

/// Returns `true` when an image exceeds the 512 px atlas threshold and should use a
/// standalone un-atlased texture evicted promptly on idle/unmount.
#[allow(dead_code)]
#[inline]
pub(crate) fn is_standalone_image(width: u32, height: u32) -> bool {
    width > STANDALONE_IMAGE_THRESHOLD_PX || height > STANDALONE_IMAGE_THRESHOLD_PX
}

/// Generational LRU entry pairing a last-touched generation with a cached payload.
pub(crate) struct LruEntry<V> {
    pub(crate) last_used_gen: AtomicU64,
    pub(crate) value: V,
}

impl<V> LruEntry<V> {
    #[inline]
    pub(crate) fn new(value: V) -> Self {
        Self { last_used_gen: AtomicU64::new(next_glyph_generation()), value }
    }

    #[inline]
    pub(crate) fn touch(&self) {
        self.last_used_gen.store(next_glyph_generation(), Ordering::Relaxed);
    }
}

/// Enforces `max_entries` on a generational LRU map by evicting the oldest 25% of entries
/// whenever capacity is exceeded. Returns the number of evicted entries.
pub(crate) fn evict_lru_to_cap<K, V, S>(map: &mut HashMap<K, LruEntry<V>, S>, max_entries: usize) -> usize
where
    K: Copy + Eq + Hash,
    S: BuildHasher,
{
    if map.len() <= max_entries {
        return 0;
    }
    let target = (max_entries * 3) / 4;
    let to_remove = map.len().saturating_sub(target);
    if to_remove == 0 {
        return 0;
    }
    let mut ages: Vec<(u64, K)> = map
        .iter()
        .map(|(&k, entry)| (entry.last_used_gen.load(Ordering::Relaxed), k))
        .collect();
    if to_remove < ages.len() {
        ages.select_nth_unstable_by_key(to_remove, |&(gen_id, _)| gen_id);
    }
    let mut evicted = 0;
    for &(_, key) in ages.iter().take(to_remove) {
        if map.remove(&key).is_some() {
            evicted += 1;
        }
    }
    evicted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standalone_threshold_triggers_above_512_px() {
        assert!(!is_standalone_image(512, 512));
        assert!(is_standalone_image(513, 64));
        assert!(is_standalone_image(64, 513));
    }

    #[test]
    fn generational_lru_evicts_oldest_quarter_and_preserves_hot_entries() {
        let mut map: HashMap<u32, LruEntry<u32>> = HashMap::new();
        for i in 0..20u32 {
            map.insert(i, LruEntry::new(i * 10));
        }
        // Touch entry 0 so it becomes hottest and survives eviction.
        map.get(&0).unwrap().touch();

        let evicted = evict_lru_to_cap(&mut map, 16);
        assert_eq!(evicted, 8);
        assert_eq!(map.len(), 12);
        assert!(map.contains_key(&0), "recently touched entry must survive");
        assert!(!map.contains_key(&1), "oldest untouched entry must be evicted");
        assert!(map.contains_key(&19), "newest entry must survive");
    }
}
