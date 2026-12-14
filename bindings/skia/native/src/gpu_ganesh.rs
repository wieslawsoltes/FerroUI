//! Skia Ganesh GPU C ABI (`GRGlInterface`, `GRContext` v3/v4, `GRBackendTexture`,
//! `GRBackendRenderTarget`, Ganesh `SKSurface` & `SKImage`).
//!
//! Compiles cleanly on every target: enables live GL/Vulkan/Metal Ganesh calls
//! wherever the corresponding `skia-safe` backend is compiled in, and returns
//! safe null/false fallbacks when a backend is absent on the current platform.

#![allow(clippy::needless_return)]

use crate::types::*;
use std::ffi::{c_char, c_void};

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh)))]
use crate::ops::{box_ptr, drop_ptr, utf8_slice};
#[cfg(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh)))]
use skia_safe as sk;

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh)))]
fn surface_origin_from_i32(v: i32) -> sk::gpu::SurfaceOrigin {
    if v == 1 {
        sk::gpu::SurfaceOrigin::BottomLeft
    } else {
        sk::gpu::SurfaceOrigin::TopLeft
    }
}

/// Bitmask of compiled-in Ganesh GPU backends:
/// bit 0 = OpenGL, bit 1 = Vulkan, bit 2 = Metal.
#[no_mangle]
pub extern "C" fn ferro_skia_ganesh_backends_mask() -> u32 {
    let mut mask = 0u32;
    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh)))]
    {
        mask |= 1 << 0; // GL
    }
    #[cfg(target_os = "linux")]
    {
        mask |= 1 << 1; // Vulkan
    }
    #[cfg(all(target_vendor = "apple", ferro_skia_apple_ganesh))]
    {
        mask |= 1 << 2; // Metal Ganesh
    }
    mask
}

// ---- GRGlInterface -----------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn ferro_skia_gr_gl_interface_new_native() -> *mut c_void {
    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh)))]
    {
        return std::panic::catch_unwind(|| match sk::gpu::gl::Interface::new_native() {
            Some(iface) => box_ptr(iface),
            None => std::ptr::null_mut(),
        })
        .unwrap_or(std::ptr::null_mut());
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh))))]
    {
        std::ptr::null_mut()
    }
}

pub type FerroSkiaGlGetProcFn = unsafe extern "C" fn(*mut c_void, *const c_char) -> *const c_void;

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_gr_gl_interface_new_load_with(
    ctx: *mut c_void,
    get_proc: Option<FerroSkiaGlGetProcFn>,
) -> *mut c_void {
    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh)))]
    {
        let Some(loader) = get_proc else {
            return ferro_skia_gr_gl_interface_new_native();
        };
        return std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            match sk::gpu::gl::Interface::new_load_with_cstr(|name| loader(ctx, name.as_ptr())) {
                Some(iface) => box_ptr(iface),
                None => std::ptr::null_mut(),
            }
        }))
        .unwrap_or(std::ptr::null_mut());
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh))))]
    {
        let _ = (ctx, get_proc);
        std::ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_gr_gl_interface_destroy(iface: *mut c_void) {
    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh)))]
    drop_ptr::<sk::gpu::gl::Interface>(iface);
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh))))]
    let _ = iface;
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_gr_gl_interface_validate(iface: *mut c_void) -> bool {
    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh)))]
    {
        if iface.is_null() {
            return false;
        }
        (*(iface as *const sk::gpu::gl::Interface)).validate()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh))))]
    {
        let _ = iface;
        false
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_gr_gl_interface_has_extension(
    iface: *mut c_void,
    ext: *const c_char,
    len: i32,
) -> bool {
    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh)))]
    {
        if iface.is_null() || ext.is_null() {
            return false;
        }
        (*(iface as *const sk::gpu::gl::Interface)).has_extension(utf8_slice(ext, len))
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh))))]
    {
        let _ = (iface, ext, len);
        false
    }
}

// ---- GRContext (DirectContext) -----------------------------------------------------------------

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_gr_context_make_gl(iface: *mut c_void) -> *mut c_void {
    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh)))]
    {
        return std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let gl_iface = if iface.is_null() {
                match sk::gpu::gl::Interface::new_native() {
                    Some(i) => i,
                    None => return std::ptr::null_mut(),
                }
            } else {
                (*(iface as *const sk::gpu::gl::Interface)).clone()
            };
            match sk::gpu::ganesh::gl::direct_contexts::make_gl(gl_iface, None) {
                Some(ctx) => box_ptr(ctx),
                None => std::ptr::null_mut(),
            }
        }))
        .unwrap_or(std::ptr::null_mut());
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh))))]
    {
        let _ = iface;
        std::ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_gr_context_destroy(ctx: *mut c_void) {
    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh)))]
    drop_ptr::<sk::gpu::DirectContext>(ctx);
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh))))]
    let _ = ctx;
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_gr_context_flush_and_submit(ctx: *mut c_void, sync_cpu: bool) {
    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh)))]
    if !ctx.is_null() {
        let c = &mut *(ctx as *mut sk::gpu::DirectContext);
        if sync_cpu {
            c.flush_submit_and_sync_cpu();
        } else {
            c.flush_and_submit();
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh))))]
    let _ = (ctx, sync_cpu);
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_gr_context_flush_image(
    ctx: *mut c_void,
    image: *mut c_void,
    submit: bool,
) {
    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh)))]
    if !ctx.is_null() && !image.is_null() {
        let c = &mut *(ctx as *mut sk::gpu::DirectContext);
        let im = &*(image as *const sk::Image);
        if submit {
            c.flush_and_submit_image(im);
        } else {
            c.flush_image(im);
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh))))]
    let _ = (ctx, image, submit);
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_gr_context_flush_surface(
    ctx: *mut c_void,
    surface: *mut c_void,
    submit: bool,
    sync_cpu: bool,
) {
    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh)))]
    if !ctx.is_null() && !surface.is_null() {
        let c = &mut *(ctx as *mut sk::gpu::DirectContext);
        let s = &mut *(surface as *mut sk::Surface);
        if submit {
            c.flush_and_submit_surface(s, if sync_cpu { sk::gpu::SyncCpu::Yes } else { sk::gpu::SyncCpu::No });
        } else {
            c.flush_surface(s);
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh))))]
    let _ = (ctx, surface, submit, sync_cpu);
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_gr_context_check_async_work(ctx: *mut c_void) {
    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh)))]
    if !ctx.is_null() {
        (*(ctx as *mut sk::gpu::DirectContext)).check_async_work_completion();
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh))))]
    let _ = ctx;
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_gr_context_reset(ctx: *mut c_void, state: u32) {
    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh)))]
    if !ctx.is_null() {
        (*(ctx as *mut sk::gpu::DirectContext)).reset(Some(state));
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh))))]
    let _ = (ctx, state);
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_gr_context_abandon(ctx: *mut c_void) {
    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh)))]
    if !ctx.is_null() {
        (*(ctx as *mut sk::gpu::DirectContext)).abandon();
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh))))]
    let _ = ctx;
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_gr_context_is_abandoned(ctx: *mut c_void) -> bool {
    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh)))]
    {
        if ctx.is_null() {
            return true;
        }
        (*(ctx as *mut sk::gpu::DirectContext)).abandoned()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh))))]
    {
        let _ = ctx;
        true
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_gr_context_purge_resources(ctx: *mut c_void, ms_not_used: i64) {
    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh)))]
    if !ctx.is_null() {
        let c = &mut *(ctx as *mut sk::gpu::DirectContext);
        if ms_not_used <= 0 {
            c.free_gpu_resources();
        } else {
            c.perform_deferred_cleanup(std::time::Duration::from_millis(ms_not_used as u64), None);
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh))))]
    let _ = (ctx, ms_not_used);
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_gr_context_get_cache_limit(ctx: *mut c_void) -> usize {
    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh)))]
    {
        if ctx.is_null() {
            return 0;
        }
        (*(ctx as *const sk::gpu::DirectContext)).resource_cache_limit()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh))))]
    {
        let _ = ctx;
        0
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_gr_context_set_cache_limit(ctx: *mut c_void, bytes: usize) {
    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh)))]
    if !ctx.is_null() {
        (*(ctx as *mut sk::gpu::DirectContext)).set_resource_cache_limit(bytes);
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh))))]
    let _ = (ctx, bytes);
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_gr_context_get_cache_usage(
    ctx: *mut c_void,
    out_resources: *mut i32,
    out_bytes: *mut usize,
) {
    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh)))]
    if !ctx.is_null() {
        let u = (*(ctx as *const sk::gpu::DirectContext)).resource_cache_usage();
        if !out_resources.is_null() { *out_resources = u.resource_count as i32; }
        if !out_bytes.is_null() { *out_bytes = u.resource_bytes; }
        return;
    }
    if !out_resources.is_null() { *out_resources = 0; }
    if !out_bytes.is_null() { *out_bytes = 0; }
}

// ---- GRBackendTexture & GRBackendRenderTarget (GL) & Ganesh Surface/Image ----------------------

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_gr_backend_texture_new_gl(
    width: i32,
    height: i32,
    mipmapped: bool,
    target: u32,
    id: u32,
    format: u32,
) -> *mut c_void {
    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh)))]
    {
        if width <= 0 || height <= 0 {
            return std::ptr::null_mut();
        }
        return std::panic::catch_unwind(|| {
            let gl_info = sk::gpu::gl::TextureInfo { target, id, format, protected: sk::gpu::Protected::No };
            let mm = if mipmapped { sk::gpu::Mipmapped::Yes } else { sk::gpu::Mipmapped::No };
            let tex = sk::gpu::ganesh::gl::backend_textures::make_gl((width, height), mm, gl_info, "");
            box_ptr(tex)
        })
        .unwrap_or(std::ptr::null_mut());
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh))))]
    {
        let _ = (width, height, mipmapped, target, id, format);
        std::ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_gr_backend_texture_destroy(tex: *mut c_void) {
    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh)))]
    drop_ptr::<sk::gpu::BackendTexture>(tex);
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh))))]
    let _ = tex;
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_gr_backend_rt_new_gl(
    width: i32,
    height: i32,
    samples: i32,
    stencils: i32,
    fboid: u32,
    format: u32,
) -> *mut c_void {
    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh)))]
    {
        if width <= 0 || height <= 0 {
            return std::ptr::null_mut();
        }
        return std::panic::catch_unwind(|| {
            let fb = sk::gpu::gl::FramebufferInfo { fboid, format, protected: sk::gpu::Protected::No };
            let rt = sk::gpu::ganesh::gl::backend_render_targets::make_gl(
                (width, height),
                samples.max(0) as usize,
                stencils.max(0) as usize,
                fb,
            );
            box_ptr(rt)
        })
        .unwrap_or(std::ptr::null_mut());
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh))))]
    {
        let _ = (width, height, samples, stencils, fboid, format);
        std::ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_gr_backend_rt_destroy(rt: *mut c_void) {
    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh)))]
    drop_ptr::<sk::gpu::BackendRenderTarget>(rt);
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh))))]
    let _ = rt;
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_surface_new_ganesh_rt(
    ctx: *mut c_void,
    budgeted: bool,
    info: *const FerroSkiaImageInfo,
    samples: i32,
    origin: i32,
) -> *mut c_void {
    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh)))]
    {
        if ctx.is_null() || info.is_null() {
            return std::ptr::null_mut();
        }
        return std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let c = &mut *(ctx as *mut sk::gpu::DirectContext);
            let sk_info = image_info_from_c(&*info);
            let b = if budgeted { sk::gpu::Budgeted::Yes } else { sk::gpu::Budgeted::No };
            let s_cnt = if samples > 0 { Some(samples as usize) } else { None };
            match sk::gpu::ganesh::surface_ganesh::render_target(
                c,
                b,
                &sk_info,
                s_cnt,
                surface_origin_from_i32(origin),
                None,
                false,
                false,
            ) {
                Some(s) => box_ptr(s),
                None => std::ptr::null_mut(),
            }
        }))
        .unwrap_or(std::ptr::null_mut());
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh))))]
    {
        let _ = (ctx, budgeted, info, samples, origin);
        std::ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_surface_wrap_ganesh_rt(
    ctx: *mut c_void,
    rt: *mut c_void,
    origin: i32,
    color_type: i32,
    cs: *mut c_void,
) -> *mut c_void {
    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh)))]
    {
        if ctx.is_null() || rt.is_null() {
            return std::ptr::null_mut();
        }
        return std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let c = &mut *(ctx as *mut sk::gpu::DirectContext);
            let r = &*(rt as *const sk::gpu::BackendRenderTarget);
            let cspace = if cs.is_null() { None } else { Some((*(cs as *const sk::ColorSpace)).clone()) };
            match sk::gpu::ganesh::surface_ganesh::wrap_backend_render_target(
                c,
                r,
                surface_origin_from_i32(origin),
                color_type_from_i32(color_type),
                cspace,
                None,
            ) {
                Some(s) => box_ptr(s),
                None => std::ptr::null_mut(),
            }
        }))
        .unwrap_or(std::ptr::null_mut());
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh))))]
    {
        let _ = (ctx, rt, origin, color_type, cs);
        std::ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_surface_wrap_ganesh_tex(
    ctx: *mut c_void,
    tex: *mut c_void,
    origin: i32,
    samples: i32,
    color_type: i32,
    cs: *mut c_void,
) -> *mut c_void {
    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh)))]
    {
        if ctx.is_null() || tex.is_null() {
            return std::ptr::null_mut();
        }
        return std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let c = &mut *(ctx as *mut sk::gpu::DirectContext);
            let t = &*(tex as *const sk::gpu::BackendTexture);
            let cspace = if cs.is_null() { None } else { Some((*(cs as *const sk::ColorSpace)).clone()) };
            let sc = if samples > 0 { Some(samples as usize) } else { None };
            match sk::gpu::ganesh::surface_ganesh::wrap_backend_texture(
                c,
                t,
                surface_origin_from_i32(origin),
                sc,
                color_type_from_i32(color_type),
                cspace,
                None,
            ) {
                Some(s) => box_ptr(s),
                None => std::ptr::null_mut(),
            }
        }))
        .unwrap_or(std::ptr::null_mut());
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh))))]
    {
        let _ = (ctx, tex, origin, samples, color_type, cs);
        std::ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_image_from_ganesh_tex(
    ctx: *mut c_void,
    tex: *mut c_void,
    origin: i32,
    color_type: i32,
    alpha_type: i32,
    cs: *mut c_void,
) -> *mut c_void {
    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh)))]
    {
        if ctx.is_null() || tex.is_null() {
            return std::ptr::null_mut();
        }
        return std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let c = &mut *(ctx as *mut sk::gpu::DirectContext);
            let t = &*(tex as *const sk::gpu::BackendTexture);
            let cspace = if cs.is_null() { None } else { Some((*(cs as *const sk::ColorSpace)).clone()) };
            match sk::gpu::ganesh::images::borrow_texture_from(
                c,
                t,
                surface_origin_from_i32(origin),
                color_type_from_i32(color_type),
                alpha_type_from_i32(alpha_type),
                cspace,
            ) {
                Some(im) => box_ptr(im),
                None => std::ptr::null_mut(),
            }
        }))
        .unwrap_or(std::ptr::null_mut());
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android", target_os = "emscripten", all(target_vendor = "apple", ferro_skia_apple_ganesh))))]
    {
        let _ = (ctx, tex, origin, color_type, alpha_type, cs);
        std::ptr::null_mut()
    }
}
