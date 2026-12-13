//! Thread-local pinned shared-memory command ring (`FerroSkiaRing v2`) enabling
//! .NET 11 to encode thousands of `SKCanvas` draw, clip, transform, inline-paint,
//! color-delta paint, peephole-fused transform, polyline, raw-path, image, bitmap,
//! surface, picture, vertices, glyphs, and text commands directly into shared
//! memory with ZERO P/Invoke per call, replaying them onto any owned
//! `skia_safe::Surface` canvas OR live borrowed FerroUI `ISkiaApiLease` canvas
//! in a single C ABI call.
//!
//! ## Ring v2 Wire Format (`0x534B4942`, `'SKIB'`)
//! - 4-byte aligned records with a compact 4-byte header:
//!   `header: u32 = (op as u32) | ((flags as u32) << 8) | ((size_words as u32) << 16)`
//! - When `size_words != 0`, total record size is `size_words * 4` bytes (up to 262,140 B)
//!   and payload begins at `record + 4`.
//! - When `size_words == 0` (extended record > 256 KB), a `u32 total_bytes` (4-byte aligned,
//!   `>= 8`) follows at `record + 4` and payload begins at `record + 8`.
//! - Paint payload encoding controlled by `flags` top bits:
//!   - `FERRO_SKIA_FLAG_REUSE_LAST_PAINT (0x40)`: 0 B — reuse cached `inline_paint` directly.
//!   - `FERRO_SKIA_FLAG_COLOR_ONLY       (0x20)`: 4 B (`u32` ARGB) — mutate color only.
//!   - `FERRO_SKIA_FLAG_NO_PAINT         (0x10)`: 0 B — `None` / default paint.
//!   - `FERRO_SKIA_FLAG_NATIVE_PAINT     (0x80)`: 8 B (`*const sk::Paint`).
//!   - `0x00`: 16 B (`FerroSkiaInlinePaint` POD).

use crate::ops::with_font_mgr;
use crate::types::{
    blend_mode_from_u32, clip_op_from_u8, fill_type_from_i32, matrix_from_f32_9,
    paint_style_from_u32, stroke_cap_from_u32, stroke_join_from_u32, FerroSkiaInlinePaint,
    FerroSkiaSampling,
};
use skia_safe as sk;
use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::OnceLock;

/// Magic layout identifier (`'SKIB'` = `0x534B4942`, Ring v2 compact 4-byte header).
pub const FERRO_SKIA_RING_LAYOUT: u32 = 0x534B_4942;
pub const FERRO_SKIA_RING_DEFAULT_CAP: u32 = 1024 * 1024;
pub const FERRO_SKIA_RING_MAX_CAP: u32 = 32 * 1024 * 1024;

/// Paint payload carries a native `*const sk::Paint` (8 bytes).
pub const FERRO_SKIA_FLAG_NATIVE_PAINT: u8 = 0x80;

/// Paint payload omitted (0 bytes): reuse the immediately preceding inline paint state.
pub const FERRO_SKIA_FLAG_REUSE_LAST_PAINT: u8 = 0x40;

/// Paint payload carries only a 4-byte `u32` ARGB color delta on top of the previous inline paint.
pub const FERRO_SKIA_FLAG_COLOR_ONLY: u8 = 0x20;

/// Paint payload omitted (0 bytes): caller passed `null` paint (for SaveLayer/Image/Bitmap/Picture/Surface).
pub const FERRO_SKIA_FLAG_NO_PAINT: u8 = 0x10;

// ---- Command Ring v2 Opcodes -------------------------------------------------------------------
pub const SKOP_CLEAR: u8 = 1;
pub const SKOP_SAVE: u8 = 2;
pub const SKOP_SAVE_LAYER: u8 = 3;
pub const SKOP_RESTORE: u8 = 4;
pub const SKOP_RESTORE_TO_COUNT: u8 = 5;
pub const SKOP_TRANSLATE: u8 = 6;
pub const SKOP_SCALE: u8 = 7;
pub const SKOP_ROTATE_ORIGIN: u8 = 8;
pub const SKOP_SKEW: u8 = 9;
pub const SKOP_CONCAT_M33: u8 = 10;
pub const SKOP_SET_MATRIX_M33: u8 = 11;
pub const SKOP_RESET_MATRIX: u8 = 12;
pub const SKOP_CLIP_RECT: u8 = 13;
pub const SKOP_CLIP_RRECT: u8 = 14;
pub const SKOP_CLIP_PATH: u8 = 15;
pub const SKOP_DRAW_COLOR: u8 = 16;
pub const SKOP_DRAW_RECT: u8 = 17;
pub const SKOP_DRAW_ROUND_RECT: u8 = 18;
pub const SKOP_DRAW_RRECT_RADII: u8 = 19;
pub const SKOP_DRAW_OVAL: u8 = 20;
pub const SKOP_DRAW_CIRCLE: u8 = 21;
pub const SKOP_DRAW_LINE: u8 = 22;
pub const SKOP_DRAW_ARC: u8 = 23;
pub const SKOP_DRAW_POINTS: u8 = 24;
pub const SKOP_DRAW_POLYLINE: u8 = 25;
pub const SKOP_DRAW_PATH: u8 = 26;
pub const SKOP_DRAW_IMAGE_AT: u8 = 27;
pub const SKOP_DRAW_IMAGE_RECT: u8 = 28;
pub const SKOP_DRAW_TEXT_UTF8: u8 = 29;
pub const SKOP_DRAW_TEXT_BLOB: u8 = 30;
pub const SKOP_DRAW_PICTURE: u8 = 31;
pub const SKOP_DRAW_REGION: u8 = 32;
pub const SKOP_DRAW_PAINT: u8 = 33;
pub const SKOP_DRAW_BITMAP: u8 = 34;
pub const SKOP_DRAW_BITMAP_RECT: u8 = 35;
pub const SKOP_ROTATE_PIVOT: u8 = 36;
pub const SKOP_SAVE_TRANSLATE: u8 = 37;
pub const SKOP_SAVE_TRANSLATE_ROTATE: u8 = 38;
pub const SKOP_DRAW_RAW_PATH: u8 = 39;
pub const SKOP_DRAW_DRRECT: u8 = 40;
pub const SKOP_CLIP_REGION: u8 = 41;
pub const SKOP_DRAW_VERTICES: u8 = 42;
pub const SKOP_DRAW_GLYPHS: u8 = 43;
pub const SKOP_DRAW_SURFACE: u8 = 44;
pub const SKOP_SAVE_TRANSLATE_SCALE: u8 = 45;

/// Branchless O(1) lookup table from `flags >> 4` to paint payload byte length.
/// `0x00 -> 16`, `0x10 (NO_PAINT) -> 0`, `0x20 (COLOR_ONLY) -> 4`,
/// `0x40 (REUSE_LAST_PAINT) -> 0`, `0x80 (NATIVE_PAINT) -> 8`.
const PAINT_PAYLOAD_LEN: [usize; 16] = [
    16, // 0x00: full inline POD
    0,  // 0x10: NO_PAINT
    4,  // 0x20: COLOR_ONLY
    0,  // 0x30: NO_PAINT | COLOR_ONLY (unused)
    0,  // 0x40: REUSE_LAST_PAINT
    0,  // 0x50
    0,  // 0x60
    0,  // 0x70
    8,  // 0x80: NATIVE_PAINT
    0,  // 0x90
    4,  // 0xA0
    0,  // 0xB0
    0,  // 0xC0
    0,  // 0xD0
    0,  // 0xE0
    0,  // 0xF0
];

/// Compile-time exact `u8 -> f32` table matching Skia's `SkColor4f::FromColor` (`v * (1.0 / 255.0)`).
const U8_TO_F32: [f32; 256] = {
    let mut lut = [0.0f32; 256];
    let mut i = 0usize;
    while i < 256 {
        lut[i] = (i as f32) * (1.0f32 / 255.0f32);
        i += 1;
    }
    lut
};

/// Exact binary layout of `skia_bindings::SkPaint` (`sk::Paint` is `#[repr(transparent)]`
/// over `SkPaint`). Verified once at runtime via `verify_direct_paint_layout()` before
/// ever being used so any future Skia ABI layout shift safely falls back to `sk::Paint::set_*`.
#[repr(C)]
struct RawSkPaintLayout {
    _sp: [*mut c_void; 6],
    color4f: [f32; 4], // R, G, B, A
    width: f32,
    miter_limit: f32,
    bitfields: u32, // bit0=AA, bit1=Dither, bits2..3=Cap, bits4..5=Join, bits6..7=Style
}

static DIRECT_PAINT_LAYOUT_OK: OnceLock<bool> = OnceLock::new();

#[inline(always)]
fn pack_sk_bitfields(pod_flags: u32) -> u32 {
    let style = (pod_flags & 0x3).min(2);
    let cap = ((pod_flags >> 2) & 0x3).min(2);
    let join = ((pod_flags >> 4) & 0x3).min(2);
    let aa = (pod_flags >> 12) & 1;
    let dither = (pod_flags >> 13) & 1;
    aa | (dither << 1) | (cap << 2) | (join << 4) | (style << 6)
}

fn verify_direct_paint_layout() -> bool {
    *DIRECT_PAINT_LAYOUT_OK.get_or_init(|| {
        if std::mem::size_of::<sk::Paint>() != std::mem::size_of::<RawSkPaintLayout>()
            || std::mem::align_of::<sk::Paint>() != std::mem::align_of::<RawSkPaintLayout>()
        {
            return false;
        }
        let mut p = sk::Paint::default();
        p.set_color(sk::Color::from_argb(0x80, 0x12, 0x34, 0x56));
        p.set_stroke_width(3.25);
        p.set_stroke_miter(7.5);
        p.set_anti_alias(true);
        p.set_dither(true);
        p.set_stroke_cap(sk::paint::Cap::Square);
        p.set_stroke_join(sk::paint::Join::Bevel);
        p.set_style(sk::paint::Style::StrokeAndFill);

        let raw = unsafe { &*((&p as *const sk::Paint).cast::<RawSkPaintLayout>()) };
        let expected_bits = 1u32 | (1u32 << 1) | (2u32 << 2) | (2u32 << 4) | (2u32 << 6);
        let color_ok = (raw.color4f[0] - U8_TO_F32[0x12]).abs() < 1e-6
            && (raw.color4f[1] - U8_TO_F32[0x34]).abs() < 1e-6
            && (raw.color4f[2] - U8_TO_F32[0x56]).abs() < 1e-6
            && (raw.color4f[3] - U8_TO_F32[0x80]).abs() < 1e-6;
        let scalars_ok = raw.width.to_bits() == 3.25f32.to_bits()
            && raw.miter_limit.to_bits() == 7.5f32.to_bits();
        let bits_ok = (raw.bitfields & 0xFF) == expected_bits;
        if !(color_ok && scalars_ok && bits_ok) {
            return false;
        }

        // Round-trip write test: mutate via RawSkPaintLayout and read back through official Skia getters.
        unsafe {
            let raw_mut = &mut *((&mut p as *mut sk::Paint).cast::<RawSkPaintLayout>());
            raw_mut.color4f = [U8_TO_F32[0xFE], U8_TO_F32[0x77], U8_TO_F32[0x11], U8_TO_F32[0xFF]];
            raw_mut.width = 5.5;
            raw_mut.miter_limit = 9.0;
            raw_mut.bitfields = (raw_mut.bitfields & !0xFF) | (1u32 << 2) | (1u32 << 4) | (1u32 << 6);
        }
        p.color() == sk::Color::from_argb(0xFF, 0xFE, 0x77, 0x11)
            && p.stroke_width() == 5.5
            && p.stroke_miter() == 9.0
            && !p.is_anti_alias()
            && !p.is_dither()
            && p.stroke_cap() == sk::paint::Cap::Round
            && p.stroke_join() == sk::paint::Join::Round
            && p.style() == sk::paint::Style::Stroke
    })
}

#[inline(always)]
unsafe fn set_paint_color_direct(paint: &mut sk::Paint, argb: u32) {
    let raw = &mut *((paint as *mut sk::Paint).cast::<RawSkPaintLayout>());
    raw.color4f = [
        *U8_TO_F32.get_unchecked(((argb >> 16) & 0xFF) as usize),
        *U8_TO_F32.get_unchecked(((argb >> 8) & 0xFF) as usize),
        *U8_TO_F32.get_unchecked((argb & 0xFF) as usize),
        *U8_TO_F32.get_unchecked(((argb >> 24) & 0xFF) as usize),
    ];
}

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
    buf: Box<[u64]>,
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
/// construction overhead per flush).
struct ReplayScratch {
    inline_paint: sk::Paint,
    default_paint: sk::Paint,
    last_pod: FerroSkiaInlinePaint,
    has_pod: bool,
    direct_paint_ok: bool,
    default_font: Option<sk::Font>,
    verb_scratch: Vec<sk::PathVerb>,
}

impl ReplayScratch {
    fn new() -> Self {
        Self {
            inline_paint: sk::Paint::default(),
            default_paint: sk::Paint::default(),
            last_pod: FerroSkiaInlinePaint {
                color: 0xFF00_0000,
                flags: 3u32 << 6, // SrcOver
                stroke_width: 0.0,
                stroke_miter: 4.0,
            },
            has_pod: false,
            direct_paint_ok: verify_direct_paint_layout(),
            default_font: None,
            verb_scratch: Vec::new(),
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
const fn paint_payload_size(flags: u8) -> usize {
    PAINT_PAYLOAD_LEN[(flags >> 4) as usize]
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
unsafe fn read_rrect(ptr: *const u8, off: usize) -> sk::RRect {
    let rect = read_rect(ptr, off);
    let radii = [
        sk::Vector::new(read_f32(ptr, off + 16), read_f32(ptr, off + 20)),
        sk::Vector::new(read_f32(ptr, off + 24), read_f32(ptr, off + 28)),
        sk::Vector::new(read_f32(ptr, off + 32), read_f32(ptr, off + 36)),
        sk::Vector::new(read_f32(ptr, off + 40), read_f32(ptr, off + 44)),
    ];
    sk::RRect::new_rect_radii(rect, &radii)
}

/// Applies a full 16-byte `FerroSkiaInlinePaint` POD delta.
/// When `scratch.direct_paint_ok` is true (verified against `SkPaint` layout once at init),
/// updates `color4f`, `fWidth`, `fMiterLimit`, and `fBitfields` directly in Rust memory with
/// ZERO C++ FFI calls — invoking `set_blend_mode` only when the blend mode actually changes!
#[inline(always)]
fn apply_inline_pod(pod: FerroSkiaInlinePaint, scratch: &mut ReplayScratch) {
    if scratch.direct_paint_ok {
        let blend_changed = !scratch.has_pod || ((pod.flags ^ scratch.last_pod.flags) & (0x3F << 6)) != 0;
        unsafe {
            set_paint_color_direct(&mut scratch.inline_paint, pod.color);
            let raw = &mut *((&mut scratch.inline_paint as *mut sk::Paint).cast::<RawSkPaintLayout>());
            raw.width = if pod.stroke_width >= 0.0 { pod.stroke_width } else { 0.0 };
            if pod.stroke_miter >= 0.0 {
                raw.miter_limit = pod.stroke_miter;
            }
            raw.bitfields = (raw.bitfields & !0xFF) | pack_sk_bitfields(pod.flags);
        }
        if blend_changed {
            apply_blend_mode_cold(pod.flags, &mut scratch.inline_paint);
        }
        scratch.last_pod = pod;
        scratch.has_pod = true;
        return;
    }
    apply_inline_pod_fallback(pod, scratch);
}

#[inline(never)]
fn apply_blend_mode_cold(pod_flags: u32, paint: &mut sk::Paint) {
    paint.set_blend_mode(blend_mode_from_u32((pod_flags >> 6) & 0x3F));
}

#[inline(never)]
fn apply_inline_pod_fallback(pod: FerroSkiaInlinePaint, scratch: &mut ReplayScratch) {
    if !scratch.has_pod {
        pod.apply_to(&mut scratch.inline_paint);
        scratch.last_pod = pod;
        scratch.has_pod = true;
        return;
    }
    if pod == scratch.last_pod {
        return;
    }
    let last = &scratch.last_pod;
    let p = &mut scratch.inline_paint;
    if pod.color != last.color {
        p.set_color(sk::Color::new(pod.color));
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

/// Ultra-fast paint resolver:
/// - `COLOR_ONLY` (`0x20`): 4 LUT loads + 4 float stores, ZERO C++ FFI calls!
/// - `REUSE_LAST_PAINT` (`0x40`): 0 work, returns `&scratch.inline_paint` directly!
/// - Full 16B POD (`0x00`): direct `SkPaint` field writes, ZERO C++ FFI unless blend mode changed!
/// - `NATIVE_PAINT` (`0x80`): direct pointer deref!
#[inline(always)]
unsafe fn resolve_paint(
    ptr: *const u8,
    paint_off: usize,
    flags: u8,
    scratch: &mut ReplayScratch,
) -> &sk::Paint {
    if flags == FERRO_SKIA_FLAG_COLOR_ONLY {
        let color = read_u32(ptr, paint_off);
        if scratch.direct_paint_ok {
            set_paint_color_direct(&mut scratch.inline_paint, color);
        } else {
            scratch.inline_paint.set_color(sk::Color::new(color));
        }
        scratch.last_pod.color = color;
        return &scratch.inline_paint;
    }
    if flags == FERRO_SKIA_FLAG_REUSE_LAST_PAINT {
        return &scratch.inline_paint;
    }
    if flags == 0 {
        let pod = std::ptr::read_unaligned(ptr.add(paint_off).cast::<FerroSkiaInlinePaint>());
        apply_inline_pod(pod, scratch);
        return &scratch.inline_paint;
    }
    if (flags & FERRO_SKIA_FLAG_NATIVE_PAINT) != 0 {
        let raw = read_u64(ptr, paint_off) as *const sk::Paint;
        if !raw.is_null() {
            return &*raw;
        }
        return &scratch.default_paint;
    }
    if (flags & FERRO_SKIA_FLAG_NO_PAINT) != 0 {
        return &scratch.default_paint;
    }
    let pod = std::ptr::read_unaligned(ptr.add(paint_off).cast::<FerroSkiaInlinePaint>());
    apply_inline_pod(pod, scratch);
    &scratch.inline_paint
}

#[inline(always)]
unsafe fn resolve_opt_paint(
    ptr: *const u8,
    paint_off: usize,
    flags: u8,
    scratch: &mut ReplayScratch,
) -> Option<&sk::Paint> {
    if (flags & FERRO_SKIA_FLAG_NO_PAINT) != 0 {
        return None;
    }
    if (flags & FERRO_SKIA_FLAG_NATIVE_PAINT) != 0 {
        let raw = read_u64(ptr, paint_off) as *const sk::Paint;
        return if raw.is_null() { None } else { Some(&*raw) };
    }
    Some(resolve_paint(ptr, paint_off, flags, scratch))
}

/// Initializes or returns the calling thread's pinned `FerroSkiaRing`.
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
/// onto `canvas_ptr` (`*mut skia_safe::Canvas`) with zero intermediate copies.
#[no_mangle]
pub unsafe extern "C" fn ferro_skia_ring_flush(canvas_ptr: *mut c_void) -> i64 {
    if canvas_ptr.is_null() {
        return -1;
    }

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

    let mut scratch = REPLAY_SCRATCH
        .with(|cell| cell.borrow_mut().take())
        .unwrap_or_else(ReplayScratch::new);

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let canvas = &*(canvas_ptr as *const sk::Canvas);
        replay_buffer(canvas, base, end, &mut scratch)
    }));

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

#[inline(never)]
unsafe fn replay_raw_path(
    canvas: &sk::Canvas,
    p: *const u8,
    pl: usize,
    flags: u8,
    scratch: &mut ReplayScratch,
) -> bool {
    let psz = paint_payload_size(flags);
    if pl < 16 + psz {
        return false;
    }
    let fill_type = fill_type_from_i32(read_i32(p, 0));
    let verb_count = read_u32(p, 4) as usize;
    let pt_count = read_u32(p, 8) as usize;
    let conic_count = read_u32(p, 12) as usize;
    let data_off = 16 + psz;

    let pts_bytes = pt_count.saturating_mul(8);
    let conics_bytes = conic_count.saturating_mul(4);
    let total_needed = pts_bytes.saturating_add(conics_bytes).saturating_add(verb_count);
    if total_needed > pl - data_off {
        let _ = resolve_paint(p, 16, flags, scratch);
        return false;
    }

    let pts = std::slice::from_raw_parts(p.add(data_off).cast::<sk::Point>(), pt_count);
    let conics = std::slice::from_raw_parts(p.add(data_off + pts_bytes).cast::<f32>(), conic_count);
    let raw_verbs = std::slice::from_raw_parts(p.add(data_off + pts_bytes + conics_bytes), verb_count);

    scratch.verb_scratch.clear();
    scratch.verb_scratch.reserve(verb_count);
    for &v in raw_verbs {
        let pv = match v {
            0 => sk::PathVerb::Move,
            1 => sk::PathVerb::Line,
            2 => sk::PathVerb::Quad,
            3 => sk::PathVerb::Conic,
            4 => sk::PathVerb::Cubic,
            5 => sk::PathVerb::Close,
            _ => continue,
        };
        scratch.verb_scratch.push(pv);
    }

    let path = sk::Path::raw(pts, &scratch.verb_scratch, conics, fill_type, false);
    let paint = resolve_paint(p, 16, flags, scratch);
    canvas.draw_path(&path, paint);
    true
}

/// Tight L1i-friendly hot-path ring decoder covering the 15 hottest draw & transform opcodes.
/// All less frequent opcodes are outlined to `#[inline(never)] replay_cold_op` so registers
/// and instruction cache stay hot across tens of thousands of primitive ops per flush.
unsafe fn replay_buffer(
    canvas: &sk::Canvas,
    base: *const u8,
    end: usize,
    scratch: &mut ReplayScratch,
) -> i64 {
    let mut cur = base;
    let end_ptr = base.add(end);
    let mut ops: i64 = 0;

    while end_ptr.offset_from(cur) >= 4 {
        let hdr = std::ptr::read_unaligned(cur.cast::<u32>());
        let op = (hdr & 0xFF) as u8;
        let flags = ((hdr >> 8) & 0xFF) as u8;
        let size_words = (hdr >> 16) as usize;
        let rem = end_ptr.offset_from(cur) as usize;

        let (rec_size, p, pl) = if size_words != 0 {
            let sz = size_words << 2;
            if sz > rem {
                break;
            }
            (sz, cur.add(4), sz - 4)
        } else {
            if rem < 8 {
                break;
            }
            let sz = read_u32(cur, 4) as usize;
            if sz < 8 || (sz & 3) != 0 || sz > rem {
                break;
            }
            (sz, cur.add(8), sz - 8)
        };
        cur = cur.add(rec_size);

        match op {
            SKOP_DRAW_RECT if pl >= 16 + paint_payload_size(flags) => {
                let rect = read_rect(p, 0);
                let paint = resolve_paint(p, 16, flags, scratch);
                canvas.draw_rect(rect, paint);
                ops += 1;
            }
            SKOP_DRAW_LINE if pl >= 16 + paint_payload_size(flags) => {
                let x0 = read_f32(p, 0);
                let y0 = read_f32(p, 4);
                let x1 = read_f32(p, 8);
                let y1 = read_f32(p, 12);
                let paint = resolve_paint(p, 16, flags, scratch);
                canvas.draw_line((x0, y0), (x1, y1), paint);
                ops += 1;
            }
            SKOP_DRAW_ROUND_RECT if pl >= 24 + paint_payload_size(flags) => {
                let rect = read_rect(p, 0);
                let rx = read_f32(p, 16);
                let ry = read_f32(p, 20);
                let paint = resolve_paint(p, 24, flags, scratch);
                canvas.draw_round_rect(rect, rx, ry, paint);
                ops += 1;
            }
            SKOP_DRAW_CIRCLE if pl >= 12 + paint_payload_size(flags) => {
                let cx = read_f32(p, 0);
                let cy = read_f32(p, 4);
                let r = read_f32(p, 8);
                let paint = resolve_paint(p, 12, flags, scratch);
                canvas.draw_circle((cx, cy), r, paint);
                ops += 1;
            }
            SKOP_DRAW_OVAL if pl >= 16 + paint_payload_size(flags) => {
                let rect = read_rect(p, 0);
                let paint = resolve_paint(p, 16, flags, scratch);
                canvas.draw_oval(rect, paint);
                ops += 1;
            }
            SKOP_SAVE => {
                canvas.save();
                ops += 1;
            }
            SKOP_RESTORE => {
                canvas.restore();
                ops += 1;
            }
            SKOP_SAVE_TRANSLATE if pl >= 8 => {
                canvas.save();
                canvas.translate((read_f32(p, 0), read_f32(p, 4)));
                ops += 2;
            }
            SKOP_SAVE_TRANSLATE_ROTATE if pl >= 12 => {
                let tx = read_f32(p, 0);
                let ty = read_f32(p, 4);
                let deg = read_f32(p, 8);
                canvas.save();
                if deg == 0.0 {
                    canvas.translate((tx, ty));
                } else {
                    // Single combined matrix T(tx, ty) * R(deg): cuts 2 C++ calls down to 1 `canvas.concat`!
                    let (mut s, mut c) = deg.to_radians().sin_cos();
                    if s.abs() < 1e-6 {
                        s = 0.0;
                    }
                    if c.abs() < 1e-6 {
                        c = 0.0;
                    }
                    let m = sk::Matrix::new_all(c, -s, tx, s, c, ty, 0.0, 0.0, 1.0);
                    canvas.concat(&m);
                }
                ops += 3;
            }
            SKOP_SAVE_TRANSLATE_SCALE if pl >= 16 => {
                let tx = read_f32(p, 0);
                let ty = read_f32(p, 4);
                let sx = read_f32(p, 8);
                let sy = read_f32(p, 12);
                canvas.save();
                canvas.translate((tx, ty));
                canvas.scale((sx, sy));
                ops += 3;
            }
            SKOP_TRANSLATE if pl >= 8 => {
                canvas.translate((read_f32(p, 0), read_f32(p, 4)));
                ops += 1;
            }
            SKOP_ROTATE_ORIGIN if pl >= 4 => {
                canvas.rotate(read_f32(p, 0), None);
                ops += 1;
            }
            SKOP_SCALE if pl >= 8 => {
                canvas.scale((read_f32(p, 0), read_f32(p, 4)));
                ops += 1;
            }
            SKOP_DRAW_POLYLINE if pl >= 8 + paint_payload_size(flags) => {
                let closed = read_u32(p, 0) != 0;
                let count = read_u32(p, 4) as usize;
                let pts_off = 8 + paint_payload_size(flags);
                let pts_bytes = count.saturating_mul(8);
                let paint = resolve_paint(p, 8, flags, scratch);
                if count >= 2 && pts_bytes <= pl - pts_off {
                    let pts = std::slice::from_raw_parts(p.add(pts_off).cast::<sk::Point>(), count);
                    let path = sk::Path::polygon(pts, closed, None, false);
                    canvas.draw_path(&path, paint);
                    ops += 1;
                }
            }
            SKOP_CLEAR if pl >= 4 => {
                canvas.clear(sk::Color::new(read_u32(p, 0)));
                ops += 1;
            }
            _ => {
                ops += replay_cold_op(canvas, op, flags, p, pl, scratch);
            }
        }
    }

    ops
}

#[inline(never)]
unsafe fn replay_cold_op(
    canvas: &sk::Canvas,
    op: u8,
    flags: u8,
    p: *const u8,
    pl: usize,
    scratch: &mut ReplayScratch,
) -> i64 {
    match op {
        SKOP_DRAW_RAW_PATH => {
            if replay_raw_path(canvas, p, pl, flags, scratch) {
                1
            } else {
                0
            }
        }
        SKOP_DRAW_PATH if pl >= 8 + paint_payload_size(flags) => {
            let path_ptr = read_u64(p, 0) as *const sk::Path;
            let paint = resolve_paint(p, 8, flags, scratch);
            if !path_ptr.is_null() {
                canvas.draw_path(&*path_ptr, paint);
                return 1;
            }
            0
        }
        SKOP_DRAW_RRECT_RADII if pl >= 48 + paint_payload_size(flags) => {
            let rrect = read_rrect(p, 0);
            let paint = resolve_paint(p, 48, flags, scratch);
            canvas.draw_rrect(rrect, paint);
            1
        }
        SKOP_DRAW_DRRECT if pl >= 96 + paint_payload_size(flags) => {
            let outer = read_rrect(p, 0);
            let inner = read_rrect(p, 48);
            let paint = resolve_paint(p, 96, flags, scratch);
            canvas.draw_drrect(outer, inner, paint);
            1
        }
        SKOP_DRAW_ARC if pl >= 28 + paint_payload_size(flags) => {
            let rect = read_rect(p, 0);
            let start = read_f32(p, 16);
            let sweep = read_f32(p, 20);
            let use_center = read_u32(p, 24) != 0;
            let paint = resolve_paint(p, 28, flags, scratch);
            canvas.draw_arc(rect, start, sweep, use_center, paint);
            1
        }
        SKOP_DRAW_POINTS if pl >= 8 + paint_payload_size(flags) => {
            let mode_i = read_u32(p, 0);
            let count = read_u32(p, 4) as usize;
            let pts_off = 8 + paint_payload_size(flags);
            let pts_bytes = count.saturating_mul(8);
            let paint = resolve_paint(p, 8, flags, scratch);
            if count > 0 && pts_bytes <= pl - pts_off {
                let mode = match mode_i {
                    0 => sk::canvas::PointMode::Points,
                    1 => sk::canvas::PointMode::Lines,
                    _ => sk::canvas::PointMode::Polygon,
                };
                let pts = std::slice::from_raw_parts(p.add(pts_off).cast::<sk::Point>(), count);
                canvas.draw_points(mode, pts, paint);
                return 1;
            }
            0
        }
        SKOP_DRAW_COLOR if pl >= 8 => {
            canvas.draw_color(sk::Color::new(read_u32(p, 0)), blend_mode_from_u32(read_u32(p, 4)));
            1
        }
        SKOP_DRAW_PAINT if pl >= paint_payload_size(flags) => {
            let paint = resolve_paint(p, 0, flags, scratch);
            canvas.draw_paint(paint);
            1
        }
        SKOP_SAVE_LAYER if pl >= 20 + paint_payload_size(flags) => {
            let has_bounds = read_u32(p, 0) != 0;
            let bounds = read_rect(p, 4);
            let paint_ref = resolve_opt_paint(p, 20, flags, scratch);
            let layer_rec = sk::canvas::SaveLayerRec::default();
            let layer_rec = if has_bounds { layer_rec.bounds(&bounds) } else { layer_rec };
            let layer_rec = match paint_ref {
                Some(pr) => layer_rec.paint(pr),
                None => layer_rec,
            };
            canvas.save_layer(&layer_rec);
            1
        }
        SKOP_RESTORE_TO_COUNT if pl >= 4 => {
            let count = read_i32(p, 0);
            if count >= 0 {
                canvas.restore_to_count(count as usize);
                return 1;
            }
            0
        }
        SKOP_ROTATE_PIVOT if pl >= 12 => {
            canvas.rotate(read_f32(p, 0), Some(sk::Point::new(read_f32(p, 4), read_f32(p, 8))));
            1
        }
        SKOP_SKEW if pl >= 8 => {
            canvas.skew((read_f32(p, 0), read_f32(p, 4)));
            1
        }
        SKOP_CONCAT_M33 if pl >= 36 => {
            let mut m = [0.0f32; 9];
            std::ptr::copy_nonoverlapping(p.cast::<f32>(), m.as_mut_ptr(), 9);
            canvas.concat(&matrix_from_f32_9(&m));
            1
        }
        SKOP_SET_MATRIX_M33 if pl >= 36 => {
            let mut m = [0.0f32; 9];
            std::ptr::copy_nonoverlapping(p.cast::<f32>(), m.as_mut_ptr(), 9);
            let m44 = sk::M44::from(&matrix_from_f32_9(&m));
            canvas.set_matrix(&m44);
            1
        }
        SKOP_RESET_MATRIX => {
            canvas.reset_matrix();
            1
        }
        SKOP_CLIP_RECT if pl >= 20 => {
            let rect = read_rect(p, 0);
            let clip_op = clip_op_from_u8(*p.add(16));
            let aa = *p.add(17) != 0;
            canvas.clip_rect(rect, clip_op, aa);
            1
        }
        SKOP_CLIP_RRECT if pl >= 52 => {
            let rrect = read_rrect(p, 0);
            let clip_op = clip_op_from_u8(*p.add(48));
            let aa = *p.add(49) != 0;
            canvas.clip_rrect(rrect, clip_op, aa);
            1
        }
        SKOP_CLIP_PATH if pl >= 12 => {
            let path_ptr = read_u64(p, 0) as *const sk::Path;
            let clip_op = clip_op_from_u8(*p.add(8));
            let aa = *p.add(9) != 0;
            if !path_ptr.is_null() {
                canvas.clip_path(&*path_ptr, clip_op, aa);
                return 1;
            }
            0
        }
        SKOP_CLIP_REGION if pl >= 12 => {
            let rgn_ptr = read_u64(p, 0) as *const sk::Region;
            let clip_op = clip_op_from_u8(read_u32(p, 8) as u8);
            if !rgn_ptr.is_null() {
                canvas.clip_region(&*rgn_ptr, clip_op);
                return 1;
            }
            0
        }
        SKOP_DRAW_IMAGE_AT if pl >= 40 + paint_payload_size(flags) => {
            let img_ptr = read_u64(p, 0) as *const sk::Image;
            let x = read_f32(p, 8);
            let y = read_f32(p, 12);
            let sampling = std::ptr::read_unaligned(p.add(16).cast::<FerroSkiaSampling>());
            let paint_ref = resolve_opt_paint(p, 40, flags, scratch);
            if !img_ptr.is_null() {
                canvas.draw_image_with_sampling_options(&*img_ptr, (x, y), sampling.to_sk(), paint_ref);
                return 1;
            }
            0
        }
        SKOP_DRAW_IMAGE_RECT if pl >= 68 + paint_payload_size(flags) => {
            let img_ptr = read_u64(p, 0) as *const sk::Image;
            let has_src = read_u32(p, 8) != 0;
            let src = read_rect(p, 12);
            let dst = read_rect(p, 28);
            let sampling = std::ptr::read_unaligned(p.add(44).cast::<FerroSkiaSampling>());
            let paint_ref = resolve_paint(p, 68, flags, scratch);
            if !img_ptr.is_null() {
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
                return 1;
            }
            0
        }
        SKOP_DRAW_BITMAP if pl >= 40 + paint_payload_size(flags) => {
            let bmp_ptr = read_u64(p, 0) as *const sk::Bitmap;
            let x = read_f32(p, 8);
            let y = read_f32(p, 12);
            let sampling = std::ptr::read_unaligned(p.add(16).cast::<FerroSkiaSampling>());
            let paint_ref = resolve_opt_paint(p, 40, flags, scratch);
            if !bmp_ptr.is_null() {
                let bmp = &*bmp_ptr;
                if !bmp.draws_nothing() {
                    let img = bmp.as_image();
                    canvas.draw_image_with_sampling_options(&img, (x, y), sampling.to_sk(), paint_ref);
                    return 1;
                }
            }
            0
        }
        SKOP_DRAW_BITMAP_RECT if pl >= 68 + paint_payload_size(flags) => {
            let bmp_ptr = read_u64(p, 0) as *const sk::Bitmap;
            let has_src = read_u32(p, 8) != 0;
            let src = read_rect(p, 12);
            let dst = read_rect(p, 28);
            let sampling = std::ptr::read_unaligned(p.add(44).cast::<FerroSkiaSampling>());
            let paint_ref = resolve_paint(p, 68, flags, scratch);
            if !bmp_ptr.is_null() {
                let bmp = &*bmp_ptr;
                if !bmp.draws_nothing() {
                    let img = bmp.as_image();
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
                    return 1;
                }
            }
            0
        }
        SKOP_DRAW_SURFACE if pl >= 40 + paint_payload_size(flags) => {
            let surf_ptr = read_u64(p, 0) as *mut sk::Surface;
            let x = read_f32(p, 8);
            let y = read_f32(p, 12);
            let sampling = std::ptr::read_unaligned(p.add(16).cast::<FerroSkiaSampling>());
            let paint_ref = resolve_opt_paint(p, 40, flags, scratch);
            if !surf_ptr.is_null() {
                (*surf_ptr).draw(canvas, (x, y), sampling.to_sk(), paint_ref);
                return 1;
            }
            0
        }
        SKOP_DRAW_TEXT_UTF8 if pl >= 20 + paint_payload_size(flags) => {
            let font_ptr = read_u64(p, 0) as *const sk::Font;
            let x = read_f32(p, 8);
            let y = read_f32(p, 12);
            let byte_len = read_u32(p, 16) as usize;
            let str_off = 20 + paint_payload_size(flags);
            if byte_len > 0 && byte_len <= pl - str_off {
                let bytes = std::slice::from_raw_parts(p.add(str_off), byte_len);
                if let Ok(text) = std::str::from_utf8(bytes) {
                    if !font_ptr.is_null() {
                        let paint = resolve_paint(p, 20, flags, scratch);
                        canvas.draw_str(text, (x, y), &*font_ptr, paint);
                    } else {
                        let _ = scratch.default_font();
                        let _ = resolve_paint(p, 20, flags, scratch);
                        let paint: &sk::Paint = if (flags & FERRO_SKIA_FLAG_NO_PAINT) != 0 {
                            &scratch.default_paint
                        } else if (flags & FERRO_SKIA_FLAG_NATIVE_PAINT) != 0 {
                            let raw = read_u64(p, 20) as *const sk::Paint;
                            if !raw.is_null() { &*raw } else { &scratch.default_paint }
                        } else {
                            &scratch.inline_paint
                        };
                        if let Some(font) = scratch.default_font.as_ref() {
                            canvas.draw_str(text, (x, y), font, paint);
                        }
                    }
                    return 1;
                }
            }
            let _ = resolve_paint(p, 20, flags, scratch);
            0
        }
        SKOP_DRAW_TEXT_BLOB if pl >= 16 + paint_payload_size(flags) => {
            let blob_ptr = read_u64(p, 0) as *const sk::TextBlob;
            let paint = resolve_paint(p, 16, flags, scratch);
            if !blob_ptr.is_null() {
                let x = read_f32(p, 8);
                let y = read_f32(p, 12);
                canvas.draw_text_blob(&*blob_ptr, (x, y), paint);
                return 1;
            }
            0
        }
        SKOP_DRAW_GLYPHS if pl >= 20 + paint_payload_size(flags) => {
            let font_ptr = read_u64(p, 0) as *const sk::Font;
            let ox = read_f32(p, 8);
            let oy = read_f32(p, 12);
            let count = read_u32(p, 16) as usize;
            let data_off = 20 + paint_payload_size(flags);
            let pts_bytes = count.saturating_mul(8);
            let glyphs_bytes = count.saturating_mul(2);
            let paint = resolve_paint(p, 20, flags, scratch);
            if !font_ptr.is_null() && count > 0 && pts_bytes.saturating_add(glyphs_bytes) <= pl - data_off {
                let pts = std::slice::from_raw_parts(p.add(data_off).cast::<sk::Point>(), count);
                let glyphs = std::slice::from_raw_parts(p.add(data_off + pts_bytes).cast::<u16>(), count);
                canvas.draw_glyphs_at(
                    glyphs,
                    sk::canvas::GlyphPositions::Points(pts),
                    (ox, oy),
                    &*font_ptr,
                    paint,
                );
                return 1;
            }
            0
        }
        SKOP_DRAW_PICTURE if pl >= 48 + paint_payload_size(flags) => {
            let pic_ptr = read_u64(p, 0) as *const sk::Picture;
            let has_matrix = read_u32(p, 8) != 0;
            let mut m = [0.0f32; 9];
            std::ptr::copy_nonoverlapping(p.add(12).cast::<f32>(), m.as_mut_ptr(), 9);
            let paint_ref = resolve_opt_paint(p, 48, flags, scratch);
            if !pic_ptr.is_null() {
                let mat_val = matrix_from_f32_9(&m);
                let mat_ref = if has_matrix { Some(&mat_val) } else { None };
                canvas.draw_picture(&*pic_ptr, mat_ref, paint_ref);
                return 1;
            }
            0
        }
        SKOP_DRAW_REGION if pl >= 8 + paint_payload_size(flags) => {
            let rgn_ptr = read_u64(p, 0) as *const sk::Region;
            let paint = resolve_paint(p, 8, flags, scratch);
            if !rgn_ptr.is_null() {
                canvas.draw_region(&*rgn_ptr, paint);
                return 1;
            }
            0
        }
        SKOP_DRAW_VERTICES if pl >= 12 + paint_payload_size(flags) => {
            let verts_ptr = read_u64(p, 0) as *const sk::Vertices;
            let mode = blend_mode_from_u32(read_u32(p, 8));
            let paint = resolve_paint(p, 12, flags, scratch);
            if !verts_ptr.is_null() {
                canvas.draw_vertices(&*verts_ptr, mode, paint);
                return 1;
            }
            0
        }
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direct_skpaint_layout_is_verified() {
        assert!(verify_direct_paint_layout(), "RawSkPaintLayout must match skia_safe::Paint");
    }
}
