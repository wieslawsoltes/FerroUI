//! SkiaSharp v3 & v4 C ABI v3 additions: RuntimeEffect (SkSL), Blender, Vertices,
//! PathBuilder, PathMeasure, Paint fill-path/fast-bounds, full Shaders/ColorFilters/
//! ImageFilters/MaskFilters/PathEffects, ColorSpace (CICP + ICC + gamma + serialize),
//! Variable Fonts / Typeface tables / TextBlobBuilder, Codec, WebP encoder (native +
//! RFC-9649 lossless VP8L fallback), PDF Document, Pixmap direct ops, Picture serialize,
//! Surface::draw, Canvas extras, and SKGraphics cache control.

use crate::ops::{box_ptr, checked_pixel_bytes, drop_ptr, rrect_from_c, utf8_slice, write_utf8_out};
use crate::types::*;
use skia_safe as sk;
use std::ffi::{c_char, c_void};

// ================================================================================================
// RuntimeEffect (SkSL Shader / ColorFilter / Blender)
// ================================================================================================

unsafe fn make_runtime_effect(
    kind: i32,
    sksl: *const c_char,
    len: i32,
    err_buf: *mut u8,
    err_cap: i32,
) -> *mut c_void {
    let src = utf8_slice(sksl, len);
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match kind {
        1 => sk::RuntimeEffect::make_for_color_filter(src, None),
        2 => sk::RuntimeEffect::make_for_blender(src, None),
        _ => sk::RuntimeEffect::make_for_shader(src, None),
    }));
    match res {
        Ok(Ok(effect)) => box_ptr(effect),
        Ok(Err(msg)) => {
            write_utf8_out(&msg, err_buf, err_cap);
            std::ptr::null_mut()
        }
        Err(_) => {
            write_utf8_out("SkSL compilation panicked", err_buf, err_cap);
            std::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_runtime_effect_make_shader(
    sksl: *const c_char,
    len: i32,
    err_buf: *mut u8,
    err_cap: i32,
) -> *mut c_void {
    make_runtime_effect(0, sksl, len, err_buf, err_cap)
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_runtime_effect_make_color_filter(
    sksl: *const c_char,
    len: i32,
    err_buf: *mut u8,
    err_cap: i32,
) -> *mut c_void {
    make_runtime_effect(1, sksl, len, err_buf, err_cap)
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_runtime_effect_make_blender(
    sksl: *const c_char,
    len: i32,
    err_buf: *mut u8,
    err_cap: i32,
) -> *mut c_void {
    make_runtime_effect(2, sksl, len, err_buf, err_cap)
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_runtime_effect_destroy(effect: *mut c_void) {
    drop_ptr::<sk::RuntimeEffect>(effect);
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_runtime_effect_uniform_size(effect: *mut c_void) -> usize {
    if effect.is_null() {
        return 0;
    }
    (*(effect as *const sk::RuntimeEffect)).uniform_size()
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_runtime_effect_uniform_count(effect: *mut c_void) -> i32 {
    if effect.is_null() {
        return 0;
    }
    (*(effect as *const sk::RuntimeEffect)).uniforms().len() as i32
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_runtime_effect_uniform_info(
    effect: *mut c_void,
    index: i32,
    out_info: *mut FerroSkiaRuntimeUniformInfo,
    out_name: *mut u8,
    name_cap: i32,
) -> i32 {
    if effect.is_null() || index < 0 {
        return -1;
    }
    let uniforms = (*(effect as *const sk::RuntimeEffect)).uniforms();
    let Some(u) = uniforms.get(index as usize) else {
        return -1;
    };
    if !out_info.is_null() {
        *out_info = FerroSkiaRuntimeUniformInfo {
            offset: u.offset() as i32,
            size_in_bytes: u.size_in_bytes() as i32,
            count: u.count(),
            uniform_type: u.ty() as i32,
            flags: u.flags().bits(),
        };
    }
    write_utf8_out(u.name(), out_name, name_cap)
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_runtime_effect_child_count(effect: *mut c_void) -> i32 {
    if effect.is_null() {
        return 0;
    }
    (*(effect as *const sk::RuntimeEffect)).children().len() as i32
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_runtime_effect_child_name(
    effect: *mut c_void,
    index: i32,
    out_type: *mut i32,
    out_name: *mut u8,
    name_cap: i32,
) -> i32 {
    if effect.is_null() || index < 0 {
        return -1;
    }
    let children = (*(effect as *const sk::RuntimeEffect)).children();
    let Some(c) = children.get(index as usize) else {
        return -1;
    };
    if !out_type.is_null() {
        *out_type = c.ty() as i32;
    }
    write_utf8_out(c.name(), out_name, name_cap)
}

/// Converts parallel `(child_kinds, child_ptrs)` arrays into `Vec<sk::runtime_effect::ChildPtr>`.
/// `kind`: 0=Shader, 1=ColorFilter, 2=Blender (or null ptr -> omitted/invalid).
unsafe fn collect_runtime_children(
    child_kinds: *const i32,
    child_ptrs: *const *mut c_void,
    child_count: i32,
) -> Vec<sk::runtime_effect::ChildPtr> {
    if child_ptrs.is_null() || child_count <= 0 {
        return Vec::new();
    }
    let n = child_count as usize;
    let ptrs = std::slice::from_raw_parts(child_ptrs, n);
    let kinds = if child_kinds.is_null() {
        None
    } else {
        Some(std::slice::from_raw_parts(child_kinds, n))
    };
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let p = ptrs[i];
        let k = kinds.map_or(0, |ks| ks[i]);
        if p.is_null() {
            // Skia allows empty shader child when null in SkiaSharp
            out.push(sk::runtime_effect::ChildPtr::Shader(sk::shaders::empty()));
            continue;
        }
        match k {
            1 => out.push(sk::runtime_effect::ChildPtr::ColorFilter(
                (*(p as *const sk::ColorFilter)).clone(),
            )),
            2 => out.push(sk::runtime_effect::ChildPtr::Blender(
                (*(p as *const sk::Blender)).clone(),
            )),
            _ => out.push(sk::runtime_effect::ChildPtr::Shader(
                (*(p as *const sk::Shader)).clone(),
            )),
        }
    }
    out
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_runtime_effect_build_shader(
    effect: *mut c_void,
    uniforms: *const u8,
    uniform_len: usize,
    child_kinds: *const i32,
    child_ptrs: *const *mut c_void,
    child_count: i32,
    local_m9: *const f32,
) -> *mut c_void {
    if effect.is_null() {
        return std::ptr::null_mut();
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let eff = &*(effect as *const sk::RuntimeEffect);
        let data = if uniforms.is_null() || uniform_len == 0 {
            sk::Data::new_zero_initialized(eff.uniform_size())
        } else {
            sk::Data::new_copy(std::slice::from_raw_parts(uniforms, uniform_len))
        };
        let children = collect_runtime_children(child_kinds, child_ptrs, child_count);
        let lm = if local_m9.is_null() {
            None
        } else {
            let mut m = [0.0f32; 9];
            std::ptr::copy_nonoverlapping(local_m9, m.as_mut_ptr(), 9);
            Some(matrix_from_f32_9(&m))
        };
        match eff.make_shader(data, &children, lm.as_ref()) {
            Some(s) => box_ptr(s),
            None => std::ptr::null_mut(),
        }
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_runtime_effect_build_color_filter(
    effect: *mut c_void,
    uniforms: *const u8,
    uniform_len: usize,
    child_kinds: *const i32,
    child_ptrs: *const *mut c_void,
    child_count: i32,
) -> *mut c_void {
    if effect.is_null() {
        return std::ptr::null_mut();
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let eff = &*(effect as *const sk::RuntimeEffect);
        let data = if uniforms.is_null() || uniform_len == 0 {
            sk::Data::new_zero_initialized(eff.uniform_size())
        } else {
            sk::Data::new_copy(std::slice::from_raw_parts(uniforms, uniform_len))
        };
        let children = collect_runtime_children(child_kinds, child_ptrs, child_count);
        match eff.make_color_filter(data, children.as_slice()) {
            Some(cf) => box_ptr(cf),
            None => std::ptr::null_mut(),
        }
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_runtime_effect_build_blender(
    effect: *mut c_void,
    uniforms: *const u8,
    uniform_len: usize,
    child_kinds: *const i32,
    child_ptrs: *const *mut c_void,
    child_count: i32,
) -> *mut c_void {
    if effect.is_null() {
        return std::ptr::null_mut();
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let eff = &*(effect as *const sk::RuntimeEffect);
        let data = if uniforms.is_null() || uniform_len == 0 {
            sk::Data::new_zero_initialized(eff.uniform_size())
        } else {
            sk::Data::new_copy(std::slice::from_raw_parts(uniforms, uniform_len))
        };
        let children = collect_runtime_children(child_kinds, child_ptrs, child_count);
        match eff.make_blender(data, children.as_slice()) {
            Some(b) => box_ptr(b),
            None => std::ptr::null_mut(),
        }
    }))
    .unwrap_or(std::ptr::null_mut())
}

// ================================================================================================
// Blender & Paint extensions
// ================================================================================================

#[no_mangle]
pub extern "C" fn ferro_skia_blender_new_mode(mode: i32) -> *mut c_void {
    box_ptr(sk::Blender::mode(blend_mode_from_u32(mode as u32)))
}

#[no_mangle]
pub extern "C" fn ferro_skia_blender_new_arithmetic(
    k1: f32,
    k2: f32,
    k3: f32,
    k4: f32,
    enforce_premul: bool,
) -> *mut c_void {
    match sk::blenders::arithmetic(k1, k2, k3, k4, enforce_premul) {
        Some(b) => box_ptr(b),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_blender_destroy(blender: *mut c_void) {
    drop_ptr::<sk::Blender>(blender);
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_paint_set_blender(paint: *mut c_void, blender: *mut c_void) {
    if paint.is_null() {
        return;
    }
    let p = &mut *(paint as *mut sk::Paint);
    if blender.is_null() {
        p.set_blender(None);
    } else {
        p.set_blender((*(blender as *const sk::Blender)).clone());
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_paint_get_fill_path(
    paint: *mut c_void,
    src_path: *mut c_void,
    dst_path: *mut c_void,
    cull_rect: *const FerroSkiaRect,
    res_scale: f32,
) -> bool {
    if paint.is_null() || src_path.is_null() || dst_path.is_null() {
        return false;
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let p = &*(paint as *const sk::Paint);
        let src = &*(src_path as *const sk::Path);
        let mut pb = sk::PathBuilder::new();
        let cull = if cull_rect.is_null() { None } else { Some(sk::Rect::from(*cull_rect)) };
        let ctm = if res_scale > 0.0 && (res_scale - 1.0).abs() > f32::EPSILON {
            Some(sk::Matrix::scale((res_scale, res_scale)))
        } else {
            None
        };
        let ok = sk::path_utils::fill_path_with_paint(src, p, &mut pb, cull.as_ref(), ctm);
        *(dst_path as *mut sk::Path) = pb.detach();
        ok
    }))
    .unwrap_or(false)
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_paint_compute_fast_bounds(
    paint: *mut c_void,
    src: *const FerroSkiaRect,
    out_dst: *mut FerroSkiaRect,
) {
    if src.is_null() || out_dst.is_null() {
        return;
    }
    if paint.is_null() {
        *out_dst = *src;
        return;
    }
    let p = &*(paint as *const sk::Paint);
    let mut r = sk::Rect::from(*src);
    if p.style() != sk::PaintStyle::Fill {
        let pad = (p.stroke_width() * 0.5).max(0.5);
        let miter = p.stroke_miter().max(1.0);
        let outset = if p.stroke_join() == sk::PaintJoin::Miter { pad * miter } else { pad };
        r = r.with_outset((outset, outset));
    }
    if let Some(imgf) = p.image_filter() {
        let ir = imgf.compute_fast_bounds(r);
        r = ir;
    }
    *out_dst = FerroSkiaRect::from(r);
}

// ================================================================================================
// Vertices
// ================================================================================================

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_vertices_new_copy(
    mode: i32,
    positions_xy: *const f32,
    texs_xy: *const f32,
    colors: *const u32,
    vertex_count: i32,
    indices: *const u16,
    index_count: i32,
) -> *mut c_void {
    if positions_xy.is_null() || vertex_count <= 0 {
        return std::ptr::null_mut();
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let vc = vertex_count as usize;
        let pos = std::slice::from_raw_parts(positions_xy.cast::<sk::Point>(), vc);
        let has_tex = !texs_xy.is_null();
        let has_col = !colors.is_null();
        let ic = if !indices.is_null() && index_count > 0 { index_count as usize } else { 0 };
        let mut flags = sk::vertices::BuilderFlags::empty();
        if has_tex {
            flags |= sk::vertices::BuilderFlags::HAS_TEX_COORDS;
        }
        if has_col {
            flags |= sk::vertices::BuilderFlags::HAS_COLORS;
        }
        let mut builder = sk::vertices::Builder::new(vertex_mode_from_i32(mode), vc, ic, flags);
        builder.positions().copy_from_slice(pos);
        if has_tex {
            if let Some(t) = builder.tex_coords() {
                t.copy_from_slice(std::slice::from_raw_parts(texs_xy.cast::<sk::Point>(), vc));
            }
        }
        if has_col {
            if let Some(c) = builder.colors() {
                let raw_c = std::slice::from_raw_parts(colors, vc);
                for (dst, &argb) in c.iter_mut().zip(raw_c.iter()) {
                    *dst = sk::Color::new(argb);
                }
            }
        }
        if ic > 0 {
            if let Some(idx) = builder.indices() {
                idx.copy_from_slice(std::slice::from_raw_parts(indices, ic));
            }
        }
        box_ptr(builder.detach())
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_vertices_destroy(vertices: *mut c_void) {
    drop_ptr::<sk::Vertices>(vertices);
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_vertices_bounds(vertices: *mut c_void, out_rect: *mut FerroSkiaRect) {
    if vertices.is_null() || out_rect.is_null() {
        return;
    }
    *out_rect = FerroSkiaRect::from(*(*(vertices as *const sk::Vertices)).bounds());
}

// ================================================================================================
// Path extras & PathMeasure
// ================================================================================================

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_simplify(src: *mut c_void, dst: *mut c_void) -> bool {
    if src.is_null() || dst.is_null() {
        return false;
    }
    match (*(src as *const sk::Path)).simplify() {
        Some(p) => {
            *(dst as *mut sk::Path) = p;
            true
        }
        None => false,
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_as_winding(src: *mut c_void, dst: *mut c_void) -> bool {
    if src.is_null() || dst.is_null() {
        return false;
    }
    match (*(src as *const sk::Path)).as_winding() {
        Some(p) => {
            *(dst as *mut sk::Path) = p;
            true
        }
        None => false,
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_is_convex(path: *mut c_void) -> bool {
    if path.is_null() {
        return false;
    }
    (*(path as *const sk::Path)).is_convex()
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_is_rect(path: *mut c_void, out_rect: *mut FerroSkiaRect) -> bool {
    if path.is_null() {
        return false;
    }
    match (*(path as *const sk::Path)).is_rect() {
        Some((r, _, _)) => {
            if !out_rect.is_null() {
                *out_rect = FerroSkiaRect::from(r);
            }
            true
        }
        None => false,
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_is_oval(path: *mut c_void, out_rect: *mut FerroSkiaRect) -> bool {
    if path.is_null() {
        return false;
    }
    match (*(path as *const sk::Path)).is_oval() {
        Some(r) => {
            if !out_rect.is_null() {
                *out_rect = FerroSkiaRect::from(r);
            }
            true
        }
        None => false,
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_get_verbs(path: *mut c_void, out_verbs: *mut u8, cap: i32) -> i32 {
    if path.is_null() {
        return 0;
    }
    let p = &*(path as *const sk::Path);
    let verbs = p.verbs();
    if !out_verbs.is_null() && cap > 0 {
        let n = verbs.len().min(cap as usize);
        let slice = std::slice::from_raw_parts_mut(out_verbs, n);
        for (dst, &v) in slice.iter_mut().zip(verbs.iter()) {
            *dst = match v {
                sk::PathVerb::Move => 0,
                sk::PathVerb::Line => 1,
                sk::PathVerb::Quad => 2,
                sk::PathVerb::Conic => 3,
                sk::PathVerb::Cubic => 4,
                sk::PathVerb::Close => 5,
            };
        }
    }
    verbs.len() as i32
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_arc_to_rotated(
    path: *mut c_void,
    rx: f32,
    ry: f32,
    x_axis_rotate: f32,
    large_arc: i32,
    sweep_dir: i32,
    x: f32,
    y: f32,
) {
    if path.is_null() {
        return;
    }
    let p = &mut *(path as *mut sk::Path);
    let mut pb = sk::PathBuilder::new_path(p);
    let arc_size = if large_arc != 0 {
        sk::path_builder::ArcSize::Large
    } else {
        sk::path_builder::ArcSize::Small
    };
    let sweep = path_direction_from_i32(sweep_dir);
    pb.arc_to_radius((rx, ry), x_axis_rotate, arc_size, sweep, (x, y));
    *p = pb.detach();
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_arc_to_tangent(
    path: *mut c_void,
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    radius: f32,
) {
    if path.is_null() {
        return;
    }
    let p = &mut *(path as *mut sk::Path);
    let mut pb = sk::PathBuilder::new_path(p);
    pb.arc_to_tangent((x1, y1), (x2, y2), radius);
    *p = pb.detach();
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_measure_new(
    path: *mut c_void,
    force_closed: bool,
    res_scale: f32,
) -> *mut c_void {
    let p = if path.is_null() { sk::Path::new() } else { (*(path as *const sk::Path)).clone() };
    let scale = if res_scale > 0.0 { res_scale } else { 1.0 };
    box_ptr(sk::PathMeasure::new(&p, force_closed, scale))
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_measure_destroy(pm: *mut c_void) {
    drop_ptr::<sk::PathMeasure>(pm);
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_measure_set_path(
    pm: *mut c_void,
    path: *mut c_void,
    force_closed: bool,
) {
    if pm.is_null() {
        return;
    }
    let p = if path.is_null() { sk::Path::new() } else { (*(path as *const sk::Path)).clone() };
    (*(pm as *mut sk::PathMeasure)).set_path(&p, force_closed);
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_measure_length(pm: *mut c_void) -> f32 {
    if pm.is_null() {
        return 0.0;
    }
    (*(pm as *mut sk::PathMeasure)).length()
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_measure_is_closed(pm: *mut c_void) -> bool {
    if pm.is_null() {
        return false;
    }
    (*(pm as *mut sk::PathMeasure)).is_closed()
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_measure_next_contour(pm: *mut c_void) -> bool {
    if pm.is_null() {
        return false;
    }
    (*(pm as *mut sk::PathMeasure)).next_contour()
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_measure_pos_tan(
    pm: *mut c_void,
    distance: f32,
    out_px: *mut f32,
    out_py: *mut f32,
    out_tx: *mut f32,
    out_ty: *mut f32,
) -> bool {
    if pm.is_null() {
        return false;
    }
    match (*(pm as *mut sk::PathMeasure)).pos_tan(distance) {
        Some((pos, tan)) => {
            if !out_px.is_null() { *out_px = pos.x; }
            if !out_py.is_null() { *out_py = pos.y; }
            if !out_tx.is_null() { *out_tx = tan.x; }
            if !out_ty.is_null() { *out_ty = tan.y; }
            true
        }
        None => false,
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_measure_matrix(
    pm: *mut c_void,
    distance: f32,
    flags: u32,
    out_m9: *mut f32,
) -> bool {
    if pm.is_null() || out_m9.is_null() {
        return false;
    }
    let mf = sk::path_measure::MatrixFlags::from_bits_truncate(flags);
    let mut m = sk::Matrix::new_identity();
    if (*(pm as *mut sk::PathMeasure)).get_matrix(distance, &mut m, mf) {
        let arr = matrix_to_f32_9(&m);
        std::ptr::copy_nonoverlapping(arr.as_ptr(), out_m9, 9);
        true
    } else {
        false
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_measure_segment(
    pm: *mut c_void,
    start_d: f32,
    stop_d: f32,
    dst_path: *mut c_void,
    start_with_move_to: bool,
) -> bool {
    if pm.is_null() || dst_path.is_null() {
        return false;
    }
    let dst = &mut *(dst_path as *mut sk::Path);
    let mut pb = sk::PathBuilder::new_path(dst);
    if (*(pm as *mut sk::PathMeasure)).get_segment(start_d, stop_d, &mut pb, start_with_move_to) {
        *dst = pb.detach();
        true
    } else {
        false
    }
}

// ================================================================================================
// Extended Shaders, ColorFilters, ImageFilters, MaskFilters, PathEffects (v3 & v4)
// ================================================================================================

#[no_mangle]
pub extern "C" fn ferro_skia_shader_new_empty() -> *mut c_void {
    box_ptr(sk::shaders::empty())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_shader_new_perlin_noise(
    turbulence: bool,
    base_freq_x: f32,
    base_freq_y: f32,
    num_octaves: i32,
    seed: f32,
    tile_w: i32,
    tile_h: i32,
) -> *mut c_void {
    let tile = if tile_w > 0 && tile_h > 0 { Some(sk::ISize::new(tile_w, tile_h)) } else { None };
    let oct = num_octaves.max(0) as usize;
    let res = if turbulence {
        sk::shaders::turbulence((base_freq_x, base_freq_y), oct, seed, tile)
    } else {
        sk::shaders::fractal_noise((base_freq_x, base_freq_y), oct, seed, tile)
    };
    match res {
        Some(s) => box_ptr(s),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_shader_new_blender(
    blender: *mut c_void,
    dst: *mut c_void,
    src: *mut c_void,
) -> *mut c_void {
    if blender.is_null() || dst.is_null() || src.is_null() {
        return std::ptr::null_mut();
    }
    let b = (*(blender as *const sk::Blender)).clone();
    let d = (*(dst as *const sk::Shader)).clone();
    let s = (*(src as *const sk::Shader)).clone();
    box_ptr(sk::shaders::blend(b, d, s))
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_shader_with_color_filter(
    shader: *mut c_void,
    cf: *mut c_void,
) -> *mut c_void {
    if shader.is_null() || cf.is_null() {
        return std::ptr::null_mut();
    }
    let s = &*(shader as *const sk::Shader);
    let c = (*(cf as *const sk::ColorFilter)).clone();
    box_ptr(s.with_color_filter(c))
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_color_filter_new_overdraw(colors_6: *const u32) -> *mut c_void {
    if colors_6.is_null() {
        return std::ptr::null_mut();
    }
    let raw = std::slice::from_raw_parts(colors_6, 6);
    let colors = [
        sk::Color::new(raw[0]),
        sk::Color::new(raw[1]),
        sk::Color::new(raw[2]),
        sk::Color::new(raw[3]),
        sk::Color::new(raw[4]),
        sk::Color::new(raw[5]),
    ];
    box_ptr(sk::overdraw_color_filter::new(&colors))
}

#[no_mangle]
pub extern "C" fn ferro_skia_color_filter_new_high_contrast(
    grayscale: bool,
    invert_style: i32,
    contrast: f32,
) -> *mut c_void {
    let style = match invert_style {
        1 => sk::high_contrast_config::InvertStyle::InvertBrightness,
        2 => sk::high_contrast_config::InvertStyle::InvertLightness,
        _ => sk::high_contrast_config::InvertStyle::NoInvert,
    };
    let cfg = sk::HighContrastConfig::new(grayscale, style, contrast.clamp(-1.0, 1.0));
    match sk::high_contrast_filter::new(&cfg) {
        Some(cf) => box_ptr(cf),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_color_filter_new_table(table_256: *const u8) -> *mut c_void {
    if table_256.is_null() {
        return std::ptr::null_mut();
    }
    let mut arr = [0u8; 256];
    std::ptr::copy_nonoverlapping(table_256, arr.as_mut_ptr(), 256);
    box_ptr(sk::color_filters::table(&arr))
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_color_filter_new_table_argb(
    a: *const u8,
    r: *const u8,
    g: *const u8,
    b: *const u8,
) -> *mut c_void {
    unsafe fn copy_opt(p: *const u8) -> Option<[u8; 256]> {
        if p.is_null() {
            return None;
        }
        let mut arr = [0u8; 256];
        std::ptr::copy_nonoverlapping(p, arr.as_mut_ptr(), 256);
        Some(arr)
    }
    let ta = copy_opt(a);
    let tr = copy_opt(r);
    let tg = copy_opt(g);
    let tb = copy_opt(b);
    box_ptr(sk::color_filters::table_argb(ta.as_ref(), tr.as_ref(), tg.as_ref(), tb.as_ref()))
}

#[no_mangle]
pub extern "C" fn ferro_skia_color_filter_new_linear_to_srgb() -> *mut c_void {
    box_ptr(sk::color_filters::linear_to_srgb_gamma())
}

#[no_mangle]
pub extern "C" fn ferro_skia_color_filter_new_srgb_to_linear() -> *mut c_void {
    box_ptr(sk::color_filters::srgb_to_linear_gamma())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_color_filter_new_lerp(
    weight: f32,
    cf0: *mut c_void,
    cf1: *mut c_void,
) -> *mut c_void {
    if cf0.is_null() || cf1.is_null() {
        return std::ptr::null_mut();
    }
    let c0 = (*(cf0 as *const sk::ColorFilter)).clone();
    let c1 = (*(cf1 as *const sk::ColorFilter)).clone();
    match sk::color_filters::lerp(weight, c0, c1) {
        Some(cf) => box_ptr(cf),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_image_filter_new_crop(
    rect: *const FerroSkiaRect,
    tile_mode: i32,
    input: *mut c_void,
) -> *mut c_void {
    if rect.is_null() {
        return std::ptr::null_mut();
    }
    let inp = if input.is_null() { None } else { Some((*(input as *const sk::ImageFilter)).clone()) };
    match sk::image_filters::crop(sk::Rect::from(*rect), tile_mode_from_i32(tile_mode), inp) {
        Some(f) => box_ptr(f),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub extern "C" fn ferro_skia_image_filter_new_empty() -> *mut c_void {
    box_ptr(sk::image_filters::empty())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_image_filter_new_morphology(
    erode: bool,
    rx: f32,
    ry: f32,
    input: *mut c_void,
    crop: *const FerroSkiaRect,
) -> *mut c_void {
    let inp = if input.is_null() { None } else { Some((*(input as *const sk::ImageFilter)).clone()) };
    let cr = if crop.is_null() { sk::image_filters::CropRect::default() } else { sk::Rect::from(*crop).into() };
    let res = if erode {
        sk::image_filters::erode((rx, ry), inp, cr)
    } else {
        sk::image_filters::dilate((rx, ry), inp, cr)
    };
    match res {
        Some(f) => box_ptr(f),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_image_filter_new_blend(
    mode: i32,
    bg: *mut c_void,
    fg: *mut c_void,
    crop: *const FerroSkiaRect,
) -> *mut c_void {
    let b = if bg.is_null() { None } else { Some((*(bg as *const sk::ImageFilter)).clone()) };
    let f = if fg.is_null() { None } else { Some((*(fg as *const sk::ImageFilter)).clone()) };
    let cr = if crop.is_null() { sk::image_filters::CropRect::default() } else { sk::Rect::from(*crop).into() };
    match sk::image_filters::blend(blend_mode_from_u32(mode as u32), b, f, cr) {
        Some(imgf) => box_ptr(imgf),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_image_filter_new_arithmetic(
    k1: f32,
    k2: f32,
    k3: f32,
    k4: f32,
    enforce_premul: bool,
    bg: *mut c_void,
    fg: *mut c_void,
    crop: *const FerroSkiaRect,
) -> *mut c_void {
    let b = if bg.is_null() { None } else { Some((*(bg as *const sk::ImageFilter)).clone()) };
    let f = if fg.is_null() { None } else { Some((*(fg as *const sk::ImageFilter)).clone()) };
    let cr = if crop.is_null() { sk::image_filters::CropRect::default() } else { sk::Rect::from(*crop).into() };
    match sk::image_filters::arithmetic(k1, k2, k3, k4, enforce_premul, b, f, cr) {
        Some(imgf) => box_ptr(imgf),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_image_filter_new_merge(
    filters: *const *mut c_void,
    count: i32,
    crop: *const FerroSkiaRect,
) -> *mut c_void {
    if filters.is_null() || count <= 0 {
        return std::ptr::null_mut();
    }
    let slice = std::slice::from_raw_parts(filters, count as usize);
    let items: Vec<Option<sk::ImageFilter>> = slice
        .iter()
        .map(|&p| if p.is_null() { None } else { Some((*(p as *const sk::ImageFilter)).clone()) })
        .collect();
    let cr = if crop.is_null() { sk::image_filters::CropRect::default() } else { sk::Rect::from(*crop).into() };
    match sk::image_filters::merge(items, cr) {
        Some(f) => box_ptr(f),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_image_filter_new_matrix_convolution(
    kw: i32,
    kh: i32,
    kernel: *const f32,
    gain: f32,
    bias: f32,
    off_x: i32,
    off_y: i32,
    tile_mode: i32,
    convolve_alpha: bool,
    input: *mut c_void,
    crop: *const FerroSkiaRect,
) -> *mut c_void {
    if kernel.is_null() || kw <= 0 || kh <= 0 {
        return std::ptr::null_mut();
    }
    let Some(klen) = (kw as usize).checked_mul(kh as usize) else {
        return std::ptr::null_mut();
    };
    let k = std::slice::from_raw_parts(kernel, klen);
    let inp = if input.is_null() { None } else { Some((*(input as *const sk::ImageFilter)).clone()) };
    let cr = if crop.is_null() { sk::image_filters::CropRect::default() } else { sk::Rect::from(*crop).into() };
    match sk::image_filters::matrix_convolution(
        (kw, kh),
        k,
        gain,
        bias,
        (off_x, off_y),
        tile_mode_from_i32(tile_mode),
        convolve_alpha,
        inp,
        cr,
    ) {
        Some(f) => box_ptr(f),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_image_filter_new_tile(
    src: *const FerroSkiaRect,
    dst: *const FerroSkiaRect,
    input: *mut c_void,
) -> *mut c_void {
    if src.is_null() || dst.is_null() {
        return std::ptr::null_mut();
    }
    let inp = if input.is_null() { None } else { Some((*(input as *const sk::ImageFilter)).clone()) };
    match sk::image_filters::tile(sk::Rect::from(*src), sk::Rect::from(*dst), inp) {
        Some(f) => box_ptr(f),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_image_filter_new_shader(
    shader: *mut c_void,
    dither: bool,
    crop: *const FerroSkiaRect,
) -> *mut c_void {
    if shader.is_null() {
        return std::ptr::null_mut();
    }
    let s = (*(shader as *const sk::Shader)).clone();
    let cr = if crop.is_null() { sk::image_filters::CropRect::default() } else { sk::Rect::from(*crop).into() };
    let d = if dither { sk::image_filters::Dither::Yes } else { sk::image_filters::Dither::No };
    match sk::image_filters::shader_with_dither(s, d, cr) {
        Some(f) => box_ptr(f),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_image_filter_new_image(
    img: *mut c_void,
    src: *const FerroSkiaRect,
    dst: *const FerroSkiaRect,
    sampling: *const FerroSkiaSampling,
) -> *mut c_void {
    if img.is_null() {
        return std::ptr::null_mut();
    }
    let im = (*(img as *const sk::Image)).clone();
    let sr = if src.is_null() { None } else { Some(sk::Rect::from(*src)) };
    let dr = if dst.is_null() { None } else { Some(sk::Rect::from(*dst)) };
    let samp = if sampling.is_null() { sk::SamplingOptions::default() } else { (*sampling).to_sk() };
    match sk::image_filters::image(im, sr.as_ref(), dr.as_ref(), samp) {
        Some(f) => box_ptr(f),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_image_filter_new_picture(
    pic: *mut c_void,
    target: *const FerroSkiaRect,
) -> *mut c_void {
    if pic.is_null() {
        return std::ptr::null_mut();
    }
    let p = (*(pic as *const sk::Picture)).clone();
    let tr = if target.is_null() { None } else { Some(sk::Rect::from(*target)) };
    match sk::image_filters::picture(p, tr.as_ref()) {
        Some(f) => box_ptr(f),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_image_filter_new_displacement(
    x_ch: i32,
    y_ch: i32,
    scale: f32,
    disp: *mut c_void,
    color: *mut c_void,
    crop: *const FerroSkiaRect,
) -> *mut c_void {
    fn ch(v: i32) -> sk::ColorChannel {
        match v {
            0 => sk::ColorChannel::R,
            1 => sk::ColorChannel::G,
            2 => sk::ColorChannel::B,
            _ => sk::ColorChannel::A,
        }
    }
    let d = if disp.is_null() { None } else { Some((*(disp as *const sk::ImageFilter)).clone()) };
    let c = if color.is_null() { None } else { Some((*(color as *const sk::ImageFilter)).clone()) };
    let cr = if crop.is_null() { sk::image_filters::CropRect::default() } else { sk::Rect::from(*crop).into() };
    match sk::image_filters::displacement_map((ch(x_ch), ch(y_ch)), scale, d, c, cr) {
        Some(f) => box_ptr(f),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_image_filter_compute_fast_bounds(
    filter: *mut c_void,
    src: *const FerroSkiaRect,
    out_dst: *mut FerroSkiaRect,
) {
    if src.is_null() || out_dst.is_null() {
        return;
    }
    if filter.is_null() {
        *out_dst = *src;
        return;
    }
    let f = &*(filter as *const sk::ImageFilter);
    *out_dst = FerroSkiaRect::from(f.compute_fast_bounds(sk::Rect::from(*src)));
}

#[no_mangle]
#[allow(deprecated)]
pub unsafe extern "C" fn ferro_skia_mask_filter_new_shader(shader: *mut c_void) -> *mut c_void {
    if shader.is_null() {
        return std::ptr::null_mut();
    }
    let s = (*(shader as *const sk::Shader)).clone();
    box_ptr(sk::shader_mask_filter::new(s))
}

#[no_mangle]
pub extern "C" fn ferro_skia_path_effect_new_trim(start: f32, stop: f32, inverted: bool) -> *mut c_void {
    let mode = if inverted { sk::trim_path_effect::Mode::Inverted } else { sk::trim_path_effect::Mode::Normal };
    match sk::trim_path_effect::new(start, stop, mode) {
        Some(pe) => box_ptr(pe),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_effect_new_1d_path(
    path: *mut c_void,
    advance: f32,
    phase: f32,
    style: i32,
) -> *mut c_void {
    if path.is_null() {
        return std::ptr::null_mut();
    }
    let st = match style {
        1 => sk::path_1d_path_effect::Style::Rotate,
        2 => sk::path_1d_path_effect::Style::Morph,
        _ => sk::path_1d_path_effect::Style::Translate,
    };
    match sk::path_1d_path_effect::new(&*(path as *const sk::Path), advance, phase, st) {
        Some(pe) => box_ptr(pe),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_effect_new_2d_line(width: f32, m9: *const f32) -> *mut c_void {
    if m9.is_null() {
        return std::ptr::null_mut();
    }
    let mut m = [0.0f32; 9];
    std::ptr::copy_nonoverlapping(m9, m.as_mut_ptr(), 9);
    match sk::line_2d_path_effect::new(width, &matrix_from_f32_9(&m)) {
        Some(pe) => box_ptr(pe),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_path_effect_new_2d_path(m9: *const f32, path: *mut c_void) -> *mut c_void {
    if m9.is_null() || path.is_null() {
        return std::ptr::null_mut();
    }
    let mut m = [0.0f32; 9];
    std::ptr::copy_nonoverlapping(m9, m.as_mut_ptr(), 9);
    box_ptr(sk::path_2d_path_effect::new(&matrix_from_f32_9(&m), &*(path as *const sk::Path)))
}

// ================================================================================================
// ColorSpace (CICP v4, ICC, gamma, serialize/deserialize, equals, transfer_fn)
// ================================================================================================

fn cicp_primaries_from_i32(v: i32) -> Option<sk::named_primaries::CicpId> {
    use sk::named_primaries::CicpId;
    match v {
        1 => Some(CicpId::Rec709),
        4 => Some(CicpId::Rec470SystemM),
        5 => Some(CicpId::Rec470SystemBG),
        6 => Some(CicpId::Rec601),
        7 => Some(CicpId::SMPTE_ST_240),
        8 => Some(CicpId::GenericFilm),
        9 => Some(CicpId::Rec2020),
        10 => Some(CicpId::SMPTE_ST_428_1),
        11 => Some(CicpId::SMPTE_RP_431_2),
        12 => Some(CicpId::SMPTE_EG_432_1),
        22 => Some(CicpId::ITU_T_H273_Value22),
        _ => None,
    }
}

fn cicp_transfer_from_i32(v: i32) -> Option<sk::named_transfer_fn::CicpId> {
    use sk::named_transfer_fn::CicpId;
    match v {
        1 => Some(CicpId::Rec709),
        4 => Some(CicpId::Rec470SystemM),
        5 => Some(CicpId::Rec470SystemBG),
        6 => Some(CicpId::Rec601),
        7 => Some(CicpId::SMPTE_ST_240),
        8 => Some(CicpId::Linear),
        11 => Some(CicpId::IEC61966_2_4),
        13 => Some(CicpId::IEC61966_2_1),
        14 => Some(CicpId::Rec2020_10bit),
        15 => Some(CicpId::Rec2020_12bit),
        16 => Some(CicpId::PQ),
        17 => Some(CicpId::SMPTE_ST_428_1),
        18 => Some(CicpId::HLG),
        _ => None,
    }
}

#[no_mangle]
pub extern "C" fn ferro_skia_color_space_new_cicp(primaries: i32, transfer_fn: i32) -> *mut c_void {
    let (Some(p), Some(t)) = (cicp_primaries_from_i32(primaries), cicp_transfer_from_i32(transfer_fn)) else {
        return std::ptr::null_mut();
    };
    match sk::ColorSpace::new_cicp(p, t) {
        Some(cs) => box_ptr(cs),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_color_space_new_icc(data: *const u8, len: usize) -> *mut c_void {
    if data.is_null() || len == 0 {
        return std::ptr::null_mut();
    }
    let slice = std::slice::from_raw_parts(data, len);
    match sk::ColorSpace::new_icc(slice) {
        Some(cs) => box_ptr(cs),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_color_space_is_srgb(cs: *mut c_void) -> bool {
    if cs.is_null() {
        return false;
    }
    (*(cs as *const sk::ColorSpace)).is_srgb()
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_color_space_to_linear_gamma(cs: *mut c_void) -> *mut c_void {
    if cs.is_null() {
        return std::ptr::null_mut();
    }
    box_ptr((*(cs as *const sk::ColorSpace)).with_linear_gamma())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_color_space_to_srgb_gamma(cs: *mut c_void) -> *mut c_void {
    if cs.is_null() {
        return std::ptr::null_mut();
    }
    box_ptr((*(cs as *const sk::ColorSpace)).with_srgb_gamma())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_color_space_equals(a: *mut c_void, b: *mut c_void) -> bool {
    if a == b {
        return true;
    }
    if a.is_null() || b.is_null() {
        return false;
    }
    (*(a as *const sk::ColorSpace)) == (*(b as *const sk::ColorSpace))
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_color_space_serialize(cs: *mut c_void) -> *mut c_void {
    if cs.is_null() {
        return std::ptr::null_mut();
    }
    box_ptr((*(cs as *const sk::ColorSpace)).serialize())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_color_space_deserialize(data: *const u8, len: usize) -> *mut c_void {
    if data.is_null() || len == 0 {
        return std::ptr::null_mut();
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let slice = std::slice::from_raw_parts(data, len);
        box_ptr(sk::ColorSpace::deserialize(sk::Data::new_copy(slice)))
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_color_space_transfer_fn(
    cs: *mut c_void,
    out_fn: *mut FerroSkiaTransferFn,
) -> bool {
    if cs.is_null() || out_fn.is_null() {
        return false;
    }
    let tf = (*(cs as *const sk::ColorSpace)).transfer_fn();
    *out_fn = FerroSkiaTransferFn {
        g: tf.g,
        a: tf.a,
        b: tf.b,
        c: tf.c,
        d: tf.d,
        e: tf.e,
        f: tf.f,
    };
    true
}

// ================================================================================================
// Variable Fonts, Typeface tables, Font::get_path, TextBlobBuilder runs
// ================================================================================================

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_typeface_clone_with_args(
    tf: *mut c_void,
    collection_index: i32,
    coords: *const FerroSkiaVariationCoord,
    coord_count: i32,
    palette_index: i32,
    overrides: *const FerroSkiaPaletteOverride,
    override_count: i32,
) -> *mut c_void {
    if tf.is_null() {
        return std::ptr::null_mut();
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let face = &*(tf as *const sk::Typeface);
        let sk_coords: Vec<sk::font_arguments::variation_position::Coordinate> =
            if !coords.is_null() && coord_count > 0 {
                std::slice::from_raw_parts(coords, coord_count as usize)
                    .iter()
                    .map(|c| sk::font_arguments::variation_position::Coordinate {
                        axis: sk::FourByteTag::new(c.axis),
                        value: c.value,
                    })
                    .collect()
            } else {
                Vec::new()
            };
        let sk_overrides: Vec<sk::font_arguments::palette::Override> =
            if !overrides.is_null() && override_count > 0 {
                std::slice::from_raw_parts(overrides, override_count as usize)
                    .iter()
                    .map(|o| sk::font_arguments::palette::Override {
                        index: o.index,
                        color: sk::Color::new(o.color),
                    })
                    .collect()
            } else {
                Vec::new()
            };
        let mut args = sk::FontArguments::new();
        if collection_index >= 0 {
            args.set_collection_index(collection_index as usize);
        }
        if !sk_coords.is_empty() {
            args = args.set_variation_design_position(sk::font_arguments::VariationPosition {
                coordinates: &sk_coords,
            });
        }
        if palette_index >= 0 || !sk_overrides.is_empty() {
            args = args.set_palette(sk::font_arguments::Palette {
                index: palette_index.max(0),
                overrides: &sk_overrides,
            });
        }
        match face.clone_with_arguments(&args) {
            Some(cloned) => box_ptr(cloned),
            None => std::ptr::null_mut(),
        }
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_typeface_variation_params(
    tf: *mut c_void,
    out_axes: *mut FerroSkiaVariationAxis,
    cap: i32,
) -> i32 {
    if tf.is_null() {
        return -1;
    }
    let Some(params) = (*(tf as *const sk::Typeface)).variation_design_parameters() else {
        return -1;
    };
    if !out_axes.is_null() && cap > 0 {
        let n = params.len().min(cap as usize);
        let dst = std::slice::from_raw_parts_mut(out_axes, n);
        for (d, s) in dst.iter_mut().zip(params.iter()) {
            *d = FerroSkiaVariationAxis {
                tag: *s.tag,
                min: s.min,
                def: s.def,
                max: s.max,
                hidden: u8::from(s.is_hidden()),
                _pad0: 0,
                _pad1: 0,
                _pad2: 0,
            };
        }
    }
    params.len() as i32
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_typeface_variation_position(
    tf: *mut c_void,
    out_coords: *mut FerroSkiaVariationCoord,
    cap: i32,
) -> i32 {
    if tf.is_null() {
        return -1;
    }
    let Some(pos) = (*(tf as *const sk::Typeface)).variation_design_position() else {
        return -1;
    };
    if !out_coords.is_null() && cap > 0 {
        let n = pos.len().min(cap as usize);
        let dst = std::slice::from_raw_parts_mut(out_coords, n);
        for (d, s) in dst.iter_mut().zip(pos.iter()) {
            *d = FerroSkiaVariationCoord { axis: *s.axis, value: s.value };
        }
    }
    pos.len() as i32
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_typeface_is_fixed_pitch(tf: *mut c_void) -> bool {
    if tf.is_null() {
        return false;
    }
    (*(tf as *const sk::Typeface)).is_fixed_pitch()
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_typeface_table_tags(
    tf: *mut c_void,
    out_tags: *mut u32,
    cap: i32,
) -> i32 {
    if tf.is_null() {
        return 0;
    }
    let Some(tags) = (*(tf as *const sk::Typeface)).read_table_tags() else {
        return 0;
    };
    if !out_tags.is_null() && cap > 0 {
        let n = tags.len().min(cap as usize);
        let dst = std::slice::from_raw_parts_mut(out_tags, n);
        for (d, &t) in dst.iter_mut().zip(tags.iter()) {
            *d = t;
        }
    }
    tags.len() as i32
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_typeface_get_table_size(tf: *mut c_void, tag: u32) -> usize {
    if tf.is_null() {
        return 0;
    }
    (*(tf as *const sk::Typeface)).get_table_size(tag).unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_typeface_get_table_data(
    tf: *mut c_void,
    tag: u32,
    out_buf: *mut u8,
    cap: usize,
) -> usize {
    if tf.is_null() || out_buf.is_null() || cap == 0 {
        return 0;
    }
    let slice = std::slice::from_raw_parts_mut(out_buf, cap);
    (*(tf as *const sk::Typeface)).get_table_data(tag, slice)
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_font_get_glyph_path(font: *mut c_void, glyph: u16) -> *mut c_void {
    if font.is_null() {
        return std::ptr::null_mut();
    }
    match (*(font as *const sk::Font)).get_path(glyph) {
        Some(p) => box_ptr(p),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_text_blob_create_from_glyphs_pos(
    font: *mut c_void,
    glyphs: *const u16,
    positions_xy: *const f32,
    count: i32,
) -> *mut c_void {
    if font.is_null() || glyphs.is_null() || count <= 0 {
        return std::ptr::null_mut();
    }
    let f = &*(font as *const sk::Font);
    let n = count as usize;
    let gs = std::slice::from_raw_parts(glyphs, n);
    let mut b = sk::TextBlobBuilder::new();
    if positions_xy.is_null() {
        let dst = b.alloc_run(f, n, (0.0, 0.0), None);
        dst.copy_from_slice(gs);
    } else {
        let pts = std::slice::from_raw_parts(positions_xy.cast::<sk::Point>(), n);
        let (dg, dp) = b.alloc_run_pos(f, n, None);
        dg.copy_from_slice(gs);
        dp.copy_from_slice(pts);
    }
    match b.make() {
        Some(blob) => box_ptr(blob),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_text_blob_create_from_glyphs_hpos(
    font: *mut c_void,
    glyphs: *const u16,
    xpos: *const f32,
    y: f32,
    count: i32,
) -> *mut c_void {
    if font.is_null() || glyphs.is_null() || xpos.is_null() || count <= 0 {
        return std::ptr::null_mut();
    }
    let f = &*(font as *const sk::Font);
    let n = count as usize;
    let mut b = sk::TextBlobBuilder::new();
    let (dg, dx) = b.alloc_run_pos_h(f, n, y, None);
    dg.copy_from_slice(std::slice::from_raw_parts(glyphs, n));
    dx.copy_from_slice(std::slice::from_raw_parts(xpos, n));
    match b.make() {
        Some(blob) => box_ptr(blob),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_text_blob_create_from_glyphs_rsxform(
    font: *mut c_void,
    glyphs: *const u16,
    xforms_f32_4: *const f32,
    count: i32,
) -> *mut c_void {
    if font.is_null() || glyphs.is_null() || xforms_f32_4.is_null() || count <= 0 {
        return std::ptr::null_mut();
    }
    let f = &*(font as *const sk::Font);
    let n = count as usize;
    let mut b = sk::TextBlobBuilder::new();
    let (dg, dt) = b.alloc_run_rsxform(f, n);
    dg.copy_from_slice(std::slice::from_raw_parts(glyphs, n));
    let raw = std::slice::from_raw_parts(xforms_f32_4, n * 4);
    for (i, slot) in dt.iter_mut().enumerate() {
        *slot = sk::RSXform::new(raw[i * 4], raw[i * 4 + 1], (raw[i * 4 + 2], raw[i * 4 + 3]));
    }
    match b.make() {
        Some(blob) => box_ptr(blob),
        None => std::ptr::null_mut(),
    }
}

// ================================================================================================
// Codec (Header-only bounds decode + multi-frame + scaled dimensions + direct pixel decode)
// ================================================================================================

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_codec_from_data(bytes: *const u8, len: usize) -> *mut c_void {
    if bytes.is_null() || len == 0 {
        return std::ptr::null_mut();
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let data = sk::Data::new_copy(std::slice::from_raw_parts(bytes, len));
        match sk::Codec::from_data(data) {
            Some(c) => box_ptr(c),
            None => std::ptr::null_mut(),
        }
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_codec_destroy(codec: *mut c_void) {
    drop_ptr::<sk::Codec>(codec);
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_codec_get_info(
    codec: *mut c_void,
    out_info: *mut FerroSkiaImageInfo,
) -> bool {
    if codec.is_null() || out_info.is_null() {
        return false;
    }
    let info = (*(codec as *const sk::Codec)).info();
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
pub unsafe extern "C" fn ferro_skia_codec_get_origin(codec: *mut c_void) -> i32 {
    if codec.is_null() {
        return 1;
    }
    encoded_origin_to_i32((*(codec as *const sk::Codec)).origin())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_codec_get_encoded_format(codec: *mut c_void) -> i32 {
    if codec.is_null() {
        return 4;
    }
    encoded_format_to_i32((*(codec as *const sk::Codec)).encoded_format())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_codec_get_frame_count(codec: *mut c_void) -> i32 {
    if codec.is_null() {
        return 0;
    }
    (*(codec as *mut sk::Codec)).get_frame_count() as i32
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_codec_get_repetition_count(codec: *mut c_void) -> i32 {
    if codec.is_null() {
        return 0;
    }
    match (*(codec as *mut sk::Codec)).get_repetition_count() {
        Some(n) => n as i32,
        None => -1,
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_codec_get_scaled_dimensions(
    codec: *mut c_void,
    scale: f32,
    out_w: *mut i32,
    out_h: *mut i32,
) {
    if codec.is_null() {
        return;
    }
    let sz = (*(codec as *const sk::Codec)).get_scaled_dimensions(scale);
    if !out_w.is_null() { *out_w = sz.width; }
    if !out_h.is_null() { *out_h = sz.height; }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_codec_get_pixels(
    codec: *mut c_void,
    dst_info: *const FerroSkiaImageInfo,
    dst_pixels: *mut u8,
    dst_row_bytes: usize,
    frame_index: i32,
) -> i32 {
    if codec.is_null() || dst_info.is_null() || dst_pixels.is_null() || dst_row_bytes == 0 {
        return 6; // InvalidParameters
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let info = image_info_from_c(&*dst_info);
        let Some(total) = checked_pixel_bytes(&info, dst_row_bytes) else {
            return 6;
        };
        let slice = std::slice::from_raw_parts_mut(dst_pixels, total);
        let c = &mut *(codec as *mut sk::Codec);
        let opts = if frame_index > 0 {
            Some(sk::codec::Options {
                zero_initialized: sk::codec::ZeroInitialized::No,
                subset: None,
                frame_index: frame_index as usize,
                prior_frame: None,
                max_decode_memory: None,
            })
        } else {
            None
        };
        match c.get_pixels_with_options(&info, slice, dst_row_bytes, opts.as_ref()) {
            sk::codec::Result::Success => 0,
            sk::codec::Result::IncompleteInput => 1,
            sk::codec::Result::ErrorInInput => 2,
            sk::codec::Result::InvalidConversion => 3,
            sk::codec::Result::InvalidScale => 4,
            sk::codec::Result::InvalidParameters => 5,
            sk::codec::Result::InvalidInput => 6,
            sk::codec::Result::CouldNotRewind => 7,
            sk::codec::Result::InternalError => 8,
            sk::codec::Result::Unimplemented => 9,
            sk::codec::Result::OutOfMemory => 10,
        }
    }))
    .unwrap_or(8)
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_codec_decode_bounds(
    bytes: *const u8,
    len: usize,
    out_info: *mut FerroSkiaImageInfo,
) -> bool {
    if bytes.is_null() || len == 0 || out_info.is_null() {
        return false;
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let data = sk::Data::new_copy(std::slice::from_raw_parts(bytes, len));
        let Some(codec) = sk::Codec::from_data(data) else {
            return false;
        };
        let info = codec.info();
        *out_info = FerroSkiaImageInfo {
            width: info.width(),
            height: info.height(),
            color_type: color_type_to_i32(info.color_type()),
            alpha_type: alpha_type_to_i32(info.alpha_type()),
            color_space: std::ptr::null_mut(),
        };
        true
    }))
    .unwrap_or(false)
}

// ================================================================================================
// Direct Pixmap Operations (ReadPixels, ScalePixels, Encode PNG/JPEG/WEBP)
// ================================================================================================

/// Minimal RFC 9649 lossless WebP (RIFF/WEBP/VP8L) encoder used when `skia-safe`
/// was compiled without `webp-encode` (default prebuilt archive mode).
/// Produces 100% standards-compliant lossless RGBA WebP bitstreams.
fn encode_vp8l_lossless(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    if width == 0 || height == 0 || width > 16384 || height > 16384 {
        return Vec::new();
    }
    // Bit writer (LSB-first per RFC 9649 §3)
    struct BitWriter {
        buf: Vec<u8>,
        acc: u64,
        bits: u32,
    }
    impl BitWriter {
        fn new() -> Self {
            Self { buf: Vec::new(), acc: 0, bits: 0 }
        }
        #[inline]
        fn put(&mut self, val: u64, n: u32) {
            self.acc |= (val & ((1u64 << n) - 1)) << self.bits;
            self.bits += n;
            while self.bits >= 8 {
                self.buf.push((self.acc & 0xFF) as u8);
                self.acc >>= 8;
                self.bits -= 8;
            }
        }
        fn finish(mut self) -> Vec<u8> {
            if self.bits > 0 {
                self.buf.push((self.acc & 0xFF) as u8);
            }
            self.buf
        }
    }

    let mut bw = BitWriter::new();
    // VP8L signature byte 0x2F
    bw.put(0x2F, 8);
    // 14-bit width-1, 14-bit height-1, 1-bit alpha_is_used=1, 3-bit version=0
    bw.put((width - 1) as u64, 14);
    bw.put((height - 1) as u64, 14);
    bw.put(1, 1);
    bw.put(0, 3);
    // 0 transforms
    bw.put(0, 1);
    // No color cache
    bw.put(0, 1);
    // No meta prefix codes
    bw.put(0, 1);

    // Emit 5 flat 8-bit prefix code tables (normal code length coding with all 256 symbols len=8,
    // except symbol group 0 which has 256+24=280 symbols -> 256 literal green symbols len=8;
    // distance table = single symbol 0).
    fn write_flat_8bit_table(bw: &mut BitWriter, num_symbols: usize) {
        // use_simple_code = 0
        bw.put(0, 1);
        // code length code order: [17,18,0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16]
        // We need code-length symbols: 8 (at idx 10) and 0 (at idx 2) -> num_code_lengths = 11 => value = 11 - 4 = 7
        bw.put(7, 4);
        // 11 3-bit code-length code lengths: idx 2 (sym 0) = 1 bit (code 0), idx 10 (sym 8) = 1 bit (code 1), rest = 0
        for i in 0..11 {
            let cl = if i == 2 || i == 10 { 1 } else { 0 };
            bw.put(cl, 3);
        }
        // max_symbol_flag = 0 (decode all num_symbols)
        bw.put(0, 1);
        // Emit 256 symbols of length 8 (bit '1'), remaining symbols length 0 (bit '0')
        for s in 0..num_symbols {
            bw.put(if s < 256 { 1 } else { 0 }, 1);
        }
    }

    // Group 0: Green (256 literals + 24 length codes = 280)
    write_flat_8bit_table(&mut bw, 280);
    // Group 1: Red (256)
    write_flat_8bit_table(&mut bw, 256);
    // Group 2: Blue (256)
    write_flat_8bit_table(&mut bw, 256);
    // Group 3: Alpha (256)
    write_flat_8bit_table(&mut bw, 256);
    // Group 4: Distance (simple 1-symbol code = 0)
    bw.put(1, 1); // simple code
    bw.put(0, 1); // 1 symbol
    bw.put(0, 1); // 1-bit symbol
    bw.put(0, 1); // symbol = 0

    // In canonical Huffman with 256 symbols all of length 8, symbol s has code bit_reverse_8(s).
    for px in rgba.as_chunks::<4>().0 {
        let r = px[0].reverse_bits() as u64;
        let g = px[1].reverse_bits() as u64;
        let b = px[2].reverse_bits() as u64;
        let a = px[3].reverse_bits() as u64;
        bw.put(g, 8);
        bw.put(r, 8);
        bw.put(b, 8);
        bw.put(a, 8);
    }

    let vp8l = bw.finish();
    let pad = vp8l.len() & 1;
    let riff_payload = 4 + 8 + vp8l.len() + pad;
    let mut out = Vec::with_capacity(8 + riff_payload);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(riff_payload as u32).to_le_bytes());
    out.extend_from_slice(b"WEBP");
    out.extend_from_slice(b"VP8L");
    out.extend_from_slice(&(vp8l.len() as u32).to_le_bytes());
    out.extend_from_slice(&vp8l);
    if pad == 1 {
        out.push(0);
    }
    out
}

pub(crate) fn encode_pixmap_to_data(pm: &sk::Pixmap, format: i32, quality: i32) -> Option<sk::Data> {
    let q = quality.clamp(0, 100) as u32;
    match format {
        4 => {
            // PNG
            let mut buf = Vec::new();
            let opts = sk::png_encoder::Options::default();
            if sk::png_encoder::encode(pm, &mut buf, &opts) {
                Some(sk::Data::new_copy(&buf))
            } else {
                None
            }
        }
        3 => {
            // JPEG
            let mut buf = Vec::new();
            let opts = sk::jpeg_encoder::Options { quality: q, ..Default::default() };
            if sk::jpeg_encoder::encode(pm, &mut buf, &opts) {
                Some(sk::Data::new_copy(&buf))
            } else {
                None
            }
        }
        6 => {
            // WEBP
            #[cfg(feature = "webp")]
            {
                let mut buf = Vec::new();
                let mut opts = sk::webp_encoder::Options::default();
                opts.quality = q as f32;
                if q >= 100 {
                    opts.compression = sk::webp_encoder::Compression::Lossless;
                }
                if sk::webp_encoder::encode(pm, &mut buf, &opts) {
                    return Some(sk::Data::new_copy(&buf));
                }
            }
            // Standards-compliant RFC 9649 lossless WebP fallback (works without libwebp!)
            let w = pm.width();
            let h = pm.height();
            if w <= 0 || h <= 0 {
                return None;
            }
            let rgba_info = sk::ImageInfo::new(
                (w, h),
                sk::ColorType::RGBA8888,
                sk::AlphaType::Unpremul,
                pm.color_space(),
            );
            let mut rgba = vec![0u8; (w as usize) * (h as usize) * 4];
            if !pm.read_pixels(&rgba_info, &mut rgba, (w as usize) * 4, (0, 0)) {
                return None;
            }
            let encoded = encode_vp8l_lossless(w as u32, h as u32, &rgba);
            if encoded.is_empty() { None } else { Some(sk::Data::new_copy(&encoded)) }
        }
        _ => None,
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_pixmap_read_pixels(
    src_info: *const FerroSkiaImageInfo,
    src_pixels: *const u8,
    src_row_bytes: usize,
    dst_info: *const FerroSkiaImageInfo,
    dst_pixels: *mut u8,
    dst_row_bytes: usize,
    src_x: i32,
    src_y: i32,
) -> bool {
    if src_info.is_null()
        || src_pixels.is_null()
        || dst_info.is_null()
        || dst_pixels.is_null()
        || src_row_bytes == 0
        || dst_row_bytes == 0
    {
        return false;
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let s_info = image_info_from_c(&*src_info);
        let d_info = image_info_from_c(&*dst_info);
        let (Some(s_total), Some(d_total)) = (
            checked_pixel_bytes(&s_info, src_row_bytes),
            checked_pixel_bytes(&d_info, dst_row_bytes),
        ) else {
            return false;
        };
        // Only `&self` read_pixels is invoked on `pm`; Skia does not mutate source pixels.
        let src_slice = std::slice::from_raw_parts_mut(src_pixels as *mut u8, s_total);
        let Some(pm) = sk::Pixmap::new(&s_info, src_slice, src_row_bytes) else {
            return false;
        };
        let dst = std::slice::from_raw_parts_mut(dst_pixels, d_total);
        pm.read_pixels(&d_info, dst, dst_row_bytes, (src_x, src_y))
    }))
    .unwrap_or(false)
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_pixmap_scale_pixels(
    src_info: *const FerroSkiaImageInfo,
    src_pixels: *const u8,
    src_row_bytes: usize,
    dst_info: *const FerroSkiaImageInfo,
    dst_pixels: *mut u8,
    dst_row_bytes: usize,
    sampling: *const FerroSkiaSampling,
) -> bool {
    if src_info.is_null()
        || src_pixels.is_null()
        || dst_info.is_null()
        || dst_pixels.is_null()
        || src_row_bytes == 0
        || dst_row_bytes == 0
    {
        return false;
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let s_info = image_info_from_c(&*src_info);
        let d_info = image_info_from_c(&*dst_info);
        let (Some(s_total), Some(d_total)) = (
            checked_pixel_bytes(&s_info, src_row_bytes),
            checked_pixel_bytes(&d_info, dst_row_bytes),
        ) else {
            return false;
        };
        let src_slice = std::slice::from_raw_parts_mut(src_pixels as *mut u8, s_total);
        let dst_slice = std::slice::from_raw_parts_mut(dst_pixels, d_total);
        let (Some(spm), Some(mut dpm)) = (
            sk::Pixmap::new(&s_info, src_slice, src_row_bytes),
            sk::Pixmap::new(&d_info, dst_slice, dst_row_bytes),
        ) else {
            return false;
        };
        let samp = if sampling.is_null() {
            sk::SamplingOptions::new(sk::FilterMode::Linear, sk::MipmapMode::None)
        } else {
            (*sampling).to_sk()
        };
        spm.scale_pixels(&mut dpm, samp)
    }))
    .unwrap_or(false)
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_pixmap_encode(
    info: *const FerroSkiaImageInfo,
    pixels: *const u8,
    row_bytes: usize,
    format: i32,
    quality: i32,
) -> *mut c_void {
    if info.is_null() || pixels.is_null() || row_bytes == 0 {
        return std::ptr::null_mut();
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let sk_info = image_info_from_c(&*info);
        let Some(total) = checked_pixel_bytes(&sk_info, row_bytes) else {
            return std::ptr::null_mut();
        };
        let src_slice = std::slice::from_raw_parts_mut(pixels as *mut u8, total);
        let Some(pm) = sk::Pixmap::new(&sk_info, src_slice, row_bytes) else {
            return std::ptr::null_mut();
        };
        match encode_pixmap_to_data(&pm, format, quality) {
            Some(d) => box_ptr(d),
            None => std::ptr::null_mut(),
        }
    }))
    .unwrap_or(std::ptr::null_mut())
}

// ================================================================================================
// PDF Document (sk::pdf::new_document over heap-pinned Vec<u8> + Metadata)
// ================================================================================================

enum PdfState {
    Open(sk::Document<'static, sk::document::state::Open>),
    OnPage(sk::Document<'static, sk::document::state::OnPage>),
    Closed,
}

struct PdfDocHandle {
    state: PdfState,
    /// Heap-pinned output buffer borrowed by `Document<'static>`.
    /// Always dropped AFTER `state` via explicit `Drop`.
    buf: *mut Vec<u8>,
    /// Heap-pinned PDF metadata borrowed by `Document<'static>`.
    /// Always dropped AFTER `state` via explicit `Drop`.
    meta: *mut sk::pdf::Metadata<'static>,
}

impl Drop for PdfDocHandle {
    fn drop(&mut self) {
        // Ensure Skia Document is dropped BEFORE freeing the underlying writer & metadata!
        self.state = PdfState::Closed;
        if !self.meta.is_null() {
            unsafe {
                drop(Box::from_raw(self.meta));
            }
            self.meta = std::ptr::null_mut();
        }
        if !self.buf.is_null() {
            unsafe {
                drop(Box::from_raw(self.buf));
            }
            self.buf = std::ptr::null_mut();
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_document_pdf_new(
    title: *const c_char,
    author: *const c_char,
    dpi: f32,
) -> *mut c_void {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let buf_ptr = Box::into_raw(Box::new(Vec::<u8>::with_capacity(4096)));
        let writer: &'static mut Vec<u8> = &mut *buf_ptr;
        let mut meta = sk::pdf::Metadata::default();
        if !title.is_null() {
            meta.title = utf8_slice(title, -1).to_owned();
        }
        if !author.is_null() {
            meta.author = utf8_slice(author, -1).to_owned();
        }
        if dpi > 0.0 {
            meta.raster_dpi = Some(dpi);
        }
        let meta_ptr = Box::into_raw(Box::new(meta));
        let meta_ref: &'static sk::pdf::Metadata<'static> = &*meta_ptr;
        let doc = sk::pdf::new_document(writer, Some(meta_ref));
        box_ptr(PdfDocHandle { state: PdfState::Open(doc), buf: buf_ptr, meta: meta_ptr })
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_document_begin_page(
    doc: *mut c_void,
    width: f32,
    height: f32,
    content: *const FerroSkiaRect,
) -> *mut c_void {
    if doc.is_null() || width <= 0.0 || height <= 0.0 {
        return std::ptr::null_mut();
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let h = &mut *(doc as *mut PdfDocHandle);
        let prev = std::mem::replace(&mut h.state, PdfState::Closed);
        let open_doc = match prev {
            PdfState::Open(d) => d,
            PdfState::OnPage(d) => d.end_page(),
            PdfState::Closed => return std::ptr::null_mut(),
        };
        let crect = if content.is_null() { None } else { Some(sk::Rect::from(*content)) };
        let mut on_page = open_doc.begin_page((width, height), crect.as_ref());
        let canvas_ptr = on_page.canvas() as *const sk::Canvas as *mut c_void;
        h.state = PdfState::OnPage(on_page);
        canvas_ptr
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_document_end_page(doc: *mut c_void) {
    if doc.is_null() {
        return;
    }
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let h = &mut *(doc as *mut PdfDocHandle);
        let prev = std::mem::replace(&mut h.state, PdfState::Closed);
        h.state = match prev {
            PdfState::OnPage(d) => PdfState::Open(d.end_page()),
            other => other,
        };
    }));
}

/// Closes the PDF document and returns an owned `*mut sk::Data` containing the
/// finalized PDF bytes (or null on failure).
#[no_mangle]
pub unsafe extern "C" fn ferro_skia_document_close(doc: *mut c_void) -> *mut c_void {
    if doc.is_null() {
        return std::ptr::null_mut();
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let h = &mut *(doc as *mut PdfDocHandle);
        let prev = std::mem::replace(&mut h.state, PdfState::Closed);
        match prev {
            PdfState::Open(d) => d.close(),
            PdfState::OnPage(d) => d.end_page().close(),
            PdfState::Closed => {}
        }
        if h.buf.is_null() {
            return std::ptr::null_mut();
        }
        let bytes = &*h.buf;
        box_ptr(sk::Data::new_copy(bytes))
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_document_abort(doc: *mut c_void) {
    if doc.is_null() {
        return;
    }
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let h = &mut *(doc as *mut PdfDocHandle);
        let prev = std::mem::replace(&mut h.state, PdfState::Closed);
        match prev {
            PdfState::Open(d) => d.abort(),
            PdfState::OnPage(d) => d.end_page().abort(),
            PdfState::Closed => {}
        }
    }));
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_document_destroy(doc: *mut c_void) {
    drop_ptr::<PdfDocHandle>(doc);
}

// ================================================================================================
// Data, Image, Surface, Canvas, Picture, and SKGraphics extras
// ================================================================================================

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_data_subset(
    data: *mut c_void,
    offset: usize,
    length: usize,
) -> *mut c_void {
    if data.is_null() {
        return std::ptr::null_mut();
    }
    let d = &*(data as *const sk::Data);
    let total = d.len();
    if offset >= total {
        return box_ptr(sk::Data::new_empty());
    }
    let clamped = length.min(total - offset);
    box_ptr(sk::Data::new_subset(d, offset, clamped))
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_surface_draw(
    surface: *mut c_void,
    canvas: *mut c_void,
    x: f32,
    y: f32,
    sampling: *const FerroSkiaSampling,
    paint: *mut c_void,
) {
    if surface.is_null() || canvas.is_null() {
        return;
    }
    let s = &mut *(surface as *mut sk::Surface);
    let c = &*(canvas as *const sk::Canvas);
    let samp = if sampling.is_null() { sk::SamplingOptions::default() } else { (*sampling).to_sk() };
    let p_ref = if paint.is_null() { None } else { Some(&*(paint as *const sk::Paint)) };
    s.draw(c, (x, y), samp, p_ref);
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_image_scale_pixels(
    img: *mut c_void,
    dst_info: *const FerroSkiaImageInfo,
    dst_pixels: *mut u8,
    dst_row_bytes: usize,
    sampling: *const FerroSkiaSampling,
) -> bool {
    if img.is_null() || dst_info.is_null() || dst_pixels.is_null() || dst_row_bytes == 0 {
        return false;
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let info = image_info_from_c(&*dst_info);
        let Some(total) = checked_pixel_bytes(&info, dst_row_bytes) else {
            return false;
        };
        let dst_slice = std::slice::from_raw_parts_mut(dst_pixels, total);
        let Some(dst) = sk::Pixmap::new(&info, dst_slice, dst_row_bytes) else {
            return false;
        };
        let samp = if sampling.is_null() {
            sk::SamplingOptions::new(sk::FilterMode::Linear, sk::MipmapMode::None)
        } else {
            (*sampling).to_sk()
        };
        (*(img as *const sk::Image)).scale_pixels(&dst, samp, sk::image::CachingHint::Allow)
    }))
    .unwrap_or(false)
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_image_encoded_data(img: *mut c_void) -> *mut c_void {
    if img.is_null() {
        return std::ptr::null_mut();
    }
    match (*(img as *const sk::Image)).encoded_data() {
        Some(d) => box_ptr(d),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_image_from_picture(
    pic: *mut c_void,
    width: i32,
    height: i32,
    m9: *const f32,
    paint: *mut c_void,
    cs: *mut c_void,
) -> *mut c_void {
    if pic.is_null() || width <= 0 || height <= 0 {
        return std::ptr::null_mut();
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let p = (*(pic as *const sk::Picture)).clone();
        let mat = if m9.is_null() {
            None
        } else {
            let mut m = [0.0f32; 9];
            std::ptr::copy_nonoverlapping(m9, m.as_mut_ptr(), 9);
            Some(matrix_from_f32_9(&m))
        };
        let p_ref = if paint.is_null() { None } else { Some(&*(paint as *const sk::Paint)) };
        let cspace = if cs.is_null() { None } else { Some((*(cs as *const sk::ColorSpace)).clone()) };
        match sk::images::deferred_from_picture(
            p,
            (width, height),
            mat.as_ref(),
            p_ref,
            sk::image::BitDepth::U8,
            cspace,
            None,
        ) {
            Some(im) => box_ptr(im),
            None => std::ptr::null_mut(),
        }
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_image_apply_filter(
    img: *mut c_void,
    filter: *mut c_void,
    subset: *const FerroSkiaIRect,
    clip_bounds: *const FerroSkiaIRect,
    out_subset: *mut FerroSkiaIRect,
    out_offset_x: *mut i32,
    out_offset_y: *mut i32,
) -> *mut c_void {
    if img.is_null() || filter.is_null() {
        return std::ptr::null_mut();
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let im = &*(img as *const sk::Image);
        let f = &*(filter as *const sk::ImageFilter);
        let full = sk::IRect::from_wh(im.width(), im.height());
        let sub = if subset.is_null() { full } else { sk::IRect::from(*subset) };
        let clip = if clip_bounds.is_null() { full } else { sk::IRect::from(*clip_bounds) };
        let (mut out_sub, mut off) = (sk::IRect::default(), sk::IPoint::default());
        match crate::members::filtered(im, f, &sub, &clip, &mut out_sub, &mut off) {
            Some(filtered) => {
                if !out_subset.is_null() {
                    *out_subset = FerroSkiaIRect::from(out_sub);
                }
                if !out_offset_x.is_null() { *out_offset_x = off.x; }
                if !out_offset_y.is_null() { *out_offset_y = off.y; }
                box_ptr(filtered)
            }
            None => std::ptr::null_mut(),
        }
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_picture_serialize(pic: *mut c_void) -> *mut c_void {
    if pic.is_null() {
        return std::ptr::null_mut();
    }
    box_ptr((*(pic as *const sk::Picture)).serialize())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_picture_deserialize(bytes: *const u8, len: usize) -> *mut c_void {
    if bytes.is_null() || len == 0 {
        return std::ptr::null_mut();
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let slice = std::slice::from_raw_parts(bytes, len);
        match sk::Picture::from_bytes(slice) {
            Some(p) => box_ptr(p),
            None => std::ptr::null_mut(),
        }
    }))
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_picture_to_shader(
    pic: *mut c_void,
    tmx: i32,
    tmy: i32,
    filter_mode: i32,
    local_m9: *const f32,
    tile: *const FerroSkiaRect,
) -> *mut c_void {
    if pic.is_null() {
        return std::ptr::null_mut();
    }
    let p = &*(pic as *const sk::Picture);
    let fm = if filter_mode == 1 { sk::FilterMode::Linear } else { sk::FilterMode::Nearest };
    let lm = if local_m9.is_null() {
        None
    } else {
        let mut m = [0.0f32; 9];
        std::ptr::copy_nonoverlapping(local_m9, m.as_mut_ptr(), 9);
        Some(matrix_from_f32_9(&m))
    };
    let tr = if tile.is_null() { None } else { Some(sk::Rect::from(*tile)) };
    box_ptr(p.to_shader(
        (tile_mode_from_i32(tmx), tile_mode_from_i32(tmy)),
        fm,
        lm.as_ref(),
        tr.as_ref(),
    ))
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_picture_approx_bytes(pic: *mut c_void) -> usize {
    if pic.is_null() {
        return 0;
    }
    (*(pic as *const sk::Picture)).approximate_bytes_used()
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_picture_approx_ops(pic: *mut c_void, nested: bool) -> i32 {
    if pic.is_null() {
        return 0;
    }
    (*(pic as *const sk::Picture)).approximate_op_count_nested(nested) as i32
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_canvas_is_clip_empty(canvas: *mut c_void) -> bool {
    if canvas.is_null() {
        return true;
    }
    (*(canvas as *const sk::Canvas)).is_clip_empty()
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_canvas_is_clip_rect(canvas: *mut c_void) -> bool {
    if canvas.is_null() {
        return false;
    }
    (*(canvas as *const sk::Canvas)).is_clip_rect()
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_canvas_draw_atlas(
    canvas: *mut c_void,
    atlas: *mut c_void,
    xforms_f32_4: *const f32,
    rects: *const FerroSkiaRect,
    colors: *const u32,
    count: i32,
    blend_mode: i32,
    sampling: *const FerroSkiaSampling,
    cull_rect: *const FerroSkiaRect,
    paint: *mut c_void,
) {
    if canvas.is_null() || atlas.is_null() || xforms_f32_4.is_null() || rects.is_null() || count <= 0 {
        return;
    }
    let n = count as usize;
    let raw_xf = std::slice::from_raw_parts(xforms_f32_4, n * 4);
    let mut xfs = Vec::with_capacity(n);
    for i in 0..n {
        xfs.push(sk::RSXform::new(
            raw_xf[i * 4],
            raw_xf[i * 4 + 1],
            (raw_xf[i * 4 + 2], raw_xf[i * 4 + 3]),
        ));
    }
    let raw_r = std::slice::from_raw_parts(rects, n);
    let sk_rects: Vec<sk::Rect> = raw_r.iter().map(|&r| sk::Rect::from(r)).collect();
    let sk_cols: Option<Vec<sk::Color>> = if colors.is_null() {
        None
    } else {
        Some(std::slice::from_raw_parts(colors, n).iter().map(|&c| sk::Color::new(c)).collect())
    };
    let samp = if sampling.is_null() { sk::SamplingOptions::default() } else { (*sampling).to_sk() };
    let cull = if cull_rect.is_null() { None } else { Some(sk::Rect::from(*cull_rect)) };
    let p_ref = if paint.is_null() { None } else { Some(&*(paint as *const sk::Paint)) };
    (*(canvas as *const sk::Canvas)).draw_atlas(
        &*(atlas as *const sk::Image),
        &xfs,
        &sk_rects,
        sk_cols.as_deref(),
        blend_mode_from_u32(blend_mode as u32),
        samp,
        cull,
        p_ref,
    );
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_canvas_draw_patch(
    canvas: *mut c_void,
    cubics_xy24: *const f32,
    colors_4: *const u32,
    texs_xy8: *const f32,
    blend_mode: i32,
    paint: *mut c_void,
) {
    if canvas.is_null() || cubics_xy24.is_null() || paint.is_null() {
        return;
    }
    let raw_c = std::slice::from_raw_parts(cubics_xy24.cast::<sk::Point>(), 12);
    let mut cubics = [sk::Point::default(); 12];
    cubics.copy_from_slice(raw_c);
    let cols = if colors_4.is_null() {
        None
    } else {
        let rc = std::slice::from_raw_parts(colors_4, 4);
        Some([
            sk::Color::new(rc[0]),
            sk::Color::new(rc[1]),
            sk::Color::new(rc[2]),
            sk::Color::new(rc[3]),
        ])
    };
    let texs = if texs_xy8.is_null() {
        None
    } else {
        let rt = std::slice::from_raw_parts(texs_xy8.cast::<sk::Point>(), 4);
        Some([rt[0], rt[1], rt[2], rt[3]])
    };
    (*(canvas as *const sk::Canvas)).draw_patch(
        &cubics,
        cols.as_ref(),
        texs.as_ref(),
        blend_mode_from_u32(blend_mode as u32),
        &*(paint as *const sk::Paint),
    );
}

#[no_mangle]
pub extern "C" fn ferro_skia_graphics_purge_font_cache() {
    sk::graphics::purge_font_cache();
}

#[no_mangle]
pub extern "C" fn ferro_skia_graphics_purge_resource_cache() {
    sk::graphics::purge_resource_cache();
}

#[no_mangle]
pub extern "C" fn ferro_skia_graphics_purge_all_caches() {
    sk::graphics::purge_all_caches();
}

#[no_mangle]
pub extern "C" fn ferro_skia_graphics_font_cache_used() -> usize {
    sk::graphics::font_cache_used()
}

#[no_mangle]
pub extern "C" fn ferro_skia_graphics_font_cache_limit() -> usize {
    sk::graphics::font_cache_limit()
}

#[no_mangle]
pub extern "C" fn ferro_skia_graphics_set_font_cache_limit(bytes: usize) -> usize {
    sk::graphics::set_font_cache_limit(bytes)
}

#[no_mangle]
pub extern "C" fn ferro_skia_graphics_font_cache_count_used() -> i32 {
    sk::graphics::font_cache_count_used()
}

#[no_mangle]
pub extern "C" fn ferro_skia_graphics_font_cache_count_limit() -> i32 {
    sk::graphics::font_cache_count_limit()
}

#[no_mangle]
pub extern "C" fn ferro_skia_graphics_set_font_cache_count_limit(count: i32) -> i32 {
    sk::graphics::set_font_cache_count_limit(count)
}

#[no_mangle]
pub extern "C" fn ferro_skia_graphics_resource_cache_used() -> usize {
    sk::graphics::resource_cache_total_bytes_used()
}

#[no_mangle]
pub extern "C" fn ferro_skia_graphics_resource_cache_limit() -> usize {
    sk::graphics::resource_cache_total_bytes_limit()
}

#[no_mangle]
pub extern "C" fn ferro_skia_graphics_set_resource_cache_limit(bytes: usize) -> usize {
    sk::graphics::set_resource_cache_total_bytes_limit(bytes)
}

#[no_mangle]
pub extern "C" fn ferro_skia_graphics_resource_cache_single_limit() -> usize {
    sk::graphics::resource_cache_single_allocation_byte_limit().unwrap_or(0)
}

#[no_mangle]
pub extern "C" fn ferro_skia_graphics_set_resource_cache_single_limit(bytes: usize) -> usize {
    sk::graphics::set_resource_cache_single_allocation_byte_limit(if bytes == 0 { None } else { Some(bytes) })
        .unwrap_or(0)
}

/// Also keep `rrect_from_c` linked for callers in this module if needed.
#[allow(dead_code)]
pub(crate) unsafe fn make_rrect(rect: &FerroSkiaRect, radii: *const f32) -> sk::RRect {
    rrect_from_c(rect, radii)
}
