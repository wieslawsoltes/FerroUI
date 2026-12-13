//! Thread-local pinned shared-memory command ring (`FerroSkiaRing`) enabling
//! .NET 11 to encode hundreds/thousands of `SKCanvas` draw, clip, transform,
//! inline-paint, polyline, path, image, bitmap, and text commands directly into
//! shared memory with ZERO P/Invoke per call, replaying them onto any owned
//! `skia_safe::Surface` canvas OR live borrowed FerroUI `ISkiaApiLease` canvas
//! in a single C ABI call.

use crate::ops::with_font_mgr;
use crate::types::{
    blend_mode_from_u32, clip_op_from_u8, matrix_from_f32_9, paint_style_from_u32, stroke_cap_from_u32,
    stroke_join_from_u32, FerroSkiaInlinePaint, FerroSkiaSampling,
};
use skia_safe as sk;
use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

/// Magic layout identifier (`'SKIA'` = `0x534B4941`).
pub const FERRO_SKIA_RING_LAYOUT: u32 = 0x534B_4941;
pub const FERRO_SKIA_RING_DEFAULT_CAP: u32 = 256 * 1024;
pub const FERRO_SKIA_RING_MAX_CAP: u32 = 32 * 1024 * 1024;

/// Record flag bit: paint payload carries a native `*const sk::Paint` (8 bytes)
/// instead of a 16-byte `FerroSkiaInlinePaint` POD.
pub const FERRO_SKIA_FLAG_NATIVE_PAINT: u16 = 0x8000;

/// Record flag bit: reuse the immediately preceding inline paint state without
/// encoding any paint payload (0 bytes instead of 16 bytes).
pub const FERRO_SKIA_FLAG_REUSE_LAST_PAINT: u16 = 0x4000;

// ---- Command Ring Opcodes ----------------------------------------------------------------------
pub const SKOP_CLEAR: u16 = 1;
pub const SKOP_SAVE: u16 = 2;
pub const SKOP_SAVE_LAYER: u16 = 3;
pub const SKOP_RESTORE: u16 = 4;
pub const SKOP_RESTORE_TO_COUNT: u16 = 5;
pub const SKOP_TRANSLATE: u16 = 6;
pub const SKOP_SCALE: u16 = 7;
pub const SKOP_ROTATE: u16 = 8;
pub const SKOP_SKEW: u16 = 9;
pub const SKOP_CONCAT_M33: u16 = 10;
pub const SKOP_SET_MATRIX_M33: u16 = 11;
pub const SKOP_RESET_MATRIX: u16 = 12;
pub const SKOP_CLIP_RECT: u16 = 13;
pub const SKOP_CLIP_RRECT: u16 = 14;
pub const SKOP_CLIP_PATH: u16 = 15;
pub const SKOP_DRAW_COLOR: u16 = 16;
pub const SKOP_DRAW_RECT: u16 = 17;
pub const SKOP_DRAW_ROUND_RECT: u16 = 18;
pub const SKOP_DRAW_RRECT_RADII: u16 = 19;
pub const SKOP_DRAW_OVAL: u16 = 20;
pub const SKOP_DRAW_CIRCLE: u16 = 21;
pub const SKOP_DRAW_LINE: u16 = 22;
pub const SKOP_DRAW_ARC: u16 = 23;
pub const SKOP_DRAW_POINTS: u16 = 24;
pub const SKOP_DRAW_POLYLINE: u16 = 25;
pub const SKOP_DRAW_PATH: u16 = 26;
pub const SKOP_DRAW_IMAGE_AT: u16 = 27;
pub const SKOP_DRAW_IMAGE_RECT: u16 = 28;
pub const SKOP_DRAW_TEXT_UTF8: u16 = 29;
pub const SKOP_DRAW_TEXT_BLOB: u16 = 30;
pub const SKOP_DRAW_PICTURE: u16 = 31;
pub const SKOP_DRAW_REGION: u16 = 32;
pub const SKOP_DRAW_PAINT: u16 = 33;
pub const SKOP_DRAW_BITMAP: u16 = 34;
pub const SKOP_DRAW_BITMAP_RECT: u16 = 35;

/// Descriptor exposed to .NET 11 per thread. The buffer, atomic counters, and
/// descriptor are heap-pinned via `Box::into_raw` and remain at stable addresses
/// for the lifetime of the thread.
#[repr(C)]
pub struct FerroSkiaRing {
    pub layout: u32,
    pub capacity: u32,
    pub buffer: *mut u8,
    pub write_pos: *mut u32,
    pub flush_count: *mut u64,
    pub op_count: *mut u64,
}

struct ThreadRingState {
    /// Active 8-byte-aligned command buffer (`len() * 8 == capacity`).
    buf: Box<[u64]>,
    /// Any previously grown buffers kept alive for the thread lifetime so no
    /// cached pointer can ever dangle even if a caller re-inits with larger cap.
    retired_bufs: Vec<Box<[u64]>>,
    write_pos: *mut AtomicU32,
    flush_count: *mut AtomicU64,
    op_count: *mut AtomicU64,
    descriptor: *mut FerroSkiaRing,
}

impl Drop for ThreadRingState {
    fn drop(&mut self) {
        unsafe {
            drop(Box::from_raw(self.descriptor));
            drop(Box::from_raw(self.write_pos));
            drop(Box::from_raw(self.flush_count));
            drop(Box::from_raw(self.op_count));
        }
    }
}

impl ThreadRingState {
    fn new(capacity: u32) -> Self {
        let cap = capacity.clamp(4096, FERRO_SKIA_RING_MAX_CAP) as usize;
        // Round up to 64-byte multiple (8 u64 words)
        let aligned_cap = (cap + 63) & !63;
        let mut buf = vec![0u64; aligned_cap / 8].into_boxed_slice();
        let buf_ptr = buf.as_mut_ptr().cast::<u8>();

        let write_pos = Box::into_raw(Box::new(AtomicU32::new(0)));
        let flush_count = Box::into_raw(Box::new(AtomicU64::new(0)));
        let op_count = Box::into_raw(Box::new(AtomicU64::new(0)));
        let descriptor = Box::into_raw(Box::new(FerroSkiaRing {
            layout: FERRO_SKIA_RING_LAYOUT,
            capacity: aligned_cap as u32,
            buffer: buf_ptr,
            write_pos: write_pos.cast::<u32>(),
            flush_count: flush_count.cast::<u64>(),
            op_count: op_count.cast::<u64>(),
        }));

        Self {
            buf,
            retired_bufs: Vec::new(),
            write_pos,
            flush_count,
            op_count,
            descriptor,
        }
    }

    fn ensure_capacity(&mut self, capacity: u32) {
        let target = capacity.clamp(4096, FERRO_SKIA_RING_MAX_CAP) as usize;
        let aligned = (target + 63) & !63;
        let current_bytes = self.buf.len() * 8;
        if aligned > current_bytes {
            let mut next = vec![0u64; aligned / 8].into_boxed_slice();
            let wp = (unsafe { (*self.write_pos).load(Ordering::Acquire) } as usize).min(current_bytes);
            if wp > 0 {
                unsafe {
                    std::ptr::copy_nonoverlapping(
                        self.buf.as_ptr().cast::<u8>(),
                        next.as_mut_ptr().cast::<u8>(),
                        wp,
                    );
                }
            }
            let next_ptr = next.as_mut_ptr().cast::<u8>();
            let old = std::mem::replace(&mut self.buf, next);
            self.retired_bufs.push(old);
            unsafe {
                (*self.descriptor).buffer = next_ptr;
                (*self.descriptor).capacity = aligned as u32;
            }
        }
    }

    #[inline]
    fn capacity_bytes(&self) -> usize {
        self.buf.len() * 8
    }
}

/// Persistent per-thread replay objects reused across flushes (zero C++ `SkPaint`
/// / `SkPathBuilder` construction overhead per flush).
struct ReplayScratch {
    inline_paint: sk::Paint,
    default_paint: sk::Paint,
    last_pod: FerroSkiaInlinePaint,
    has_pod: bool,
    polyline_builder: sk::PathBuilder,
    default_font: Option<sk::Font>,
}

impl ReplayScratch {
    fn new() -> Self {
        Self {
            inline_paint: sk::Paint::default(),
            default_paint: sk::Paint::default(),
            last_pod: FerroSkiaInlinePaint {
                color: 0xFF00_0000,
                flags: 0,
                stroke_width: 0.0,
                stroke_miter: 4.0,
            },
            has_pod: false,
            polyline_builder: sk::PathBuilder::new(),
            default_font: None,
        }
    }

    #[inline]
    fn default_font(&mut self) -> &sk::Font {
        self.default_font.get_or_insert_with(|| {
            if let Some(tf) = with_font_mgr(|mgr| mgr.legacy_make_typeface(None, sk::FontStyle::normal())) {
                sk::Font::from_typeface(tf, 12.0)
            } else {
                let mut f = sk::Font::default();
                f.set_size(12.0);
                f
            }
        })
    }
}

thread_local! {
    static SKIA_RING: RefCell<Option<ThreadRingState>> = const { RefCell::new(None) };
    static REPLAY_SCRATCH: RefCell<Option<ReplayScratch>> = const { RefCell::new(None) };
}

#[inline(always)]
const fn paint_payload_size(flags: u16) -> usize {
    if (flags & FERRO_SKIA_FLAG_REUSE_LAST_PAINT) != 0 {
        0
    } else if (flags & FERRO_SKIA_FLAG_NATIVE_PAINT) != 0 {
        8
    } else {
        16
    }
}

#[inline(always)]
unsafe fn read_u16(ptr: *const u8, off: usize) -> u16 {
    std::ptr::read_unaligned(ptr.add(off).cast::<u16>())
}

#[inline(always)]
unsafe fn read_u32(ptr: *const u8, off: usize) -> u32 {
    std::ptr::read_unaligned(ptr.add(off).cast::<u32>())
}

#[inline(always)]
unsafe fn read_i32(ptr: *const u8, off: usize) -> i32 {
    std::ptr::read_unaligned(ptr.add(off).cast::<i32>())
}

#[inline(always)]
unsafe fn read_u64(ptr: *const u8, off: usize) -> u64 {
    std::ptr::read_unaligned(ptr.add(off).cast::<u64>())
}

#[inline(always)]
unsafe fn read_f32(ptr: *const u8, off: usize) -> f32 {
    std::ptr::read_unaligned(ptr.add(off).cast::<f32>())
}

#[inline(always)]
unsafe fn read_rect(ptr: *const u8, off: usize) -> sk::Rect {
    sk::Rect::new(
        read_f32(ptr, off),
        read_f32(ptr, off + 4),
        read_f32(ptr, off + 8),
        read_f32(ptr, off + 12),
    )
}

#[inline(always)]
unsafe fn resolve_paint(
    ptr: *const u8,
    paint_off: usize,
    flags: u16,
    scratch: &mut ReplayScratch,
) -> &sk::Paint {
    if (flags & FERRO_SKIA_FLAG_REUSE_LAST_PAINT) != 0 {
        return &scratch.inline_paint;
    }
    if (flags & FERRO_SKIA_FLAG_NATIVE_PAINT) != 0 {
        let raw = read_u64(ptr, paint_off) as *const sk::Paint;
        if !raw.is_null() {
            return &*raw;
        }
        return &scratch.default_paint;
    }
    let pod = std::ptr::read_unaligned(ptr.add(paint_off).cast::<FerroSkiaInlinePaint>());
    if !scratch.has_pod {
        pod.apply_to(&mut scratch.inline_paint);
        scratch.last_pod = pod;
        scratch.has_pod = true;
    } else if pod != scratch.last_pod {
        let last = &scratch.last_pod;
        let p = &mut scratch.inline_paint;
        if pod.color != last.color {
            p.set_color(sk::Color::new(pod.color));
        }
        if pod.flags == last.flags
            && pod.stroke_width.to_bits() == last.stroke_width.to_bits()
            && pod.stroke_miter.to_bits() == last.stroke_miter.to_bits()
        {
            scratch.last_pod.color = pod.color;
            return &scratch.inline_paint;
        }
        if pod.flags != last.flags {
            let diff = pod.flags ^ last.flags;
            if (diff & 0x3) != 0 {
                p.set_style(paint_style_from_u32(pod.flags & 0x3));
            }
            if (diff & (0x3 << 2)) != 0 {
                p.set_stroke_cap(stroke_cap_from_u32((pod.flags >> 2) & 0x3));
            }
            if (diff & (0x3 << 4)) != 0 {
                p.set_stroke_join(stroke_join_from_u32((pod.flags >> 4) & 0x3));
            }
            if (diff & (0x3F << 6)) != 0 {
                p.set_blend_mode(blend_mode_from_u32((pod.flags >> 6) & 0x3F));
            }
            if (diff & (1 << 12)) != 0 {
                p.set_anti_alias((pod.flags & (1 << 12)) != 0);
            }
            if (diff & (1 << 13)) != 0 {
                p.set_dither((pod.flags & (1 << 13)) != 0);
            }
        }
        if pod.stroke_width.to_bits() != last.stroke_width.to_bits() {
            p.set_stroke_width(pod.stroke_width);
        }
        if pod.stroke_miter.to_bits() != last.stroke_miter.to_bits() {
            p.set_stroke_miter(pod.stroke_miter);
        }
        scratch.last_pod = pod;
    }
    &scratch.inline_paint
}

/// Initializes or returns the calling thread's pinned `FerroSkiaRing`.
/// Thread-safe (each thread owns an independent lock-free command ring).
#[no_mangle]
pub extern "C" fn ferro_skia_ring_init(capacity: u32) -> *const FerroSkiaRing {
    std::panic::catch_unwind(|| {
        let cap = if capacity == 0 {
            FERRO_SKIA_RING_DEFAULT_CAP
        } else {
            capacity.max(FERRO_SKIA_RING_DEFAULT_CAP)
        };
        SKIA_RING.with(|cell| {
            let mut slot = cell.borrow_mut();
            match slot.as_mut() {
                Some(state) => {
                    state.ensure_capacity(cap);
                    state.descriptor as *const FerroSkiaRing
                }
                None => {
                    let state = ThreadRingState::new(cap);
                    let ptr = state.descriptor as *const FerroSkiaRing;
                    *slot = Some(state);
                    ptr
                }
            }
        })
    })
    .unwrap_or(std::ptr::null())
}

/// Replays all pending commands in the calling thread's `FerroSkiaRing` directly
/// onto `canvas_ptr` (`*mut skia_safe::Canvas`) with zero intermediate copies
/// and returns the number of executed commands (or negative error on null canvas).
#[no_mangle]
pub unsafe extern "C" fn ferro_skia_ring_flush(canvas_ptr: *mut c_void) -> i64 {
    if canvas_ptr.is_null() {
        return -1;
    }

    // Extract raw buffer slice + atomic counter pointers and DROP the SKIA_RING
    // RefCell borrow BEFORE executing any Skia calls (re-entrancy safe).
    // The buffer stays pinned and valid for the thread lifetime even if ring_init grows.
    let extracted = SKIA_RING.with(|cell| {
        let slot = cell.borrow();
        let state = slot.as_ref()?;
        let wp = &*state.write_pos;
        let end = wp.swap(0, Ordering::Acquire) as usize;
        if end == 0 {
            return None;
        }
        let end = end.min(state.capacity_bytes());
        Some((
            state.buf.as_ptr().cast::<u8>(),
            end,
            state.flush_count,
            state.op_count,
        ))
    });

    let Some((base, end, flush_count_ptr, op_count_ptr)) = extracted else {
        return 0;
    };

    // Take persistent ReplayScratch out of TLS (no RefCell borrow held across Skia calls!)
    let mut scratch = REPLAY_SCRATCH
        .with(|cell| cell.borrow_mut().take())
        .unwrap_or_else(ReplayScratch::new);

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let canvas = &*(canvas_ptr as *const sk::Canvas);
        replay_buffer(canvas, base, end, &mut scratch)
    }));

    // Return persistent ReplayScratch to TLS for reuse on subsequent flushes.
    REPLAY_SCRATCH.with(|cell| {
        if let Ok(mut slot) = cell.try_borrow_mut() {
            *slot = Some(scratch);
        }
    });

    match result {
        Ok(ops) => {
            (*flush_count_ptr).fetch_add(1, Ordering::Relaxed);
            (*op_count_ptr).fetch_add(ops as u64, Ordering::Relaxed);
            ops
        }
        Err(_) => -2,
    }
}

unsafe fn replay_buffer(
    canvas: &sk::Canvas,
    base: *const u8,
    end: usize,
    scratch: &mut ReplayScratch,
) -> i64 {
    let mut pos: usize = 0;
    let mut ops: i64 = 0;

    while pos + 8 <= end {
        let rec = base.add(pos);
        let op = read_u16(rec, 0);
        let flags = read_u16(rec, 2);
        let size = read_u32(rec, 4) as usize;
        // Enforce 8-byte record alignment so every aligned slice cast (e.g. sk::Point) is sound.
        if size < 8 || (size & 7) != 0 || size > end - pos {
            break;
        }
        pos += size;

        match op {
            SKOP_CLEAR if size >= 16 => {
                let color = read_u32(rec, 8);
                canvas.clear(sk::Color::new(color));
                ops += 1;
            }
            SKOP_SAVE => {
                canvas.save();
                ops += 1;
            }
            SKOP_SAVE_LAYER if size >= 40 => {
                let has_bounds = read_u32(rec, 8) != 0;
                let bounds = read_rect(rec, 12);
                let paint_raw = read_u64(rec, 32) as *const sk::Paint;
                let paint_ref = if paint_raw.is_null() { None } else { Some(&*paint_raw) };
                let bounds_ref = if has_bounds { Some(&bounds) } else { None };
                let layer_rec = sk::canvas::SaveLayerRec::default();
                let layer_rec = match bounds_ref {
                    Some(b) => layer_rec.bounds(b),
                    None => layer_rec,
                };
                let layer_rec = match paint_ref {
                    Some(p) => layer_rec.paint(p),
                    None => layer_rec,
                };
                canvas.save_layer(&layer_rec);
                ops += 1;
            }
            SKOP_RESTORE => {
                canvas.restore();
                ops += 1;
            }
            SKOP_RESTORE_TO_COUNT if size >= 16 => {
                let count = read_i32(rec, 8);
                if count >= 0 {
                    canvas.restore_to_count(count as usize);
                    ops += 1;
                }
            }
            SKOP_TRANSLATE if size >= 16 => {
                canvas.translate((read_f32(rec, 8), read_f32(rec, 12)));
                ops += 1;
            }
            SKOP_SCALE if size >= 16 => {
                canvas.scale((read_f32(rec, 8), read_f32(rec, 12)));
                ops += 1;
            }
            SKOP_ROTATE if size >= 24 => {
                let deg = read_f32(rec, 8);
                let px = read_f32(rec, 12);
                let py = read_f32(rec, 16);
                if px == 0.0 && py == 0.0 {
                    canvas.rotate(deg, None);
                } else {
                    canvas.rotate(deg, Some(sk::Point::new(px, py)));
                }
                ops += 1;
            }
            SKOP_SKEW if size >= 16 => {
                canvas.skew((read_f32(rec, 8), read_f32(rec, 12)));
                ops += 1;
            }
            SKOP_CONCAT_M33 if size >= 48 => {
                let mut m = [0.0f32; 9];
                std::ptr::copy_nonoverlapping(rec.add(8).cast::<f32>(), m.as_mut_ptr(), 9);
                canvas.concat(&matrix_from_f32_9(&m));
                ops += 1;
            }
            SKOP_SET_MATRIX_M33 if size >= 48 => {
                let mut m = [0.0f32; 9];
                std::ptr::copy_nonoverlapping(rec.add(8).cast::<f32>(), m.as_mut_ptr(), 9);
                let m44 = sk::M44::from(&matrix_from_f32_9(&m));
                canvas.set_matrix(&m44);
                ops += 1;
            }
            SKOP_RESET_MATRIX => {
                canvas.reset_matrix();
                ops += 1;
            }
            SKOP_CLIP_RECT if size >= 32 => {
                let rect = read_rect(rec, 8);
                let clip_op = clip_op_from_u8(*rec.add(24));
                let aa = *rec.add(25) != 0;
                canvas.clip_rect(rect, clip_op, aa);
                ops += 1;
            }
            SKOP_CLIP_RRECT if size >= 64 => {
                let rect = read_rect(rec, 8);
                let mut radii = [sk::Vector::new(0.0, 0.0); 4];
                for (i, r) in radii.iter_mut().enumerate() {
                    *r = sk::Vector::new(read_f32(rec, 24 + i * 8), read_f32(rec, 28 + i * 8));
                }
                let clip_op = clip_op_from_u8(*rec.add(56));
                let aa = *rec.add(57) != 0;
                let rrect = sk::RRect::new_rect_radii(rect, &radii);
                canvas.clip_rrect(rrect, clip_op, aa);
                ops += 1;
            }
            SKOP_CLIP_PATH if size >= 24 => {
                let path_ptr = read_u64(rec, 8) as *const sk::Path;
                let clip_op = clip_op_from_u8(*rec.add(16));
                let aa = *rec.add(17) != 0;
                if !path_ptr.is_null() {
                    canvas.clip_path(&*path_ptr, clip_op, aa);
                    ops += 1;
                }
            }
            SKOP_DRAW_COLOR if size >= 16 => {
                let color = read_u32(rec, 8);
                let mode = blend_mode_from_u32(read_u32(rec, 12));
                canvas.draw_color(sk::Color::new(color), mode);
                ops += 1;
            }
            SKOP_DRAW_PAINT if size >= 8 + paint_payload_size(flags) => {
                let p = resolve_paint(rec, 8, flags, scratch);
                canvas.draw_paint(p);
                ops += 1;
            }
            SKOP_DRAW_RECT if size >= 24 + paint_payload_size(flags) => {
                let rect = read_rect(rec, 8);
                let p = resolve_paint(rec, 24, flags, scratch);
                canvas.draw_rect(rect, p);
                ops += 1;
            }
            SKOP_DRAW_ROUND_RECT if size >= 32 + paint_payload_size(flags) => {
                let rect = read_rect(rec, 8);
                let rx = read_f32(rec, 24);
                let ry = read_f32(rec, 28);
                let p = resolve_paint(rec, 32, flags, scratch);
                canvas.draw_round_rect(rect, rx, ry, p);
                ops += 1;
            }
            SKOP_DRAW_RRECT_RADII if size >= 56 + paint_payload_size(flags) => {
                let rect = read_rect(rec, 8);
                let mut radii = [sk::Vector::new(0.0, 0.0); 4];
                for (i, r) in radii.iter_mut().enumerate() {
                    *r = sk::Vector::new(read_f32(rec, 24 + i * 8), read_f32(rec, 28 + i * 8));
                }
                let rrect = sk::RRect::new_rect_radii(rect, &radii);
                let p = resolve_paint(rec, 56, flags, scratch);
                canvas.draw_rrect(rrect, p);
                ops += 1;
            }
            SKOP_DRAW_OVAL if size >= 24 + paint_payload_size(flags) => {
                let rect = read_rect(rec, 8);
                let p = resolve_paint(rec, 24, flags, scratch);
                canvas.draw_oval(rect, p);
                ops += 1;
            }
            SKOP_DRAW_CIRCLE if size >= 24 + paint_payload_size(flags) => {
                let cx = read_f32(rec, 8);
                let cy = read_f32(rec, 12);
                let r = read_f32(rec, 16);
                let p = resolve_paint(rec, 24, flags, scratch);
                canvas.draw_circle((cx, cy), r, p);
                ops += 1;
            }
            SKOP_DRAW_LINE if size >= 24 + paint_payload_size(flags) => {
                let x0 = read_f32(rec, 8);
                let y0 = read_f32(rec, 12);
                let x1 = read_f32(rec, 16);
                let y1 = read_f32(rec, 20);
                let p = resolve_paint(rec, 24, flags, scratch);
                canvas.draw_line((x0, y0), (x1, y1), p);
                ops += 1;
            }
            SKOP_DRAW_ARC if size >= 40 + paint_payload_size(flags) => {
                let rect = read_rect(rec, 8);
                let start = read_f32(rec, 24);
                let sweep = read_f32(rec, 28);
                let use_center = read_u32(rec, 32) != 0;
                let p = resolve_paint(rec, 40, flags, scratch);
                canvas.draw_arc(rect, start, sweep, use_center, p);
                ops += 1;
            }
            SKOP_DRAW_POINTS if size >= 16 + paint_payload_size(flags) => {
                let mode_i = read_u32(rec, 8);
                let count = read_u32(rec, 12) as usize;
                let pts_off = 16 + paint_payload_size(flags);
                let pts_bytes = count.saturating_mul(8);
                let p = resolve_paint(rec, 16, flags, scratch);
                if count > 0 && pts_bytes <= size - pts_off {
                    let mode = match mode_i {
                        0 => sk::canvas::PointMode::Points,
                        1 => sk::canvas::PointMode::Lines,
                        _ => sk::canvas::PointMode::Polygon,
                    };
                    // SAFETY: base is 8-byte aligned, pos and pts_off are multiples of 8,
                    // sk::Point is repr(C) { f32, f32 } (4-byte aligned, 8 bytes).
                    let pts = std::slice::from_raw_parts(rec.add(pts_off).cast::<sk::Point>(), count);
                    canvas.draw_points(mode, pts, p);
                    ops += 1;
                }
            }
            SKOP_DRAW_POLYLINE if size >= 16 + paint_payload_size(flags) => {
                let closed = read_u32(rec, 8) != 0;
                let count = read_u32(rec, 12) as usize;
                let pts_off = 16 + paint_payload_size(flags);
                let pts_bytes = count.saturating_mul(8);
                if count >= 2 && pts_bytes <= size - pts_off {
                    let pts = std::slice::from_raw_parts(rec.add(pts_off).cast::<sk::Point>(), count);
                    scratch.polyline_builder.reset();
                    scratch.polyline_builder.add_polygon(pts, closed);
                    let path = scratch.polyline_builder.snapshot();
                    let p = resolve_paint(rec, 16, flags, scratch);
                    canvas.draw_path(&path, p);
                    ops += 1;
                } else {
                    let _ = resolve_paint(rec, 16, flags, scratch);
                }
            }
            SKOP_DRAW_PATH if size >= 16 + paint_payload_size(flags) => {
                let path_ptr = read_u64(rec, 8) as *const sk::Path;
                let p = resolve_paint(rec, 16, flags, scratch);
                if !path_ptr.is_null() {
                    canvas.draw_path(&*path_ptr, p);
                    ops += 1;
                }
            }
            SKOP_DRAW_IMAGE_AT if size >= 56 => {
                let img_ptr = read_u64(rec, 8) as *const sk::Image;
                let x = read_f32(rec, 16);
                let y = read_f32(rec, 20);
                let sampling = std::ptr::read_unaligned(rec.add(24).cast::<FerroSkiaSampling>());
                let paint_raw = read_u64(rec, 48) as *const sk::Paint;
                if !img_ptr.is_null() {
                    let paint_ref = if paint_raw.is_null() { None } else { Some(&*paint_raw) };
                    canvas.draw_image_with_sampling_options(&*img_ptr, (x, y), sampling.to_sk(), paint_ref);
                    ops += 1;
                }
            }
            SKOP_DRAW_IMAGE_RECT if size >= 88 => {
                let img_ptr = read_u64(rec, 8) as *const sk::Image;
                let has_src = read_u32(rec, 16) != 0;
                let src = read_rect(rec, 20);
                let dst = read_rect(rec, 36);
                let sampling = std::ptr::read_unaligned(rec.add(52).cast::<FerroSkiaSampling>());
                let paint_raw = read_u64(rec, 80) as *const sk::Paint;
                if !img_ptr.is_null() {
                    let paint_ref = if paint_raw.is_null() {
                        &scratch.default_paint
                    } else {
                        &*paint_raw
                    };
                    let src_opt = if has_src {
                        Some((&src, sk::canvas::SrcRectConstraint::Strict))
                    } else {
                        None
                    };
                    canvas.draw_image_rect_with_sampling_options(
                        &*img_ptr,
                        src_opt,
                        dst,
                        sampling.to_sk(),
                        paint_ref,
                    );
                    ops += 1;
                }
            }
            SKOP_DRAW_BITMAP if size >= 56 => {
                let bmp_ptr = read_u64(rec, 8) as *const sk::Bitmap;
                let x = read_f32(rec, 16);
                let y = read_f32(rec, 20);
                let sampling = std::ptr::read_unaligned(rec.add(24).cast::<FerroSkiaSampling>());
                let paint_raw = read_u64(rec, 48) as *const sk::Paint;
                if !bmp_ptr.is_null() {
                    let bmp = &*bmp_ptr;
                    if !bmp.draws_nothing() {
                        let img = bmp.as_image();
                        let paint_ref = if paint_raw.is_null() { None } else { Some(&*paint_raw) };
                        canvas.draw_image_with_sampling_options(&img, (x, y), sampling.to_sk(), paint_ref);
                        ops += 1;
                    }
                }
            }
            SKOP_DRAW_BITMAP_RECT if size >= 88 => {
                let bmp_ptr = read_u64(rec, 8) as *const sk::Bitmap;
                let has_src = read_u32(rec, 16) != 0;
                let src = read_rect(rec, 20);
                let dst = read_rect(rec, 36);
                let sampling = std::ptr::read_unaligned(rec.add(52).cast::<FerroSkiaSampling>());
                let paint_raw = read_u64(rec, 80) as *const sk::Paint;
                if !bmp_ptr.is_null() {
                    let bmp = &*bmp_ptr;
                    if !bmp.draws_nothing() {
                        let img = bmp.as_image();
                        let paint_ref = if paint_raw.is_null() {
                            &scratch.default_paint
                        } else {
                            &*paint_raw
                        };
                        let src_opt = if has_src {
                            Some((&src, sk::canvas::SrcRectConstraint::Strict))
                        } else {
                            None
                        };
                        canvas.draw_image_rect_with_sampling_options(
                            &img,
                            src_opt,
                            dst,
                            sampling.to_sk(),
                            paint_ref,
                        );
                        ops += 1;
                    }
                }
            }
            SKOP_DRAW_TEXT_UTF8 if size >= 32 + paint_payload_size(flags) => {
                let font_ptr = read_u64(rec, 8) as *const sk::Font;
                let x = read_f32(rec, 16);
                let y = read_f32(rec, 20);
                let byte_len = read_u32(rec, 24) as usize;
                let str_off = 32 + paint_payload_size(flags);
                if byte_len > 0 && byte_len <= size - str_off {
                    let bytes = std::slice::from_raw_parts(rec.add(str_off), byte_len);
                    if let Ok(text) = std::str::from_utf8(bytes) {
                        if !font_ptr.is_null() {
                            let p = resolve_paint(rec, 32, flags, scratch);
                            canvas.draw_str(text, (x, y), &*font_ptr, p);
                        } else {
                            let _ = scratch.default_font();
                            let _ = resolve_paint(rec, 32, flags, scratch);
                            let p: &sk::Paint = if (flags & FERRO_SKIA_FLAG_REUSE_LAST_PAINT) == 0
                                && (flags & FERRO_SKIA_FLAG_NATIVE_PAINT) != 0
                            {
                                let raw = read_u64(rec, 32) as *const sk::Paint;
                                if !raw.is_null() {
                                    &*raw
                                } else {
                                    &scratch.default_paint
                                }
                            } else {
                                &scratch.inline_paint
                            };
                            if let Some(font) = scratch.default_font.as_ref() {
                                canvas.draw_str(text, (x, y), font, p);
                            }
                        }
                        ops += 1;
                    } else {
                        let _ = resolve_paint(rec, 32, flags, scratch);
                    }
                } else {
                    let _ = resolve_paint(rec, 32, flags, scratch);
                }
            }
            SKOP_DRAW_TEXT_BLOB if size >= 24 + paint_payload_size(flags) => {
                let blob_ptr = read_u64(rec, 8) as *const sk::TextBlob;
                let p = resolve_paint(rec, 24, flags, scratch);
                if !blob_ptr.is_null() {
                    let x = read_f32(rec, 16);
                    let y = read_f32(rec, 20);
                    canvas.draw_text_blob(&*blob_ptr, (x, y), p);
                    ops += 1;
                }
            }
            SKOP_DRAW_PICTURE if size >= 64 => {
                let pic_ptr = read_u64(rec, 8) as *const sk::Picture;
                let has_matrix = read_u32(rec, 16) != 0;
                let mut m = [0.0f32; 9];
                std::ptr::copy_nonoverlapping(rec.add(20).cast::<f32>(), m.as_mut_ptr(), 9);
                let paint_raw = read_u64(rec, 56) as *const sk::Paint;
                if !pic_ptr.is_null() {
                    let mat_val = matrix_from_f32_9(&m);
                    let mat_ref = if has_matrix { Some(&mat_val) } else { None };
                    let paint_ref = if paint_raw.is_null() { None } else { Some(&*paint_raw) };
                    canvas.draw_picture(&*pic_ptr, mat_ref, paint_ref);
                    ops += 1;
                }
            }
            SKOP_DRAW_REGION if size >= 16 + paint_payload_size(flags) => {
                let rgn_ptr = read_u64(rec, 8) as *const sk::Region;
                let p = resolve_paint(rec, 16, flags, scratch);
                if !rgn_ptr.is_null() {
                    canvas.draw_region(&*rgn_ptr, p);
                    ops += 1;
                }
            }
            _ => {}
        }
    }

    ops
}
