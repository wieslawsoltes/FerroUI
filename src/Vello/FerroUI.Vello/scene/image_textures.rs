//! What the sinks over a GPU keep of the textures of images between frames.
//!
//! The pixels of an image are uploaded to a texture when the image is first
//! drawn. A texture that a render did not draw is kept for a while: content
//! that scrolls out of view and back, or is drawn now and then, is not
//! uploaded again, which on a phone in a browser is the slow part of a frame
//! that reveals images (a copy of the pixels in the module, and the upload).

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

/// The textures of images, and their bytes, that the last render of a sink kept (#1909): what the
/// memory diagnostics show.
#[cfg(ferro_memory_diagnostics)]
static KEPT_TEXTURES: AtomicU64 = AtomicU64::new(0);
#[cfg(ferro_memory_diagnostics)]
static KEPT_TEXTURE_BYTES: AtomicU64 = AtomicU64::new(0);

/// The counters of the textures of images for the memory diagnostics (#1909).
#[cfg(ferro_memory_diagnostics)]
pub(crate) fn memory_counters() -> Vec<ferroui_rendering_contracts::diagnostics::MemoryCounter> {
    use ferroui_rendering_contracts::diagnostics::MemoryCounter;
    vec![
        MemoryCounter::count("Vello", "Image textures", KEPT_TEXTURES.load(Ordering::Relaxed)),
        MemoryCounter::bytes("Vello", "Image texture bytes", KEPT_TEXTURE_BYTES.load(Ordering::Relaxed)),
        MemoryCounter::bytes("Vello", "Image texture budget", IMAGE_TEXTURE_BUDGET),
    ]
}

/// The renders a texture that is no longer drawn is always kept for (unless
/// explicitly retired or over the hard burst cap).
#[allow(dead_code)]
pub(crate) const IMAGE_TEXTURE_LIFETIME: u64 = 4;

/// The renders a texture that is no longer drawn is kept for at most, while
/// the textures fit [`IMAGE_TEXTURE_BUDGET`] (~5 s at 60 fps).
#[allow(dead_code)]
pub(crate) const IMAGE_TEXTURE_IDLE_LIFETIME: u64 = 300;

/// The default bytes of the textures of images the renders keep beyond those
/// they drew in the last [`IMAGE_TEXTURE_LIFETIME`] renders: those drawn the
/// longest ago are released first.
#[allow(dead_code)]
pub(crate) const IMAGE_TEXTURE_BUDGET: u64 =
    crate::vello_options::DEFAULT_MAX_GPU_RESOURCE_SIZE_BYTES as u64;

/// Default hard burst cap: even recently drawn (not current-frame) textures are
/// evicted oldest-first once total bytes exceed this cap so fast scroll
/// bursts never spike VRAM unboundedly.
#[allow(dead_code)]
pub(crate) const HARD_IMAGE_TEXTURE_BUDGET: u64 = IMAGE_TEXTURE_BUDGET * 2;

static CONFIGURED_IMAGE_TEXTURE_BUDGET: AtomicU64 = AtomicU64::new(IMAGE_TEXTURE_BUDGET);

/// Resolves [`VelloOptions::max_gpu_resource_size_bytes`](crate::VelloOptions::max_gpu_resource_size_bytes)
/// into the active soft GPU image texture budget in bytes (#1910).
///
/// `None` and negative values fall back to [`IMAGE_TEXTURE_BUDGET`]; `Some(0)`
/// disables idle retention beyond [`IMAGE_TEXTURE_LIFETIME`].
pub(crate) fn resolve_image_texture_budget(max_gpu_resource_size_bytes: Option<i64>) -> u64 {
    match max_gpu_resource_size_bytes {
        Some(bytes) if bytes >= 0 => bytes as u64,
        _ => IMAGE_TEXTURE_BUDGET,
    }
}

/// Applies the configured GPU image texture budget from [`VelloOptions`](crate::VelloOptions).
pub(crate) fn set_image_texture_budget(max_gpu_resource_size_bytes: Option<i64>) {
    CONFIGURED_IMAGE_TEXTURE_BUDGET
        .store(resolve_image_texture_budget(max_gpu_resource_size_bytes), Ordering::Release);
}

/// Returns the active soft GPU image texture budget in bytes.
#[allow(dead_code)]
pub(crate) fn image_texture_budget() -> u64 {
    CONFIGURED_IMAGE_TEXTURE_BUDGET.load(Ordering::Acquire)
}

/// Returns the hard burst cap (`2 * soft_budget`, saturating) for a soft budget.
#[allow(dead_code)]
pub(crate) fn hard_image_texture_budget(soft_budget: u64) -> u64 {
    soft_budget.saturating_mul(2)
}

const RETIRED_RING_CAPACITY: usize = 4096;

static RETIRED_GENERATION: AtomicU64 = AtomicU64::new(0);
static RETIRED_BLOBS: Mutex<VecDeque<(u64, u64)>> = Mutex::new(VecDeque::new());

/// Records a single `peniko::Blob::id()` as retired so GPU/Hybrid/WebGL/CPU
/// caches evict its texture deterministically on the next frame or trim.
pub(crate) fn retire_blob_id(blob_id: u64) {
    if blob_id == 0 {
        return;
    }
    let mut ring = RETIRED_BLOBS.lock().unwrap_or_else(|e| e.into_inner());
    let generation = RETIRED_GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
    if ring.len() >= RETIRED_RING_CAPACITY {
        ring.pop_front();
    }
    ring.push_back((generation, blob_id));
}

/// Records multiple `peniko::Blob::id()` values as retired in one lock acquisition.
pub(crate) fn retire_blob_ids(blob_ids: &[u64]) {
    if blob_ids.is_empty() {
        return;
    }
    let mut ring = RETIRED_BLOBS.lock().unwrap_or_else(|e| e.into_inner());
    for &blob_id in blob_ids {
        if blob_id == 0 {
            continue;
        }
        let generation = RETIRED_GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
        if ring.len() >= RETIRED_RING_CAPACITY {
            ring.pop_front();
        }
        ring.push_back((generation, blob_id));
    }
}

/// Retires a bitmap's source `Blob::id()` and evicts any derived CPU mipmap
/// levels for that bitmap, retiring their generated `Blob::id()`s as well.
pub(crate) fn retire_bitmap_blob_id(blob_id: u64) {
    if blob_id == 0 {
        return;
    }
    let mip_ids = crate::helpers::mipmap_helper::evict_source_blob(blob_id);
    if mip_ids.is_empty() {
        retire_blob_id(blob_id);
        return;
    }
    let mut ring = RETIRED_BLOBS.lock().unwrap_or_else(|e| e.into_inner());
    for id in std::iter::once(blob_id).chain(mip_ids) {
        if id == 0 {
            continue;
        }
        let generation = RETIRED_GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
        if ring.len() >= RETIRED_RING_CAPACITY {
            ring.pop_front();
        }
        ring.push_back((generation, id));
    }
}

pub(crate) enum RetiredBlobs {
    None,
    Ids(Vec<u64>),
    Overflow,
}

/// Collects `Blob::id()`s retired since `seen_generation`. One atomic load on
/// the common path when nothing was disposed.
pub(crate) fn collect_retired_blob_ids(seen_generation: &mut u64) -> RetiredBlobs {
    let current = RETIRED_GENERATION.load(Ordering::Acquire);
    if current == *seen_generation {
        return RetiredBlobs::None;
    }
    let ring = RETIRED_BLOBS.lock().unwrap_or_else(|e| e.into_inner());
    let latest = RETIRED_GENERATION.load(Ordering::Acquire);
    let previous = *seen_generation;
    *seen_generation = latest;
    let oldest_in_ring = ring.front().map(|(g, _)| *g).unwrap_or(latest + 1);
    if previous > 0 && previous + 1 < oldest_in_ring {
        return RetiredBlobs::Overflow;
    }
    let mut ids = Vec::new();
    for &(gen, id) in ring.iter() {
        if gen > previous {
            ids.push(id);
        }
    }
    if ids.is_empty() {
        RetiredBlobs::None
    } else {
        RetiredBlobs::Ids(ids)
    }
}

/// Immediately releases cached textures whose owning bitmaps were disposed or
/// dropped since `seen_generation`. Returns how many entries were released.
pub(crate) fn release_retired_textures<T>(
    textures: &mut HashMap<u64, T>,
    seen_generation: &mut u64,
    mut release: impl FnMut(T),
) -> usize {
    match collect_retired_blob_ids(seen_generation) {
        RetiredBlobs::None => 0,
        RetiredBlobs::Ids(ids) => {
            let mut released = 0;
            for id in ids {
                if let Some(texture) = textures.remove(&id) {
                    release(texture);
                    released += 1;
                }
            }
            released
        }
        RetiredBlobs::Overflow => {
            let count = textures.len();
            for (_, texture) in textures.drain() {
                release(texture);
            }
            count
        }
    }
}

/// The bytes of a texture of RGBA pixels of 8 bits a channel.
#[allow(dead_code)]
pub(crate) fn rgba_bytes(width: u32, height: u32) -> u64 {
    u64::from(width) * u64::from(height) * 4
}

/// Releases the textures of `textures` that render `render_count` does not
/// keep under the active configured budget ([`image_texture_budget`]): one
/// drawn in the last [`IMAGE_TEXTURE_LIFETIME`] renders is kept (subject to
/// [`hard_image_texture_budget`]); one drawn before is kept while it was drawn
/// in the last [`IMAGE_TEXTURE_IDLE_LIFETIME`] renders and all the textures,
/// the older ones released first, fit the soft budget.
/// Returns how many textures were released.
#[allow(dead_code)]
pub(crate) fn release_unused_textures<T>(
    textures: &mut HashMap<u64, T>,
    render_count: u64,
    usage: impl Fn(&T) -> (u64, u64),
    release: impl FnMut(T),
) -> usize {
    release_unused_textures_with_budget(
        textures,
        render_count,
        image_texture_budget(),
        usage,
        release,
    )
}

/// Releases the textures of `textures` that render `render_count` does not
/// keep under an explicit `soft_budget` in bytes (with hard burst cap
/// `hard_image_texture_budget(soft_budget)`).
#[allow(dead_code)]
pub(crate) fn release_unused_textures_with_budget<T>(
    textures: &mut HashMap<u64, T>,
    render_count: u64,
    soft_budget: u64,
    usage: impl Fn(&T) -> (u64, u64),
    mut release: impl FnMut(T),
) -> usize {
    let hard_budget = hard_image_texture_budget(soft_budget);
    let mut total: u64 = 0;
    let mut idle = Vec::new();
    let mut recent = Vec::new();
    for (id, texture) in textures.iter() {
        let (last_used, bytes) = usage(texture);
        total = total.saturating_add(bytes);
        let age = render_count.saturating_sub(last_used);
        if age >= IMAGE_TEXTURE_LIFETIME {
            idle.push((last_used, bytes, *id));
        } else if last_used < render_count {
            recent.push((last_used, bytes, *id));
        }
    }
    idle.sort_unstable();

    let mut released = 0;
    for (last_used, bytes, id) in idle {
        if total <= soft_budget && render_count.saturating_sub(last_used) < IMAGE_TEXTURE_IDLE_LIFETIME {
            break;
        }
        if let Some(texture) = textures.remove(&id) {
            total = total.saturating_sub(bytes);
            release(texture);
            released += 1;
        }
    }
    if total > hard_budget && !recent.is_empty() {
        recent.sort_unstable();
        for (_, bytes, id) in recent {
            if total <= hard_budget {
                break;
            }
            if let Some(texture) = textures.remove(&id) {
                total = total.saturating_sub(bytes);
                release(texture);
                released += 1;
            }
        }
    }

    #[cfg(ferro_memory_diagnostics)]
    {
        KEPT_TEXTURES.store(textures.len() as u64, Ordering::Relaxed);
        KEPT_TEXTURE_BYTES.store(total, Ordering::Relaxed);
    }
    released
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(textures: &mut HashMap<u64, (u64, u64)>, render_count: u64) -> Vec<u64> {
        release_with_budget(textures, render_count, IMAGE_TEXTURE_BUDGET)
    }

    fn release_with_budget(
        textures: &mut HashMap<u64, (u64, u64)>,
        render_count: u64,
        soft_budget: u64,
    ) -> Vec<u64> {
        let mut released = Vec::new();
        let ids: HashMap<(u64, u64), u64> = textures.iter().map(|(id, usage)| (*usage, *id)).collect();
        release_unused_textures_with_budget(
            textures,
            render_count,
            soft_budget,
            |usage| *usage,
            |usage| released.push(ids[&usage]),
        );
        released.sort_unstable();
        released
    }

    #[test]
    fn a_texture_that_left_the_scene_is_kept_while_the_textures_fit_the_budget() {
        let mut textures = HashMap::from([(1, (10, 5_000_000)), (2, (100, 5_000_000))]);
        assert!(release(&mut textures, 100).is_empty());
        assert_eq!(textures.len(), 2);
    }

    #[test]
    fn the_textures_drawn_the_longest_ago_are_released_first_beyond_the_budget() {
        let mb = 1024 * 1024;
        let mut textures = HashMap::from([(1, (10, 60 * mb)), (2, (20, 60 * mb)), (3, (30, 60 * mb))]);
        assert_eq!(release(&mut textures, 100), vec![1]);
        assert_eq!(textures.len(), 2);
    }

    #[test]
    fn a_texture_drawn_in_the_last_renders_is_kept_beyond_the_budget() {
        let mb = 1024 * 1024;
        let mut textures = HashMap::from([(1, (97, 100 * mb)), (2, (99, 100 * mb))]);
        assert!(release(&mut textures, 100).is_empty());
    }

    #[test]
    fn scroll_burst_beyond_hard_budget_evicts_non_current_recent_textures() {
        let mb = 1024 * 1024;
        let mut textures = HashMap::from([
            (1, (97, 100 * mb)),
            (2, (98, 100 * mb)),
            (3, (99, 100 * mb)),
            (4, (100, 100 * mb)),
        ]);
        let evicted = release(&mut textures, 100);
        assert_eq!(evicted, vec![1, 2]);
        assert_eq!(textures.len(), 2);
    }

    #[test]
    fn retired_blob_id_is_released_immediately() {
        let mut seen = RETIRED_GENERATION.load(Ordering::Acquire);
        let mut textures = HashMap::from([(777_001, 1u32), (777_002, 2u32)]);
        retire_blob_id(777_001);
        let mut dropped = Vec::new();
        let count = release_retired_textures(&mut textures, &mut seen, |v| dropped.push(v));
        assert_eq!(count, 1);
        assert_eq!(dropped, vec![1]);
        assert!(!textures.contains_key(&777_001));
        assert!(textures.contains_key(&777_002));
    }

    #[test]
    fn a_texture_not_drawn_for_long_is_released_within_the_budget() {
        let mut textures = HashMap::from([(1, (1, 1000)), (2, (IMAGE_TEXTURE_IDLE_LIFETIME, 1000))]);
        assert_eq!(release(&mut textures, IMAGE_TEXTURE_IDLE_LIFETIME + 1), vec![1]);
    }

    #[test]
    fn resolve_image_texture_budget_respects_explicit_values_and_defaults() {
        assert_eq!(resolve_image_texture_budget(None), IMAGE_TEXTURE_BUDGET);
        assert_eq!(resolve_image_texture_budget(Some(-1)), IMAGE_TEXTURE_BUDGET);
        assert_eq!(resolve_image_texture_budget(Some(0)), 0);
        assert_eq!(resolve_image_texture_budget(Some(16 * 1024 * 1024)), 16 * 1024 * 1024);
        assert_eq!(hard_image_texture_budget(16 * 1024 * 1024), 32 * 1024 * 1024);
        assert_eq!(hard_image_texture_budget(u64::MAX), u64::MAX);
    }

    #[test]
    fn custom_budget_evicts_idle_and_burst_textures_at_configured_limit() {
        let mb = 1024 * 1024;
        let mut textures = HashMap::from([
            (1, (10, 6 * mb)),
            (2, (20, 6 * mb)),
            (3, (100, 6 * mb)),
        ]);
        // Under a 10 MiB budget, oldest idle texture (1) is evicted so 12 -> 12 MiB? No: 18 - 6 = 12 > 10, so (2) also evicts -> 6 <= 10.
        assert_eq!(release_with_budget(&mut textures, 100, 10 * mb), vec![1, 2]);
        assert_eq!(textures.len(), 1);
        assert!(textures.contains_key(&3));

        // Zero budget evicts every idle texture once it leaves the active window.
        let mut zero_case = HashMap::from([(1, (90, 1024)), (2, (100, 1024))]);
        assert_eq!(release_with_budget(&mut zero_case, 100, 0), vec![1]);

        // Scroll burst beyond 2 * soft_budget evicts non-current recent textures oldest-first.
        let mut burst = HashMap::from([
            (1, (97, 8 * mb)),
            (2, (98, 8 * mb)),
            (3, (99, 8 * mb)),
            (4, (100, 8 * mb)),
        ]);
        assert_eq!(release_with_budget(&mut burst, 100, 10 * mb), vec![1, 2]);
        assert_eq!(burst.len(), 2);
    }

    #[test]
    fn platform_render_interface_applies_vello_options_gpu_budget() {
        let custom = 24 * 1024 * 1024;
        let options = crate::VelloOptions {
            max_gpu_resource_size_bytes: Some(custom),
            ..crate::VelloOptions::default()
        };
        let _interface = crate::PlatformRenderInterface::new(options);
        assert_eq!(image_texture_budget(), custom as u64);

        // Restore default so parallel tests in the process observe the platform default.
        let _default = crate::PlatformRenderInterface::new(crate::VelloOptions::default());
        assert_eq!(image_texture_budget(), IMAGE_TEXTURE_BUDGET);
    }
}
