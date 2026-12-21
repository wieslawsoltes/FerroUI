//! State-of-the-art image memory management for `FerroUI.Skia`:
//! - Viewport-Transition S3-FIFO (`VtS3FifoPolicy`) for Graphite & Ganesh uploaded GPU textures:
//!   active-frame entries are protected; inactive entries are bounded strictly below GPUI's 64 MiB
//!   cache (`32 MiB` desktop / `16 MiB` mobile / `12 MiB` browser), with a 25% Small queue
//!   (`8 / 4 / 3 MiB`) that absorbs pure forward virtualized scrolling without polluting Main.
//! - Lossless QOI (Quite OK Image) codec (`qoi_encode_if_smaller` / `qoi_decode`) for 0 ms
//!   render-thread-stall background CPU backing compaction of immutable 4-bpp bitmaps after GPU
//!   upload.
//! - Managed cache ID allocator (`0x8000_0000..=u32::MAX`) disjoint from Skia's `Image::unique_id`.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU32, Ordering};

/// Inactive Small FIFO cap (25% of inactive budget) isolating one-hit virtualized scroll scans.
#[cfg(target_os = "emscripten")]
pub(crate) const INACTIVE_SMALL_MAX_BYTES: usize = 3 * 1024 * 1024;
#[cfg(all(not(target_os = "emscripten"), any(target_os = "ios", target_os = "android")))]
pub(crate) const INACTIVE_SMALL_MAX_BYTES: usize = 4 * 1024 * 1024;
#[cfg(not(any(target_os = "emscripten", target_os = "ios", target_os = "android")))]
pub(crate) const INACTIVE_SMALL_MAX_BYTES: usize = 8 * 1024 * 1024;

/// Inactive Main FIFO cap (75% of inactive budget) retaining frequently revisited images.
#[cfg(target_os = "emscripten")]
pub(crate) const INACTIVE_MAIN_MAX_BYTES: usize = 9 * 1024 * 1024;
#[cfg(all(not(target_os = "emscripten"), any(target_os = "ios", target_os = "android")))]
pub(crate) const INACTIVE_MAIN_MAX_BYTES: usize = 12 * 1024 * 1024;
#[cfg(not(any(target_os = "emscripten", target_os = "ios", target_os = "android")))]
pub(crate) const INACTIVE_MAIN_MAX_BYTES: usize = 24 * 1024 * 1024;

/// Total inactive GPU texture budget (`<= 32 MiB` desktop, `16 MiB` mobile, `12 MiB` browser),
/// strictly lower than GPUI's 64 MiB cache on every platform.
#[allow(dead_code)]
pub(crate) const INACTIVE_TOTAL_MAX_BYTES: usize =
    INACTIVE_SMALL_MAX_BYTES + INACTIVE_MAIN_MAX_BYTES;

/// Flushes an inactive GPU image texture may stay cached before idle eviction (~3 s at 60 fps,
/// strictly greater than `UPLOADED_IMAGE_SWEEP_INTERVAL = 60`).
#[allow(dead_code)]
pub(crate) const IDLE_EVICT_FLUSHES: u64 = 180;

/// Ghost queue capacity (tracks evicted Small keys at 0 GPU bytes to detect back-scroll revisits).
const GHOST_MAX_ENTRIES: usize = 256;

/// Minimum raw CPU byte length before background QOI compaction is considered.
pub(crate) const COLD_COMPACT_MIN_BYTES: usize = 64 * 1024;

/// Allocates a non-zero cache ID with the high bit set (`0x8000_0001..=u32::MAX`) so managed
/// `WriteableBitmapImpl` IDs never collide with Skia's monotonically increasing `Image::unique_id`.
pub(crate) fn next_managed_image_id() -> u32 {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    loop {
        let raw = NEXT.fetch_add(1, Ordering::Relaxed) & 0x7FFF_FFFF;
        if raw != 0 {
            return raw | 0x8000_0000;
        }
    }
}

/// Computes effective `(small_cap, main_cap)` clamped to a caller-configured GPU budget.
#[allow(dead_code)]
pub(crate) fn effective_inactive_caps(max_gpu_bytes: usize) -> (usize, usize) {
    let total = (max_gpu_bytes / 4).min(INACTIVE_TOTAL_MAX_BYTES);
    let small = (total / 4).min(INACTIVE_SMALL_MAX_BYTES);
    let main = total.saturating_sub(small).min(INACTIVE_MAIN_MAX_BYTES);
    (small, main)
}

// ---------------------------------------------------------------------------
// Viewport-Transition S3-FIFO Eviction Policy (keyed by Skia `u32` IDs)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum QueueKind {
    Active,
    Small,
    Main,
}

struct PolicyEntry {
    bytes: usize,
    queue: QueueKind,
    freq: u8,
    last_used_flush: u64,
    ghost_revisit: bool,
}

#[allow(dead_code)]
pub(crate) struct VtS3FifoPolicy {
    entries: HashMap<u32, PolicyEntry>,
    active_ids: Vec<u32>,
    small_queue: VecDeque<u32>,
    main_queue: VecDeque<u32>,
    ghost_queue: VecDeque<u32>,
    ghost_set: HashMap<u32, ()>,
    small_bytes: usize,
    main_bytes: usize,
    small_cap: usize,
    main_cap: usize,
}

#[allow(dead_code)]
impl VtS3FifoPolicy {
    pub(crate) fn new(small_cap: usize, main_cap: usize) -> Self {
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

    pub(crate) fn set_caps(&mut self, small_cap: usize, main_cap: usize) {
        self.small_cap = small_cap;
        self.main_cap = main_cap;
    }

    pub(crate) fn inactive_bytes(&self) -> usize {
        self.small_bytes.saturating_add(self.main_bytes)
    }

    /// Marks `id` active during `flush`, updating its byte size and recording any Ghost revisit.
    pub(crate) fn touch_active(&mut self, id: u32, bytes: usize, flush: u64) {
        if let Some(entry) = self.entries.get_mut(&id) {
            let old_bytes = entry.bytes;
            entry.bytes = bytes;
            match entry.queue {
                QueueKind::Active => {
                    entry.last_used_flush = flush;
                }
                QueueKind::Small => {
                    self.small_bytes = self.small_bytes.saturating_sub(old_bytes);
                    entry.queue = QueueKind::Active;
                    entry.freq = entry.freq.saturating_add(1).min(3);
                    entry.last_used_flush = flush;
                    self.active_ids.push(id);
                }
                QueueKind::Main => {
                    self.main_bytes = self.main_bytes.saturating_sub(old_bytes);
                    entry.queue = QueueKind::Active;
                    entry.freq = entry.freq.saturating_add(1).min(3);
                    entry.last_used_flush = flush;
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
                last_used_flush: flush,
                ghost_revisit,
            },
        );
        self.active_ids.push(id);
    }

    /// Removes `id` from tracking (disposed/retired or explicitly evicted).
    pub(crate) fn remove(&mut self, id: u32) {
        if let Some(entry) = self.entries.remove(&id) {
            match entry.queue {
                QueueKind::Small => self.small_bytes = self.small_bytes.saturating_sub(entry.bytes),
                QueueKind::Main => self.main_bytes = self.main_bytes.saturating_sub(entry.bytes),
                QueueKind::Active => {}
            }
        }
    }

    /// Clears all state (context trim or dispose).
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

    /// Transitions active entries that were NOT drawn in `current_flush` into Small/Main, then
    /// collects victims exceeding idle age or VT-S3-FIFO Small/Main caps.
    /// When `protect_flush` is `Some(f)`, entries with `last_used_flush == f` remain protected.
    pub(crate) fn end_flush_and_collect_evictions(
        &mut self,
        current_flush: u64,
        protect_flush: Option<u64>,
        out_evicted: &mut Vec<u32>,
    ) {
        let mut still_active = Vec::with_capacity(self.active_ids.len());
        for id in self.active_ids.drain(..) {
            let Some(entry) = self.entries.get_mut(&id) else {
                continue;
            };
            if entry.queue != QueueKind::Active {
                continue;
            }
            if protect_flush.is_some_and(|f| entry.last_used_flush >= f) {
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

        // 1. Idle-age eviction of entries untouched for >= IDLE_EVICT_FLUSHES.
        self.evict_idle_from_queue(QueueKind::Small, current_flush, out_evicted);
        self.evict_idle_from_queue(QueueKind::Main, current_flush, out_evicted);

        // 2. Enforce Small FIFO cap (promotes hot Small entries to Main; cold Small -> Ghost).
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
            let bytes = entry.bytes;
            self.small_bytes = self.small_bytes.saturating_sub(bytes);
            if entry.freq > 0 {
                entry.freq = entry.freq.saturating_sub(1);
                entry.queue = QueueKind::Main;
                self.main_bytes = self.main_bytes.saturating_add(bytes);
                self.main_queue.push_back(id);
            } else {
                self.entries.remove(&id);
                self.push_ghost(id);
                out_evicted.push(id);
            }
        }

        // 3. Enforce Main FIFO cap (clock-decrement hot entries; evict freq == 0).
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
            if entry.freq > 0 {
                entry.freq -= 1;
                self.main_queue.push_back(id);
            } else {
                let bytes = entry.bytes;
                self.main_bytes = self.main_bytes.saturating_sub(bytes);
                self.entries.remove(&id);
                out_evicted.push(id);
            }
        }
    }

    fn evict_idle_from_queue(&mut self, kind: QueueKind, current_flush: u64, out_evicted: &mut Vec<u32>) {
        let queue = match kind {
            QueueKind::Small => &mut self.small_queue,
            QueueKind::Main => &mut self.main_queue,
            QueueKind::Active => return,
        };
        let mut kept = VecDeque::with_capacity(queue.len());
        while let Some(id) = queue.pop_front() {
            let Some(entry) = self.entries.get(&id) else {
                continue;
            };
            if entry.queue != kind {
                continue;
            }
            if current_flush.saturating_sub(entry.last_used_flush) >= IDLE_EVICT_FLUSHES {
                let bytes = entry.bytes;
                match kind {
                    QueueKind::Small => self.small_bytes = self.small_bytes.saturating_sub(bytes),
                    QueueKind::Main => self.main_bytes = self.main_bytes.saturating_sub(bytes),
                    QueueKind::Active => {}
                }
                self.entries.remove(&id);
                out_evicted.push(id);
            } else {
                kept.push_back(id);
            }
        }
        *queue = kept;
    }

    fn push_ghost(&mut self, id: u32) {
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
// Pure-Rust Lossless QOI Codec (4-byte pixels, byte-exact for RGBA8 & BGRA8)
// ---------------------------------------------------------------------------

const QOI_OP_RUN: u8 = 0xC0;
const QOI_OP_INDEX: u8 = 0x00;
const QOI_OP_DIFF: u8 = 0x40;
const QOI_OP_LUMA: u8 = 0x80;
const QOI_OP_RGB: u8 = 0xFE;
const QOI_OP_RGBA: u8 = 0xFF;

#[inline]
fn qoi_hash(p: [u8; 4]) -> usize {
    ((p[0] as usize)
        .wrapping_mul(3)
        .wrapping_add((p[1] as usize).wrapping_mul(5))
        .wrapping_add((p[2] as usize).wrapping_mul(7))
        .wrapping_add((p[3] as usize).wrapping_mul(11)))
        & 63
}

/// Losslessly QOI-encodes tightly packed 4-bpp pixels (`RGBA8888` or `BGRA8888`) iff the encoded
/// output is `<= 75%` of the raw size.
#[allow(dead_code)]
pub(crate) fn qoi_encode_if_smaller(pixels: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    let pixel_count = (width as usize).checked_mul(height as usize)?;
    let raw_len = pixel_count.checked_mul(4)?;
    if pixel_count == 0 || pixels.len() != raw_len {
        return None;
    }
    let max_accepted = raw_len.saturating_mul(3) / 4;
    if max_accepted < 24 {
        return None;
    }

    let mut out = Vec::with_capacity((raw_len / 2).max(64));
    out.extend_from_slice(b"qoif");
    out.extend_from_slice(&width.to_be_bytes());
    out.extend_from_slice(&height.to_be_bytes());
    out.push(4);
    out.push(0);

    let mut index = [[0u8; 4]; 64];
    let mut prev = [0u8, 0u8, 0u8, 255u8];
    let mut run: u8 = 0;

    for (i, chunk) in pixels.chunks_exact(4).enumerate() {
        let px = [chunk[0], chunk[1], chunk[2], chunk[3]];
        if px == prev {
            run += 1;
            if run == 62 || i + 1 == pixel_count {
                out.push(QOI_OP_RUN | (run - 1));
                run = 0;
            }
        } else {
            if run > 0 {
                out.push(QOI_OP_RUN | (run - 1));
                run = 0;
            }
            let idx = qoi_hash(px);
            if index[idx] == px {
                out.push(QOI_OP_INDEX | (idx as u8));
            } else {
                index[idx] = px;
                if px[3] == prev[3] {
                    let dr = px[0].wrapping_sub(prev[0]) as i8;
                    let dg = px[1].wrapping_sub(prev[1]) as i8;
                    let db = px[2].wrapping_sub(prev[2]) as i8;
                    let dr_dg = dr.wrapping_sub(dg);
                    let db_dg = db.wrapping_sub(dg);
                    if (-2..=1).contains(&dr) && (-2..=1).contains(&dg) && (-2..=1).contains(&db) {
                        out.push(
                            QOI_OP_DIFF
                                | (((dr + 2) as u8) << 4)
                                | (((dg + 2) as u8) << 2)
                                | ((db + 2) as u8),
                        );
                    } else if (-32..=31).contains(&dg)
                        && (-8..=7).contains(&dr_dg)
                        && (-8..=7).contains(&db_dg)
                    {
                        out.push(QOI_OP_LUMA | ((dg + 32) as u8));
                        out.push((((dr_dg + 8) as u8) << 4) | ((db_dg + 8) as u8));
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
        }
        if out.len() + 8 > max_accepted {
            return None;
        }
    }

    out.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 1]);
    if out.len() <= max_accepted {
        out.shrink_to_fit();
        Some(out)
    } else {
        None
    }
}

/// Decodes a QOI byte slice produced by [`qoi_encode_if_smaller`] back into byte-exact 4-bpp pixels.
pub(crate) fn qoi_decode(data: &[u8], expected_len: usize) -> Option<Vec<u8>> {
    if data.len() < 22 || &data[0..4] != b"qoif" {
        return None;
    }
    let width = u32::from_be_bytes([data[4], data[5], data[6], data[7]]) as usize;
    let height = u32::from_be_bytes([data[8], data[9], data[10], data[11]]) as usize;
    let total_bytes = width.checked_mul(height)?.checked_mul(4)?;
    if total_bytes != expected_len {
        return None;
    }

    let mut out = vec![0u8; total_bytes];
    let mut index = [[0u8; 4]; 64];
    let mut px = [0u8, 0u8, 0u8, 255u8];
    let mut pos = 14usize;
    let end = data.len() - 8;
    let mut run = 0usize;

    for dst in out.chunks_exact_mut(4) {
        if run > 0 {
            run -= 1;
        } else if pos < end {
            let b1 = data[pos];
            pos += 1;
            if b1 == QOI_OP_RGB {
                if pos + 3 > end {
                    return None;
                }
                px[0] = data[pos];
                px[1] = data[pos + 1];
                px[2] = data[pos + 2];
                pos += 3;
            } else if b1 == QOI_OP_RGBA {
                if pos + 4 > end {
                    return None;
                }
                px = [data[pos], data[pos + 1], data[pos + 2], data[pos + 3]];
                pos += 4;
            } else {
                match b1 & 0xC0 {
                    QOI_OP_INDEX => px = index[(b1 & 0x3F) as usize],
                    QOI_OP_DIFF => {
                        px[0] = px[0].wrapping_add(((b1 >> 4) & 0x03).wrapping_sub(2));
                        px[1] = px[1].wrapping_add(((b1 >> 2) & 0x03).wrapping_sub(2));
                        px[2] = px[2].wrapping_add((b1 & 0x03).wrapping_sub(2));
                    }
                    QOI_OP_LUMA => {
                        if pos >= end {
                            return None;
                        }
                        let b2 = data[pos];
                        pos += 1;
                        let vg = (b1 & 0x3F).wrapping_sub(32);
                        px[0] = px[0].wrapping_add(vg.wrapping_add(((b2 >> 4) & 0x0F).wrapping_sub(8)));
                        px[1] = px[1].wrapping_add(vg);
                        px[2] = px[2].wrapping_add(vg.wrapping_add((b2 & 0x0F).wrapping_sub(8)));
                    }
                    QOI_OP_RUN => {
                        run = (b1 & 0x3F) as usize;
                    }
                    _ => unreachable!(),
                }
            }
            index[qoi_hash(px)] = px;
        }
        dst.copy_from_slice(&px);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skia_vt_s3_fifo_forward_scan_bounded_by_small_cap() {
        let mut policy = VtS3FifoPolicy::new(8 * 1024 * 1024, 24 * 1024 * 1024);
        let mut evicted = Vec::new();
        for frame in 1..=40u64 {
            policy.touch_active(frame as u32, 2 * 1024 * 1024, frame);
            evicted.clear();
            policy.end_flush_and_collect_evictions(frame, Some(frame), &mut evicted);
            assert!(
                policy.inactive_bytes() <= 8 * 1024 * 1024,
                "frame {frame}: inactive bytes {} exceeded 8 MiB small cap",
                policy.inactive_bytes()
            );
            assert_eq!(policy.main_bytes, 0, "pure forward scan must never pollute Main");
        }
    }

    #[test]
    fn skia_vt_s3_fifo_revisited_entries_promote_to_main() {
        let mut policy = VtS3FifoPolicy::new(4 * 1024 * 1024, 12 * 1024 * 1024);
        let mut evicted = Vec::new();
        // Touch IDs 1 and 2 on frame 1, leave active on frame 2, revisit ID 1 on frame 3.
        policy.touch_active(1, 2 * 1024 * 1024, 1);
        policy.touch_active(2, 2 * 1024 * 1024, 1);
        policy.end_flush_and_collect_evictions(1, Some(1), &mut evicted);
        policy.end_flush_and_collect_evictions(2, Some(2), &mut evicted);
        policy.touch_active(1, 2 * 1024 * 1024, 3);
        policy.end_flush_and_collect_evictions(3, Some(3), &mut evicted);
        policy.end_flush_and_collect_evictions(4, Some(4), &mut evicted);
        assert!(policy.main_bytes >= 2 * 1024 * 1024, "revisited item promoted to Main");
        // Now scan 10 one-hit items: ID 1 must survive in Main!
        for k in 10..20u64 {
            policy.touch_active(k as u32, 2 * 1024 * 1024, k);
            evicted.clear();
            policy.end_flush_and_collect_evictions(k, Some(k), &mut evicted);
            assert!(!evicted.contains(&1), "hot Main item 1 must survive scan");
        }
    }

    #[test]
    fn skia_qoi_roundtrip_is_bit_exact() {
        let (w, h) = (128u32, 128u32);
        let mut raw = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let off = ((y * w + x) * 4) as usize;
                raw[off] = (x * 2) as u8;
                raw[off + 1] = (y * 2) as u8;
                raw[off + 2] = ((x + y) / 2) as u8;
                raw[off + 3] = if x < 16 { 128 } else { 255 };
            }
        }
        let encoded = qoi_encode_if_smaller(&raw, w, h).expect("gradient compresses well");
        assert!(encoded.len() * 4 <= raw.len() * 3);
        let decoded = qoi_decode(&encoded, raw.len()).expect("decode succeeds");
        assert_eq!(decoded, raw);
    }

    #[test]
    fn managed_ids_never_overlap_skia_low_range() {
        let a = next_managed_image_id();
        let b = next_managed_image_id();
        assert_ne!(a, b);
        assert_ne!(a & 0x8000_0000, 0);
        assert_ne!(b & 0x8000_0000, 0);
    }
}
