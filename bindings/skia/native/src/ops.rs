//! Direct zero-lock C ABI operations for FerroUI's Skia build (`skia-safe 0.153.3`).
//!
//! Every native object is exposed as a direct `Box::into_raw` typed opaque pointer
//! (`*mut c_void`) — zero mutex locks, zero hash-table indirection, safe from any
//! thread. Surface canvases and borrowed FerroUI `ISkiaApiLease` canvases share the
//! exact same `*mut sk::Canvas` representation.

use crate::types::*;
use skia_safe::{self as sk, QuickReject};
use std::ffi::{c_char, c_void};

thread_local! {
    static FONT_MGR: sk::FontMgr = sk::FontMgr::new();
}

#[inline]
pub(crate) fn with_font_mgr<R>(f: impl FnOnce(&sk::FontMgr) -> R) -> R {
    FONT_MGR.with(f)
}

#[inline]
pub(crate) fn box_ptr<T>(val: T) -> *mut c_void {
    Box::into_raw(Box::new(val)).cast::<c_void>()
}

#[inline]
pub(crate) unsafe fn drop_ptr<T>(ptr: *mut c_void) {
    if !ptr.is_null() {
        drop(Box::from_raw(ptr.cast::<T>()));
    }
}

#[inline]
pub(crate) fn checked_pixel_bytes(info: &sk::ImageInfo, row_bytes: usize) -> Option<usize> {
    if info.width() <= 0 || info.height() <= 0 {
        return None;
    }
    let min_rb = info.min_row_bytes();
    if min_rb == 0 || row_bytes < min_rb {
        return None;
    }
    let total = info.compute_byte_size(row_bytes);
    if total == 0 || total == usize::MAX || total > isize::MAX as usize {
        return None;
    }
    Some(total)
}

#[inline]
pub(crate) unsafe fn utf8_slice<'a>(ptr: *const c_char, len: i32) -> &'a str {
    if ptr.is_null() || len == 0 {
        return "";
    }
    let bytes = if len < 0 {
        std::ffi::CStr::from_ptr(ptr).to_bytes()
    } else {
        std::slice::from_raw_parts(ptr.cast::<u8>(), len as usize)
    };
    std::str::from_utf8(bytes).unwrap_or("")
}

#[inline]
pub(crate) unsafe fn write_utf8_out(s: &str, out_buf: *mut u8, cap: i32) -> i32 {
    let bytes = s.as_bytes();
    if !out_buf.is_null() && cap > 0 {
        let n = bytes.len().min(cap as usize);
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), out_buf, n);
    }
    bytes.len() as i32
}

// ================================================================================================
// Surface
// ================================================================================================

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_surface_new_raster(
    info: *const FerroSkiaImageInfo,
    row_bytes: usize,
) -> *mut c_void {
    if info.is_null() {
        return std::ptr::null_mut();
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let sk_info = image_info_from_c(&*info);
        let rb = if row_bytes == 0 { None } else { Some(row_bytes) };
        match sk::surfaces::raster(&sk_info, rb, None) {
            Some(s) => box_ptr(s),
            None => std::ptr::null_mut(),
        }
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_surface_new_raster_direct(
    info: *const FerroSkiaImageInfo,
    pixels: *mut u8,
    row_bytes: usize,
) -> *mut c_void {
    if info.is_null() || pixels.is_null() || row_bytes == 0 {
        return std::ptr::null_mut();
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let sk_info = image_info_from_c(&*info);
        let Some(total) = checked_pixel_bytes(&sk_info, row_bytes) else {
            return std::ptr::null_mut();
        };
        let slice = std::slice::from_raw_parts_mut(pixels, total);
        match sk::surfaces::wrap_pixels(&sk_info, slice, Some(row_bytes), None) {
            // Release Borrows<'_, sk::Surface> into owned sk::Surface so drop_ptr::<sk::Surface> matches exact type.
            Some(s) => box_ptr(s.release()),
            None => std::ptr::null_mut(),
        }
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_surface_new_null(width: i32, height: i32) -> *mut c_void {
    if width <= 0 || height <= 0 {
        return std::ptr::null_mut();
    }
    match sk::surfaces::null((width, height)) {
        Some(s) => box_ptr(s),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_surface_destroy(surface: *mut c_void) {
    drop_ptr::<sk::Surface>(surface);
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_surface_canvas(surface: *mut c_void) -> *mut c_void {
    if surface.is_null() {
        return std::ptr::null_mut();
    }
    let s = &mut *(surface as *mut sk::Surface);
    s.canvas() as *const sk::Canvas as *mut c_void
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_surface_snapshot(surface: *mut c_void) -> *mut c_void {
    if surface.is_null() {
        return std::ptr::null_mut();
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let s = &mut *(surface as *mut sk::Surface);
        let bounds = sk::IRect::from_wh(s.width(), s.height());
        match s.image_snapshot_with_bounds(bounds) {
            Some(i) => box_ptr(i),
            None => std::ptr::null_mut(),
        }
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_surface_snapshot_bounds(
    surface: *mut c_void,
    bounds: *const FerroSkiaIRect,
) -> *mut c_void {
    if surface.is_null() {
        return std::ptr::null_mut();
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let s = &mut *(surface as *mut sk::Surface);
        let rect = if bounds.is_null() {
            sk::IRect::from_wh(s.width(), s.height())
        } else {
            sk::IRect::from(*bounds)
        };
        match s.image_snapshot_with_bounds(rect) {
            Some(i) => box_ptr(i),
            None => std::ptr::null_mut(),
        }
    }))
    .unwrap_or(std::ptr::null_mut())
}

/// Zero-copy direct pixel access into a raster `SKSurface`.
#[no_mangle]
pub unsafe extern "C" fn ferro_skia_surface_peek_pixels(
    surface: *mut c_void,
    out_pixels: *mut *mut u8,
    out_row_bytes: *mut usize,
    out_info: *mut FerroSkiaImageInfo,
) -> bool {
    if surface.is_null() {
        return false;
    }
    let s = &mut *(surface as *mut sk::Surface);
    let Some(pm) = s.peek_pixels() else {
        return false;
    };
    let info = pm.info();
    if !out_info.is_null() {
        *out_info = FerroSkiaImageInfo {
            width: info.width(),
            height: info.height(),
            color_type: color_type_to_i32(info.color_type()),
            alpha_type: alpha_type_to_i32(info.alpha_type()),
            color_space: std::ptr::null_mut(),
        };
    }
    if !out_row_bytes.is_null() {
        *out_row_bytes = pm.row_bytes();
    }
    if !out_pixels.is_null() {
        *out_pixels = pm.writable_addr().cast::<u8>();
    }
    true
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_surface_read_pixels(
    surface: *mut c_void,
    dst_info: *const FerroSkiaImageInfo,
    dst_pixels: *mut u8,
    dst_row_bytes: usize,
    src_x: i32,
    src_y: i32,
) -> bool {
    if surface.is_null() || dst_info.is_null() || dst_pixels.is_null() || dst_row_bytes == 0 {
        return false;
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let s = &mut *(surface as *mut sk::Surface);
        let info = image_info_from_c(&*dst_info);
        let Some(len) = checked_pixel_bytes(&info, dst_row_bytes) else {
            return false;
        };
        let dst = std::slice::from_raw_parts_mut(dst_pixels, len);
        s.read_pixels(&info, dst, dst_row_bytes, (src_x, src_y))
    }))
    .unwrap_or(false)
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_surface_flush(surface: *mut c_void) {
    if !surface.is_null() {
        let s = &mut *(surface as *mut sk::Surface);
        let _ = s.image_info();
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_surface_get_info(
    surface: *mut c_void,
    out_info: *mut FerroSkiaImageInfo,
) -> bool {
    if surface.is_null() || out_info.is_null() {
        return false;
    }
    let s = &mut *(surface as *mut sk::Surface);
    let info = s.image_info();
    *out_info = FerroSkiaImageInfo {
        width: info.width(),
        height: info.height(),
        color_type: color_type_to_i32(info.color_type()),
        alpha_type: alpha_type_to_i32(info.alpha_type()),
        color_space: std::ptr::null_mut(),
    };
    true
}

// ================================================================================================
// Canvas Immediate Queries & Direct Fallbacks
// ================================================================================================

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_canvas_save_count(canvas: *mut c_void) -> i32 {
    if canvas.is_null() {
        return 0;
    }
    (*(canvas as *const sk::Canvas)).save_count() as i32
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_canvas_get_total_matrix(canvas: *mut c_void, out_m9: *mut f32) -> bool {
    if canvas.is_null() || out_m9.is_null() {
        return false;
    }
    let c = &*(canvas as *const sk::Canvas);
    let m33 = c.local_to_device_as_3x3();
    let arr = matrix_to_f32_9(&m33);
    std::ptr::copy_nonoverlapping(arr.as_ptr(), out_m9, 9);
    true
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_canvas_get_device_clip_bounds(
    canvas: *mut c_void,
    out_rect: *mut FerroSkiaIRect,
) -> bool {
    if canvas.is_null() || out_rect.is_null() {
        return false;
    }
    let c = &*(canvas as *const sk::Canvas);
    match c.device_clip_bounds() {
        Some(r) => {
            *out_rect = FerroSkiaIRect::from(r);
            true
        }
        None => {
            *out_rect = FerroSkiaIRect::default();
            false
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_canvas_get_local_clip_bounds(
    canvas: *mut c_void,
    out_rect: *mut FerroSkiaRect,
) -> bool {
    if canvas.is_null() || out_rect.is_null() {
        return false;
    }
    let c = &*(canvas as *const sk::Canvas);
    match c.local_clip_bounds() {
        Some(r) => {
            *out_rect = FerroSkiaRect::from(r);
            true
        }
        None => {
            *out_rect = FerroSkiaRect::default();
            false
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_canvas_quick_reject_rect(
    canvas: *mut c_void,
    rect: *const FerroSkiaRect,
) -> bool {
    if canvas.is_null() || rect.is_null() {
        return true;
    }
    (*(canvas as *const sk::Canvas)).quick_reject(&sk::Rect::from(*rect))
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_canvas_quick_reject_path(canvas: *mut c_void, path: *mut c_void) -> bool {
    if canvas.is_null() || path.is_null() {
        return true;
    }
    (*(canvas as *const sk::Canvas)).quick_reject(&*(path as *const sk::Path))
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_canvas_discard(canvas: *mut c_void) {
    if !canvas.is_null() {
        (*(canvas as *const sk::Canvas)).discard();
    }
}

/// Immediate direct draw_rect (used for non-ring microbenchmarking and immediate-mode callers).
#[no_mangle]
pub unsafe extern "C" fn ferro_skia_canvas_draw_rect_direct(
    canvas: *mut c_void,
    l: f32,
    t: f32,
    r: f32,
    b: f32,
    paint: *mut c_void,
) {
    if canvas.is_null() || paint.is_null() {
        return;
    }
    (*(canvas as *const sk::Canvas)).draw_rect(sk::Rect::new(l, t, r, b), &*(paint as *const sk::Paint));
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_canvas_draw_circle_direct(
    canvas: *mut c_void,
    cx: f32,
    cy: f32,
    radius: f32,
    paint: *mut c_void,
) {
    if canvas.is_null() || paint.is_null() {
        return;
    }
    (*(canvas as *const sk::Canvas)).draw_circle((cx, cy), radius, &*(paint as *const sk::Paint));
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_canvas_draw_round_rect_difference(
    canvas: *mut c_void,
    outer_rect: *const FerroSkiaRect,
    outer_radii_xy8: *const f32,
    inner_rect: *const FerroSkiaRect,
    inner_radii_xy8: *const f32,
    paint: *mut c_void,
) {
    if canvas.is_null() || outer_rect.is_null() || inner_rect.is_null() || paint.is_null() {
        return;
    }
    let outer = rrect_from_c(&*outer_rect, outer_radii_xy8);
    let inner = rrect_from_c(&*inner_rect, inner_radii_xy8);
    (*(canvas as *const sk::Canvas)).draw_drrect(outer, inner, &*(paint as *const sk::Paint));
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_canvas_clip_region(
    canvas: *mut c_void,
    region: *mut c_void,
    clip_op: i32,
) {
    if canvas.is_null() || region.is_null() {
        return;
    }
    (*(canvas as *const sk::Canvas)).clip_region(
        &*(region as *const sk::Region),
        clip_op_from_u8(clip_op as u8),
    );
}

#[inline]
pub(crate) unsafe fn rrect_from_c(rect: &FerroSkiaRect, radii_xy8: *const f32) -> sk::RRect {
    if radii_xy8.is_null() {
        sk::RRect::new_rect(sk::Rect::from(*rect))
    } else {
        let r = std::slice::from_raw_parts(radii_xy8, 8);
        let radii = [
            sk::Vector::new(r[0], r[1]),
            sk::Vector::new(r[2], r[3]),
            sk::Vector::new(r[4], r[5]),
            sk::Vector::new(r[6], r[7]),
        ];
        sk::RRect::new_rect_radii(sk::Rect::from(*rect), &radii)
    }
}

// ================================================================================================
// Paint
// ================================================================================================

#[no_mangle]
pub extern "C" fn ferro_skia_paint_new() -> *mut c_void {
    box_ptr(sk::Paint::default())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_paint_clone(paint: *mut c_void) -> *mut c_void {
    if paint.is_null() {
        return box_ptr(sk::Paint::default());
    }
    box_ptr((*(paint as *const sk::Paint)).clone())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_paint_destroy(paint: *mut c_void) {
    drop_ptr::<sk::Paint>(paint);
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_paint_reset(paint: *mut c_void) {
    if !paint.is_null() {
        (*(paint as *mut sk::Paint)).reset();
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_paint_sync_pod(paint: *mut c_void, pod: *const FerroSkiaInlinePaint) {
    if !paint.is_null() && !pod.is_null() {
        (*pod).apply_to(&mut *(paint as *mut sk::Paint));
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_paint_set_shader(paint: *mut c_void, shader: *mut c_void) {
    if paint.is_null() {
        return;
    }
    let p = &mut *(paint as *mut sk::Paint);
    if shader.is_null() {
        p.set_shader(None);
    } else {
        p.set_shader((*(shader as *const sk::Shader)).clone());
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_paint_set_color_filter(paint: *mut c_void, cf: *mut c_void) {
    if paint.is_null() {
        return;
    }
    let p = &mut *(paint as *mut sk::Paint);
    if cf.is_null() {
        p.set_color_filter(None);
    } else {
        p.set_color_filter((*(cf as *const sk::ColorFilter)).clone());
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_paint_set_image_filter(paint: *mut c_void, imgf: *mut c_void) {
    if paint.is_null() {
        return;
    }
    let p = &mut *(paint as *mut sk::Paint);
    if imgf.is_null() {
        p.set_image_filter(None);
    } else {
        p.set_image_filter((*(imgf as *const sk::ImageFilter)).clone());
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_paint_set_mask_filter(paint: *mut c_void, mf: *mut c_void) {
    if paint.is_null() {
        return;
    }
    let p = &mut *(paint as *mut sk::Paint);
    if mf.is_null() {
        p.set_mask_filter(None);
    } else {
        p.set_mask_filter((*(mf as *const sk::MaskFilter)).clone());
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_paint_set_path_effect(paint: *mut c_void, pe: *mut c_void) {
    if paint.is_null() {
        return;
    }
    let p = &mut *(paint as *mut sk::Paint);
    if pe.is_null() {
        p.set_path_effect(None);
    } else {
        p.set_path_effect((*(pe as *const sk::PathEffect)).clone());
    }
}

// ================================================================================================
// Path (including bulk verb/point upload for zero-chatter path building!)
// ================================================================================================

#[no_mangle]
pub extern "C" fn ferro_skia_path_new() -> *mut c_void {
    box_ptr(sk::Path::new())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_clone(path: *mut c_void) -> *mut c_void {
    if path.is_null() {
        return box_ptr(sk::Path::new());
    }
    box_ptr((*(path as *const sk::Path)).clone())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_destroy(path: *mut c_void) {
    drop_ptr::<sk::Path>(path);
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_reset(path: *mut c_void) {
    if !path.is_null() {
        *(path as *mut sk::Path) = sk::Path::new();
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_rewind(path: *mut c_void) {
    if !path.is_null() {
        let p = &mut *(path as *mut sk::Path);
        let ft = p.fill_type();
        *p = sk::Path::new().with_fill_type(ft);
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_set_fill_type(path: *mut c_void, fill_type: i32) {
    if !path.is_null() {
        let p = &mut *(path as *mut sk::Path);
        *p = p.with_fill_type(fill_type_from_i32(fill_type));
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_get_fill_type(path: *mut c_void) -> i32 {
    if path.is_null() {
        return 0;
    }
    fill_type_to_i32((*(path as *const sk::Path)).fill_type())
}

/// Bulk path construction in a single C ABI call from managed verb/point/weight buffers.
/// Verbs: 0=Move, 1=Line, 2=Quad, 3=Conic, 4=Cubic, 5=Close.
#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_set_verbs_points(
    path: *mut c_void,
    fill_type: i32,
    verbs: *const u8,
    verb_count: i32,
    points: *const f32,
    point_count: i32,
    conic_weights: *const f32,
    conic_count: i32,
) {
    if path.is_null() {
        return;
    }
    let ft = fill_type_from_i32(fill_type);
    if verbs.is_null() || verb_count <= 0 {
        *(path as *mut sk::Path) = sk::Path::new().with_fill_type(ft);
        return;
    }
    let vc = verb_count as usize;
    if vc > (isize::MAX as usize) {
        return;
    }
    let vs = std::slice::from_raw_parts(verbs, vc);
    let pts = if points.is_null() || point_count <= 0 {
        &[]
    } else {
        let pc = point_count as usize;
        if pc > (isize::MAX as usize) / std::mem::size_of::<sk::Point>() {
            return;
        }
        std::slice::from_raw_parts(points.cast::<sk::Point>(), pc)
    };
    let ws = if conic_weights.is_null() || conic_count <= 0 {
        &[]
    } else {
        let wc = conic_count as usize;
        if wc > (isize::MAX as usize) / std::mem::size_of::<f32>() {
            return;
        }
        std::slice::from_raw_parts(conic_weights, wc)
    };

    // Fast path: verify exact verb/point/conic correspondence and call single-shot `sk::Path::raw`!
    let mut expected_pts = 0usize;
    let mut expected_conics = 0usize;
    let mut all_valid = true;
    let mut has_move = false;
    for &v in vs {
        match v {
            0 => {
                expected_pts += 1;
                has_move = true;
            }
            1 => {
                if !has_move {
                    all_valid = false;
                    break;
                }
                expected_pts += 1;
            }
            2 => {
                if !has_move {
                    all_valid = false;
                    break;
                }
                expected_pts += 2;
            }
            3 => {
                if !has_move {
                    all_valid = false;
                    break;
                }
                expected_pts += 2;
                expected_conics += 1;
            }
            4 => {
                if !has_move {
                    all_valid = false;
                    break;
                }
                expected_pts += 3;
            }
            5 => {}
            _ => {
                all_valid = false;
                break;
            }
        }
    }
    if all_valid && expected_pts == pts.len() && expected_conics == ws.len() {
        let mut pverbs = Vec::with_capacity(vc);
        for &v in vs {
            pverbs.push(match v {
                0 => sk::PathVerb::Move,
                1 => sk::PathVerb::Line,
                2 => sk::PathVerb::Quad,
                3 => sk::PathVerb::Conic,
                4 => sk::PathVerb::Cubic,
                _ => sk::PathVerb::Close,
            });
        }
        *(path as *mut sk::Path) = sk::Path::raw(pts, &pverbs, ws, ft, false);
        return;
    }

    let mut pb = sk::PathBuilder::new_with_fill_type(ft);
    let mut pi = 0usize;
    let mut wi = 0usize;
    for &v in vs {
        match v {
            0 if pi < pts.len() => {
                pb.move_to(pts[pi]);
                pi += 1;
            }
            1 if pi < pts.len() => {
                pb.line_to(pts[pi]);
                pi += 1;
            }
            2 if pi + 1 < pts.len() => {
                pb.quad_to(pts[pi], pts[pi + 1]);
                pi += 2;
            }
            3 if pi + 1 < pts.len() => {
                let w = ws.get(wi).copied().unwrap_or(std::f32::consts::FRAC_1_SQRT_2);
                pb.conic_to(pts[pi], pts[pi + 1], w);
                pi += 2;
                wi += 1;
            }
            4 if pi + 2 < pts.len() => {
                pb.cubic_to(pts[pi], pts[pi + 1], pts[pi + 2]);
                pi += 3;
            }
            5 => {
                pb.close();
            }
            _ => {}
        }
    }
    *(path as *mut sk::Path) = pb.detach();
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_add_rect(
    path: *mut c_void,
    rect: *const FerroSkiaRect,
    dir: i32,
) {
    if path.is_null() || rect.is_null() {
        return;
    }
    let p = &mut *(path as *mut sk::Path);
    let mut pb = sk::PathBuilder::new_path(p);
    let d = if dir == 1 { sk::PathDirection::CCW } else { sk::PathDirection::CW };
    pb.add_rect(sk::Rect::from(*rect), d, 0);
    *p = pb.detach();
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_add_round_rect(
    path: *mut c_void,
    rect: *const FerroSkiaRect,
    rx: f32,
    ry: f32,
    dir: i32,
) {
    if path.is_null() || rect.is_null() {
        return;
    }
    let p = &mut *(path as *mut sk::Path);
    let mut pb = sk::PathBuilder::new_path(p);
    let d = if dir == 1 { sk::PathDirection::CCW } else { sk::PathDirection::CW };
    let rrect = sk::RRect::new_rect_xy(sk::Rect::from(*rect), rx, ry);
    pb.add_rrect(rrect, d, None);
    *p = pb.detach();
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_add_rrect_radii(
    path: *mut c_void,
    rect: *const FerroSkiaRect,
    radii_xy8: *const f32,
    dir: i32,
) {
    if path.is_null() || rect.is_null() {
        return;
    }
    let p = &mut *(path as *mut sk::Path);
    let mut pb = sk::PathBuilder::new_path(p);
    let d = if dir == 1 { sk::PathDirection::CCW } else { sk::PathDirection::CW };
    let rrect = rrect_from_c(&*rect, radii_xy8);
    pb.add_rrect(rrect, d, None);
    *p = pb.detach();
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_add_oval(
    path: *mut c_void,
    rect: *const FerroSkiaRect,
    dir: i32,
) {
    if path.is_null() || rect.is_null() {
        return;
    }
    let p = &mut *(path as *mut sk::Path);
    let mut pb = sk::PathBuilder::new_path(p);
    let d = if dir == 1 { sk::PathDirection::CCW } else { sk::PathDirection::CW };
    pb.add_oval(sk::Rect::from(*rect), d, None);
    *p = pb.detach();
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_add_circle(
    path: *mut c_void,
    cx: f32,
    cy: f32,
    radius: f32,
    dir: i32,
) {
    if path.is_null() {
        return;
    }
    let p = &mut *(path as *mut sk::Path);
    let mut pb = sk::PathBuilder::new_path(p);
    let d = if dir == 1 { sk::PathDirection::CCW } else { sk::PathDirection::CW };
    pb.add_circle((cx, cy), radius, d);
    *p = pb.detach();
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_add_arc(
    path: *mut c_void,
    oval: *const FerroSkiaRect,
    start_angle: f32,
    sweep_angle: f32,
) {
    if path.is_null() || oval.is_null() {
        return;
    }
    let p = &mut *(path as *mut sk::Path);
    let mut pb = sk::PathBuilder::new_path(p);
    pb.add_arc(sk::Rect::from(*oval), start_angle, sweep_angle);
    *p = pb.detach();
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_arc_to(
    path: *mut c_void,
    oval: *const FerroSkiaRect,
    start_angle: f32,
    sweep_angle: f32,
    force_move_to: bool,
) {
    if path.is_null() || oval.is_null() {
        return;
    }
    let p = &mut *(path as *mut sk::Path);
    let mut pb = sk::PathBuilder::new_path(p);
    pb.arc_to(sk::Rect::from(*oval), start_angle, sweep_angle, force_move_to);
    *p = pb.detach();
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_add_path(
    dst: *mut c_void,
    src: *mut c_void,
    dx: f32,
    dy: f32,
    mode: i32,
) {
    if dst.is_null() || src.is_null() {
        return;
    }
    let add_mode = if mode == 1 { sk::path::AddPathMode::Extend } else { sk::path::AddPathMode::Append };
    if dst == src {
        let cloned = (*(src as *const sk::Path)).clone();
        let p = &mut *(dst as *mut sk::Path);
        let mut pb = sk::PathBuilder::new_path(p);
        pb.add_path_with_offset(&cloned, (dx, dy), add_mode);
        *p = pb.detach();
    } else {
        let p = &mut *(dst as *mut sk::Path);
        let s = &*(src as *const sk::Path);
        let mut pb = sk::PathBuilder::new_path(p);
        pb.add_path_with_offset(s, (dx, dy), add_mode);
        *p = pb.detach();
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_transform(path: *mut c_void, m9: *const f32) {
    if path.is_null() || m9.is_null() {
        return;
    }
    let mut arr = [0.0f32; 9];
    std::ptr::copy_nonoverlapping(m9, arr.as_mut_ptr(), 9);
    let p = &mut *(path as *mut sk::Path);
    *p = p.make_transform(&matrix_from_f32_9(&arr));
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_offset(path: *mut c_void, dx: f32, dy: f32) {
    if path.is_null() {
        return;
    }
    let p = &mut *(path as *mut sk::Path);
    *p = p.with_offset((dx, dy));
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_contains(path: *mut c_void, x: f32, y: f32) -> bool {
    if path.is_null() {
        return false;
    }
    (*(path as *const sk::Path)).contains((x, y))
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_get_bounds(path: *mut c_void, out_rect: *mut FerroSkiaRect) {
    if path.is_null() || out_rect.is_null() {
        return;
    }
    *out_rect = FerroSkiaRect::from(*(*(path as *const sk::Path)).bounds());
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_compute_tight_bounds(path: *mut c_void, out_rect: *mut FerroSkiaRect) {
    if path.is_null() || out_rect.is_null() {
        return;
    }
    *out_rect = FerroSkiaRect::from((*(path as *const sk::Path)).compute_tight_bounds());
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_point_count(path: *mut c_void) -> i32 {
    if path.is_null() {
        return 0;
    }
    (*(path as *const sk::Path)).count_points() as i32
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_get_points(
    path: *mut c_void,
    out_xy: *mut f32,
    max_points: i32,
) -> i32 {
    if path.is_null() {
        return 0;
    }
    let p = &*(path as *const sk::Path);
    let pts = p.points();
    if out_xy.is_null() || max_points <= 0 {
        return pts.len() as i32;
    }
    let max_elems = (isize::MAX as usize) / std::mem::size_of::<sk::Point>();
    let cap = (max_points as usize).min(pts.len()).min(max_elems);
    let dst = std::slice::from_raw_parts_mut(out_xy.cast::<sk::Point>(), cap);
    dst.copy_from_slice(&pts[..cap]);
    cap as i32
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_verb_count(path: *mut c_void) -> i32 {
    if path.is_null() {
        return 0;
    }
    (*(path as *const sk::Path)).count_verbs() as i32
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_to_svg(path: *mut c_void, out_buf: *mut u8, cap: i32) -> i32 {
    if path.is_null() {
        return 0;
    }
    let svg = (*(path as *const sk::Path)).to_svg();
    write_utf8_out(&svg, out_buf, cap)
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_from_svg(svg: *const c_char, len: i32) -> *mut c_void {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let s = utf8_slice(svg, len);
        if s.as_bytes().contains(&0) {
            return std::ptr::null_mut();
        }
        match sk::Path::from_svg(s) {
            Some(p) => box_ptr(p),
            None => std::ptr::null_mut(),
        }
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_op(
    path_a: *mut c_void,
    path_b: *mut c_void,
    op: i32,
    out_path: *mut c_void,
) -> bool {
    if path_a.is_null() || path_b.is_null() || out_path.is_null() {
        return false;
    }
    let res = {
        let a = &*(path_a as *const sk::Path);
        let b = &*(path_b as *const sk::Path);
        a.op(b, path_op_from_i32(op))
    };
    match res {
        Some(r) => {
            *(out_path as *mut sk::Path) = r;
            true
        }
        None => false,
    }
}

// ================================================================================================
// Data (zero-copy raw pointer access)
// ================================================================================================

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_data_new_copy(bytes: *const u8, len: usize) -> *mut c_void {
    if bytes.is_null() || len == 0 || len > isize::MAX as usize {
        return box_ptr(sk::Data::new_empty());
    }
    let slice = std::slice::from_raw_parts(bytes, len);
    box_ptr(sk::Data::new_copy(slice))
}

#[no_mangle]
pub extern "C" fn ferro_skia_data_new_empty() -> *mut c_void {
    box_ptr(sk::Data::new_empty())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_data_destroy(data: *mut c_void) {
    drop_ptr::<sk::Data>(data);
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_data_get_ptr(data: *mut c_void) -> *const u8 {
    if data.is_null() {
        return std::ptr::null();
    }
    let d = &*(data as *const sk::Data);
    if d.is_empty() {
        return std::ptr::null();
    }
    d.as_bytes().as_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_data_get_size(data: *mut c_void) -> usize {
    if data.is_null() {
        return 0;
    }
    (&*(data as *const sk::Data)).len()
}

// ================================================================================================
// Image & Encoding (PNG / JPEG / WEBP via FerroUI's built-in Skia encoders)
// ================================================================================================

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_image_from_raster_copy(
    info: *const FerroSkiaImageInfo,
    pixels: *const u8,
    row_bytes: usize,
) -> *mut c_void {
    if info.is_null() || pixels.is_null() || row_bytes == 0 {
        return std::ptr::null_mut();
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let sk_info = image_info_from_c(&*info);
        let Some(len) = checked_pixel_bytes(&sk_info, row_bytes) else {
            return std::ptr::null_mut();
        };
        let data = sk::Data::new_copy(std::slice::from_raw_parts(pixels, len));
        match sk::images::raster_from_data(&sk_info, data, row_bytes) {
            Some(img) => box_ptr(img),
            None => std::ptr::null_mut(),
        }
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_image_from_encoded(bytes: *const u8, len: usize) -> *mut c_void {
    if bytes.is_null() || len == 0 || len > isize::MAX as usize {
        return std::ptr::null_mut();
    }
    let data = sk::Data::new_copy(std::slice::from_raw_parts(bytes, len));
    match sk::images::deferred_from_encoded_data(data, None) {
        Some(img) => box_ptr(img),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_image_destroy(img: *mut c_void) {
    drop_ptr::<sk::Image>(img);
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_image_get_info(
    img: *mut c_void,
    out_info: *mut FerroSkiaImageInfo,
) -> bool {
    if img.is_null() || out_info.is_null() {
        return false;
    }
    let info = (*(img as *const sk::Image)).image_info();
    *out_info = FerroSkiaImageInfo {
        width: info.width(),
        height: info.height(),
        color_type: color_type_to_i32(info.color_type()),
        alpha_type: alpha_type_to_i32(info.alpha_type()),
        color_space: std::ptr::null_mut(),
    };
    true
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_image_peek_pixels(
    img: *mut c_void,
    out_pixels: *mut *const u8,
    out_row_bytes: *mut usize,
    out_info: *mut FerroSkiaImageInfo,
) -> bool {
    if img.is_null() {
        return false;
    }
    let image = &*(img as *const sk::Image);
    let Some(pm) = image.peek_pixels() else {
        return false;
    };
    let info = pm.info();
    if !out_info.is_null() {
        *out_info = FerroSkiaImageInfo {
            width: info.width(),
            height: info.height(),
            color_type: color_type_to_i32(info.color_type()),
            alpha_type: alpha_type_to_i32(info.alpha_type()),
            color_space: std::ptr::null_mut(),
        };
    }
    if !out_row_bytes.is_null() {
        *out_row_bytes = pm.row_bytes();
    }
    if !out_pixels.is_null() {
        *out_pixels = pm.bytes().map(|b| b.as_ptr()).unwrap_or(std::ptr::null());
    }
    true
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_image_read_pixels(
    img: *mut c_void,
    dst_info: *const FerroSkiaImageInfo,
    dst_pixels: *mut u8,
    dst_row_bytes: usize,
    src_x: i32,
    src_y: i32,
) -> bool {
    if img.is_null() || dst_info.is_null() || dst_pixels.is_null() || dst_row_bytes == 0 {
        return false;
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let image = &*(img as *const sk::Image);
        let info = image_info_from_c(&*dst_info);
        let Some(len) = checked_pixel_bytes(&info, dst_row_bytes) else {
            return false;
        };
        let dst = std::slice::from_raw_parts_mut(dst_pixels, len);
        image.read_pixels(&info, dst, dst_row_bytes, (src_x, src_y), sk::image::CachingHint::Allow)
    }))
    .unwrap_or(false)
}

/// Encodes an `SKImage` to JPEG (format=3), PNG (format=4), or WEBP (format=6 when compiled with webp-encode)
/// matching `SKEncodedImageFormat` values, returning an owned `*mut sk::Data` directly
/// with zero intermediate buffer copy (or null for unsupported formats).
#[no_mangle]
pub unsafe extern "C" fn ferro_skia_image_encode(img: *mut c_void, format: i32, quality: i32) -> *mut c_void {
    if img.is_null() {
        return std::ptr::null_mut();
    }
    let fmt = match format {
        3 => sk::EncodedImageFormat::JPEG,
        4 => sk::EncodedImageFormat::PNG,
        6 => sk::EncodedImageFormat::WEBP,
        _ => return std::ptr::null_mut(),
    };
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let image = &*(img as *const sk::Image);
        let Some(raster) = image.make_raster_image(None, sk::image::CachingHint::Allow) else {
            return std::ptr::null_mut();
        };
        let q = quality.clamp(0, 100) as u32;
        if let Some(d) = sk::encode::image(None, &raster, fmt, q) {
            if !d.is_empty() {
                return box_ptr::<sk::Data>(d);
            }
        }
        if format == 6 {
            if let Some(pm) = raster.peek_pixels() {
                if let Some(d) = crate::effects_v4::encode_pixmap_to_data(&pm, format, quality) {
                    return box_ptr::<sk::Data>(d);
                }
            }
        }
        std::ptr::null_mut()
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_image_subset(
    img: *mut c_void,
    subset: *const FerroSkiaIRect,
) -> *mut c_void {
    if img.is_null() || subset.is_null() {
        return std::ptr::null_mut();
    }
    let image = &*(img as *const sk::Image);
    match image.make_subset(None, sk::IRect::from(*subset), sk::image::RequiredProperties::default()) {
        Some(sub) => box_ptr(sub),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_image_to_shader(
    img: *mut c_void,
    tmx: i32,
    tmy: i32,
    sampling: *const FerroSkiaSampling,
    local_matrix_m9: *const f32,
) -> *mut c_void {
    if img.is_null() {
        return std::ptr::null_mut();
    }
    let image = &*(img as *const sk::Image);
    let samp = if sampling.is_null() {
        sk::SamplingOptions::default()
    } else {
        (*sampling).to_sk()
    };
    let mat_val;
    let mat_ref = if local_matrix_m9.is_null() {
        None
    } else {
        let mut arr = [0.0f32; 9];
        std::ptr::copy_nonoverlapping(local_matrix_m9, arr.as_mut_ptr(), 9);
        mat_val = matrix_from_f32_9(&arr);
        Some(&mat_val)
    };
    match image.to_shader((tile_mode_from_i32(tmx), tile_mode_from_i32(tmy)), samp, mat_ref) {
        Some(s) => box_ptr(s),
        None => std::ptr::null_mut(),
    }
}

// ================================================================================================
// Bitmap (zero-copy backing buffer access)
// ================================================================================================

#[no_mangle]
pub extern "C" fn ferro_skia_bitmap_new() -> *mut c_void {
    box_ptr(sk::Bitmap::new())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_bitmap_alloc_pixels(
    bmp: *mut c_void,
    info: *const FerroSkiaImageInfo,
    row_bytes: usize,
) -> bool {
    if bmp.is_null() || info.is_null() {
        return false;
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let b = &mut *(bmp as *mut sk::Bitmap);
        let sk_info = image_info_from_c(&*info);
        let rb = if row_bytes == 0 { None } else { Some(row_bytes) };
        if !b.set_info(&sk_info, rb) {
            return false;
        }
        b.try_alloc_pixels()
    }))
    .unwrap_or(false)
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_bitmap_destroy(bmp: *mut c_void) {
    drop_ptr::<sk::Bitmap>(bmp);
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_bitmap_get_info(
    bmp: *mut c_void,
    out_info: *mut FerroSkiaImageInfo,
) -> bool {
    if bmp.is_null() || out_info.is_null() {
        return false;
    }
    let info = (*(bmp as *const sk::Bitmap)).info();
    *out_info = FerroSkiaImageInfo {
        width: info.width(),
        height: info.height(),
        color_type: color_type_to_i32(info.color_type()),
        alpha_type: alpha_type_to_i32(info.alpha_type()),
        color_space: std::ptr::null_mut(),
    };
    true
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_bitmap_get_pixels(bmp: *mut c_void) -> *mut u8 {
    if bmp.is_null() {
        return std::ptr::null_mut();
    }
    (*(bmp as *mut sk::Bitmap)).pixels().cast::<u8>()
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_bitmap_get_row_bytes(bmp: *mut c_void) -> usize {
    if bmp.is_null() {
        return 0;
    }
    (*(bmp as *const sk::Bitmap)).row_bytes()
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_bitmap_get_pixel(bmp: *mut c_void, x: i32, y: i32) -> u32 {
    if bmp.is_null() {
        return 0;
    }
    let b = &*(bmp as *const sk::Bitmap);
    if x < 0 || y < 0 || x >= b.width() || y >= b.height() || b.is_null() {
        return 0;
    }
    let c = b.get_color((x, y));
    ((c.a() as u32) << 24) | ((c.r() as u32) << 16) | ((c.g() as u32) << 8) | (c.b() as u32)
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_bitmap_erase(bmp: *mut c_void, color: u32) {
    if !bmp.is_null() {
        let b = &mut *(bmp as *mut sk::Bitmap);
        if !b.is_null() {
            b.erase_color(sk::Color::new(color));
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_bitmap_decode(bytes: *const u8, len: usize) -> *mut c_void {
    if bytes.is_null() || len == 0 || len > isize::MAX as usize {
        return std::ptr::null_mut();
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let data = sk::Data::new_copy(std::slice::from_raw_parts(bytes, len));
        let Some(img) = sk::images::deferred_from_encoded_data(data, None) else {
            return std::ptr::null_mut();
        };
        let info = sk::ImageInfo::new_n32_premul((img.width(), img.height()), None);
        let mut bmp = sk::Bitmap::new();
        if !bmp.set_info(&info, None) || !bmp.try_alloc_pixels() {
            return std::ptr::null_mut();
        }
        let rb = bmp.row_bytes();
        let Some(total) = checked_pixel_bytes(&info, rb) else {
            return std::ptr::null_mut();
        };
        let dst = std::slice::from_raw_parts_mut(bmp.pixels().cast::<u8>(), total);
        if !img.read_pixels(&info, dst, rb, (0, 0), sk::image::CachingHint::Allow) {
            return std::ptr::null_mut();
        }
        box_ptr(bmp)
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_bitmap_to_image(bmp: *mut c_void) -> *mut c_void {
    if bmp.is_null() {
        return std::ptr::null_mut();
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let b = &*(bmp as *const sk::Bitmap);
        if b.draws_nothing() {
            return std::ptr::null_mut();
        }
        box_ptr::<sk::Image>(b.as_image())
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_bitmap_to_shader(
    bmp: *mut c_void,
    tmx: i32,
    tmy: i32,
    sampling: *const FerroSkiaSampling,
    local_matrix_m9: *const f32,
) -> *mut c_void {
    if bmp.is_null() {
        return std::ptr::null_mut();
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let b = &*(bmp as *const sk::Bitmap);
        if b.draws_nothing() {
            return std::ptr::null_mut();
        }
        let img = b.as_image();
        let samp = if sampling.is_null() {
            sk::SamplingOptions::default()
        } else {
            (*sampling).to_sk()
        };
        let mat_val;
        let mat_ref = if local_matrix_m9.is_null() {
            None
        } else {
            let mut arr = [0.0f32; 9];
            std::ptr::copy_nonoverlapping(local_matrix_m9, arr.as_mut_ptr(), 9);
            mat_val = matrix_from_f32_9(&arr);
            Some(&mat_val)
        };
        match img.to_shader((tile_mode_from_i32(tmx), tile_mode_from_i32(tmy)), samp, mat_ref) {
            Some(s) => box_ptr::<sk::Shader>(s),
            None => std::ptr::null_mut(),
        }
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_bitmap_scale_pixels(
    src_bmp: *mut c_void,
    dst_bmp: *mut c_void,
    sampling: *const FerroSkiaSampling,
) -> bool {
    if src_bmp.is_null() || dst_bmp.is_null() || src_bmp == dst_bmp {
        return false;
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let src = &*(src_bmp as *const sk::Bitmap);
        let dst = &mut *(dst_bmp as *mut sk::Bitmap);
        let (Some(src_pm), Some(mut dst_pm)) = (src.peek_pixels(), dst.peek_pixels()) else {
            return false;
        };
        let samp = if sampling.is_null() {
            sk::SamplingOptions::default()
        } else {
            (*sampling).to_sk()
        };
        src_pm.scale_pixels(&mut dst_pm, samp)
    }))
    .unwrap_or(false)
}

// ================================================================================================
// Shaders
// ================================================================================================

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_shader_destroy(shader: *mut c_void) {
    drop_ptr::<sk::Shader>(shader);
}

#[no_mangle]
pub extern "C" fn ferro_skia_shader_new_color(color: u32) -> *mut c_void {
    box_ptr::<sk::Shader>(sk::shaders::color(sk::Color::new(color)))
}

unsafe fn with_gradient_shader<F>(
    colors: *const u32,
    positions: *const f32,
    count: i32,
    tile_mode: i32,
    local_matrix_m9: *const f32,
    build: F,
) -> *mut c_void
where
    F: FnOnce(&sk::gradient::Gradient<'_>, Option<&sk::Matrix>) -> Option<sk::Shader>,
{
    if colors.is_null() || count <= 0 || (count as usize) > (isize::MAX as usize / 16) {
        return std::ptr::null_mut();
    }
    let n = count as usize;
    let cs = std::slice::from_raw_parts(colors, n);
    let pos_opt = if positions.is_null() {
        None
    } else {
        Some(std::slice::from_raw_parts(positions, n))
    };
    let mat_val;
    let mat_ref = if local_matrix_m9.is_null() {
        None
    } else {
        let mut arr = [0.0f32; 9];
        std::ptr::copy_nonoverlapping(local_matrix_m9, arr.as_mut_ptr(), 9);
        mat_val = matrix_from_f32_9(&arr);
        Some(&mat_val)
    };
    let tm = tile_mode_from_i32(tile_mode);

    // Zero heap allocation fast path for <= 16 gradient stops.
    let mut stack_colors = [sk::Color4f::new(0.0, 0.0, 0.0, 0.0); 16];
    let heap_colors;
    let color_slice: &[sk::Color4f] = if n <= stack_colors.len() {
        for i in 0..n {
            stack_colors[i] = sk::Color4f::from(sk::Color::new(cs[i]));
        }
        &stack_colors[..n]
    } else {
        heap_colors = cs.iter().map(|&c| sk::Color4f::from(sk::Color::new(c))).collect::<Vec<_>>();
        &heap_colors
    };

    let grad = sk::gradient::Gradient::new(
        sk::gradient::Colors::new(color_slice, pos_opt, tm, None),
        sk::gradient::Interpolation::default(),
    );
    match build(&grad, mat_ref) {
        Some(s) => box_ptr::<sk::Shader>(s),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_shader_new_linear_gradient(
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    colors: *const u32,
    positions: *const f32,
    count: i32,
    tile_mode: i32,
    local_matrix_m9: *const f32,
) -> *mut c_void {
    with_gradient_shader(colors, positions, count, tile_mode, local_matrix_m9, |grad, mat| {
        sk::gradient::shaders::linear_gradient((sk::Point::new(x0, y0), sk::Point::new(x1, y1)), grad, mat)
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_shader_new_radial_gradient(
    cx: f32,
    cy: f32,
    radius: f32,
    colors: *const u32,
    positions: *const f32,
    count: i32,
    tile_mode: i32,
    local_matrix_m9: *const f32,
) -> *mut c_void {
    with_gradient_shader(colors, positions, count, tile_mode, local_matrix_m9, |grad, mat| {
        sk::gradient::shaders::radial_gradient((sk::Point::new(cx, cy), radius), grad, mat)
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_shader_new_sweep_gradient(
    cx: f32,
    cy: f32,
    start_angle: f32,
    end_angle: f32,
    colors: *const u32,
    positions: *const f32,
    count: i32,
    tile_mode: i32,
    local_matrix_m9: *const f32,
) -> *mut c_void {
    with_gradient_shader(colors, positions, count, tile_mode, local_matrix_m9, |grad, mat| {
        sk::gradient::shaders::sweep_gradient(sk::Point::new(cx, cy), (start_angle, end_angle), grad, mat)
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_shader_new_two_point_conical_gradient(
    x0: f32,
    y0: f32,
    r0: f32,
    x1: f32,
    y1: f32,
    r1: f32,
    colors: *const u32,
    positions: *const f32,
    count: i32,
    tile_mode: i32,
    local_matrix_m9: *const f32,
) -> *mut c_void {
    with_gradient_shader(colors, positions, count, tile_mode, local_matrix_m9, |grad, mat| {
        sk::gradient::shaders::two_point_conical_gradient(
            (sk::Point::new(x0, y0), r0),
            (sk::Point::new(x1, y1), r1),
            grad,
            mat,
        )
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_shader_new_compose(
    dst: *mut c_void,
    src: *mut c_void,
    blend_mode: i32,
) -> *mut c_void {
    if dst.is_null() || src.is_null() {
        return std::ptr::null_mut();
    }
    let d = (*(dst as *const sk::Shader)).clone();
    let s = (*(src as *const sk::Shader)).clone();
    box_ptr::<sk::Shader>(sk::shaders::blend(blend_mode_from_u32(blend_mode as u32), d, s))
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_shader_with_local_matrix(
    shader: *mut c_void,
    local_matrix_m9: *const f32,
) -> *mut c_void {
    if shader.is_null() || local_matrix_m9.is_null() {
        return std::ptr::null_mut();
    }
    let mut arr = [0.0f32; 9];
    std::ptr::copy_nonoverlapping(local_matrix_m9, arr.as_mut_ptr(), 9);
    let m = matrix_from_f32_9(&arr);
    box_ptr::<sk::Shader>((*(shader as *const sk::Shader)).with_local_matrix(&m))
}

// ================================================================================================
// ColorFilter / ImageFilter / MaskFilter / PathEffect
// ================================================================================================

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_color_filter_destroy(cf: *mut c_void) {
    drop_ptr::<sk::ColorFilter>(cf);
}

#[no_mangle]
pub extern "C" fn ferro_skia_color_filter_new_blend_mode(color: u32, mode: i32) -> *mut c_void {
    match sk::color_filters::blend(sk::Color::new(color), blend_mode_from_u32(mode as u32)) {
        Some(cf) => box_ptr::<sk::ColorFilter>(cf),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_color_filter_new_color_matrix(matrix_20: *const f32) -> *mut c_void {
    if matrix_20.is_null() {
        return std::ptr::null_mut();
    }
    let mut m = [0.0f32; 20];
    std::ptr::copy_nonoverlapping(matrix_20, m.as_mut_ptr(), 20);
    if !m.iter().all(|v| v.is_finite()) {
        return std::ptr::null_mut();
    }
    box_ptr::<sk::ColorFilter>(sk::color_filters::matrix_row_major(&m, None))
}

#[no_mangle]
pub extern "C" fn ferro_skia_color_filter_new_lighting(mul: u32, add: u32) -> *mut c_void {
    match sk::color_filters::lighting(sk::Color::new(mul), sk::Color::new(add)) {
        Some(cf) => box_ptr::<sk::ColorFilter>(cf),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_color_filter_new_compose(
    outer: *mut c_void,
    inner: *mut c_void,
) -> *mut c_void {
    if outer.is_null() || inner.is_null() {
        return std::ptr::null_mut();
    }
    let o = (*(outer as *const sk::ColorFilter)).clone();
    let i = (*(inner as *const sk::ColorFilter)).clone();
    match sk::color_filters::compose(o, i) {
        Some(cf) => box_ptr::<sk::ColorFilter>(cf),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub extern "C" fn ferro_skia_color_filter_new_luma() -> *mut c_void {
    box_ptr::<sk::ColorFilter>(sk::ColorFilter::luma())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_image_filter_destroy(f: *mut c_void) {
    drop_ptr::<sk::ImageFilter>(f);
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_image_filter_new_blur(
    sigma_x: f32,
    sigma_y: f32,
    tile_mode: i32,
    input: *mut c_void,
) -> *mut c_void {
    let inp = if input.is_null() {
        None
    } else {
        Some((*(input as *const sk::ImageFilter)).clone())
    };
    match sk::image_filters::blur((sigma_x, sigma_y), tile_mode_from_i32(tile_mode), inp, None) {
        Some(f) => box_ptr::<sk::ImageFilter>(f),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_image_filter_new_drop_shadow(
    dx: f32,
    dy: f32,
    sigma_x: f32,
    sigma_y: f32,
    color: u32,
    shadow_only: bool,
    input: *mut c_void,
) -> *mut c_void {
    let inp = if input.is_null() {
        None
    } else {
        Some((*(input as *const sk::ImageFilter)).clone())
    };
    let res = if shadow_only {
        sk::image_filters::drop_shadow_only((dx, dy), (sigma_x, sigma_y), sk::Color::new(color), None, inp, None)
    } else {
        sk::image_filters::drop_shadow((dx, dy), (sigma_x, sigma_y), sk::Color::new(color), None, inp, None)
    };
    match res {
        Some(f) => box_ptr::<sk::ImageFilter>(f),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_image_filter_new_offset(
    dx: f32,
    dy: f32,
    input: *mut c_void,
) -> *mut c_void {
    let inp = if input.is_null() {
        None
    } else {
        Some((*(input as *const sk::ImageFilter)).clone())
    };
    match sk::image_filters::offset((dx, dy), inp, None) {
        Some(f) => box_ptr::<sk::ImageFilter>(f),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_image_filter_new_color_filter(
    cf: *mut c_void,
    input: *mut c_void,
) -> *mut c_void {
    if cf.is_null() {
        return std::ptr::null_mut();
    }
    let c = (*(cf as *const sk::ColorFilter)).clone();
    let inp = if input.is_null() {
        None
    } else {
        Some((*(input as *const sk::ImageFilter)).clone())
    };
    match sk::image_filters::color_filter(c, inp, None) {
        Some(f) => box_ptr::<sk::ImageFilter>(f),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_image_filter_new_compose(
    outer: *mut c_void,
    inner: *mut c_void,
) -> *mut c_void {
    if outer.is_null() || inner.is_null() {
        return std::ptr::null_mut();
    }
    let o = (*(outer as *const sk::ImageFilter)).clone();
    let i = (*(inner as *const sk::ImageFilter)).clone();
    match sk::image_filters::compose(o, i) {
        Some(f) => box_ptr::<sk::ImageFilter>(f),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_mask_filter_destroy(mf: *mut c_void) {
    drop_ptr::<sk::MaskFilter>(mf);
}

#[no_mangle]
pub extern "C" fn ferro_skia_mask_filter_new_blur(style: i32, sigma: f32, respect_ctm: bool) -> *mut c_void {
    match sk::MaskFilter::blur(blur_style_from_i32(style), sigma, respect_ctm) {
        Some(mf) => box_ptr::<sk::MaskFilter>(mf),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_effect_destroy(pe: *mut c_void) {
    drop_ptr::<sk::PathEffect>(pe);
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_effect_new_dash(
    intervals: *const f32,
    count: i32,
    phase: f32,
) -> *mut c_void {
    if intervals.is_null() || count <= 0 || (count as usize) > (isize::MAX as usize) / std::mem::size_of::<f32>() {
        return std::ptr::null_mut();
    }
    let sl = std::slice::from_raw_parts(intervals, count as usize);
    match sk::PathEffect::dash(sl, phase) {
        Some(pe) => box_ptr::<sk::PathEffect>(pe),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub extern "C" fn ferro_skia_path_effect_new_corner(radius: f32) -> *mut c_void {
    match sk::PathEffect::corner_path(radius) {
        Some(pe) => box_ptr::<sk::PathEffect>(pe),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub extern "C" fn ferro_skia_path_effect_new_discrete(seg_len: f32, deviation: f32, seed: u32) -> *mut c_void {
    match sk::PathEffect::discrete(seg_len, deviation, seed) {
        Some(pe) => box_ptr::<sk::PathEffect>(pe),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_effect_new_compose(
    outer: *mut c_void,
    inner: *mut c_void,
) -> *mut c_void {
    if outer.is_null() || inner.is_null() {
        return std::ptr::null_mut();
    }
    let o = (*(outer as *const sk::PathEffect)).clone();
    let i = (*(inner as *const sk::PathEffect)).clone();
    box_ptr::<sk::PathEffect>(sk::PathEffect::compose(o, i))
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_effect_new_sum(
    first: *mut c_void,
    second: *mut c_void,
) -> *mut c_void {
    if first.is_null() || second.is_null() {
        return std::ptr::null_mut();
    }
    let a = (*(first as *const sk::PathEffect)).clone();
    let b = (*(second as *const sk::PathEffect)).clone();
    box_ptr::<sk::PathEffect>(sk::PathEffect::sum(a, b))
}

// ================================================================================================
// Typeface, Font, FontManager, TextBlob
// ================================================================================================

#[inline]
pub(crate) fn font_style_from_i32(weight: i32, width: i32, slant: i32) -> sk::FontStyle {
    let sl = match slant {
        1 => sk::font_style::Slant::Italic,
        2 => sk::font_style::Slant::Oblique,
        _ => sk::font_style::Slant::Upright,
    };
    sk::FontStyle::new(
        sk::font_style::Weight::from(weight),
        sk::font_style::Width::from(width.clamp(1, 9)),
        sl,
    )
}

#[no_mangle]
pub extern "C" fn ferro_skia_typeface_default() -> *mut c_void {
    match with_font_mgr(|mgr| mgr.legacy_make_typeface(None, sk::FontStyle::normal())) {
        Some(tf) => box_ptr::<sk::Typeface>(tf),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_typeface_from_family_name(
    family: *const c_char,
    len: i32,
    weight: i32,
    width: i32,
    slant: i32,
) -> *mut c_void {
    let fam = utf8_slice(family, len);
    let fam_opt = if fam.is_empty() { None } else { Some(fam) };
    let style = font_style_from_i32(weight, width, slant);
    match with_font_mgr(|mgr| mgr.legacy_make_typeface(fam_opt, style)) {
        Some(tf) => box_ptr::<sk::Typeface>(tf),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_typeface_from_data(bytes: *const u8, len: usize, index: i32) -> *mut c_void {
    if bytes.is_null() || len == 0 || len > isize::MAX as usize {
        return std::ptr::null_mut();
    }
    let data = sk::Data::new_copy(std::slice::from_raw_parts(bytes, len));
    let idx = if index < 0 { None } else { Some(index as u32) };
    match with_font_mgr(|mgr| mgr.new_from_data(data, idx)) {
        Some(tf) => box_ptr::<sk::Typeface>(tf),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_typeface_destroy(tf: *mut c_void) {
    drop_ptr::<sk::Typeface>(tf);
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_typeface_family_name(
    tf: *mut c_void,
    out_buf: *mut u8,
    cap: i32,
) -> i32 {
    if tf.is_null() {
        return 0;
    }
    let name = (*(tf as *const sk::Typeface)).family_name();
    write_utf8_out(&name, out_buf, cap)
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_typeface_get_style(
    tf: *mut c_void,
    out_weight: *mut i32,
    out_width: *mut i32,
    out_slant: *mut i32,
) -> bool {
    if tf.is_null() {
        return false;
    }
    let style = (*(tf as *const sk::Typeface)).font_style();
    if !out_weight.is_null() {
        *out_weight = *style.weight();
    }
    if !out_width.is_null() {
        *out_width = *style.width();
    }
    if !out_slant.is_null() {
        *out_slant = match style.slant() {
            sk::font_style::Slant::Italic => 1,
            sk::font_style::Slant::Oblique => 2,
            _ => 0,
        };
    }
    true
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_typeface_glyph_count(tf: *mut c_void) -> i32 {
    if tf.is_null() {
        return 0;
    }
    (*(tf as *const sk::Typeface)).count_glyphs() as i32
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_typeface_units_per_em(tf: *mut c_void) -> i32 {
    if tf.is_null() {
        return 0;
    }
    (*(tf as *const sk::Typeface)).units_per_em().unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_typeface_get_glyph(tf: *mut c_void, codepoint: u32) -> u16 {
    if tf.is_null() {
        return 0;
    }
    let Some(ch) = char::from_u32(codepoint) else {
        return 0;
    };
    (*(tf as *const sk::Typeface)).unichar_to_glyph(ch as i32)
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_font_new(
    typeface: *mut c_void,
    size: f32,
    scale_x: f32,
    skew_x: f32,
) -> *mut c_void {
    let mut font = if typeface.is_null() {
        if let Some(tf) = with_font_mgr(|mgr| mgr.legacy_make_typeface(None, sk::FontStyle::normal())) {
            sk::Font::from_typeface_with_params(tf, size, scale_x, skew_x)
        } else {
            let mut f = sk::Font::default();
            f.set_size(size);
            f.set_scale_x(scale_x);
            f.set_skew_x(skew_x);
            f
        }
    } else {
        let tf = (*(typeface as *const sk::Typeface)).clone();
        sk::Font::from_typeface_with_params(tf, size, scale_x, skew_x)
    };
    font.set_subpixel(true);
    box_ptr::<sk::Font>(font)
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_font_destroy(font: *mut c_void) {
    drop_ptr::<sk::Font>(font);
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_font_set_props(
    font: *mut c_void,
    size: f32,
    scale_x: f32,
    skew_x: f32,
    edging: i32,
    hinting: i32,
    subpixel: bool,
    embolden: bool,
    linear_metrics: bool,
) {
    if font.is_null() {
        return;
    }
    let f = &mut *(font as *mut sk::Font);
    f.set_size(size);
    f.set_scale_x(scale_x);
    f.set_skew_x(skew_x);
    f.set_edging(match edging {
        0 => sk::font::Edging::Alias,
        2 => sk::font::Edging::SubpixelAntiAlias,
        _ => sk::font::Edging::AntiAlias,
    });
    f.set_hinting(match hinting {
        0 => sk::FontHinting::None,
        1 => sk::FontHinting::Slight,
        3 => sk::FontHinting::Full,
        _ => sk::FontHinting::Normal,
    });
    f.set_subpixel(subpixel);
    f.set_embolden(embolden);
    f.set_linear_metrics(linear_metrics);
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_font_measure_text(
    font: *mut c_void,
    text: *const c_char,
    len: i32,
    paint: *mut c_void,
    out_bounds: *mut FerroSkiaRect,
) -> f32 {
    if font.is_null() {
        return 0.0;
    }
    let f = &*(font as *const sk::Font);
    let s = utf8_slice(text, len);
    let p_ref = if paint.is_null() { None } else { Some(&*(paint as *const sk::Paint)) };
    let (adv, bounds) = f.measure_str(s, p_ref);
    if !out_bounds.is_null() {
        *out_bounds = FerroSkiaRect::from(bounds);
    }
    adv
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_font_get_metrics(
    font: *mut c_void,
    out_metrics: *mut FerroSkiaFontMetrics,
) -> f32 {
    if font.is_null() {
        return 0.0;
    }
    let (spacing, metrics) = (*(font as *const sk::Font)).metrics();
    if !out_metrics.is_null() {
        *out_metrics = FerroSkiaFontMetrics::from(metrics);
    }
    spacing
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_font_get_glyphs(
    font: *mut c_void,
    text: *const c_char,
    len: i32,
    out_glyphs: *mut u16,
    cap: i32,
) -> i32 {
    if font.is_null() {
        return 0;
    }
    let f = &*(font as *const sk::Font);
    let s = utf8_slice(text, len);
    let count = f.count_str(s);
    if !out_glyphs.is_null() && cap > 0 {
        let n = count.min(cap as usize);
        let dst = std::slice::from_raw_parts_mut(out_glyphs, n);
        let _ = f.str_to_glyphs(s, dst);
    }
    count as i32
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_font_get_glyph_widths(
    font: *mut c_void,
    glyphs: *const u16,
    count: i32,
    out_widths: *mut f32,
    paint: *mut c_void,
) {
    if font.is_null()
        || glyphs.is_null()
        || out_widths.is_null()
        || count <= 0
        || (count as usize) > (isize::MAX as usize) / std::mem::size_of::<f32>()
    {
        return;
    }
    let f = &*(font as *const sk::Font);
    let gs = std::slice::from_raw_parts(glyphs, count as usize);
    let ws = std::slice::from_raw_parts_mut(out_widths, count as usize);
    let p_ref = if paint.is_null() { None } else { Some(&*(paint as *const sk::Paint)) };
    f.get_widths_bounds(gs, Some(ws), None, p_ref);
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_font_get_glyph_positions(
    font: *mut c_void,
    glyphs: *const u16,
    count: i32,
    out_xy: *mut f32,
    origin_x: f32,
    origin_y: f32,
) {
    if font.is_null()
        || glyphs.is_null()
        || out_xy.is_null()
        || count <= 0
        || (count as usize) > (isize::MAX as usize) / std::mem::size_of::<sk::Point>()
    {
        return;
    }
    let f = &*(font as *const sk::Font);
    let gs = std::slice::from_raw_parts(glyphs, count as usize);
    let pts = std::slice::from_raw_parts_mut(out_xy.cast::<sk::Point>(), count as usize);
    f.get_pos(gs, pts, Some(sk::Point::new(origin_x, origin_y)));
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_font_mgr_family_count() -> i32 {
    with_font_mgr(|mgr| mgr.count_families() as i32)
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_font_mgr_family_name(index: i32, out_buf: *mut u8, cap: i32) -> i32 {
    with_font_mgr(|mgr| {
        if index < 0 || (index as usize) >= mgr.count_families() {
            return 0;
        }
        let name = mgr.family_name(index as usize);
        write_utf8_out(&name, out_buf, cap)
    })
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_text_blob_create(
    text: *const c_char,
    len: i32,
    font: *mut c_void,
) -> *mut c_void {
    if font.is_null() {
        return std::ptr::null_mut();
    }
    let s = utf8_slice(text, len);
    match sk::TextBlob::from_str(s, &*(font as *const sk::Font)) {
        Some(b) => box_ptr::<sk::TextBlob>(b),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_text_blob_create_positioned(
    text: *const c_char,
    len: i32,
    font: *mut c_void,
    positions_xy: *const f32,
    pos_count: i32,
) -> *mut c_void {
    if font.is_null() || positions_xy.is_null() || pos_count <= 0 {
        return std::ptr::null_mut();
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let s = utf8_slice(text, len);
        let f = &*(font as *const sk::Font);
        let expected = f.count_str(s);
        if expected == 0 || (pos_count as usize) != expected {
            return std::ptr::null_mut();
        }
        let pts = std::slice::from_raw_parts(positions_xy.cast::<sk::Point>(), expected);
        match sk::TextBlob::from_pos_text(s, pts, f) {
            Some(b) => box_ptr::<sk::TextBlob>(b),
            None => std::ptr::null_mut(),
        }
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_text_blob_destroy(blob: *mut c_void) {
    drop_ptr::<sk::TextBlob>(blob);
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_text_blob_bounds(blob: *mut c_void, out_rect: *mut FerroSkiaRect) {
    if blob.is_null() || out_rect.is_null() {
        return;
    }
    *out_rect = FerroSkiaRect::from(*(*(blob as *const sk::TextBlob)).bounds());
}

// ================================================================================================
// PictureRecorder & Picture
// ================================================================================================

#[no_mangle]
pub extern "C" fn ferro_skia_picture_recorder_new() -> *mut c_void {
    box_ptr::<sk::PictureRecorder>(sk::PictureRecorder::new())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_picture_recorder_destroy(rec: *mut c_void) {
    drop_ptr::<sk::PictureRecorder>(rec);
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_picture_recorder_begin(
    rec: *mut c_void,
    cull_rect: *const FerroSkiaRect,
) -> *mut c_void {
    ferro_skia_picture_recorder_begin_bbh(rec, cull_rect, false)
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_picture_recorder_begin_bbh(
    rec: *mut c_void,
    cull_rect: *const FerroSkiaRect,
    use_bbh: bool,
) -> *mut c_void {
    if rec.is_null() || cull_rect.is_null() {
        return std::ptr::null_mut();
    }
    let r = &mut *(rec as *mut sk::PictureRecorder);
    let canvas = r.begin_recording(sk::Rect::from(*cull_rect), use_bbh);
    canvas as *const sk::Canvas as *mut c_void
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_picture_recorder_end(rec: *mut c_void) -> *mut c_void {
    if rec.is_null() {
        return std::ptr::null_mut();
    }
    let r = &mut *(rec as *mut sk::PictureRecorder);
    match r.finish_recording_as_picture(None) {
        Some(pic) => box_ptr::<sk::Picture>(pic),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_picture_destroy(pic: *mut c_void) {
    drop_ptr::<sk::Picture>(pic);
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_picture_cull_rect(pic: *mut c_void, out_rect: *mut FerroSkiaRect) {
    if pic.is_null() || out_rect.is_null() {
        return;
    }
    *out_rect = FerroSkiaRect::from((*(pic as *const sk::Picture)).cull_rect());
}

// ================================================================================================
// Region & ColorSpace
// ================================================================================================

#[no_mangle]
pub extern "C" fn ferro_skia_region_new() -> *mut c_void {
    box_ptr::<sk::Region>(sk::Region::new())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_region_destroy(rgn: *mut c_void) {
    drop_ptr::<sk::Region>(rgn);
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_region_set_empty(rgn: *mut c_void) {
    if !rgn.is_null() {
        (*(rgn as *mut sk::Region)).set_empty();
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_region_set_rect(rgn: *mut c_void, rect: *const FerroSkiaIRect) -> bool {
    if rgn.is_null() || rect.is_null() {
        return false;
    }
    (*(rgn as *mut sk::Region)).set_rect(sk::IRect::from(*rect))
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_region_set_path(
    rgn: *mut c_void,
    path: *mut c_void,
    clip: *mut c_void,
) -> bool {
    if rgn.is_null() || path.is_null() || clip.is_null() {
        return false;
    }
    let p = &*(path as *const sk::Path);
    if rgn == clip {
        let cloned = (*(clip as *const sk::Region)).clone();
        (*(rgn as *mut sk::Region)).set_path(p, &cloned)
    } else {
        (*(rgn as *mut sk::Region)).set_path(p, &*(clip as *const sk::Region))
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_region_op_rect(
    rgn: *mut c_void,
    rect: *const FerroSkiaIRect,
    op: i32,
) -> bool {
    if rgn.is_null() || rect.is_null() {
        return false;
    }
    (*(rgn as *mut sk::Region)).op_rect(sk::IRect::from(*rect), region_op_from_i32(op))
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_region_op_region(
    rgn: *mut c_void,
    other: *mut c_void,
    op: i32,
) -> bool {
    if rgn.is_null() || other.is_null() {
        return false;
    }
    let rop = region_op_from_i32(op);
    if rgn == other {
        let cloned = (*(other as *const sk::Region)).clone();
        (*(rgn as *mut sk::Region)).op_region(&cloned, rop)
    } else {
        (*(rgn as *mut sk::Region)).op_region(&*(other as *const sk::Region), rop)
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_region_contains(rgn: *mut c_void, x: i32, y: i32) -> bool {
    if rgn.is_null() {
        return false;
    }
    (*(rgn as *const sk::Region)).contains_point((x, y).into())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_region_get_bounds(rgn: *mut c_void, out_rect: *mut FerroSkiaIRect) {
    if rgn.is_null() || out_rect.is_null() {
        return;
    }
    *out_rect = FerroSkiaIRect::from(*(*(rgn as *const sk::Region)).bounds());
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_region_is_empty(rgn: *mut c_void) -> bool {
    if rgn.is_null() {
        return true;
    }
    (*(rgn as *const sk::Region)).is_empty()
}

#[no_mangle]
pub extern "C" fn ferro_skia_color_space_new_srgb() -> *mut c_void {
    box_ptr::<sk::ColorSpace>(sk::ColorSpace::new_srgb())
}

#[no_mangle]
pub extern "C" fn ferro_skia_color_space_new_srgb_linear() -> *mut c_void {
    box_ptr::<sk::ColorSpace>(sk::ColorSpace::new_srgb_linear())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_color_space_destroy(cs: *mut c_void) {
    drop_ptr::<sk::ColorSpace>(cs);
}
