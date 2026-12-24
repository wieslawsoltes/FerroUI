//! Shared-memory command ring (`FerroAvaloniaRing`) for zero-copy, single-flush
//! batching of property writes, tree edits, style/pseudo classes, brushes,
//! transforms, layout/grid/canvas ops, and custom drawing commands from .NET 11
//! into FerroUI.
//!
//! Safety & re-entrancy:
//! - The ring holds raw pointers (`*mut u8`) instead of aliased `&'static mut [u8]`.
//! - `ferro_avalonia_ring_flush` snapshots the queued byte span into a reusable
//!   thread-local scratch buffer before executing records, so any re-entrant managed
//!   callback invoked during property/tree/render dispatch can safely enqueue new
//!   commands into `ring.buffer[0..]` without clobbering the in-flight batch.

use crate::backend::{
    ferro_avalonia_canvas_set_pos, ferro_avalonia_grid_set_cell, ferro_avalonia_invalidate,
    ferro_avalonia_panel_clear, ferro_avalonia_panel_insert_child, ferro_avalonia_panel_move_child,
    ferro_avalonia_scroll_set_offset, ferro_avalonia_set_corner_radius,
    ferro_avalonia_set_solid_brush, ferro_avalonia_set_thickness, ferro_avalonia_set_transform,
};
use ferroui_capi::{
    ferro_add_child, ferro_clear, ferro_draw_brush, ferro_draw_ellipse, ferro_draw_line, ferro_draw_path,
    ferro_draw_pen, ferro_draw_pop, ferro_draw_push_clip, ferro_draw_push_opacity, ferro_draw_push_transform,
    ferro_draw_rect, ferro_draw_text, ferro_pseudo_class_set, ferro_remove_child, ferro_set_bool, ferro_set_f64,
    ferro_set_handle, ferro_set_i64, ferro_set_str16, ferro_style_class_add, ferro_style_class_remove,
    FerroHandle, FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE, FERRO_OK,
};
use std::cell::RefCell;
use std::ffi::c_char;
use std::sync::atomic::{AtomicI32, AtomicU32, AtomicU64, Ordering};
use std::sync::OnceLock;

/// Version of the `FerroAvaloniaRing` memory layout.
pub const FERRO_RING_LAYOUT: u32 = 2;

/// Ring command opcodes (every record starts with `[op: u16, flags: u16, size: u32]`, 8-byte aligned).
pub const FERRO_RING_OP_SET_F64: u16 = 1;
pub const FERRO_RING_OP_SET_I64: u16 = 2;
pub const FERRO_RING_OP_SET_BOOL: u16 = 3;
pub const FERRO_RING_OP_SET_HANDLE: u16 = 4;
pub const FERRO_RING_OP_SET_STR16: u16 = 5;
pub const FERRO_RING_OP_CLEAR: u16 = 6;
pub const FERRO_RING_OP_ADD_CHILD: u16 = 7;
pub const FERRO_RING_OP_REMOVE_CHILD: u16 = 8;
pub const FERRO_RING_OP_STYLE_CLASS_ADD: u16 = 9;
pub const FERRO_RING_OP_STYLE_CLASS_REMOVE: u16 = 10;
pub const FERRO_RING_OP_PSEUDO_CLASS_SET: u16 = 11;
pub const FERRO_RING_OP_SET_SOLID_BRUSH: u16 = 12;
pub const FERRO_RING_OP_SET_TRANSFORM: u16 = 13;
pub const FERRO_RING_OP_PANEL_INSERT_CHILD: u16 = 14;
pub const FERRO_RING_OP_PANEL_MOVE_CHILD: u16 = 15;
pub const FERRO_RING_OP_PANEL_CLEAR: u16 = 16;
pub const FERRO_RING_OP_CANVAS_SET_POS: u16 = 17;
pub const FERRO_RING_OP_GRID_SET_CELL: u16 = 18;
pub const FERRO_RING_OP_SET_SCROLL_OFFSET: u16 = 19;
pub const FERRO_RING_OP_DRAW_RECT: u16 = 20;
pub const FERRO_RING_OP_DRAW_ROUNDED_RECT: u16 = 21;
pub const FERRO_RING_OP_DRAW_ELLIPSE: u16 = 22;
pub const FERRO_RING_OP_DRAW_LINE: u16 = 23;
pub const FERRO_RING_OP_DRAW_TEXT: u16 = 24;
pub const FERRO_RING_OP_DRAW_PUSH_OPACITY: u16 = 25;
pub const FERRO_RING_OP_DRAW_PUSH_CLIP: u16 = 26;
pub const FERRO_RING_OP_DRAW_POP: u16 = 27;
pub const FERRO_RING_OP_DRAW_PATH: u16 = 28;
pub const FERRO_RING_OP_DRAW_PUSH_TRANSFORM: u16 = 29;
pub const FERRO_RING_OP_INVALIDATE_VISUAL: u16 = 30;
pub const FERRO_RING_OP_INVALIDATE_MEASURE: u16 = 31;
pub const FERRO_RING_OP_INVALIDATE_ARRANGE: u16 = 32;
pub const FERRO_RING_OP_SET_THICKNESS: u16 = 33;
pub const FERRO_RING_OP_SET_CORNER_RADIUS: u16 = 34;

/// Shared-memory command ring exposed directly to .NET 11 (`Span<byte>` + `Unsafe`).
/// Pinned for the lifetime of the process; all fields are safe to read/write according
/// to the UI-thread flush protocol.
#[repr(C)]
pub struct FerroAvaloniaRing {
    /// Layout version (`FERRO_RING_LAYOUT`).
    pub layout: u32,
    /// Buffer capacity in bytes (multiple of 64).
    pub capacity: u32,
    /// Shared command byte buffer (8-byte aligned records written by .NET 11).
    pub buffer: *mut u8,
    /// Current byte offset written by .NET 11; reset to 0 by `ferro_avalonia_ring_flush`.
    pub write_pos: *mut u32,
    /// Total commands applied across all flushes.
    pub applied_count: *mut u64,
    /// Total commands that returned a non-zero status.
    pub error_count: *mut u64,
    /// Status code of the most recent failing command (or `FERRO_OK`).
    pub last_status: *mut i32,
}

struct SharedRing {
    header: FerroAvaloniaRing,
    buffer_ptr: *mut u8,
    capacity: usize,
    write_pos: &'static AtomicU32,
    applied_count: &'static AtomicU64,
    error_count: &'static AtomicU64,
    last_status: &'static AtomicI32,
}

// SAFETY: The ring is allocated once and leaked for the process lifetime; mutation of `buffer_ptr`
// happens strictly on the UI thread between flush boundaries with Release/Acquire fences on `write_pos`.
unsafe impl Send for SharedRing {}
unsafe impl Sync for SharedRing {}

static RING: OnceLock<SharedRing> = OnceLock::new();

ferroui_base::ferro_thread_local! {
    /// Pool of reusable aligned scratch buffers to support nested/re-entrant flushes cleanly.
    static SCRATCH_POOL: RefCell<Vec<Vec<u64>>> = const { RefCell::new(Vec::new()) };
}

#[inline]
fn read_u16(buf: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([buf[off], buf[off + 1]])
}

#[inline]
fn read_u32(buf: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

#[inline]
fn read_i32(buf: &[u8], off: usize) -> i32 {
    i32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

#[inline]
fn read_u64(buf: &[u8], off: usize) -> u64 {
    u64::from_le_bytes([
        buf[off],
        buf[off + 1],
        buf[off + 2],
        buf[off + 3],
        buf[off + 4],
        buf[off + 5],
        buf[off + 6],
        buf[off + 7],
    ])
}

#[inline]
fn read_i64(buf: &[u8], off: usize) -> i64 {
    i64::from_le_bytes([
        buf[off],
        buf[off + 1],
        buf[off + 2],
        buf[off + 3],
        buf[off + 4],
        buf[off + 5],
        buf[off + 6],
        buf[off + 7],
    ])
}

#[inline]
fn read_f64(buf: &[u8], off: usize) -> f64 {
    f64::from_bits(read_u64(buf, off))
}

#[inline]
fn brush_or_zero(argb: u32) -> i64 {
    if argb == 0 {
        0
    } else {
        ferro_draw_brush(i64::from(argb))
    }
}

#[inline]
fn pen_or_zero(argb: u32, thickness: f64) -> i64 {
    if argb == 0 || !thickness.is_finite() || thickness <= 0.0 {
        0
    } else {
        ferro_draw_pen(i64::from(argb), thickness)
    }
}

/// Initializes (or returns the existing) process-wide shared-memory command ring.
/// `capacity` is rounded up to a multiple of 64 bytes (clamped between 4096 and 16 MiB).
/// The returned pointer is owned by the library and stays valid for the process.
/// Returns `NULL` on a failure. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_ring_init(capacity: u32) -> *const FerroAvaloniaRing {
    let shared = RING.get_or_init(|| {
        let cap = (capacity.clamp(4096, 16 * 1024 * 1024) as usize).div_ceil(64) * 64;
        // Allocate as u64 vector first to guarantee >= 8-byte alignment for all records.
        let words = vec![0u64; cap / 8].into_boxed_slice();
        let leaked_ptr: *mut u8 = Box::into_raw(words).cast::<u8>();
        let write_pos: &'static AtomicU32 = Box::leak(Box::new(AtomicU32::new(0)));
        let applied_count: &'static AtomicU64 = Box::leak(Box::new(AtomicU64::new(0)));
        let error_count: &'static AtomicU64 = Box::leak(Box::new(AtomicU64::new(0)));
        let last_status: &'static AtomicI32 = Box::leak(Box::new(AtomicI32::new(FERRO_OK)));
        let header = FerroAvaloniaRing {
            layout: FERRO_RING_LAYOUT,
            capacity: cap as u32,
            buffer: leaked_ptr,
            write_pos: write_pos.as_ptr(),
            applied_count: applied_count.as_ptr(),
            error_count: error_count.as_ptr(),
            last_status: last_status.as_ptr(),
        };
        SharedRing { header, buffer_ptr: leaked_ptr, capacity: cap, write_pos, applied_count, error_count, last_status }
    });
    &shared.header
}

/// Flushes and executes all commands currently queued in the shared-memory command ring
/// in a single C ABI call. Safe against re-entrant managed callbacks enqueuing further
/// commands during execution. Returns the number of commands executed (non-negative),
/// or a negative status code on failure. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_ring_flush() -> i64 {
    if !ferroui_capi::ferro_is_ui_thread() {
        return i64::from(ferroui_capi::FERRO_WRONG_THREAD);
    }
    let Some(ring) = RING.get() else {
        return i64::from(FERRO_INVALID_STATE);
    };
    let end = ring.write_pos.swap(0, Ordering::Acquire) as usize;
    if end == 0 {
        return 0;
    }
    let end = end.min(ring.capacity);
    let word_len = end.div_ceil(8);

    // Pop (or allocate) an 8-byte aligned scratch buffer and snapshot the ring bytes
    // before executing any command that could re-enter managed code.
    let mut scratch = SCRATCH_POOL.with(|pool| pool.borrow_mut().pop()).unwrap_or_default();
    if scratch.len() < word_len {
        scratch.resize(word_len, 0);
    }
    unsafe {
        std::ptr::copy_nonoverlapping(ring.buffer_ptr, scratch.as_mut_ptr().cast::<u8>(), end);
    }

    let mut applied = 0u64;
    let mut errors = 0u64;
    let mut last_err = FERRO_OK;

    let run_res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let buf: &[u8] = unsafe { std::slice::from_raw_parts(scratch.as_ptr().cast::<u8>(), end) };
        let mut pos = 0usize;
        while pos + 8 <= end {
            let op = read_u16(buf, pos);
            let flags = read_u16(buf, pos + 2);
            let size = read_u32(buf, pos + 4) as usize;
            if size < 8 || (size & 7) != 0 || size > end - pos {
                last_err = FERRO_INVALID_ARGUMENT;
                errors += 1;
                break;
            }
            let rec = &buf[pos..pos + size];
            let st: FerroStatus = execute_record(op, flags, rec);
            applied += 1;
            if st != FERRO_OK {
                errors += 1;
                last_err = st;
            }
            pos += size;
        }
    }));

    if run_res.is_err() {
        errors += 1;
        last_err = FERRO_INVALID_ARGUMENT;
    }

    SCRATCH_POOL.with(|pool| {
        let mut p = pool.borrow_mut();
        if p.len() < 4 {
            p.push(scratch);
        }
    });

    ring.applied_count.fetch_add(applied, Ordering::Relaxed);
    ring.last_status.store(last_err, Ordering::Relaxed);
    if errors > 0 {
        ring.error_count.fetch_add(errors, Ordering::Relaxed);
    }
    applied as i64
}

#[inline]
fn execute_record(op: u16, flags: u16, rec: &[u8]) -> FerroStatus {
    match op {
        FERRO_RING_OP_SET_F64 if rec.len() >= 32 => {
            let handle: FerroHandle = read_u64(rec, 8);
            let prop = read_i64(rec, 16);
            let val = read_f64(rec, 24);
            ferro_set_f64(handle, prop, val)
        }
        FERRO_RING_OP_SET_I64 if rec.len() >= 32 => {
            let handle: FerroHandle = read_u64(rec, 8);
            let prop = read_i64(rec, 16);
            let val = read_i64(rec, 24);
            ferro_set_i64(handle, prop, val)
        }
        FERRO_RING_OP_SET_BOOL if rec.len() >= 32 => {
            let handle: FerroHandle = read_u64(rec, 8);
            let prop = read_i64(rec, 16);
            let val = read_u64(rec, 24) != 0;
            ferro_set_bool(handle, prop, val)
        }
        FERRO_RING_OP_SET_HANDLE if rec.len() >= 32 => {
            let handle: FerroHandle = read_u64(rec, 8);
            let prop = read_i64(rec, 16);
            let val = read_u64(rec, 24);
            ferro_set_handle(handle, prop, val)
        }
        FERRO_RING_OP_SET_STR16 if rec.len() >= 32 => {
            let handle: FerroHandle = read_u64(rec, 8);
            let prop = read_i64(rec, 16);
            let units = read_u32(rec, 24) as usize;
            let byte_len = units.saturating_mul(2);
            if byte_len > rec.len() - 32 {
                return FERRO_INVALID_ARGUMENT;
            }
            // SAFETY: `scratch` is 8-byte aligned and offset 32 is 8-byte aligned (>= 2-byte aligned for u16).
            let ptr = unsafe { rec.as_ptr().add(32).cast::<u16>() };
            unsafe { ferro_set_str16(handle, prop, ptr, units as i64) }
        }
        FERRO_RING_OP_CLEAR if rec.len() >= 24 => {
            let handle: FerroHandle = read_u64(rec, 8);
            let prop = read_i64(rec, 16);
            ferro_clear(handle, prop)
        }
        FERRO_RING_OP_ADD_CHILD if rec.len() >= 24 => {
            let parent: FerroHandle = read_u64(rec, 8);
            let child: FerroHandle = read_u64(rec, 16);
            ferro_add_child(parent, child)
        }
        FERRO_RING_OP_REMOVE_CHILD if rec.len() >= 24 => {
            let parent: FerroHandle = read_u64(rec, 8);
            let child: FerroHandle = read_u64(rec, 16);
            ferro_remove_child(parent, child)
        }
        FERRO_RING_OP_STYLE_CLASS_ADD | FERRO_RING_OP_STYLE_CLASS_REMOVE if rec.len() >= 24 => {
            let handle: FerroHandle = read_u64(rec, 8);
            let byte_len = read_u32(rec, 16) as usize;
            if byte_len > rec.len() - 24 {
                return FERRO_INVALID_ARGUMENT;
            }
            let ptr = unsafe { rec.as_ptr().add(24).cast::<c_char>() };
            if op == FERRO_RING_OP_STYLE_CLASS_ADD {
                unsafe { ferro_style_class_add(handle, ptr, byte_len as i64) }
            } else {
                unsafe { ferro_style_class_remove(handle, ptr, byte_len as i64) }
            }
        }
        FERRO_RING_OP_PSEUDO_CLASS_SET if rec.len() >= 24 => {
            let handle: FerroHandle = read_u64(rec, 8);
            let byte_len = read_u32(rec, 16) as usize;
            let active = flags != 0;
            if byte_len > rec.len() - 24 {
                return FERRO_INVALID_ARGUMENT;
            }
            let ptr = unsafe { rec.as_ptr().add(24).cast::<c_char>() };
            unsafe { ferro_pseudo_class_set(handle, ptr, byte_len as i64, active) }
        }
        FERRO_RING_OP_SET_SOLID_BRUSH if rec.len() >= 24 => {
            let handle: FerroHandle = read_u64(rec, 8);
            let prop_slot = read_i32(rec, 16);
            let argb = read_u32(rec, 20);
            ferro_avalonia_set_solid_brush(handle, prop_slot, argb, flags != 0)
        }
        FERRO_RING_OP_SET_TRANSFORM if rec.len() >= 56 => {
            let handle: FerroHandle = read_u64(rec, 8);
            let tx = read_f64(rec, 16);
            let ty = read_f64(rec, 24);
            let angle_deg = read_f64(rec, 32);
            let sx = read_f64(rec, 40);
            let sy = read_f64(rec, 48);
            ferro_avalonia_set_transform(handle, tx, ty, angle_deg, sx, sy)
        }
        FERRO_RING_OP_PANEL_INSERT_CHILD if rec.len() >= 32 => {
            let parent: FerroHandle = read_u64(rec, 8);
            let child: FerroHandle = read_u64(rec, 16);
            let index = read_i32(rec, 24);
            ferro_avalonia_panel_insert_child(parent, index, child)
        }
        FERRO_RING_OP_PANEL_MOVE_CHILD if rec.len() >= 24 => {
            let parent: FerroHandle = read_u64(rec, 8);
            let old_idx = read_i32(rec, 16);
            let new_idx = read_i32(rec, 20);
            ferro_avalonia_panel_move_child(parent, old_idx, new_idx)
        }
        FERRO_RING_OP_PANEL_CLEAR if rec.len() >= 16 => {
            let parent: FerroHandle = read_u64(rec, 8);
            ferro_avalonia_panel_clear(parent)
        }
        FERRO_RING_OP_CANVAS_SET_POS if rec.len() >= 32 => {
            let child: FerroHandle = read_u64(rec, 8);
            let left = read_f64(rec, 16);
            let top = read_f64(rec, 24);
            ferro_avalonia_canvas_set_pos(child, left, top)
        }
        FERRO_RING_OP_GRID_SET_CELL if rec.len() >= 32 => {
            let child: FerroHandle = read_u64(rec, 8);
            let row = read_i32(rec, 16);
            let col = read_i32(rec, 20);
            let row_span = read_i32(rec, 24);
            let col_span = read_i32(rec, 28);
            ferro_avalonia_grid_set_cell(child, row, col, row_span, col_span)
        }
        FERRO_RING_OP_SET_SCROLL_OFFSET if rec.len() >= 32 => {
            let scroller: FerroHandle = read_u64(rec, 8);
            let x = read_f64(rec, 16);
            let y = read_f64(rec, 24);
            ferro_avalonia_scroll_set_offset(scroller, x, y)
        }
        FERRO_RING_OP_DRAW_RECT if rec.len() >= 64 => {
            let ctx = read_i64(rec, 8);
            let x = read_f64(rec, 16);
            let y = read_f64(rec, 24);
            let w = read_f64(rec, 32);
            let h = read_f64(rec, 40);
            let fill_argb = read_u32(rec, 48);
            let stroke_argb = read_u32(rec, 52);
            let thickness = read_f64(rec, 56);
            if ctx < 0 {
                crate::custom_draw::ferro_avalonia_ctx_draw_rect(
                    ctx, x, y, w, h, 0.0, 0.0, fill_argb, stroke_argb, thickness,
                )
            } else {
                ferro_draw_rect(ctx, x, y, w, h, 0.0, 0.0, brush_or_zero(fill_argb), pen_or_zero(stroke_argb, thickness))
            }
        }
        FERRO_RING_OP_DRAW_ROUNDED_RECT if rec.len() >= 80 => {
            let ctx = read_i64(rec, 8);
            let x = read_f64(rec, 16);
            let y = read_f64(rec, 24);
            let w = read_f64(rec, 32);
            let h = read_f64(rec, 40);
            let rx = read_f64(rec, 48);
            let ry = read_f64(rec, 56);
            let fill_argb = read_u32(rec, 64);
            let stroke_argb = read_u32(rec, 68);
            let thickness = read_f64(rec, 72);
            if ctx < 0 {
                crate::custom_draw::ferro_avalonia_ctx_draw_rect(
                    ctx, x, y, w, h, rx, ry, fill_argb, stroke_argb, thickness,
                )
            } else {
                ferro_draw_rect(ctx, x, y, w, h, rx, ry, brush_or_zero(fill_argb), pen_or_zero(stroke_argb, thickness))
            }
        }
        FERRO_RING_OP_DRAW_ELLIPSE if rec.len() >= 64 => {
            let ctx = read_i64(rec, 8);
            let x = read_f64(rec, 16);
            let y = read_f64(rec, 24);
            let w = read_f64(rec, 32);
            let h = read_f64(rec, 40);
            let fill_argb = read_u32(rec, 48);
            let stroke_argb = read_u32(rec, 52);
            let thickness = read_f64(rec, 56);
            if ctx < 0 {
                let rx = w * 0.5;
                let ry = h * 0.5;
                crate::custom_draw::ferro_avalonia_ctx_draw_ellipse(
                    ctx,
                    x + rx,
                    y + ry,
                    rx,
                    ry,
                    fill_argb,
                    stroke_argb,
                    thickness,
                )
            } else {
                ferro_draw_ellipse(ctx, x, y, w, h, brush_or_zero(fill_argb), pen_or_zero(stroke_argb, thickness))
            }
        }
        FERRO_RING_OP_DRAW_LINE if rec.len() >= 64 => {
            let ctx = read_i64(rec, 8);
            let x1 = read_f64(rec, 16);
            let y1 = read_f64(rec, 24);
            let x2 = read_f64(rec, 32);
            let y2 = read_f64(rec, 40);
            let stroke_argb = read_u32(rec, 48);
            let thickness = read_f64(rec, 56);
            if ctx < 0 {
                crate::custom_draw::ferro_avalonia_ctx_draw_line(ctx, x1, y1, x2, y2, stroke_argb, thickness)
            } else {
                ferro_draw_line(ctx, x1, y1, x2, y2, pen_or_zero(stroke_argb, thickness))
            }
        }
        FERRO_RING_OP_DRAW_TEXT if rec.len() >= 48 => {
            let ctx = read_i64(rec, 8);
            let x = read_f64(rec, 16);
            let y = read_f64(rec, 24);
            let font_size = read_f64(rec, 32);
            let color_argb = read_u32(rec, 40);
            let byte_len = read_u32(rec, 44) as usize;
            if byte_len > rec.len() - 48 {
                return FERRO_INVALID_ARGUMENT;
            }
            let ptr = unsafe { rec.as_ptr().add(48).cast::<c_char>() };
            if ctx < 0 {
                unsafe { crate::custom_draw::ferro_avalonia_ctx_draw_text(ctx, ptr, byte_len as i64, x, y, font_size, color_argb) }
            } else {
                unsafe { ferro_draw_text(ctx, ptr, byte_len as i64, x, y, font_size, brush_or_zero(color_argb)) }
            }
        }
        FERRO_RING_OP_DRAW_PATH if rec.len() >= 40 => {
            let ctx = read_i64(rec, 8);
            let fill_argb = read_u32(rec, 16);
            let stroke_argb = read_u32(rec, 20);
            let thickness = read_f64(rec, 24);
            let byte_len = read_u32(rec, 32) as usize;
            if byte_len > rec.len() - 40 {
                return FERRO_INVALID_ARGUMENT;
            }
            let ptr = unsafe { rec.as_ptr().add(40).cast::<c_char>() };
            if ctx < 0 {
                unsafe { crate::custom_draw::ferro_avalonia_ctx_draw_path(ctx, ptr, byte_len as i64, fill_argb, stroke_argb, thickness) }
            } else {
                unsafe { ferro_draw_path(ctx, ptr, byte_len as i64, brush_or_zero(fill_argb), pen_or_zero(stroke_argb, thickness)) }
            }
        }
        FERRO_RING_OP_DRAW_PUSH_OPACITY if rec.len() >= 24 => {
            let ctx = read_i64(rec, 8);
            let opacity = read_f64(rec, 16);
            if ctx < 0 {
                crate::custom_draw::ferro_avalonia_ctx_push_opacity(ctx, opacity)
            } else {
                ferro_draw_push_opacity(ctx, opacity)
            }
        }
        FERRO_RING_OP_DRAW_PUSH_CLIP if rec.len() >= 48 => {
            let ctx = read_i64(rec, 8);
            let x = read_f64(rec, 16);
            let y = read_f64(rec, 24);
            let w = read_f64(rec, 32);
            let h = read_f64(rec, 40);
            if ctx < 0 {
                crate::custom_draw::ferro_avalonia_ctx_push_clip(ctx, x, y, w, h)
            } else {
                ferro_draw_push_clip(ctx, x, y, w, h)
            }
        }
        FERRO_RING_OP_DRAW_PUSH_TRANSFORM if rec.len() >= 64 => {
            let ctx = read_i64(rec, 8);
            let m11 = read_f64(rec, 16);
            let m12 = read_f64(rec, 24);
            let m21 = read_f64(rec, 32);
            let m22 = read_f64(rec, 40);
            let dx = read_f64(rec, 48);
            let dy = read_f64(rec, 56);
            if ctx < 0 {
                crate::custom_draw::ferro_avalonia_ctx_push_transform(ctx, m11, m12, m21, m22, dx, dy)
            } else {
                ferro_draw_push_transform(ctx, m11, m12, m21, m22, dx, dy)
            }
        }
        FERRO_RING_OP_DRAW_POP if rec.len() >= 24 => {
            let ctx = read_i64(rec, 8);
            let count = read_i32(rec, 16);
            if count <= 0 {
                return FERRO_OK;
            }
            for _ in 0..count {
                let st = if ctx < 0 {
                    crate::custom_draw::ferro_avalonia_ctx_pop(ctx)
                } else {
                    ferro_draw_pop(ctx)
                };
                if st != FERRO_OK {
                    return st;
                }
            }
            FERRO_OK
        }
        FERRO_RING_OP_INVALIDATE_VISUAL if rec.len() >= 16 => {
            ferro_avalonia_invalidate(read_u64(rec, 8), 0)
        }
        FERRO_RING_OP_INVALIDATE_MEASURE if rec.len() >= 16 => {
            ferro_avalonia_invalidate(read_u64(rec, 8), 1)
        }
        FERRO_RING_OP_INVALIDATE_ARRANGE if rec.len() >= 16 => {
            ferro_avalonia_invalidate(read_u64(rec, 8), 2)
        }
        FERRO_RING_OP_SET_THICKNESS if rec.len() >= 48 => {
            let handle: FerroHandle = read_u64(rec, 8);
            let l = read_f64(rec, 16);
            let t = read_f64(rec, 24);
            let r = read_f64(rec, 32);
            let b = read_f64(rec, 40);
            ferro_avalonia_set_thickness(handle, i32::from(flags), l, t, r, b)
        }
        FERRO_RING_OP_SET_CORNER_RADIUS if rec.len() >= 48 => {
            let handle: FerroHandle = read_u64(rec, 8);
            let tl = read_f64(rec, 16);
            let tr = read_f64(rec, 24);
            let br = read_f64(rec, 32);
            let bl = read_f64(rec, 40);
            ferro_avalonia_set_corner_radius(handle, tl, tr, br, bl)
        }
        _ => FERRO_INVALID_ARGUMENT,
    }
}
