//! Retained flattened `kurbo::BezPath` cache keyed by the geometry and the linear part of its
//! transform to the device
//! (Modernization Track 5E).
//!
//! Avoids re-flattening immutable curved Bézier geometries on every draw call in Vello
//! CPU, Hybrid, and GPU modes while enforcing a hard 32 MiB LRU byte budget and
//! cooperating with [`MemoryTrimLevel`] eviction.

use ferroui_rendering_contracts::platform::MemoryTrimLevel;
use kurbo::{Affine, BezPath, PathEl};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// Hard ceiling (32 MiB) on retained flattened path segments per thread.
pub(crate) const MAX_FLATTENED_CACHE_BYTES: usize = 32 * 1024 * 1024;

/// Minimum curve segments before a path benefits from retained flattening cache.
/// Simple UI shapes (such as 4–8 curve rounded borders) stay on Vello's native flattener for
/// bit-exact anti-aliasing coverage and lower allocation overhead.
const MIN_CURVES_TO_CACHE: usize = 32;

struct CachedFlattenedPath {
    path: Rc<BezPath>,
    bytes: usize,
    last_used_tick: u64,
}

/// The geometry and the bits of the linear part of the transform it was flattened with.
type Key = (u64, [u64; 4]);

#[derive(Default)]
struct FlattenedCache {
    entries: HashMap<Key, CachedFlattenedPath>,
    total_bytes: usize,
    tick: u64,
}

ferroui_rendering_contracts::ferro_thread_local! {
    static FLATTENED_CACHE: RefCell<FlattenedCache> = RefCell::new(FlattenedCache::default());
}

/// Returns `true` if `path` contains at least [`MIN_CURVES_TO_CACHE`] Bézier curve elements.
#[inline]
pub(crate) fn should_cache_flattened(path: &BezPath) -> bool {
    let mut curves = 0usize;
    for el in path.elements() {
        if matches!(el, PathEl::QuadTo(..) | PathEl::CurveTo(..)) {
            curves += 1;
            if curves >= MIN_CURVES_TO_CACHE {
                return true;
            }
        }
    }
    false
}

/// Returns the cached lines of `path` under `linear`, a transform without a translation,
/// computing and caching them on first miss.
///
/// The lines are those the sinks and the cache of glyph outlines make of the path (the same
/// space and the same tolerance): an outline covers the same pixels drawn as text and as a
/// geometry, and a path the same ones below and above the limit of the cache.
pub(crate) fn get_or_flatten(geometry_key: u64, path: &BezPath, linear: Affine) -> Rc<BezPath> {
    let [a, b, c, d, _, _] = linear.as_coeffs();
    let key = (geometry_key, [a.to_bits(), b.to_bits(), c.to_bits(), d.to_bits()]);

    FLATTENED_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        cache.tick = cache.tick.wrapping_add(1);
        let tick = cache.tick;

        if let Some(entry) = cache.entries.get_mut(&key) {
            entry.last_used_tick = tick;
            return entry.path.clone();
        }

        let mut flattened = BezPath::new();
        kurbo::flatten(path.iter().map(|el| linear * el), crate::scene::glyph_curve_tolerance(), |el| {
            flattened.push(el)
        });
        let bytes = flattened.elements().len() * std::mem::size_of::<PathEl>();
        let rc = Rc::new(flattened);

        if bytes <= MAX_FLATTENED_CACHE_BYTES / 4 {
            evict_over_budget(&mut cache, bytes);
            if let Some(old) = cache.entries.insert(
                key,
                CachedFlattenedPath { path: rc.clone(), bytes, last_used_tick: tick },
            ) {
                cache.total_bytes = cache.total_bytes.saturating_sub(old.bytes);
            }
            cache.total_bytes = cache.total_bytes.saturating_add(bytes);
        }

        rc
    })
}

fn evict_over_budget(cache: &mut FlattenedCache, incoming_bytes: usize) {
    if cache.total_bytes.saturating_add(incoming_bytes) <= MAX_FLATTENED_CACHE_BYTES {
        return;
    }
    let target = (MAX_FLATTENED_CACHE_BYTES * 3) / 4;
    let mut ages: Vec<(u64, Key)> = cache
        .entries
        .iter()
        .map(|(&k, entry)| (entry.last_used_tick, k))
        .collect();
    use ferroui_system::collections::SharedSort;
    ages.sort_shared_by_key(|&(tick, _)| tick);
    for (_, key) in ages {
        if cache.total_bytes.saturating_add(incoming_bytes) <= target {
            break;
        }
        if let Some(removed) = cache.entries.remove(&key) {
            cache.total_bytes = cache.total_bytes.saturating_sub(removed.bytes);
        }
    }
}

/// Evicts retained flattened geometry entries according to `level`.
pub(crate) fn trim_memory(level: MemoryTrimLevel) {
    FLATTENED_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        match level {
            MemoryTrimLevel::Idle => {
                let now = cache.tick;
                let mut removed_bytes = 0usize;
                cache.entries.retain(|_, entry| {
                    if now.saturating_sub(entry.last_used_tick) > 240 {
                        removed_bytes = removed_bytes.saturating_add(entry.bytes);
                        false
                    } else {
                        true
                    }
                });
                cache.total_bytes = cache.total_bytes.saturating_sub(removed_bytes);
            }
            MemoryTrimLevel::Background | MemoryTrimLevel::Critical => {
                cache.entries.clear();
                cache.entries.shrink_to_fit();
                cache.total_bytes = 0;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use kurbo::{Circle, Point, Shape};

    #[test]
    fn caches_and_reuses_curved_path_per_linear_transform() {
        trim_memory(MemoryTrimLevel::Critical);
        let simple_circle = Circle::new(Point::new(50.0, 50.0), 40.0).to_path(0.1);
        assert!(!should_cache_flattened(&simple_circle), "simple 4-curve borders stay on native flattener");

        let mut complex = BezPath::new();
        for i in 0..10 {
            let circle = Circle::new(Point::new(50.0 + i as f64 * 10.0, 50.0), 40.0).to_path(0.1);
            complex.extend(circle.elements().iter().copied());
        }
        assert!(should_cache_flattened(&complex));
        let a = get_or_flatten(42, &complex, Affine::IDENTITY);
        let b = get_or_flatten(42, &complex, Affine::IDENTITY);
        assert!(Rc::ptr_eq(&a, &b), "same key & linear transform must hit cache");
        let c = get_or_flatten(42, &complex, Affine::scale(2.0));
        assert!(!Rc::ptr_eq(&a, &c), "a different scale must store a separate flattened path");
        assert!(c.elements().len() >= a.elements().len());
        trim_memory(MemoryTrimLevel::Critical);
    }
}
