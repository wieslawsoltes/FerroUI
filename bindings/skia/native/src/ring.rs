//! Thread-local pinned shared-memory command ring (`FerroSkiaRing`) enabling
//! .NET 11 to encode hundreds/thousands of `SKCanvas` draw, clip, transform,
//! inline-paint, polyline, path, image, and text commands directly into shared
//! memory with ZERO P/Invoke per call, replaying them onto any owned
//! `skia_safe::Surface` canvas OR live borrowed FerroUI `ISkiaApiLease` canvas
//! in a single C ABI call.

use crate::types::{
    blend_mode_from_u32, clip_op_from_u8, matrix_from_f32_9, paint_style_from_u32, stroke_cap_from_u32,
    stroke_join_from_u32, FerroSkiaInlinePaint, FerroSkiaSampling,
};
use skia_safe as sk;
use std::cell::RefCell;
use std::ffi::c_void;

/// Magic layout identifier (`'SKIA'` = `0x534B4941`).
pub const FERRO_SKIA_RING_LAYOUT: u32 = 0x534B_4941;
pub const FERRO_SKIA_RING_DEFAULT_CAP: u32 = 256 * 1024;
pub const FERRO_SKIA_RING_MAX_CAP: u32 = 32 * 1024 * 1024;

/// Record flag bit: paint payload carries a native `*const sk::Paint` (8 bytes)
/// instead of a 16-byte `FerroSkiaInlinePaint` POD.
pub const FERRO_SKIA_FLAG_NATIVE_PAINT: u16 = 0x8000;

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

/// Descriptor exposed to .NET 11 per thread. The buffer, counters, and descriptor
/// remain pinned in memory for the lifetime of the thread (or until re-initialized
/// with a larger capacity).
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
    buf: Vec<u8>,
    write_pos: Box<u32>,
    flush_count: Box<u64>,
    op_count: Box<u64>,
    descriptor: Box<FerroSkiaRing>,
}

impl ThreadRingState {
    fn new(capacity: u32) -> Self {
        let cap = capacity.clamp(4096, FERRO_SKIA_RING_MAX_CAP) as usize;
        // Round up to 64-byte multiple
        let aligned_cap = (cap + 63) & !63;
        let mut buf = vec![0u8; aligned_cap];
        let mut write_pos = Box::new(0u32);
        let mut flush_count = Box::new(0u64);
        let mut op_count = Box::new(0u64);
        let descriptor = Box::new(FerroSkiaRing {
            layout: FERRO_SKIA_RING_LAYOUT,
            capacity: aligned_cap as u32,
            buffer: buf.as_mut_ptr(),
            write_pos: &mut *write_pos as *mut u32,
            flush_count: &mut *flush_count as *mut u64,
            op_count: &mut *op_count as *mut u64,
        });
        Self { buf, write_pos, flush_count, op_count, descriptor }
    }

    fn ensure_capacity(&mut self, capacity: u32) {
        let target = capacity.clamp(4096, FERRO_SKIA_RING_MAX_CAP) as usize;
        let aligned = (target + 63) & !63;
        if aligned > self.buf.len() {
            self.buf.resize(aligned, 0);
            self.descriptor.buffer = self.buf.as_mut_ptr();
            self.descriptor.capacity = aligned as u32;
        }
    }
}

thread_local! {
    static SKIA_RING: RefCell<Option<ThreadRingState>> = const { RefCell::new(None) };
    static DEFAULT_FONT: RefCell<Option<sk::Font>> = const { RefCell::new(None) };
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
unsafe fn resolve_paint<'a>(
    ptr: *const u8,
    paint_off: usize,
    flags: u16,
    inline_paint: &'a mut sk::Paint,
    last_pod: &mut FerroSkiaInlinePaint,
    has_pod: &mut bool,
) -> &'a sk::Paint {
    if (flags & FERRO_SKIA_FLAG_NATIVE_PAINT) != 0 {
        let raw = read_u64(ptr, paint_off) as *const sk::Paint;
        if !raw.is_null() {
            return &*raw;
        }
        return inline_paint;
    }
    let pod = std::ptr::read_unaligned(ptr.add(paint_off).cast::<FerroSkiaInlinePaint>());
    if !*has_pod {
        pod.apply_to(inline_paint);
        *last_pod = pod;
        *has_pod = true;
    } else if pod != *last_pod {
        if pod.color != last_pod.color {
            inline_paint.set_color(sk::Color::new(pod.color));
        }
        if pod.flags != last_pod.flags {
            let diff = pod.flags ^ last_pod.flags;
            if (diff & 0x3) != 0 {
                inline_paint.set_style(paint_style_from_u32(pod.flags & 0x3));
            }
            if (diff & (0x3 << 2)) != 0 {
                inline_paint.set_stroke_cap(stroke_cap_from_u32((pod.flags >> 2) & 0x3));
            }
            if (diff & (0x3 << 4)) != 0 {
                inline_paint.set_stroke_join(stroke_join_from_u32((pod.flags >> 4) & 0x3));
            }
            if (diff & (0x3F << 6)) != 0 {
                inline_paint.set_blend_mode(blend_mode_from_u32((pod.flags >> 6) & 0x3F));
            }
            if (diff & (1 << 12)) != 0 {
                inline_paint.set_anti_alias((pod.flags & (1 << 12)) != 0);
            }
            if (diff & (1 << 13)) != 0 {
                inline_paint.set_dither((pod.flags & (1 << 13)) != 0);
            }
        }
        if pod.stroke_width != last_pod.stroke_width {
            inline_paint.set_stroke_width(pod.stroke_width);
        }
        if pod.stroke_miter != last_pod.stroke_miter {
            inline_paint.set_stroke_miter(pod.stroke_miter);
        }
        *last_pod = pod;
    }
    inline_paint
}

/// Initializes or returns the calling thread's pinned `FerroSkiaRing`.
/// Thread-safe (each thread owns an independent lock-free command ring).
#[no_mangle]
pub extern "C" fn ferro_skia_ring_init(capacity: u32) -> *const FerroSkiaRing {
    let cap = if capacity == 0 { FERRO_SKIA_RING_DEFAULT_CAP } else { capacity };
    SKIA_RING.with(|cell| {
        let mut slot = cell.borrow_mut();
        match slot.as_mut() {
            Some(state) => {
                state.ensure_capacity(cap);
                &*state.descriptor as *const FerroSkiaRing
            }
            None => {
                let state = ThreadRingState::new(cap);
                let ptr = &*state.descriptor as *const FerroSkiaRing;
                *slot = Some(state);
                ptr
            }
        }
    })
}

/// Replays all pending commands in the calling thread's `FerroSkiaRing` directly
/// onto `canvas_ptr` (`*mut skia_safe::Canvas`) with zero intermediate copies
/// and returns the number of executed commands (or negative error on null canvas).
#[no_mangle]
pub unsafe extern "C" fn ferro_skia_ring_flush(canvas_ptr: *mut c_void) -> i64 {
    if canvas_ptr.is_null() {
        return -1;
    }
    let canvas = &*(canvas_ptr as *const sk::Canvas);

    SKIA_RING.with(|cell| {
        let mut slot = cell.borrow_mut();
        let Some(state) = slot.as_mut() else {
            return 0;
        };
        let end = std::ptr::read_volatile(&*state.write_pos) as usize;
        if end == 0 {
            return 0;
        }
        let end = end.min(state.buf.len());
        std::ptr::write_volatile(&mut *state.write_pos, 0);

        let base = state.buf.as_ptr();
        let mut pos: usize = 0;
        let mut ops: i64 = 0;

        let mut inline_paint = sk::Paint::default();
        let mut last_pod = FerroSkiaInlinePaint {
            color: 0xFF00_0000,
            flags: 0,
            stroke_width: 0.0,
            stroke_miter: 4.0,
        };
        let mut has_pod = false;

        while pos + 8 <= end {
            let rec = base.add(pos);
            let op = read_u16(rec, 0);
            let flags = read_u16(rec, 2);
            let size = read_u32(rec, 4) as usize;
            if size < 8 || pos + size > end {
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
                    let count = read_i32(rec, 8) as usize;
                    canvas.restore_to_count(count);
                    ops += 1;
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
                    for i in 0..4 {
                        radii[i] = sk::Vector::new(read_f32(rec, 24 + i * 8), read_f32(rec, 28 + i * 8));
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
                    }
                    ops += 1;
                }
                SKOP_DRAW_COLOR if size >= 16 => {
                    let color = read_u32(rec, 8);
                    let mode = blend_mode_from_u32(read_u32(rec, 12));
                    canvas.draw_color(sk::Color::new(color), mode);
                    ops += 1;
                }
                SKOP_DRAW_PAINT if size >= 24 => {
                    let p = resolve_paint(rec, 8, flags, &mut inline_paint, &mut last_pod, &mut has_pod);
                    canvas.draw_paint(p);
                    ops += 1;
                }
                SKOP_DRAW_RECT if size >= 40 => {
                    let rect = read_rect(rec, 8);
                    let p = resolve_paint(rec, 24, flags, &mut inline_paint, &mut last_pod, &mut has_pod);
                    canvas.draw_rect(rect, p);
                    ops += 1;
                }
                SKOP_DRAW_ROUND_RECT if size >= 48 => {
                    let rect = read_rect(rec, 8);
                    let rx = read_f32(rec, 24);
                    let ry = read_f32(rec, 28);
                    let p = resolve_paint(rec, 32, flags, &mut inline_paint, &mut last_pod, &mut has_pod);
                    canvas.draw_round_rect(rect, rx, ry, p);
                    ops += 1;
                }
                SKOP_DRAW_RRECT_RADII if size >= 72 => {
                    let rect = read_rect(rec, 8);
                    let mut radii = [sk::Vector::new(0.0, 0.0); 4];
                    for i in 0..4 {
                        radii[i] = sk::Vector::new(read_f32(rec, 24 + i * 8), read_f32(rec, 28 + i * 8));
                    }
                    let rrect = sk::RRect::new_rect_radii(rect, &radii);
                    let p = resolve_paint(rec, 56, flags, &mut inline_paint, &mut last_pod, &mut has_pod);
                    canvas.draw_rrect(rrect, p);
                    ops += 1;
                }
                SKOP_DRAW_OVAL if size >= 40 => {
                    let rect = read_rect(rec, 8);
                    let p = resolve_paint(rec, 24, flags, &mut inline_paint, &mut last_pod, &mut has_pod);
                    canvas.draw_oval(rect, p);
                    ops += 1;
                }
                SKOP_DRAW_CIRCLE if size >= 40 => {
                    let cx = read_f32(rec, 8);
                    let cy = read_f32(rec, 12);
                    let r = read_f32(rec, 16);
                    let p = resolve_paint(rec, 24, flags, &mut inline_paint, &mut last_pod, &mut has_pod);
                    canvas.draw_circle((cx, cy), r, p);
                    ops += 1;
                }
                SKOP_DRAW_LINE if size >= 40 => {
                    let x0 = read_f32(rec, 8);
                    let y0 = read_f32(rec, 12);
                    let x1 = read_f32(rec, 16);
                    let y1 = read_f32(rec, 20);
                    let p = resolve_paint(rec, 24, flags, &mut inline_paint, &mut last_pod, &mut has_pod);
                    canvas.draw_line((x0, y0), (x1, y1), p);
                    ops += 1;
                }
                SKOP_DRAW_ARC if size >= 56 => {
                    let rect = read_rect(rec, 8);
                    let start = read_f32(rec, 24);
                    let sweep = read_f32(rec, 28);
                    let use_center = read_u32(rec, 32) != 0;
                    let p = resolve_paint(rec, 40, flags, &mut inline_paint, &mut last_pod, &mut has_pod);
                    canvas.draw_arc(rect, start, sweep, use_center, p);
                    ops += 1;
                }
                SKOP_DRAW_POINTS if size >= 32 => {
                    let mode_i = read_u32(rec, 8);
                    let count = read_u32(rec, 12) as usize;
                    let pts_bytes = count.saturating_mul(8);
                    if 32 + pts_bytes <= size && count > 0 {
                        let mode = match mode_i {
                            0 => sk::canvas::PointMode::Points,
                            1 => sk::canvas::PointMode::Lines,
                            _ => sk::canvas::PointMode::Polygon,
                        };
                        let p = resolve_paint(rec, 16, flags, &mut inline_paint, &mut last_pod, &mut has_pod);
                        let pts = std::slice::from_raw_parts(rec.add(32).cast::<sk::Point>(), count);
                        canvas.draw_points(mode, pts, p);
                    }
                    ops += 1;
                }
                SKOP_DRAW_POLYLINE if size >= 32 => {
                    let closed = read_u32(rec, 8) != 0;
                    let count = read_u32(rec, 12) as usize;
                    let pts_bytes = count.saturating_mul(8);
                    if 32 + pts_bytes <= size && count >= 2 {
                        let p = resolve_paint(rec, 16, flags, &mut inline_paint, &mut last_pod, &mut has_pod);
                        let pts = std::slice::from_raw_parts(rec.add(32).cast::<sk::Point>(), count);
                        let mut pb = sk::PathBuilder::new();
                        pb.move_to(pts[0]);
                        for pt in &pts[1..] {
                            pb.line_to(*pt);
                        }
                        if closed {
                            pb.close();
                        }
                        let path = pb.detach();
                        canvas.draw_path(&path, p);
                    }
                    ops += 1;
                }
                SKOP_DRAW_PATH if size >= 32 => {
                    let path_ptr = read_u64(rec, 8) as *const sk::Path;
                    if !path_ptr.is_null() {
                        let p = resolve_paint(rec, 16, flags, &mut inline_paint, &mut last_pod, &mut has_pod);
                        canvas.draw_path(&*path_ptr, p);
                    }
                    ops += 1;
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
                    }
                    ops += 1;
                }
                SKOP_DRAW_IMAGE_RECT if size >= 88 => {
                    let img_ptr = read_u64(rec, 8) as *const sk::Image;
                    let has_src = read_u32(rec, 16) != 0;
                    let src = read_rect(rec, 20);
                    let dst = read_rect(rec, 36);
                    let sampling = std::ptr::read_unaligned(rec.add(52).cast::<FerroSkiaSampling>());
                    let paint_raw = read_u64(rec, 80) as *const sk::Paint;
                    if !img_ptr.is_null() {
                        let default_paint = sk::Paint::default();
                        let paint_ref = if paint_raw.is_null() { &default_paint } else { &*paint_raw };
                        let src_opt = if has_src {
                            Some((&src, sk::canvas::SrcRectConstraint::Fast))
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
                    }
                    ops += 1;
                }
                SKOP_DRAW_TEXT_UTF8 if size >= 48 => {
                    let font_ptr = read_u64(rec, 8) as *const sk::Font;
                    let x = read_f32(rec, 16);
                    let y = read_f32(rec, 20);
                    let byte_len = read_u32(rec, 24) as usize;
                    if 48 + byte_len <= size && byte_len > 0 {
                        let bytes = std::slice::from_raw_parts(rec.add(48), byte_len);
                        if let Ok(text) = std::str::from_utf8(bytes) {
                            let p = resolve_paint(rec, 32, flags, &mut inline_paint, &mut last_pod, &mut has_pod);
                            if !font_ptr.is_null() {
                                canvas.draw_str(text, (x, y), &*font_ptr, p);
                            } else {
                                DEFAULT_FONT.with(|fc| {
                                    let mut opt = fc.borrow_mut();
                                    let font = opt.get_or_insert_with(|| {
                                        if let Some(tf) =
                                            sk::FontMgr::new().legacy_make_typeface(None, sk::FontStyle::normal())
                                        {
                                            sk::Font::from_typeface(tf, 12.0)
                                        } else {
                                            let mut f = sk::Font::default();
                                            f.set_size(12.0);
                                            f
                                        }
                                    });
                                    canvas.draw_str(text, (x, y), font, p);
                                });
                            }
                        }
                    }
                    ops += 1;
                }
                SKOP_DRAW_TEXT_BLOB if size >= 40 => {
                    let blob_ptr = read_u64(rec, 8) as *const sk::TextBlob;
                    let x = read_f32(rec, 16);
                    let y = read_f32(rec, 20);
                    if !blob_ptr.is_null() {
                        let p = resolve_paint(rec, 24, flags, &mut inline_paint, &mut last_pod, &mut has_pod);
                        canvas.draw_text_blob(&*blob_ptr, (x, y), p);
                    }
                    ops += 1;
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
                    }
                    ops += 1;
                }
                SKOP_DRAW_REGION if size >= 32 => {
                    let rgn_ptr = read_u64(rec, 8) as *const sk::Region;
                    if !rgn_ptr.is_null() {
                        let p = resolve_paint(rec, 16, flags, &mut inline_paint, &mut last_pod, &mut has_pod);
                        canvas.draw_region(&*rgn_ptr, p);
                    }
                    ops += 1;
                }
                _ => {}
            }
        }

        *state.flush_count += 1;
        *state.op_count += ops as u64;
        ops
    })
}
