//! State-of-the-art image memory management primitives for `ferroui-progpu`:
//!
//! 1. **Lossless QOI Codec** ([`qoi_encode_if_smaller`], [`qoi_decode`]): bit-exact 4-channel
//!    compression for cold CPU backing of GPU-resident bitmaps.
//! 2. **Pre-Filtered Separable CPU Resampler** ([`resample_to_premul_rgba8`]): eliminates UI-thread
//!    secondary WebGPU device creation and synchronous GPU readbacks during `decode_to_width`,
//!    `decode_to_height`, and `resize_bitmap`.
//! 3. **Adaptive 2D Shelf Texture Atlas with 1px Extruded Borders** ([`ShelfAtlas`]): packs
//!    `<= 512x512` immutable bitmaps into `576x576` (1.27 MiB) / `1088x1088` (4.51 MiB) pages
//!    aligned to 64px GPU tiles and 256-byte row copies with 88.6% power-of-two packing density
//!    and zero bilinear edge bleed.
//! 4. **Viewport-Transition S3-FIFO Eviction Policy** ([`VtS3FifoPolicy`]): active-protected,
//!    scan-resistant inactive GPU cache bounded strictly below GPUI's 64 MiB LRU pool (Desktop:
//!    8 MiB Small + 24 MiB Main = 32 MiB; Mobile: 4 + 12 = 16 MiB; Browser: 3 + 9 = 12 MiB).

use ferroui_rendering_contracts::media::imaging::BitmapInterpolationMode;
use ferroui_rendering_contracts::platform::{AlphaFormat, PixelFormat};
use std::collections::{HashMap, HashSet, VecDeque};

// ---------------------------------------------------------------------------
// 1. Budgets & constants (all platforms strictly below GPUI's 64 MiB LRU pool)
// ---------------------------------------------------------------------------

/// Maximum side length of an immutable bitmap packed into the shared 2D shelf atlas.
pub(crate) const ATLAS_TILE_MAX_DIM: u32 = 512;

/// Extruded border halo width on each side of an atlas tile (1px on all 4 sides).
pub(crate) const ATLAS_HALO: u32 = 1;

/// Initial small atlas page side (`9 * 64 = 576`, 256-byte row-aligned, 1.27 MiB) so light icon
/// and emoji workloads pay ~3.15x less upfront VRAM than a 1024x1024 page.
pub(crate) const ATLAS_SMALL_PAGE_DIM: u32 = 576;

/// Full atlas page side (`17 * 64 = 1088`, 256-byte row-aligned, 4.51 MiB) fitting 4x `512x512`,
/// 16x `256x256`, 64x `128x128`, 256x `64x64`, or 1024x `32x32` tiles with 1px halos at 88.6%
/// density.
pub(crate) const ATLAS_LARGE_PAGE_DIM: u32 = 1088;

/// Small-FIFO inactive GPU cap (25% of inactive budget): absorbs one-hit-wonder forward scroll
/// scans without polluting Main FIFO.
#[cfg(target_os = "emscripten")]
pub(crate) const INACTIVE_SMALL_MAX_BYTES: u64 = 3 * 1024 * 1024;
#[cfg(all(not(target_os = "emscripten"), any(target_os = "ios", target_os = "android")))]
pub(crate) const INACTIVE_SMALL_MAX_BYTES: u64 = 4 * 1024 * 1024;
#[cfg(not(any(target_os = "emscripten", target_os = "ios", target_os = "android")))]
pub(crate) const INACTIVE_SMALL_MAX_BYTES: u64 = 8 * 1024 * 1024;

/// Main-FIFO inactive GPU cap (75% of inactive budget): retains genuinely revisited textures.
#[cfg(target_os = "emscripten")]
pub(crate) const INACTIVE_MAIN_MAX_BYTES: u64 = 9 * 1024 * 1024;
#[cfg(all(not(target_os = "emscripten"), any(target_os = "ios", target_os = "android")))]
pub(crate) const INACTIVE_MAIN_MAX_BYTES: u64 = 12 * 1024 * 1024;
#[cfg(not(any(target_os = "emscripten", target_os = "ios", target_os = "android")))]
pub(crate) const INACTIVE_MAIN_MAX_BYTES: u64 = 24 * 1024 * 1024;

/// Total inactive GPU texture budget (strictly < GPUI's 64 MiB on every platform).
pub(crate) const INACTIVE_TOTAL_MAX_BYTES: u64 = INACTIVE_SMALL_MAX_BYTES + INACTIVE_MAIN_MAX_BYTES;

/// Maximum number of 0-GPU-byte ghost IDs remembered from Small FIFO evictions.
pub(crate) const GHOST_QUEUE_CAPACITY: usize = 256;

/// Frames after which an untouched inactive texture is gently reclaimed even within budget.
pub(crate) const IDLE_EVICT_FRAMES: u64 = 180;

/// Minimum raw pixel byte size eligible for background lossless QOI compaction (64 KiB).
pub(crate) const COLD_COMPACT_MIN_BYTES: usize = 64 * 1024;

// ---------------------------------------------------------------------------
// 2. Pure-Rust Lossless QOI Codec (4-channel byte-exact round-trip)
// ---------------------------------------------------------------------------

const QOI_MAGIC: [u8; 4] = *b"qoif";
const QOI_END_MARKER: [u8; 8] = [0, 0, 0, 0, 0, 0, 0, 1];
const QOI_OP_INDEX: u8 = 0x00;
const QOI_OP_DIFF: u8 = 0x40;
const QOI_OP_LUMA: u8 = 0x80;
const QOI_OP_RUN: u8 = 0xc0;
const QOI_OP_RGB: u8 = 0xfe;
const QOI_OP_RGBA: u8 = 0xff;
const QOI_MASK_2: u8 = 0xc0;

#[inline]
fn qoi_hash(p: [u8; 4]) -> usize {
    ((p[0] as usize) * 3 + (p[1] as usize) * 5 + (p[2] as usize) * 7 + (p[3] as usize) * 11) & 63
}

/// Losslessly encodes 4-byte-per-pixel `pixels` (`RGBA8888` or `BGRA8888`) into QOI format,
/// aborting early and returning `None` if the encoded stream exceeds 75% of the raw size.
pub(crate) fn qoi_encode_if_smaller(pixels: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    let expected = (width as usize).checked_mul(height as usize)?.checked_mul(4)?;
    if expected == 0 || pixels.len() != expected {
        return None;
    }
    let max_out = (expected * 3) / 4;
    if max_out <= 22 {
        return None;
    }

    let mut out = Vec::with_capacity(expected / 3 + 32);
    out.extend_from_slice(&QOI_MAGIC);
    out.extend_from_slice(&width.to_be_bytes());
    out.extend_from_slice(&height.to_be_bytes());
    out.push(4);
    out.push(0);

    let mut index = [[0u8; 4]; 64];
    let mut prev = [0u8, 0, 0, 255];
    let mut run: u8 = 0;

    let chunks = pixels.as_chunks::<4>().0;
    let last_idx = chunks.len() - 1;

    for (i, &px) in chunks.iter().enumerate() {
        if px == prev {
            run += 1;
            if run == 62 || i == last_idx {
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
                    out.push(
                        QOI_OP_DIFF
                            | (((vr + 2) as u8) << 4)
                            | (((vg + 2) as u8) << 2)
                            | ((vb + 2) as u8),
                    );
                } else if (-32..=31).contains(&vg)
                    && (-8..=7).contains(&vg_r)
                    && (-8..=7).contains(&vg_b)
                {
                    out.push(QOI_OP_LUMA | ((vg + 32) as u8));
                    out.push((((vg_r + 8) as u8) << 4) | ((vg_b + 8) as u8));
                } else {
                    out.push(QOI_OP_RGB);
                    out.push(px[0]);
                    out.push(px[1]);
                    out.push(px[2]);
                }
            } else {
                out.push(QOI_OP_RGBA);
                out.extend_from_slice(&px);
            }
        }
        prev = px;
        if out.len() + 8 > max_out {
            return None;
        }
    }

    out.extend_from_slice(&QOI_END_MARKER);
    if out.len() > max_out {
        return None;
    }
    out.shrink_to_fit();
    Some(out)
}

/// Decodes a 4-channel QOI stream back into the exact original `expected_len` raw pixel bytes.
pub(crate) fn qoi_decode(encoded: &[u8], expected_len: usize) -> Option<Vec<u8>> {
    if encoded.len() < 22 || encoded[0..4] != QOI_MAGIC || encoded[12] != 4 {
        return None;
    }
    let width = u32::from_be_bytes([encoded[4], encoded[5], encoded[6], encoded[7]]) as usize;
    let height = u32::from_be_bytes([encoded[8], encoded[9], encoded[10], encoded[11]]) as usize;
    let total_bytes = width.checked_mul(height)?.checked_mul(4)?;
    if total_bytes != expected_len {
        return None;
    }

    let mut out = vec![0u8; total_bytes];
    let mut index = [[0u8; 4]; 64];
    let mut px = [0u8, 0, 0, 255];
    let mut run: usize = 0;
    let mut pos = 14usize;
    let end_limit = encoded.len().saturating_sub(8);

    for dst in out.as_chunks_mut::<4>().0.iter_mut() {
        if run > 0 {
            run -= 1;
            *dst = px;
            continue;
        }
        if pos < end_limit {
            let b1 = encoded[pos];
            pos += 1;
            if b1 == QOI_OP_RGB {
                if pos + 3 > end_limit {
                    return None;
                }
                px[0] = encoded[pos];
                px[1] = encoded[pos + 1];
                px[2] = encoded[pos + 2];
                pos += 3;
            } else if b1 == QOI_OP_RGBA {
                if pos + 4 > end_limit {
                    return None;
                }
                px = [encoded[pos], encoded[pos + 1], encoded[pos + 2], encoded[pos + 3]];
                pos += 4;
            } else {
                match b1 & QOI_MASK_2 {
                    QOI_OP_INDEX => {
                        px = index[(b1 & 0x3f) as usize];
                    }
                    QOI_OP_DIFF => {
                        px[0] = px[0].wrapping_add(((b1 >> 4) & 0x03).wrapping_sub(2));
                        px[1] = px[1].wrapping_add(((b1 >> 2) & 0x03).wrapping_sub(2));
                        px[2] = px[2].wrapping_add((b1 & 0x03).wrapping_sub(2));
                    }
                    QOI_OP_LUMA => {
                        if pos >= end_limit {
                            return None;
                        }
                        let b2 = encoded[pos];
                        pos += 1;
                        let vg = (b1 & 0x3f).wrapping_sub(32);
                        px[0] = px[0].wrapping_add(vg.wrapping_sub(8).wrapping_add((b2 >> 4) & 0x0f));
                        px[1] = px[1].wrapping_add(vg);
                        px[2] = px[2].wrapping_add(vg.wrapping_sub(8).wrapping_add(b2 & 0x0f));
                    }
                    QOI_OP_RUN => {
                        run = (b1 & 0x3f) as usize;
                    }
                    _ => unreachable!(),
                }
            }
            index[qoi_hash(px)] = px;
        }
        *dst = px;
    }

    Some(out)
}

// ---------------------------------------------------------------------------
// 3. Fast Pure-CPU Pre-Filtered Separable Resampler
// ---------------------------------------------------------------------------

#[inline]
fn to_premul_rgba_pixel(
    row: &[u8],
    x: usize,
    format: PixelFormat,
    alpha_format: AlphaFormat,
) -> [u8; 4] {
    if format == PixelFormat::RGB565 {
        let off = x * 2;
        let v = u16::from_le_bytes([row[off], row[off + 1]]);
        let r5 = ((v >> 11) & 0x1F) as u8;
        let g6 = ((v >> 5) & 0x3F) as u8;
        let b5 = (v & 0x1F) as u8;
        return [
            (r5 << 3) | (r5 >> 2),
            (g6 << 2) | (g6 >> 4),
            (b5 << 3) | (b5 >> 2),
            255,
        ];
    }
    let off = x * 4;
    let (r, g, b, a) = if format == PixelFormat::BGRA8888 {
        (row[off + 2], row[off + 1], row[off], row[off + 3])
    } else {
        (row[off], row[off + 1], row[off + 2], row[off + 3])
    };
    match alpha_format {
        AlphaFormat::Premul => [r, g, b, a],
        AlphaFormat::Opaque => [r, g, b, 255],
        AlphaFormat::Unpremul => {
            if a == 255 {
                [r, g, b, 255]
            } else if a == 0 {
                [0, 0, 0, 0]
            } else {
                let a32 = u32::from(a);
                [
                    ((u32::from(r) * a32 + 127) / 255) as u8,
                    ((u32::from(g) * a32 + 127) / 255) as u8,
                    ((u32::from(b) * a32 + 127) / 255) as u8,
                    a,
                ]
            }
        }
    }
}

#[derive(Clone, Copy)]
enum FilterKind {
    Bilinear,
    AreaTriangle,
    Lanczos3,
}

#[inline]
fn eval_filter(kind: FilterKind, x: f64) -> f64 {
    let ax = x.abs();
    match kind {
        FilterKind::Bilinear | FilterKind::AreaTriangle => (1.0 - ax).max(0.0),
        FilterKind::Lanczos3 => {
            if ax == 0.0 {
                1.0
            } else if ax >= 3.0 {
                0.0
            } else {
                let px = std::f64::consts::PI * ax;
                let px3 = px / 3.0;
                (px.sin() / px) * (px3.sin() / px3)
            }
        }
    }
}

const FILTER_Q: i32 = 16384; // Q14 fixed-point weights sum

struct FilterTable {
    bounds: Vec<(usize, usize, usize)>, // (start_src, tap_count, weight_offset)
    weights: Vec<i32>,
}

fn build_filter_table(src_len: usize, dst_len: usize, kind: FilterKind) -> FilterTable {
    let base_radius = match kind {
        FilterKind::Bilinear | FilterKind::AreaTriangle => 1.0,
        FilterKind::Lanczos3 => 3.0,
    };
    let ratio = src_len as f64 / dst_len as f64;
    let support_scale = match kind {
        FilterKind::Bilinear => 1.0,
        FilterKind::AreaTriangle | FilterKind::Lanczos3 => ratio.max(1.0),
    };
    let radius = base_radius * support_scale;
    let inv_scale = 1.0 / support_scale;

    let mut bounds = Vec::with_capacity(dst_len);
    let mut weights = Vec::with_capacity(dst_len * ((radius.ceil() as usize) * 2 + 2));
    let mut raw = Vec::new();

    for dst_i in 0..dst_len {
        let center = (dst_i as f64 + 0.5) * ratio - 0.5;
        let left = (center - radius).floor().max(0.0) as isize;
        let right = (center + radius).ceil().min((src_len - 1) as f64) as isize;

        raw.clear();
        let mut sum = 0.0f64;
        for src_i in left..=right {
            let w = eval_filter(kind, (src_i as f64 - center) * inv_scale);
            raw.push(w);
            sum += w;
        }
        let weight_offset = weights.len();
        if sum.abs() < 1e-12 {
            let nearest = center.round().clamp(0.0, (src_len - 1) as f64) as usize;
            bounds.push((nearest, 1, weight_offset));
            weights.push(FILTER_Q);
        } else {
            let inv_sum = FILTER_Q as f64 / sum;
            let mut int_sum = 0i32;
            let mut best_idx = 0usize;
            let mut best_abs = -1.0f64;
            for (k, &w) in raw.iter().enumerate() {
                if w.abs() > best_abs {
                    best_abs = w.abs();
                    best_idx = k;
                }
                let q = (w * inv_sum).round() as i32;
                int_sum += q;
                weights.push(q);
            }
            // Fold quantization remainder into dominant tap so flat regions stay bit-exact.
            weights[weight_offset + best_idx] += FILTER_Q - int_sum;
            bounds.push((left as usize, raw.len(), weight_offset));
        }
    }
    FilterTable { bounds, weights }
}

fn convolve_horizontal(src: &[u8], src_w: usize, h: usize, table: &FilterTable, dst: &mut [u8]) {
    let dst_w = table.bounds.len();
    for y in 0..h {
        let src_row = &src[y * src_w * 4..(y + 1) * src_w * 4];
        let dst_row = &mut dst[y * dst_w * 4..(y + 1) * dst_w * 4];
        for (dx, &(start, count, w_off)) in table.bounds.iter().enumerate() {
            let mut acc = [FILTER_Q / 2; 4];
            let ws = &table.weights[w_off..w_off + count];
            for (k, &w) in ws.iter().enumerate() {
                let off = (start + k) * 4;
                acc[0] += i32::from(src_row[off]) * w;
                acc[1] += i32::from(src_row[off + 1]) * w;
                acc[2] += i32::from(src_row[off + 2]) * w;
                acc[3] += i32::from(src_row[off + 3]) * w;
            }
            let a = (acc[3] >> 14).clamp(0, 255) as u8;
            let a_i32 = i32::from(a);
            let out_off = dx * 4;
            dst_row[out_off] = (acc[0] >> 14).clamp(0, a_i32) as u8;
            dst_row[out_off + 1] = (acc[1] >> 14).clamp(0, a_i32) as u8;
            dst_row[out_off + 2] = (acc[2] >> 14).clamp(0, a_i32) as u8;
            dst_row[out_off + 3] = a;
        }
    }
}

fn convolve_vertical(src: &[u8], w: usize, table: &FilterTable, dst: &mut [u8]) {
    let row_bytes = w * 4;
    for (dy, &(start, count, w_off)) in table.bounds.iter().enumerate() {
        let dst_row = &mut dst[dy * row_bytes..(dy + 1) * row_bytes];
        let ws = &table.weights[w_off..w_off + count];
        for x in 0..w {
            let x_off = x * 4;
            let mut acc = [FILTER_Q / 2; 4];
            for (k, &w_tap) in ws.iter().enumerate() {
                let off = (start + k) * row_bytes + x_off;
                acc[0] += i32::from(src[off]) * w_tap;
                acc[1] += i32::from(src[off + 1]) * w_tap;
                acc[2] += i32::from(src[off + 2]) * w_tap;
                acc[3] += i32::from(src[off + 3]) * w_tap;
            }
            let a = (acc[3] >> 14).clamp(0, 255) as u8;
            let a_i32 = i32::from(a);
            dst_row[x_off] = (acc[0] >> 14).clamp(0, a_i32) as u8;
            dst_row[x_off + 1] = (acc[1] >> 14).clamp(0, a_i32) as u8;
            dst_row[x_off + 2] = (acc[2] >> 14).clamp(0, a_i32) as u8;
            dst_row[x_off + 3] = a;
        }
    }
}

/// Resamples a source bitmap buffer in any supported ProGPU format to tightly packed premultiplied
/// `RGBA8888` pixels of size `dst_w x dst_h` purely on CPU (zero GPU device, zero readback stall).
#[allow(clippy::too_many_arguments)]
pub(crate) fn resample_to_premul_rgba8(
    src: &[u8],
    src_row_bytes: usize,
    src_w: u32,
    src_h: u32,
    format: PixelFormat,
    alpha_format: AlphaFormat,
    dst_w: u32,
    dst_h: u32,
    mode: BitmapInterpolationMode,
) -> Vec<u8> {
    let (sw, sh, dw, dh) = (src_w as usize, src_h as usize, dst_w as usize, dst_h as usize);
    let mut out = vec![0u8; dw * dh * 4];
    if sw == 0 || sh == 0 || dw == 0 || dh == 0 {
        return out;
    }
    let bpp = if format == PixelFormat::RGB565 { 2 } else { 4 };
    if src_row_bytes < sw * bpp || src.len() < src_row_bytes * (sh - 1) + sw * bpp {
        return out;
    }

    // Nearest-neighbor fast path (zero intermediate allocation).
    if mode == BitmapInterpolationMode::None {
        for dy in 0..dh {
            let sy = (((dy as f64 + 0.5) * sh as f64 / dh as f64).floor() as usize).min(sh - 1);
            let src_row = &src[sy * src_row_bytes..];
            let dst_row = &mut out[dy * dw * 4..(dy + 1) * dw * 4];
            for dx in 0..dw {
                let sx = (((dx as f64 + 0.5) * sw as f64 / dw as f64).floor() as usize).min(sw - 1);
                let px = to_premul_rgba_pixel(src_row, sx, format, alpha_format);
                dst_row[dx * 4..dx * 4 + 4].copy_from_slice(&px);
            }
        }
        return out;
    }

    // Convert source to tightly packed premultiplied RGBA8888 (borrowing when already exact).
    let already_tight_premul =
        format == PixelFormat::RGBA8888 && alpha_format == AlphaFormat::Premul && src_row_bytes == sw * 4;
    let converted_owned;
    let src_premul: &[u8] = if already_tight_premul {
        &src[..sw * sh * 4]
    } else {
        let mut buf = vec![0u8; sw * sh * 4];
        for y in 0..sh {
            let src_row = &src[y * src_row_bytes..];
            let dst_row = &mut buf[y * sw * 4..(y + 1) * sw * 4];
            for x in 0..sw {
                let px = to_premul_rgba_pixel(src_row, x, format, alpha_format);
                dst_row[x * 4..x * 4 + 4].copy_from_slice(&px);
            }
        }
        converted_owned = buf;
        &converted_owned
    };

    if sw == dw && sh == dh {
        out.copy_from_slice(src_premul);
        return out;
    }

    let kind = match mode {
        BitmapInterpolationMode::LowQuality => FilterKind::Bilinear,
        BitmapInterpolationMode::HighQuality => FilterKind::Lanczos3,
        _ => FilterKind::AreaTriangle,
    };

    if sw == dw {
        let vt = build_filter_table(sh, dh, kind);
        convolve_vertical(src_premul, sw, &vt, &mut out);
        return out;
    }
    if sh == dh {
        let ht = build_filter_table(sw, dw, kind);
        convolve_horizontal(src_premul, sw, sh, &ht, &mut out);
        return out;
    }

    let ht = build_filter_table(sw, dw, kind);
    let vt = build_filter_table(sh, dh, kind);
    // Pick pass order that minimizes intermediate buffer memory.
    if dw.saturating_mul(sh) <= sw.saturating_mul(dh) {
        let mut tmp = vec![0u8; dw * sh * 4];
        convolve_horizontal(src_premul, sw, sh, &ht, &mut tmp);
        convolve_vertical(&tmp, dw, &vt, &mut out);
    } else {
        let mut tmp = vec![0u8; sw * dh * 4];
        convolve_vertical(src_premul, sw, &vt, &mut tmp);
        convolve_horizontal(&tmp, sw, dh, &ht, &mut out);
    }
    out
}

// ---------------------------------------------------------------------------
// 4. Adaptive 2D Shelf Texture Atlas with 1px Extruded Border Halo
// ---------------------------------------------------------------------------

/// Allocated sub-rectangle inside a 2D shelf atlas page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AtlasSlot {
    pub(crate) page_id: u64,
    pub(crate) shelf_idx: u16,
    /// Outer padded slot origin including the 1px extruded left/top border.
    pub(crate) slot_x: u16,
    pub(crate) slot_y: u16,
    /// Outer padded width (`width + 2`) and height (`height + 2`).
    pub(crate) slot_w: u16,
    pub(crate) slot_h: u16,
    /// Inner logical bitmap origin (`slot_x + 1, slot_y + 1`).
    pub(crate) content_x: u16,
    pub(crate) content_y: u16,
    /// Logical bitmap dimensions.
    pub(crate) width: u16,
    pub(crate) height: u16,
}

#[derive(Debug)]
struct Shelf {
    y: u16,
    height: u16,
    alloc_x: u16,
    /// Coalesced freed horizontal `(x, width)` spans inside this shelf.
    free_spans: Vec<(u16, u16)>,
}

impl Shelf {
    fn try_alloc(&mut self, slot_w: u16, page_width: u16) -> Option<u16> {
        // Best-fit among freed spans to minimize fragmentation.
        let mut best: Option<(usize, u16)> = None;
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
        if u32::from(self.alloc_x) + u32::from(slot_w) <= u32::from(page_width) {
            let x = self.alloc_x;
            self.alloc_x += slot_w;
            return Some(x);
        }
        None
    }

    fn free_span(&mut self, x: u16, w: u16) {
        self.free_spans.push((x, w));
        self.free_spans.sort_unstable_by_key(|&(sx, _)| sx);
        // Coalesce adjacent spans.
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
        // Reclaim trailing span back into bump cursor.
        while let Some(&(sx, sw)) = self.free_spans.last() {
            if sx + sw == self.alloc_x {
                self.alloc_x = sx;
                self.free_spans.pop();
            } else {
                break;
            }
        }
    }
}

struct AtlasPage<T> {
    id: u64,
    dim: u16,
    next_y: u16,
    shelves: Vec<Shelf>,
    live_tiles: usize,
    texture: T,
}

/// Quantizes `slot_h` (`h + 2`) to standard power-of-two + halo shelf buckets so freed slots are
/// reused cleanly across common icon/thumbnail sizes with zero vertical waste.
#[inline]
pub(crate) fn quantize_shelf_height(slot_h: u16) -> u16 {
    const BUCKETS: [u16; 10] = [18, 34, 50, 66, 98, 130, 194, 258, 386, 514];
    for &b in &BUCKETS {
        if slot_h <= b {
            return b;
        }
    }
    slot_h
}

/// Generic 2D Shelf Texture Atlas with adaptive initial page sizing (`576x576` → `1088x1088`),
/// 1px extruded border halos, coalesced free-span reuse, and immediate empty-page reclamation.
pub(crate) struct ShelfAtlas<T> {
    next_page_id: u64,
    pages: Vec<AtlasPage<T>>,
    total_bytes: u64,
}

impl<T> ShelfAtlas<T> {
    pub(crate) fn new() -> Self {
        Self {
            next_page_id: 1,
            pages: Vec::new(),
            total_bytes: 0,
        }
    }

    pub(crate) fn can_pack(width: u32, height: u32) -> bool {
        width >= 1 && height >= 1 && width <= ATLAS_TILE_MAX_DIM && height <= ATLAS_TILE_MAX_DIM
    }

    /// Allocates a slot for a `width x height` bitmap, creating a new backing page via `make_page`
    /// if no existing page has room. Returns `(slot, &T)`.
    pub(crate) fn allocate(&mut self, width: u32, height: u32, make_page: impl FnOnce(u32) -> T) -> (AtlasSlot, &T) {
        debug_assert!(Self::can_pack(width, height));
        let slot_w = (width + ATLAS_HALO * 2) as u16;
        let slot_h = (height + ATLAS_HALO * 2) as u16;
        let shelf_h = quantize_shelf_height(slot_h);

        // 1. Try existing pages (prefer matching-height shelf, then open a new shelf).
        for page_idx in 0..self.pages.len() {
            let page = &mut self.pages[page_idx];
            if let Some(slot) = Self::try_alloc_in_page(page, width as u16, height as u16, slot_w, slot_h, shelf_h) {
                return (slot, &self.pages[page_idx].texture);
            }
        }

        // 2. Allocate a new adaptive page: 576x576 (1.27 MiB) for the first small page,
        //    1088x1088 (4.51 MiB) for subsequent pages or large bursts.
        let dim = if self.pages.is_empty()
            && u32::from(slot_w) <= ATLAS_SMALL_PAGE_DIM
            && u32::from(shelf_h) <= ATLAS_SMALL_PAGE_DIM
        {
            ATLAS_SMALL_PAGE_DIM
        } else {
            ATLAS_LARGE_PAGE_DIM
        };
        let page_id = self.next_page_id;
        self.next_page_id += 1;
        let texture = make_page(dim);
        let page_bytes = u64::from(dim) * u64::from(dim) * 4;
        self.total_bytes = self.total_bytes.saturating_add(page_bytes);
        self.pages.push(AtlasPage {
            id: page_id,
            dim: dim as u16,
            next_y: 0,
            shelves: Vec::new(),
            live_tiles: 0,
            texture,
        });
        let page_idx = self.pages.len() - 1;
        let slot = Self::try_alloc_in_page(
            &mut self.pages[page_idx],
            width as u16,
            height as u16,
            slot_w,
            slot_h,
            shelf_h,
        )
        .expect("fresh atlas page must fit tile <= 512x512");
        (slot, &self.pages[page_idx].texture)
    }

    fn try_alloc_in_page(
        page: &mut AtlasPage<T>,
        width: u16,
        height: u16,
        slot_w: u16,
        slot_h: u16,
        shelf_h: u16,
    ) -> Option<AtlasSlot> {
        let max_acceptable_h = shelf_h.saturating_add((shelf_h / 4).max(16));
        for (idx, shelf) in page.shelves.iter_mut().enumerate() {
            if shelf.height >= slot_h && shelf.height <= max_acceptable_h {
                if let Some(x) = shelf.try_alloc(slot_w, page.dim) {
                    page.live_tiles += 1;
                    return Some(AtlasSlot {
                        page_id: page.id,
                        shelf_idx: idx as u16,
                        slot_x: x,
                        slot_y: shelf.y,
                        slot_w,
                        slot_h,
                        content_x: x + ATLAS_HALO as u16,
                        content_y: shelf.y + ATLAS_HALO as u16,
                        width,
                        height,
                    });
                }
            }
        }
        if u32::from(page.next_y) + u32::from(shelf_h) <= u32::from(page.dim) && slot_w <= page.dim {
            let y = page.next_y;
            page.next_y += shelf_h;
            let idx = page.shelves.len();
            page.shelves.push(Shelf {
                y,
                height: shelf_h,
                alloc_x: slot_w,
                free_spans: Vec::new(),
            });
            page.live_tiles += 1;
            return Some(AtlasSlot {
                page_id: page.id,
                shelf_idx: idx as u16,
                slot_x: 0,
                slot_y: y,
                slot_w,
                slot_h,
                content_x: ATLAS_HALO as u16,
                content_y: y + ATLAS_HALO as u16,
                width,
                height,
            });
        }
        None
    }

    /// Frees `slot`, returning the backing page `T` for immediate GPU destruction when the page
    /// reaches zero live tiles.
    pub(crate) fn free(&mut self, slot: AtlasSlot) -> Option<T> {
        let page_idx = self.pages.iter().position(|p| p.id == slot.page_id)?;
        let page = &mut self.pages[page_idx];
        if let Some(shelf) = page.shelves.get_mut(slot.shelf_idx as usize) {
            shelf.free_span(slot.slot_x, slot.slot_w);
        }
        page.live_tiles = page.live_tiles.saturating_sub(1);
        if page.live_tiles == 0 {
            let removed = self.pages.remove(page_idx);
            let page_bytes = u64::from(removed.dim) * u64::from(removed.dim) * 4;
            self.total_bytes = self.total_bytes.saturating_sub(page_bytes);
            Some(removed.texture)
        } else {
            None
        }
    }

    pub(crate) fn total_bytes(&self) -> u64 {
        self.total_bytes
    }

    #[cfg(test)]
    pub(crate) fn page_count(&self) -> usize {
        self.pages.len()
    }
}

/// Builds a `(width + 2) x (height + 2)` `RGBA8` upload buffer with a 1px extruded border halo on
/// all 4 sides into reusable `scratch`, optionally swizzling `BGRA8` → `RGBA8` in the same pass.
pub(crate) fn build_extruded_rgba8(
    src: &[u8],
    width: u32,
    height: u32,
    bgra: bool,
    scratch: &mut Vec<u8>,
) -> (u32, u32) {
    let w = width as usize;
    let h = height as usize;
    let pad_w = w + 2;
    let pad_h = h + 2;
    let out_len = pad_w * pad_h * 4;
    scratch.clear();
    scratch.resize(out_len, 0);

    let copy_px = |dst: &mut [u8], s: &[u8]| {
        if bgra {
            dst[0] = s[2];
            dst[1] = s[1];
            dst[2] = s[0];
            dst[3] = s[3];
        } else {
            dst.copy_from_slice(s);
        }
    };

    let dst_row_bytes = pad_w * 4;
    let src_row_bytes = w * 4;
    for y in 0..h {
        let src_row = &src[y * src_row_bytes..(y + 1) * src_row_bytes];
        let dst_row = &mut scratch[(y + 1) * dst_row_bytes..(y + 2) * dst_row_bytes];
        // Left halo pixel = first pixel of row.
        copy_px(&mut dst_row[0..4], &src_row[0..4]);
        // Center pixels.
        if bgra {
            for (d, s) in dst_row[4..4 + src_row_bytes]
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(src_row.as_chunks::<4>().0.iter())
            {
                d[0] = s[2];
                d[1] = s[1];
                d[2] = s[0];
                d[3] = s[3];
            }
        } else {
            dst_row[4..4 + src_row_bytes].copy_from_slice(src_row);
        }
        // Right halo pixel = last pixel of row.
        copy_px(&mut dst_row[4 + src_row_bytes..8 + src_row_bytes], &src_row[src_row_bytes - 4..src_row_bytes]);
    }
    // Top halo row = copy of first interior row (including corners).
    scratch.copy_within(dst_row_bytes..2 * dst_row_bytes, 0);
    // Bottom halo row = copy of last interior row (including corners).
    let last_interior = h * dst_row_bytes;
    let bottom_row = (h + 1) * dst_row_bytes;
    scratch.copy_within(last_interior..last_interior + dst_row_bytes, bottom_row);

    (pad_w as u32, pad_h as u32)
}

// ---------------------------------------------------------------------------
// 5. Viewport-Transition S3-FIFO Eviction Policy (VT-S3-FIFO)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CacheQueue {
    Active,
    Small,
    Main,
}

#[derive(Clone, Copy, Debug)]
struct PolicyEntry {
    bytes: u64,
    queue: CacheQueue,
    freq: u8,
    last_frame: u64,
}

/// Active-protected, scan-resistant Viewport-Transition S3-FIFO eviction policy.
///
/// - Entries painted in the current frame live in `Active` and are never evicted mid-frame.
/// - On leaving the viewport (`last_frame < current_frame`), an entry enters `Small` FIFO (25% cap)
///   with `freq = 0` unless its ID is in the 0-GPU-byte `Ghost` queue, in which case it enters
///   `Main` FIFO (75% cap).
/// - Re-entering the viewport from `Small` or `Main` increments `freq = (freq + 1).min(3)`.
/// - Pure forward virtualized scans never promote items into `Main`, bounding inactive GPU memory
///   strictly to `small_cap` (8 MiB desktop / 4 MiB mobile / 3 MiB browser — up to 8x lower than
///   GPUI's 64 MiB LRU pool).
pub(crate) struct VtS3FifoPolicy {
    small_cap: u64,
    main_cap: u64,
    small_bytes: u64,
    main_bytes: u64,
    active_bytes: u64,
    entries: HashMap<u64, PolicyEntry>,
    small_queue: VecDeque<u64>,
    main_queue: VecDeque<u64>,
    ghost_queue: VecDeque<u64>,
    ghost_set: HashSet<u64>,
}

impl VtS3FifoPolicy {
    pub(crate) fn new(small_cap: u64, main_cap: u64) -> Self {
        Self {
            small_cap,
            main_cap,
            small_bytes: 0,
            main_bytes: 0,
            active_bytes: 0,
            entries: HashMap::new(),
            small_queue: VecDeque::new(),
            main_queue: VecDeque::new(),
            ghost_queue: VecDeque::new(),
            ghost_set: HashSet::new(),
        }
    }

    pub(crate) fn with_default_budgets() -> Self {
        Self::new(INACTIVE_SMALL_MAX_BYTES, INACTIVE_MAIN_MAX_BYTES)
    }

    #[allow(dead_code)]
    pub(crate) fn inactive_bytes(&self) -> u64 {
        self.small_bytes.saturating_add(self.main_bytes)
    }

    #[allow(dead_code)]
    pub(crate) fn small_bytes(&self) -> u64 {
        self.small_bytes
    }

    #[allow(dead_code)]
    pub(crate) fn main_bytes(&self) -> u64 {
        self.main_bytes
    }

    #[allow(dead_code)]
    pub(crate) fn active_bytes(&self) -> u64 {
        self.active_bytes
    }

    #[allow(dead_code)]
    pub(crate) fn total_cap(&self) -> u64 {
        self.small_cap.saturating_add(self.main_cap)
    }

    /// Records a newly uploaded entry as `Active` in `frame`.
    pub(crate) fn insert_active(&mut self, id: u64, bytes: u64, frame: u64) {
        self.remove(id);
        self.entries.insert(
            id,
            PolicyEntry {
                bytes,
                queue: CacheQueue::Active,
                freq: 0,
                last_frame: frame,
            },
        );
        self.active_bytes = self.active_bytes.saturating_add(bytes);
    }

    /// Marks an existing resident entry as active in `frame`. Transitions from inactive (`Small` or
    /// `Main`) back to `Active` count as a genuine cache revisit and increment `freq` up to 3.
    pub(crate) fn touch(&mut self, id: u64, frame: u64) {
        let Some(entry) = self.entries.get_mut(&id) else {
            return;
        };
        match entry.queue {
            CacheQueue::Active => {}
            CacheQueue::Small => {
                self.small_bytes = self.small_bytes.saturating_sub(entry.bytes);
                self.active_bytes = self.active_bytes.saturating_add(entry.bytes);
                entry.queue = CacheQueue::Active;
                entry.freq = entry.freq.saturating_add(1).min(3);
            }
            CacheQueue::Main => {
                self.main_bytes = self.main_bytes.saturating_sub(entry.bytes);
                self.active_bytes = self.active_bytes.saturating_add(entry.bytes);
                entry.queue = CacheQueue::Active;
                entry.freq = entry.freq.saturating_add(1).min(3);
            }
        }
        entry.last_frame = frame;
    }

    /// Removes `id` from all resident accounting (e.g. deterministic bitmap dispose/drop).
    pub(crate) fn remove(&mut self, id: u64) -> bool {
        let Some(entry) = self.entries.remove(&id) else {
            return false;
        };
        match entry.queue {
            CacheQueue::Active => self.active_bytes = self.active_bytes.saturating_sub(entry.bytes),
            CacheQueue::Small => self.small_bytes = self.small_bytes.saturating_sub(entry.bytes),
            CacheQueue::Main => self.main_bytes = self.main_bytes.saturating_sub(entry.bytes),
        }
        true
    }

    fn record_ghost(&mut self, id: u64) {
        if self.ghost_set.insert(id) {
            if self.ghost_queue.len() >= GHOST_QUEUE_CAPACITY {
                if let Some(old) = self.ghost_queue.pop_front() {
                    self.ghost_set.remove(&old);
                }
            }
            self.ghost_queue.push_back(id);
        }
    }

    /// Advances end-of-frame transitions and collects evicted IDs in S3-FIFO order while protecting
    /// all current-frame active entries and any externally pinned entries (`is_pinned(id) == true`).
    pub(crate) fn end_frame(
        &mut self,
        current_frame: u64,
        is_pinned: impl Fn(u64) -> bool,
        evicted: &mut Vec<u64>,
    ) {
        // 1. Transition entries that left the viewport (`Active` with `last_frame < current_frame`)
        //    into Small or Main FIFO.
        let mut leaving: Vec<(u64, u64, u8)> = Vec::new();
        for (&id, entry) in &self.entries {
            if entry.queue == CacheQueue::Active && entry.last_frame < current_frame {
                leaving.push((id, entry.bytes, entry.freq));
            }
        }
        leaving.sort_unstable_by_key(|&(id, _, _)| id);
        for (id, bytes, freq) in leaving {
            if let Some(entry) = self.entries.get_mut(&id) {
                self.active_bytes = self.active_bytes.saturating_sub(bytes);
                let in_ghost = self.ghost_set.remove(&id);
                if in_ghost || freq > 0 {
                    entry.queue = CacheQueue::Main;
                    if in_ghost {
                        entry.freq = 0;
                    }
                    self.main_bytes = self.main_bytes.saturating_add(bytes);
                    self.main_queue.push_back(id);
                } else {
                    entry.queue = CacheQueue::Small;
                    self.small_bytes = self.small_bytes.saturating_add(bytes);
                    self.small_queue.push_back(id);
                }
            }
        }

        // 2. Idle decay: reclaim untouched inactive entries older than IDLE_EVICT_FRAMES.
        let mut idle_expired = Vec::new();
        for (&id, entry) in &self.entries {
            if entry.queue != CacheQueue::Active
                && current_frame.saturating_sub(entry.last_frame) >= IDLE_EVICT_FRAMES
                && !is_pinned(id)
            {
                idle_expired.push(id);
            }
        }
        for id in idle_expired {
            if self.remove(id) {
                evicted.push(id);
            }
        }

        // 3. Enforce Small FIFO cap (`small_bytes <= small_cap`).
        let mut small_scans = self.small_queue.len();
        while self.small_bytes > self.small_cap && small_scans > 0 {
            let Some(id) = self.small_queue.pop_front() else {
                break;
            };
            small_scans -= 1;
            let Some(entry) = self.entries.get_mut(&id) else {
                continue;
            };
            if entry.queue != CacheQueue::Small {
                continue;
            }
            if is_pinned(id) {
                self.small_queue.push_back(id);
                continue;
            }
            let bytes = entry.bytes;
            if entry.freq > 0 {
                // Promote revisited entry from Small -> Main FIFO.
                entry.freq = 0;
                entry.queue = CacheQueue::Main;
                self.small_bytes = self.small_bytes.saturating_sub(bytes);
                self.main_bytes = self.main_bytes.saturating_add(bytes);
                self.main_queue.push_back(id);
            } else {
                self.entries.remove(&id);
                self.small_bytes = self.small_bytes.saturating_sub(bytes);
                self.record_ghost(id);
                evicted.push(id);
            }
        }

        // 4. Enforce Main FIFO cap (`main_bytes <= main_cap`) and total inactive cap.
        let total_cap = self.total_cap();
        let mut main_scans = self.main_queue.len().saturating_mul(4);
        while (self.main_bytes > self.main_cap || self.inactive_bytes() > total_cap) && main_scans > 0 {
            let Some(id) = self.main_queue.pop_front() else {
                break;
            };
            main_scans -= 1;
            let Some(entry) = self.entries.get_mut(&id) else {
                continue;
            };
            if entry.queue != CacheQueue::Main {
                continue;
            }
            if is_pinned(id) {
                self.main_queue.push_back(id);
                continue;
            }
            if entry.freq > 0 {
                entry.freq -= 1;
                self.main_queue.push_back(id);
            } else {
                let bytes = entry.bytes;
                self.entries.remove(&id);
                self.main_bytes = self.main_bytes.saturating_sub(bytes);
                evicted.push(id);
            }
        }

        // Compact stale IDs if queues grow much larger than live entries.
        let max_q = self.entries.len().saturating_mul(4).max(64);
        if self.small_queue.len() > max_q {
            let entries = &self.entries;
            self.small_queue
                .retain(|id| entries.get(id).is_some_and(|e| e.queue == CacheQueue::Small));
        }
        if self.main_queue.len() > max_q {
            let entries = &self.entries;
            self.main_queue
                .retain(|id| entries.get(id).is_some_and(|e| e.queue == CacheQueue::Main));
        }
    }

    /// Evicts all unpinned inactive entries (e.g. `MemoryTrimLevel::Background` / `Critical`).
    pub(crate) fn evict_all_inactive(&mut self, is_pinned: impl Fn(u64) -> bool, evicted: &mut Vec<u64>) {
        let candidates: Vec<u64> = self
            .entries
            .iter()
            .filter(|(&id, e)| e.queue != CacheQueue::Active && !is_pinned(id))
            .map(|(&id, _)| id)
            .collect();
        for id in candidates {
            if self.remove(id) {
                evicted.push(id);
            }
        }
        self.small_queue.clear();
        self.main_queue.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qoi_roundtrip_bit_exact_on_gradient_and_alpha() {
        let (w, h) = (128u32, 96u32);
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                pixels[i] = ((x * 2) & 0xff) as u8;
                pixels[i + 1] = ((y * 2) & 0xff) as u8;
                pixels[i + 2] = ((x + y) & 0xff) as u8;
                pixels[i + 3] = if (x + y) % 17 == 0 { 128 } else { 255 };
            }
        }
        let encoded = qoi_encode_if_smaller(&pixels, w, h).expect("gradient compresses well");
        assert!(encoded.len() * 4 <= pixels.len() * 3);
        let decoded = qoi_decode(&encoded, pixels.len()).expect("valid QOI");
        assert_eq!(decoded, pixels);
    }

    #[test]
    fn qoi_rejects_incompressible_noise_above_75_percent() {
        let (w, h) = (64u32, 64u32);
        let mut state = 0x1234_5678_9abc_def0u64;
        let mut noise = vec![0u8; (w * h * 4) as usize];
        for b in &mut noise {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            *b = (state >> 56) as u8;
        }
        assert!(qoi_encode_if_smaller(&noise, w, h).is_none());
    }

    #[test]
    fn resampler_preserves_solid_color_and_downscales_cleanly() {
        let (sw, sh) = (64u32, 64u32);
        let mut solid = Vec::with_capacity((sw * sh * 4) as usize);
        for _ in 0..(sw * sh) {
            solid.extend_from_slice(&[200, 100, 50, 255]);
        }
        for mode in [
            BitmapInterpolationMode::None,
            BitmapInterpolationMode::LowQuality,
            BitmapInterpolationMode::MediumQuality,
            BitmapInterpolationMode::HighQuality,
        ] {
            let out = resample_to_premul_rgba8(
                &solid,
                (sw * 4) as usize,
                sw,
                sh,
                PixelFormat::RGBA8888,
                AlphaFormat::Premul,
                16,
                16,
                mode,
            );
            assert_eq!(out.len(), 16 * 16 * 4);
            for px in out.as_chunks::<4>().0 {
                assert_eq!(*px, [200, 100, 50, 255], "solid color drift in mode {mode:?}");
            }
        }
    }

    #[test]
    fn shelf_atlas_packs_16_tiles_of_256_in_1088_and_reclaims_empty_pages() {
        let mut atlas: ShelfAtlas<u32> = ShelfAtlas::new();
        // First 4 tiles fit in initial 576x576 page (1.27 MiB).
        let mut slots = Vec::new();
        for _ in 0..4 {
            let (slot, _) = atlas.allocate(256, 256, |dim| dim);
            assert_eq!(slot.content_x, slot.slot_x + 1);
            assert_eq!(slot.content_y, slot.slot_y + 1);
            slots.push(slot);
        }
        assert_eq!(atlas.page_count(), 1);
        assert_eq!(atlas.total_bytes(), u64::from(ATLAS_SMALL_PAGE_DIM) * u64::from(ATLAS_SMALL_PAGE_DIM) * 4);

        // Next 16 tiles fit in ONE 1088x1088 page (88.6% density).
        for _ in 0..16 {
            let (slot, _) = atlas.allocate(256, 256, |dim| dim);
            slots.push(slot);
        }
        assert_eq!(atlas.page_count(), 2);

        // Freeing all tiles destroys both pages back to 0 bytes.
        let mut destroyed = 0;
        for slot in slots {
            if atlas.free(slot).is_some() {
                destroyed += 1;
            }
        }
        assert_eq!(destroyed, 2);
        assert_eq!(atlas.page_count(), 0);
        assert_eq!(atlas.total_bytes(), 0);
    }

    #[test]
    fn vt_s3fifo_forward_scan_stays_within_small_cap_never_pollutes_main() {
        let mb = 1024 * 1024;
        let mut policy = VtS3FifoPolicy::new(8 * mb, 24 * mb);
        let mut evicted = Vec::new();

        // Simulate 200 frames of pure forward scrolling, 1 new 4 MiB photo per frame.
        for frame in 1..=200u64 {
            policy.insert_active(frame, 4 * mb, frame);
            evicted.clear();
            policy.end_frame(frame, |_| false, &mut evicted);
            assert!(
                policy.inactive_bytes() <= 8 * mb,
                "forward scan polluted beyond Small FIFO 8 MiB cap: {}",
                policy.inactive_bytes()
            );
            assert_eq!(policy.main_bytes(), 0, "one-hit wonders must never enter Main FIFO");
        }
    }

    #[test]
    fn vt_s3fifo_revisited_items_promote_to_main_and_survive_scans() {
        let mb = 1024 * 1024;
        let mut policy = VtS3FifoPolicy::new(8 * mb, 24 * mb);
        let mut evicted = Vec::new();

        // Insert hot image 1 at frame 1, leave viewport at frame 2, revisit at frame 3!
        policy.insert_active(1, 4 * mb, 1);
        policy.end_frame(1, |_| false, &mut evicted);
        policy.end_frame(2, |_| false, &mut evicted); // 1 -> Small (freq=0)
        policy.touch(1, 3); // Re-entry hit! freq -> 1
        policy.end_frame(3, |_| false, &mut evicted);
        policy.end_frame(4, |_| false, &mut evicted); // 1 leaves with freq=1 -> Main!
        assert_eq!(policy.main_bytes(), 4 * mb);

        // Stream 10 one-hit wonders through Small FIFO: hot image 1 in Main stays resident!
        for i in 10..20u64 {
            let frame = i;
            policy.insert_active(i, 4 * mb, frame);
            evicted.clear();
            policy.end_frame(frame, |_| false, &mut evicted);
            assert!(!evicted.contains(&1), "hot Main entry 1 should survive scan at frame {frame}");
        }
        assert!(policy.inactive_bytes() <= 32 * mb);
    }
}
