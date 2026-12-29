//! Skia Graphite C ABI v3 (`SKGraphiteContext`, `SKGraphiteRecorder`, `SKGraphiteRecording`,
//! `SKGraphiteBackendTexture`, `SKGraphiteTextureInfo`, Graphite `SKSurface` & `SKImage`,
//! and synchronous/async Graphite readback).
//!
//! Backed directly by FerroUI's patched `skia-safe::gpu::graphite` on Apple Metal
//! (`cfg(all(target_vendor = "apple", not(ferro_skia_apple_ganesh)))`) AND Linux/desktop
//! Vulkan when `feature = "graphite-vulkan"` is enabled; returns clean availability bits
//! and safe null/false fallbacks when built without Graphite.

#![allow(clippy::needless_return)]

use crate::types::*;
use std::ffi::{c_char, c_void};

#[cfg(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
))]
use crate::ops::{box_ptr, checked_pixel_bytes, drop_ptr, utf8_slice};
#[cfg(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
))]
use skia_safe as sk;
#[cfg(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
))]
use skia_safe::gpu::graphite;

/// Backend kind identifiers matching `SKGraphiteBackend` / `GRBackend`:
/// 0 = Metal, 1 = Vulkan, 2 = Dawn.
#[no_mangle]
pub extern "C" fn ferro_skia_graphite_is_backend_available(backend: i32) -> bool {
    match backend {
        0 => {
            #[cfg(all(target_vendor = "apple", not(ferro_skia_apple_ganesh)))]
            {
                true
            }
            #[cfg(not(all(target_vendor = "apple", not(ferro_skia_apple_ganesh))))]
            {
                false
            }
        }
        1 => {
            #[cfg(feature = "graphite-vulkan")]
            {
                true
            }
            #[cfg(not(feature = "graphite-vulkan"))]
            {
                false
            }
        }
        2 => {
            #[cfg(feature = "graphite-dawn")]
            {
                true
            }
            #[cfg(not(feature = "graphite-dawn"))]
            {
                false
            }
        }
        _ => false,
    }
}

#[cfg(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
))]
pub(crate) unsafe fn make_context_options(opts: *const FerroSkiaGraphiteContextOptions) -> graphite::ContextOptions {
    let mut out = graphite::ContextOptions::new();
    if !opts.is_null() {
        let o = &*opts;
        let native = &mut *(&mut out as *mut graphite::ContextOptions)
            .cast::<skia_bindings::skgpu_graphite_ContextOptions>();
        native.fDisableDriverCorrectnessWorkarounds = o.disable_driver_correctness_workarounds != 0;
        native.fRequireOrderedRecordings = o.require_ordered_recordings != 0;
        native.fSetBackendLabels = o.set_backend_labels != 0;
        if o.internal_multisample_count > 0 {
            native.fInternalMultisampleCount = match o.internal_multisample_count {
                1 => skia_bindings::skgpu_graphite_SampleCount::k1,
                2 => skia_bindings::skgpu_graphite_SampleCount::k2,
                8 => skia_bindings::skgpu_graphite_SampleCount::k8,
                16 => skia_bindings::skgpu_graphite_SampleCount::k16,
                _ => skia_bindings::skgpu_graphite_SampleCount::k4,
            };
        }
        if o.gpu_budget_in_bytes > 0 {
            native.fGpuBudgetInBytes = o.gpu_budget_in_bytes as usize;
        }
    }
    out
}

#[cfg(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
))]
fn backend_api_to_i32(api: sk::gpu::BackendApi) -> i32 {
    match api {
        sk::gpu::BackendApi::Metal => 0,
        sk::gpu::BackendApi::Vulkan => 1,
        sk::gpu::BackendApi::Dawn => 2,
        _ => -1,
    }
}

// ---- Graphite Context --------------------------------------------------------------------------

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_context_make_metal(
    device: *mut c_void,
    queue: *mut c_void,
    options: *const FerroSkiaGraphiteContextOptions,
) -> *mut c_void {
    #[cfg(all(target_vendor = "apple", not(ferro_skia_apple_ganesh)))]
    {
        if device.is_null() || queue.is_null() {
            return std::ptr::null_mut();
        }
        return std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let backend = graphite::mtl::BackendContext::new(device, queue);
            let opts = make_context_options(options);
            match graphite::mtl::context_factory::make_metal(&backend, Some(&opts)) {
                Some(ctx) => box_ptr(ctx),
                None => std::ptr::null_mut(),
            }
        }))
        .unwrap_or(std::ptr::null_mut());
    }
    #[cfg(not(all(target_vendor = "apple", not(ferro_skia_apple_ganesh))))]
    {
        let _ = (device, queue, options);
        std::ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_context_make_vulkan(
    vk_backend_ctx_opaque: *const c_void,
    options: *const FerroSkiaGraphiteContextOptions,
) -> *mut c_void {
    #[cfg(feature = "graphite-vulkan")]
    {
        if vk_backend_ctx_opaque.is_null() {
            return std::ptr::null_mut();
        }
        return std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let opts = make_context_options(options);
            let raw = skia_bindings::C_ContextFactory_MakeVulkan(
                vk_backend_ctx_opaque,
                (&opts as *const graphite::ContextOptions)
                    .cast::<skia_bindings::skgpu_graphite_ContextOptions>(),
            );
            if raw.is_null() {
                std::ptr::null_mut()
            } else {
                // Transfer ownership directly into boxed graphite::Context via repr(transparent) handle
                let ctx: graphite::Context = std::mem::transmute(raw);
                box_ptr(ctx)
            }
        }))
        .unwrap_or(std::ptr::null_mut());
    }
    #[cfg(not(feature = "graphite-vulkan"))]
    {
        let _ = (vk_backend_ctx_opaque, options);
        std::ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_context_destroy(ctx: *mut c_void) {
    #[cfg(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
))]
    drop_ptr::<graphite::Context>(ctx);
    #[cfg(not(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
)))]
    let _ = ctx;
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_context_make_recorder(
    ctx: *mut c_void,
    gpu_budget_bytes: i64,
    require_ordered: bool,
) -> *mut c_void {
    #[cfg(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
))]
    {
        if ctx.is_null() {
            return std::ptr::null_mut();
        }
        return std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let c = &mut *(ctx as *mut graphite::Context);
            // Whether recordings are inserted in their order is an option of the context (`make_context_options`).
            let _ = require_ordered;
            let mut options = graphite::RecorderOptions::new();
            if let Ok(bytes @ 1..) = usize::try_from(gpu_budget_bytes) {
                let native = (&mut options as *mut graphite::RecorderOptions)
                    .cast::<skia_bindings::skgpu_graphite_RecorderOptions>();
                (*native).fGpuBudgetInBytes = bytes;
            }
            match c.make_recorder(Some(&options)) {
                Some(rec) => box_ptr(rec),
                None => std::ptr::null_mut(),
            }
        }))
        .unwrap_or(std::ptr::null_mut());
    }
    #[cfg(not(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
)))]
    {
        let _ = (ctx, gpu_budget_bytes, require_ordered);
        std::ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_context_insert_recording(
    ctx: *mut c_void,
    info: *const FerroSkiaGraphiteInsertInfo,
) -> i32 {
    #[cfg(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
))]
    {
        if ctx.is_null() || info.is_null() || (*info).recording.is_null() {
            return 1; // InvalidRecording
        }
        return std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let c = &mut *(ctx as *mut graphite::Context);
            let ins = &*info;
            let rec = &mut *(ins.recording as *mut graphite::Recording);
            let mut insert_info = graphite::InsertRecordingInfo::new(rec);
            if !ins.target_surface.is_null() {
                let native = *(&mut insert_info as *mut graphite::InsertRecordingInfo)
                    .cast::<*mut skia_bindings::skgpu_graphite_InsertRecordingInfo>();
                let surf = &*(ins.target_surface as *const sk::Surface);
                (*native).fTargetSurface =
                    *(surf as *const sk::Surface).cast::<*mut skia_bindings::SkSurface>();
                (*native).fTargetTranslation.fX = ins.target_translation_x;
                (*native).fTargetTranslation.fY = ins.target_translation_y;
                (*native).fTargetClip.fLeft = ins.target_clip.left;
                (*native).fTargetClip.fTop = ins.target_clip.top;
                (*native).fTargetClip.fRight = ins.target_clip.right;
                (*native).fTargetClip.fBottom = ins.target_clip.bottom;
            }
            c.insert_recording(&insert_info) as i32
        }))
        .unwrap_or(1);
    }
    #[cfg(not(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
)))]
    {
        let _ = (ctx, info);
        1
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_context_submit(
    ctx: *mut c_void,
    info: *const FerroSkiaGraphiteSubmitInfo,
) -> bool {
    #[cfg(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
))]
    {
        if ctx.is_null() {
            return false;
        }
        return std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let c = &mut *(ctx as *mut graphite::Context);
            let mut sub = graphite::SubmitInfo::new();
            if !info.is_null() {
                let s = &*info;
                let native = &mut *(&mut sub as *mut graphite::SubmitInfo)
                    .cast::<skia_bindings::skgpu_graphite_SubmitInfo>();
                native.fSync = if s.sync != 0 {
                    skia_bindings::skgpu_graphite_SyncToCpu::Yes
                } else {
                    skia_bindings::skgpu_graphite_SyncToCpu::No
                };
                if s.mark_boundary != 0 {
                    native.fMarkBoundary = skia_bindings::skgpu_graphite_MarkFrameBoundary::kYes;
                    native.fFrameID = s.frame_id;
                }
            }
            c.submit(Some(&sub))
        }))
        .unwrap_or(false);
    }
    #[cfg(not(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
)))]
    {
        let _ = (ctx, info);
        false
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_context_check_async_work(ctx: *mut c_void) {
    #[cfg(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
))]
    if !ctx.is_null() {
        (*(ctx as *mut graphite::Context)).check_async_work_completion();
    }
    #[cfg(not(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
)))]
    let _ = ctx;
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_context_is_device_lost(ctx: *mut c_void) -> bool {
    #[cfg(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
))]
    {
        if ctx.is_null() {
            return true;
        }
        (*(ctx as *const graphite::Context)).is_device_lost()
    }
    #[cfg(not(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
)))]
    {
        let _ = ctx;
        true
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_context_delete_backend_texture(
    ctx: *mut c_void,
    tex: *mut c_void,
) {
    #[cfg(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
))]
    if !ctx.is_null() && !tex.is_null() {
        (*(ctx as *mut graphite::Context)).delete_backend_texture(&*(tex as *const graphite::BackendTexture));
    }
    #[cfg(not(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
)))]
    let _ = (ctx, tex);
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_context_perform_deferred_cleanup(
    ctx: *mut c_void,
    ms_not_used: i64,
) {
    #[cfg(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
))]
    if !ctx.is_null() {
        let age: skia_bindings::std_chrono_milliseconds = std::mem::transmute(ms_not_used.max(0));
        let no_limit = skia_bindings::__BindgenOpaqueArray([0u64; 2]);
        let native = *(ctx as *mut graphite::Context).cast::<*mut skia_bindings::skgpu_graphite_Context>();
        (*native).performDeferredCleanup(age, no_limit);
    }
    #[cfg(not(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
)))]
    let _ = (ctx, ms_not_used);
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_context_read_pixels(
    ctx: *mut c_void,
    surface: *mut c_void,
    dst_info: *const FerroSkiaImageInfo,
    dst_pixels: *mut u8,
    dst_row_bytes: usize,
    src_x: i32,
    src_y: i32,
) -> bool {
    #[cfg(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
))]
    {
        if ctx.is_null() || surface.is_null() || dst_info.is_null() || dst_pixels.is_null() || dst_row_bytes == 0 {
            return false;
        }
        return std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let info = image_info_from_c(&*dst_info);
            let Some(total) = checked_pixel_bytes(&info, dst_row_bytes) else {
                return false;
            };
            let dst = std::slice::from_raw_parts_mut(dst_pixels, total);
            (*(ctx as *mut graphite::Context)).read_pixels(
                &mut *(surface as *mut sk::Surface),
                &info,
                dst,
                dst_row_bytes,
                (src_x, src_y),
            )
        }))
        .unwrap_or(false);
    }
    #[cfg(not(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
)))]
    {
        let _ = (ctx, surface, dst_info, dst_pixels, dst_row_bytes, src_x, src_y);
        false
    }
}

// ---- Graphite Recorder & Recording -------------------------------------------------------------

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_recorder_destroy(rec: *mut c_void) {
    #[cfg(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
))]
    drop_ptr::<graphite::Recorder>(rec);
    #[cfg(not(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
)))]
    let _ = rec;
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_recorder_snap(rec: *mut c_void) -> *mut c_void {
    #[cfg(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
))]
    {
        if rec.is_null() {
            return std::ptr::null_mut();
        }
        match (*(rec as *mut graphite::Recorder)).snap() {
            Some(r) => box_ptr(r),
            None => std::ptr::null_mut(),
        }
    }
    #[cfg(not(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
)))]
    {
        let _ = rec;
        std::ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_recorder_backend(rec: *mut c_void) -> i32 {
    #[cfg(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
))]
    {
        if rec.is_null() {
            return -1;
        }
        backend_api_to_i32((*(rec as *const graphite::Recorder)).backend())
    }
    #[cfg(not(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
)))]
    {
        let _ = rec;
        -1
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_recorder_make_deferred_canvas(
    rec: *mut c_void,
    info: *const FerroSkiaImageInfo,
    tex_info: *mut c_void,
) -> *mut c_void {
    #[cfg(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
))]
    {
        if rec.is_null() || info.is_null() || tex_info.is_null() {
            return std::ptr::null_mut();
        }
        let sk_info = image_info_from_c(&*info);
        match (*(rec as *mut graphite::Recorder))
            .make_deferred_canvas(&sk_info, &*(tex_info as *const graphite::TextureInfo))
        {
            Some(c) => c as *const sk::Canvas as *mut c_void,
            None => std::ptr::null_mut(),
        }
    }
    #[cfg(not(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
)))]
    {
        let _ = (rec, info, tex_info);
        std::ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_recorder_perform_deferred_cleanup(
    rec: *mut c_void,
    ms_not_used: i64,
) {
    #[cfg(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
))]
    if !rec.is_null() {
        let age: skia_bindings::std_chrono_milliseconds = std::mem::transmute(ms_not_used.max(0));
        let no_limit = skia_bindings::__BindgenOpaqueArray([0u64; 2]);
        let native = *(rec as *mut graphite::Recorder).cast::<*mut skia_bindings::skgpu_graphite_Recorder>();
        (*native).performDeferredCleanup(age, no_limit);
    }
    #[cfg(not(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
)))]
    let _ = (rec, ms_not_used);
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_recording_destroy(recording: *mut c_void) {
    #[cfg(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
))]
    drop_ptr::<graphite::Recording>(recording);
    #[cfg(not(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
)))]
    let _ = recording;
}

// ---- Graphite BackendTexture & TextureInfo -----------------------------------------------------

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_backend_texture_make_metal(
    width: i32,
    height: i32,
    mtl_texture: *mut c_void,
) -> *mut c_void {
    #[cfg(all(target_vendor = "apple", not(ferro_skia_apple_ganesh)))]
    {
        if width <= 0 || height <= 0 || mtl_texture.is_null() {
            return std::ptr::null_mut();
        }
        return box_ptr(graphite::mtl::backend_textures::make_metal((width, height), mtl_texture));
    }
    #[cfg(not(all(target_vendor = "apple", not(ferro_skia_apple_ganesh))))]
    {
        let _ = (width, height, mtl_texture);
        std::ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_backend_texture_make_vulkan(
    width: i32,
    height: i32,
    info: *const FerroSkiaGraphiteVkTextureInfo,
    image_layout: u32,
    queue_family: u32,
    vk_image: u64,
) -> *mut c_void {
    #[cfg(feature = "graphite-vulkan")]
    {
        if width <= 0 || height <= 0 || info.is_null() || vk_image == 0 {
            return std::ptr::null_mut();
        }
        let vi = &*info;
        let mut raw = std::mem::MaybeUninit::<skia_bindings::skgpu_graphite_BackendTexture>::uninit();
        skia_bindings::C_BackendTextures_MakeVulkan(
            raw.as_mut_ptr(),
            width,
            height,
            vi.format as u32,
            vi.image_tiling as u32,
            vi.image_usage_flags,
            image_layout,
            queue_family,
            vk_image,
        );
        let tex: graphite::BackendTexture = std::mem::transmute(raw.assume_init());
        return box_ptr(tex);
    }
    #[cfg(not(feature = "graphite-vulkan"))]
    {
        let _ = (width, height, info, image_layout, queue_family, vk_image);
        std::ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_backend_texture_destroy(tex: *mut c_void) {
    #[cfg(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
))]
    drop_ptr::<graphite::BackendTexture>(tex);
    #[cfg(not(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
)))]
    let _ = tex;
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_backend_texture_is_valid(tex: *mut c_void) -> bool {
    #[cfg(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
))]
    {
        if tex.is_null() {
            return false;
        }
        (*(tex as *const graphite::BackendTexture)).is_valid()
    }
    #[cfg(not(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
)))]
    {
        let _ = tex;
        false
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_backend_texture_dimensions(
    tex: *mut c_void,
    out_w: *mut i32,
    out_h: *mut i32,
) {
    #[cfg(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
))]
    if !tex.is_null() {
        let sz = (*(tex as *const graphite::BackendTexture)).dimensions();
        if !out_w.is_null() { *out_w = sz.width; }
        if !out_h.is_null() { *out_h = sz.height; }
        return;
    }
    #[cfg(not(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
)))]
    let _ = tex;
    if !out_w.is_null() { *out_w = 0; }
    if !out_h.is_null() { *out_h = 0; }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_backend_texture_info(tex: *mut c_void) -> *mut c_void {
    #[cfg(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
))]
    {
        if tex.is_null() {
            return std::ptr::null_mut();
        }
        box_ptr((*(tex as *const graphite::BackendTexture)).info())
    }
    #[cfg(not(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
)))]
    {
        let _ = tex;
        std::ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_texture_info_destroy(ti: *mut c_void) {
    #[cfg(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
))]
    drop_ptr::<graphite::TextureInfo>(ti);
    #[cfg(not(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
)))]
    let _ = ti;
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_texture_info_is_valid(ti: *mut c_void) -> bool {
    #[cfg(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
))]
    {
        if ti.is_null() {
            return false;
        }
        (*(ti as *const graphite::TextureInfo)).is_valid()
    }
    #[cfg(not(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
)))]
    {
        let _ = ti;
        false
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_texture_info_backend(ti: *mut c_void) -> i32 {
    #[cfg(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
))]
    {
        if ti.is_null() {
            return -1;
        }
        backend_api_to_i32((*(ti as *const graphite::TextureInfo)).backend())
    }
    #[cfg(not(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
)))]
    {
        let _ = ti;
        -1
    }
}

// ---- Graphite Surface & Image ------------------------------------------------------------------

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_surface_render_target(
    rec: *mut c_void,
    info: *const FerroSkiaImageInfo,
    mipmapped: bool,
    label: *const c_char,
) -> *mut c_void {
    #[cfg(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
))]
    {
        if rec.is_null() || info.is_null() {
            return std::ptr::null_mut();
        }
        let sk_info = image_info_from_c(&*info);
        let mm = if mipmapped { sk::gpu::Mipmapped::Yes } else { sk::gpu::Mipmapped::No };
        let lbl = if label.is_null() { None } else { Some(utf8_slice(label, -1)) };
        match graphite::surfaces::render_target(&mut *(rec as *mut graphite::Recorder), &sk_info, mm, None, lbl) {
            Some(s) => box_ptr(s),
            None => std::ptr::null_mut(),
        }
    }
    #[cfg(not(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
)))]
    {
        let _ = (rec, info, mipmapped, label);
        std::ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_surface_wrap_backend_texture(
    rec: *mut c_void,
    tex: *mut c_void,
    color_type: i32,
    cs: *mut c_void,
) -> *mut c_void {
    #[cfg(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
))]
    {
        if rec.is_null() || tex.is_null() {
            return std::ptr::null_mut();
        }
        let cspace = if cs.is_null() { None } else { Some((*(cs as *const sk::ColorSpace)).clone()) };
        match graphite::surfaces::wrap_backend_texture(
            &mut *(rec as *mut graphite::Recorder),
            &*(tex as *const graphite::BackendTexture),
            color_type_from_i32(color_type),
            cspace,
            None,
        ) {
            Some(s) => box_ptr(s),
            None => std::ptr::null_mut(),
        }
    }
    #[cfg(not(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
)))]
    {
        let _ = (rec, tex, color_type, cs);
        std::ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_surface_as_image(
    surface: *mut c_void,
    copy: bool,
    subset: *const FerroSkiaIRect,
    mipmapped: bool,
) -> *mut c_void {
    #[cfg(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
))]
    {
        if surface.is_null() {
            return std::ptr::null_mut();
        }
        let s = &*(surface as *const sk::Surface);
        let res = if copy {
            let sub = if subset.is_null() { None } else { Some(sk::IRect::from(*subset)) };
            let mm = if mipmapped { sk::gpu::Mipmapped::Yes } else { sk::gpu::Mipmapped::No };
            graphite::surfaces::as_image_copy(s, sub.as_ref(), mm)
        } else {
            graphite::surfaces::as_image(s)
        };
        match res {
            Some(im) => box_ptr(im),
            None => std::ptr::null_mut(),
        }
    }
    #[cfg(not(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
)))]
    {
        let _ = (surface, copy, subset, mipmapped);
        std::ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_image_wrap_texture(
    rec: *mut c_void,
    tex: *mut c_void,
    color_type: i32,
    alpha_type: i32,
    cs: *mut c_void,
) -> *mut c_void {
    #[cfg(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
))]
    {
        if rec.is_null() || tex.is_null() {
            return std::ptr::null_mut();
        }
        let cspace = if cs.is_null() { None } else { Some((*(cs as *const sk::ColorSpace)).clone()) };
        match graphite::images::wrap_texture(
            &mut *(rec as *mut graphite::Recorder),
            &*(tex as *const graphite::BackendTexture),
            color_type_from_i32(color_type),
            alpha_type_from_i32(alpha_type),
            cspace,
        ) {
            Some(im) => box_ptr(im),
            None => std::ptr::null_mut(),
        }
    }
    #[cfg(not(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
)))]
    {
        let _ = (rec, tex, color_type, alpha_type, cs);
        std::ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_image_texture_from_image(
    rec: *mut c_void,
    img: *mut c_void,
    subset: *const FerroSkiaIRect,
) -> *mut c_void {
    #[cfg(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
))]
    {
        if rec.is_null() || img.is_null() {
            return std::ptr::null_mut();
        }
        let r = &mut *(rec as *mut graphite::Recorder);
        let im = &*(img as *const sk::Image);
        let res = if subset.is_null() {
            graphite::images::texture_from_image(r, im)
        } else {
            graphite::images::subset_texture_from(r, im, &sk::IRect::from(*subset))
        };
        match res {
            Some(out) => box_ptr(out),
            None => std::ptr::null_mut(),
        }
    }
    #[cfg(not(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
)))]
    {
        let _ = (rec, img, subset);
        std::ptr::null_mut()
    }
}

// ---- Graphite Dawn (WebGPU) extensions (v3 append-only) ----------------------------------------

#[cfg(feature = "graphite-dawn")]
mod dawn_ffi {
    use std::ffi::{c_int, c_void};

    unsafe extern "C" {
        pub fn C_Graphite_MakeDawnContext(
            instance: *mut c_void,
            device: *mut c_void,
            queue: *mut c_void,
            tick_on_yield: bool,
            options: *const skia_bindings::skgpu_graphite_ContextOptions,
        ) -> *mut skia_bindings::skgpu_graphite_Context;

        pub fn C_BackendTextures_MakeDawn(
            uninitialized: *mut skia_bindings::skgpu_graphite_BackendTexture,
            texture: *mut c_void,
        );

        pub fn C_BackendTextures_MakeDawnWithInfo(
            uninitialized: *mut skia_bindings::skgpu_graphite_BackendTexture,
            width: c_int,
            height: c_int,
            sample_count: u8,
            mipmapped: bool,
            format: u32,
            view_format: u32,
            usage: u64,
            aspect: u32,
            slice: u32,
            texture: *mut c_void,
        );

        pub fn C_BackendTextures_MakeDawnTextureView(
            uninitialized: *mut skia_bindings::skgpu_graphite_BackendTexture,
            width: c_int,
            height: c_int,
            sample_count: u8,
            mipmapped: bool,
            format: u32,
            view_format: u32,
            usage: u64,
            aspect: u32,
            slice: u32,
            texture_view: *mut c_void,
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_context_make_dawn(
    backend: *const FerroSkiaGraphiteDawnBackendContext,
    options: *const FerroSkiaGraphiteContextOptions,
) -> *mut c_void {
    #[cfg(feature = "graphite-dawn")]
    {
        if backend.is_null() {
            return std::ptr::null_mut();
        }
        let b = &*backend;
        if b.instance.is_null() || b.device.is_null() || b.queue.is_null() {
            return std::ptr::null_mut();
        }
        return std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let opts = make_context_options(options);
            let raw = dawn_ffi::C_Graphite_MakeDawnContext(
                b.instance,
                b.device,
                b.queue,
                b.non_yielding == 0,
                (&opts as *const graphite::ContextOptions)
                    .cast::<skia_bindings::skgpu_graphite_ContextOptions>(),
            );
            let Some(ptr) = std::ptr::NonNull::new(raw) else {
                return std::ptr::null_mut();
            };
            const _: () = assert!(
                std::mem::size_of::<graphite::Context>()
                    == std::mem::size_of::<std::ptr::NonNull<skia_bindings::skgpu_graphite_Context>>()
            );
            let ctx: graphite::Context = std::mem::transmute(ptr);
            box_ptr(ctx)
        }))
        .unwrap_or(std::ptr::null_mut());
    }
    #[cfg(not(feature = "graphite-dawn"))]
    {
        let _ = (backend, options);
        std::ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_context_has_unfinished_gpu_work(ctx: *mut c_void) -> bool {
    #[cfg(any(
        all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
        feature = "graphite-vulkan",
        feature = "graphite-dawn"
    ))]
    {
        if ctx.is_null() {
            return false;
        }
        let c = &*(ctx as *const graphite::Context);
        if c.is_device_lost() {
            return false;
        }
        let native = *(ctx as *const graphite::Context)
            .cast::<*const skia_bindings::skgpu_graphite_Context>();
        (*native).hasUnfinishedGpuWork()
    }
    #[cfg(not(any(
        all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
        feature = "graphite-vulkan",
        feature = "graphite-dawn"
    )))]
    {
        let _ = ctx;
        false
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_backend_texture_make_dawn(
    wgpu_texture: *mut c_void,
) -> *mut c_void {
    #[cfg(feature = "graphite-dawn")]
    {
        if wgpu_texture.is_null() {
            return std::ptr::null_mut();
        }
        return std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut tex = graphite::BackendTexture::new();
            let native = (&mut tex as *mut graphite::BackendTexture)
                .cast::<skia_bindings::skgpu_graphite_BackendTexture>();
            skia_bindings::C_BackendTexture_destruct(native);
            dawn_ffi::C_BackendTextures_MakeDawn(native, wgpu_texture);
            if tex.is_valid() {
                box_ptr(tex)
            } else {
                std::ptr::null_mut()
            }
        }))
        .unwrap_or(std::ptr::null_mut());
    }
    #[cfg(not(feature = "graphite-dawn"))]
    {
        let _ = wgpu_texture;
        std::ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_backend_texture_make_dawn_with_info(
    width: i32,
    height: i32,
    info: *const FerroSkiaGraphiteDawnTextureInfo,
    wgpu_texture: *mut c_void,
) -> *mut c_void {
    #[cfg(feature = "graphite-dawn")]
    {
        if width <= 0 || height <= 0 || info.is_null() || wgpu_texture.is_null() {
            return std::ptr::null_mut();
        }
        return std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let di = &*info;
            let mut tex = graphite::BackendTexture::new();
            let native = (&mut tex as *mut graphite::BackendTexture)
                .cast::<skia_bindings::skgpu_graphite_BackendTexture>();
            skia_bindings::C_BackendTexture_destruct(native);
            dawn_ffi::C_BackendTextures_MakeDawnWithInfo(
                native,
                width,
                height,
                di.sample_count.max(1),
                di.mipmapped != 0,
                di.format,
                di.view_format,
                di.usage,
                if di.aspect == 0 { 1 } else { di.aspect },
                di.slice,
                wgpu_texture,
            );
            if tex.is_valid() {
                box_ptr(tex)
            } else {
                std::ptr::null_mut()
            }
        }))
        .unwrap_or(std::ptr::null_mut());
    }
    #[cfg(not(feature = "graphite-dawn"))]
    {
        let _ = (width, height, info, wgpu_texture);
        std::ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn ferro_skia_graphite_backend_texture_make_dawn_view(
    width: i32,
    height: i32,
    info: *const FerroSkiaGraphiteDawnTextureInfo,
    wgpu_texture_view: *mut c_void,
) -> *mut c_void {
    #[cfg(feature = "graphite-dawn")]
    {
        if width <= 0 || height <= 0 || info.is_null() || wgpu_texture_view.is_null() {
            return std::ptr::null_mut();
        }
        return std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let di = &*info;
            let mut tex = graphite::BackendTexture::new();
            let native = (&mut tex as *mut graphite::BackendTexture)
                .cast::<skia_bindings::skgpu_graphite_BackendTexture>();
            skia_bindings::C_BackendTexture_destruct(native);
            dawn_ffi::C_BackendTextures_MakeDawnTextureView(
                native,
                width,
                height,
                di.sample_count.max(1),
                di.mipmapped != 0,
                di.format,
                di.view_format,
                di.usage,
                if di.aspect == 0 { 1 } else { di.aspect },
                di.slice,
                wgpu_texture_view,
            );
            if tex.is_valid() {
                box_ptr(tex)
            } else {
                std::ptr::null_mut()
            }
        }))
        .unwrap_or(std::ptr::null_mut());
    }
    #[cfg(not(feature = "graphite-dawn"))]
    {
        let _ = (width, height, info, wgpu_texture_view);
        std::ptr::null_mut()
    }
}
