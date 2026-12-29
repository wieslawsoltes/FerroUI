//! Safe Rust FFI wrappers around the opaque Dawn shims in `skia-bindings` (`src/graphite_dawn.h`),
//! standalone [`GraphiteDawnContext`], and the shared native Dawn device/surface runtime bridge
//! (`NativeDawnDevice`, `NativeDawnDeviceFactory`, `NativeDawnSurface`).

use ferroui_dawn::{DawnTextureFormat, DawnTextureInfo, IDawnPlatformGraphicsContext};
use ferroui_skia_graphite::graphite::pipeline_gate::{ContextGate, GatedContext, Gate};
use ferroui_skia_graphite::AsyncReadPixelsResult;
use skia_safe::gpu::graphite::{self, InsertRecordingInfo};
use skia_safe::{ColorSpace, ColorType, ImageInfo, Surface, SurfaceProps};
use std::ffi::{c_int, c_void};
use std::ptr::NonNull;
use std::rc::Rc;

/// Extern declarations for the opaque Dawn shim functions compiled into FerroUI's patched
/// `skia-bindings` (`src/graphite_dawn.h`). Declared directly (mirroring `pipeline_record.rs` and
/// `graphite_gr_context.rs`) so `ferroui-skia` stays compatible with published `skia-bindings`
/// manifests while linking cleanly when built with `FERROUI_SKIA_DAWN=1` or `skia-bindings/dawn`.
mod dawn_ffi {
    use std::ffi::{c_int, c_void};

    pub(super) type AsyncReadCallback = Option<
        unsafe extern "C" fn(
            user_context: *mut c_void,
            success: bool,
            pixels: *const c_void,
            row_bytes: usize,
            width: c_int,
            height: c_int,
        ),
    >;

    #[cfg(ferro_skia_graphite_dawn)]
    unsafe extern "C" {
        pub(super) fn C_Dawn_SetNativeProcs() -> bool;
        pub(super) fn C_Dawn_DeviceTick(wgpu_device: *mut c_void);
        pub(super) fn C_Dawn_InstanceProcessEvents(wgpu_instance: *mut c_void);
        pub(super) fn C_Dawn_InstanceWaitAny(
            wgpu_instance: *mut c_void,
            future_id: u64,
            timeout_ns: u64,
        ) -> u32;
        pub(super) fn C_Dawn_NativeQueueWaitIdle(
            wgpu_instance: *mut c_void,
            wgpu_queue: *mut c_void,
        ) -> bool;
        pub(super) fn C_Dawn_ReleaseObject(kind: u32, object: *mut c_void);

        pub(super) fn C_Graphite_MakeDawnContext(
            wgpu_instance: *mut c_void,
            wgpu_device: *mut c_void,
            wgpu_queue: *mut c_void,
            yielding: bool,
            options: *const skia_bindings::skgpu_graphite_ContextOptions,
        ) -> *mut skia_bindings::skgpu_graphite_Context;

        pub(super) fn C_BackendTextures_MakeDawn(
            uninitialized: *mut skia_bindings::skgpu_graphite_BackendTexture,
            wgpu_texture: *mut c_void,
        );

        pub(super) fn C_BackendTextures_MakeDawnWithInfo(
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
            wgpu_texture: *mut c_void,
        );

        pub(super) fn C_BackendTextures_MakeDawnTextureView(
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
            wgpu_texture_view: *mut c_void,
        );

        pub(super) fn C_Context_asyncReadPixels(
            context: *mut skia_bindings::skgpu_graphite_Context,
            surface: *mut skia_bindings::SkSurface,
            dst_info: *const skia_bindings::SkImageInfo,
            src_x: c_int,
            src_y: c_int,
            callback: AsyncReadCallback,
            user_context: *mut c_void,
        );

        #[cfg(not(target_os = "emscripten"))]
        pub(super) fn C_Dawn_NativeCreateDevice(
            backend_type: u32,
            power_preference: u32,
            enable_validation: bool,
            allow_unsafe_apis: bool,
            out_instance: *mut *mut c_void,
            out_adapter: *mut *mut c_void,
            out_device: *mut *mut c_void,
            out_queue: *mut *mut c_void,
            out_backend_type: *mut u32,
            out_vendor_id: *mut u32,
            out_device_id: *mut u32,
            out_max_texture_dim_2d: *mut u32,
        ) -> bool;

        #[cfg(not(target_os = "emscripten"))]
        pub(super) fn C_Dawn_NativeDeviceIsLost(wgpu_device: *mut c_void) -> bool;

        #[cfg(not(target_os = "emscripten"))]
        pub(super) fn C_Dawn_NativeCreateOffscreenTexture(
            wgpu_device: *mut c_void,
            width: u32,
            height: u32,
            wgpu_format: u32,
            wgpu_usage: u64,
        ) -> *mut c_void;

        #[cfg(not(target_os = "emscripten"))]
        pub(super) fn C_Dawn_NativeCreateSurfaceMetalLayer(
            wgpu_instance: *mut c_void,
            ca_metal_layer: *mut c_void,
        ) -> *mut c_void;

        #[cfg(not(target_os = "emscripten"))]
        pub(super) fn C_Dawn_NativeCreateSurfaceWin32Hwnd(
            wgpu_instance: *mut c_void,
            hinstance: *mut c_void,
            hwnd: *mut c_void,
        ) -> *mut c_void;

        #[cfg(not(target_os = "emscripten"))]
        pub(super) fn C_Dawn_NativeCreateSurfaceXlib(
            wgpu_instance: *mut c_void,
            display: *mut c_void,
            window: u64,
        ) -> *mut c_void;

        #[cfg(not(target_os = "emscripten"))]
        pub(super) fn C_Dawn_NativeCreateSurfaceWayland(
            wgpu_instance: *mut c_void,
            wl_display: *mut c_void,
            wl_surface: *mut c_void,
        ) -> *mut c_void;

        #[cfg(not(target_os = "emscripten"))]
        pub(super) fn C_Dawn_NativeCreateSurfaceAndroid(
            wgpu_instance: *mut c_void,
            a_native_window: *mut c_void,
        ) -> *mut c_void;

        #[cfg(not(target_os = "emscripten"))]
        pub(super) fn C_Dawn_NativeSurfaceConfigure(
            wgpu_surface: *mut c_void,
            wgpu_device: *mut c_void,
            width: u32,
            height: u32,
            wgpu_format: u32,
            wgpu_usage: u64,
            present_mode: u32,
            alpha_mode: u32,
        ) -> bool;

        #[cfg(not(target_os = "emscripten"))]
        pub(super) fn C_Dawn_NativeSurfaceGetCurrentTexture(
            wgpu_surface: *mut c_void,
            out_status: *mut u32,
        ) -> *mut c_void;

        #[cfg(not(target_os = "emscripten"))]
        pub(super) fn C_Dawn_NativeSurfacePresent(wgpu_surface: *mut c_void) -> bool;

        #[cfg(not(target_os = "emscripten"))]
        pub(super) fn C_Dawn_NativeSurfaceUnconfigure(wgpu_surface: *mut c_void);
    }

    /// Fail-closed stubs when `skia-bindings` was built without `FERROUI_SKIA_DAWN=1`
    /// (`DEP_SKIA_GRAPHITE_DAWN != "1"`), so `--workspace` builds and unit tests link cleanly.
    #[cfg(not(ferro_skia_graphite_dawn))]
    #[allow(dead_code, non_snake_case, clippy::too_many_arguments)]
    pub(super) use stubs::*;

    #[cfg(not(ferro_skia_graphite_dawn))]
    #[allow(dead_code, non_snake_case, clippy::too_many_arguments)]
    mod stubs {
        use super::AsyncReadCallback;
        use std::ffi::{c_int, c_void};

        pub(in super::super) unsafe fn C_Dawn_SetNativeProcs() -> bool {
            false
        }

        pub(in super::super) unsafe fn C_Dawn_DeviceTick(_wgpu_device: *mut c_void) {}

        pub(in super::super) unsafe fn C_Dawn_InstanceProcessEvents(_wgpu_instance: *mut c_void) {}

        pub(in super::super) unsafe fn C_Dawn_InstanceWaitAny(
            _wgpu_instance: *mut c_void,
            _future_id: u64,
            _timeout_ns: u64,
        ) -> u32 {
            3 // WGPUWaitStatus_Error
        }

        pub(in super::super) unsafe fn C_Dawn_NativeQueueWaitIdle(
            _wgpu_instance: *mut c_void,
            _wgpu_queue: *mut c_void,
        ) -> bool {
            false
        }

        pub(in super::super) unsafe fn C_Dawn_ReleaseObject(_kind: u32, _object: *mut c_void) {}

        pub(in super::super) unsafe fn C_Graphite_MakeDawnContext(
            _wgpu_instance: *mut c_void,
            _wgpu_device: *mut c_void,
            _wgpu_queue: *mut c_void,
            _yielding: bool,
            _options: *const skia_bindings::skgpu_graphite_ContextOptions,
        ) -> *mut skia_bindings::skgpu_graphite_Context {
            std::ptr::null_mut()
        }

        pub(in super::super) unsafe fn C_Context_asyncReadPixels(
            _context: *mut skia_bindings::skgpu_graphite_Context,
            _surface: *mut skia_bindings::SkSurface,
            _dst_info: *const skia_bindings::SkImageInfo,
            _src_x: c_int,
            _src_y: c_int,
            callback: AsyncReadCallback,
            user_context: *mut c_void,
        ) {
            if let Some(cb) = callback {
                // SAFETY: invokes caller's fail-closed callback so boxed `user_context` is freed
                // and async readback callers never hang when Dawn shims are unavailable.
                unsafe { cb(user_context, false, std::ptr::null(), 0, 0, 0) };
            }
        }

        #[cfg(not(target_os = "emscripten"))]
        pub(in super::super) unsafe fn C_Dawn_NativeCreateDevice(
            _backend_type: u32,
            _power_preference: u32,
            _enable_validation: bool,
            _allow_unsafe_apis: bool,
            _out_instance: *mut *mut c_void,
            _out_adapter: *mut *mut c_void,
            _out_device: *mut *mut c_void,
            _out_queue: *mut *mut c_void,
            _out_backend_type: *mut u32,
            _out_vendor_id: *mut u32,
            _out_device_id: *mut u32,
            _out_max_texture_dim_2d: *mut u32,
        ) -> bool {
            false
        }

        #[cfg(not(target_os = "emscripten"))]
        pub(in super::super) unsafe fn C_Dawn_NativeDeviceIsLost(_wgpu_device: *mut c_void) -> bool {
            true
        }

        #[cfg(not(target_os = "emscripten"))]
        pub(in super::super) unsafe fn C_Dawn_NativeCreateOffscreenTexture(
            _wgpu_device: *mut c_void,
            _width: u32,
            _height: u32,
            _wgpu_format: u32,
            _wgpu_usage: u64,
        ) -> *mut c_void {
            std::ptr::null_mut()
        }

        #[cfg(not(target_os = "emscripten"))]
        pub(in super::super) unsafe fn C_Dawn_NativeCreateSurfaceMetalLayer(
            _wgpu_instance: *mut c_void,
            _ca_metal_layer: *mut c_void,
        ) -> *mut c_void {
            std::ptr::null_mut()
        }

        #[cfg(not(target_os = "emscripten"))]
        pub(in super::super) unsafe fn C_Dawn_NativeCreateSurfaceWin32Hwnd(
            _wgpu_instance: *mut c_void,
            _hinstance: *mut c_void,
            _hwnd: *mut c_void,
        ) -> *mut c_void {
            std::ptr::null_mut()
        }

        #[cfg(not(target_os = "emscripten"))]
        pub(in super::super) unsafe fn C_Dawn_NativeCreateSurfaceXlib(
            _wgpu_instance: *mut c_void,
            _display: *mut c_void,
            _window: u64,
        ) -> *mut c_void {
            std::ptr::null_mut()
        }

        #[cfg(not(target_os = "emscripten"))]
        pub(in super::super) unsafe fn C_Dawn_NativeCreateSurfaceWayland(
            _wgpu_instance: *mut c_void,
            _wl_display: *mut c_void,
            _wl_surface: *mut c_void,
        ) -> *mut c_void {
            std::ptr::null_mut()
        }

        #[cfg(not(target_os = "emscripten"))]
        pub(in super::super) unsafe fn C_Dawn_NativeCreateSurfaceAndroid(
            _wgpu_instance: *mut c_void,
            _a_native_window: *mut c_void,
        ) -> *mut c_void {
            std::ptr::null_mut()
        }

        #[cfg(not(target_os = "emscripten"))]
        pub(in super::super) unsafe fn C_Dawn_NativeSurfaceConfigure(
            _wgpu_surface: *mut c_void,
            _wgpu_device: *mut c_void,
            _width: u32,
            _height: u32,
            _wgpu_format: u32,
            _wgpu_usage: u64,
            _present_mode: u32,
            _alpha_mode: u32,
        ) -> bool {
            false
        }

        #[cfg(not(target_os = "emscripten"))]
        pub(in super::super) unsafe fn C_Dawn_NativeSurfaceGetCurrentTexture(
            _wgpu_surface: *mut c_void,
            out_status: *mut u32,
        ) -> *mut c_void {
            if !out_status.is_null() {
                // SAFETY: caller provides a writable status out-parameter.
                unsafe { *out_status = 5 }; // Lost/Error
            }
            std::ptr::null_mut()
        }

        #[cfg(not(target_os = "emscripten"))]
        pub(in super::super) unsafe fn C_Dawn_NativeSurfacePresent(_wgpu_surface: *mut c_void) -> bool {
            false
        }

        #[cfg(not(target_os = "emscripten"))]
        pub(in super::super) unsafe fn C_Dawn_NativeSurfaceUnconfigure(_wgpu_surface: *mut c_void) {}
    }
}

/// `C_DawnObjectKind::C_DAWN_OBJECT_INSTANCE`.
pub const OBJECT_INSTANCE: u32 = 0;
/// `C_DawnObjectKind::C_DAWN_OBJECT_ADAPTER`.
pub const OBJECT_ADAPTER: u32 = 1;
/// `C_DawnObjectKind::C_DAWN_OBJECT_DEVICE`.
pub const OBJECT_DEVICE: u32 = 2;
/// `C_DawnObjectKind::C_DAWN_OBJECT_QUEUE`.
pub const OBJECT_QUEUE: u32 = 3;
/// `C_DawnObjectKind::C_DAWN_OBJECT_TEXTURE`.
pub const OBJECT_TEXTURE: u32 = 4;
/// `C_DawnObjectKind::C_DAWN_OBJECT_TEXTURE_VIEW`.
pub const OBJECT_TEXTURE_VIEW: u32 = 5;
/// `C_DawnObjectKind::C_DAWN_OBJECT_SURFACE`.
pub const OBJECT_SURFACE: u32 = 6;
/// `C_DawnObjectKind::C_DAWN_OBJECT_BUFFER`.
pub const OBJECT_BUFFER: u32 = 7;

/// Initializes native Dawn's global proc table (`dawnProcSetProcs(&dawn::native::GetProcs())`).
/// Idempotent. Returns `true` on native targets, `false` on Emscripten.
pub fn set_native_procs() -> bool {
    // SAFETY: `C_Dawn_SetNativeProcs` uses `std::call_once` internally and takes no pointers.
    unsafe { dawn_ffi::C_Dawn_SetNativeProcs() }
}

/// Polls Dawn device progress (`wgpuDeviceTick` on native; no-op on Emscripten).
pub fn device_tick(wgpu_device: *mut c_void) {
    if !wgpu_device.is_null() {
        // SAFETY: `wgpu_device` is a live `WGPUDevice` owned by the caller.
        unsafe { dawn_ffi::C_Dawn_DeviceTick(wgpu_device) };
    }
}

/// Processes pending Dawn instance events (`wgpuInstanceProcessEvents`).
pub fn instance_process_events(wgpu_instance: *mut c_void) {
    if !wgpu_instance.is_null() {
        // SAFETY: `wgpu_instance` is a live `WGPUInstance` owned by the caller.
        unsafe { dawn_ffi::C_Dawn_InstanceProcessEvents(wgpu_instance) };
    }
}

/// Waits on a single `WGPUFuture` id. On Emscripten, `timeout_ns` is clamped to `0`.
pub fn instance_wait_any(wgpu_instance: *mut c_void, future_id: u64, timeout_ns: u64) -> u32 {
    if wgpu_instance.is_null() {
        return 3; // WGPUWaitStatus_Error
    }
    // SAFETY: `wgpu_instance` is a live `WGPUInstance` owned by the caller.
    unsafe { dawn_ffi::C_Dawn_InstanceWaitAny(wgpu_instance, future_id, timeout_ns) }
}

/// Waits until all GPU commands previously submitted to `wgpu_queue` have completed via
/// `wgpuQueueOnSubmittedWorkDone(WaitAnyOnly)` + `wgpuInstanceWaitAny(UINT64_MAX)`.
///
/// Unlike `graphite::Context::submit_and_wait()`, this does not acquire Skia's `SharedContext`
/// lock or submit newly inserted pipelined band recordings, matching `OffscreenMetalSurface`'s
/// queue completion fence.
pub fn native_queue_wait_idle(wgpu_instance: *mut c_void, wgpu_queue: *mut c_void) -> bool {
    if wgpu_instance.is_null() || wgpu_queue.is_null() {
        return false;
    }
    // SAFETY: `wgpu_instance` and `wgpu_queue` are live native Dawn handles kept alive by the
    // caller for the duration of the wait.
    unsafe { dawn_ffi::C_Dawn_NativeQueueWaitIdle(wgpu_instance, wgpu_queue) }
}

/// Releases a raw Dawn / WebGPU object handle through Skia's isolated proc table.
pub fn release_object(kind: u32, object: *mut c_void) {
    if !object.is_null() {
        // SAFETY: caller transfers ownership of one reference of type `kind`.
        unsafe { dawn_ffi::C_Dawn_ReleaseObject(kind, object) };
    }
}

/// Creates a Graphite Dawn `Context` for `dawn` configured with `gpu_budget_bytes`.
pub(crate) fn make_context_with_budget(
    dawn: &dyn IDawnPlatformGraphicsContext,
    gpu_budget_bytes: usize,
) -> Option<GatedContext> {
    GatedContext::make(|gate| make_context_with_gate(dawn, gpu_budget_bytes, gate))
}

fn make_context_with_gate(
    dawn: &dyn IDawnPlatformGraphicsContext,
    gpu_budget_bytes: usize,
    gate: &'static Gate,
) -> Option<graphite::Context> {
    let instance = dawn.instance_handle();
    let device = dawn.device_handle();
    let queue = dawn.queue_handle();
    if instance.is_null() || device.is_null() || queue.is_null() {
        return None;
    }

    let options = ordered_recordings_options(gpu_budget_bytes, dawn.is_yielding(), gate);
    const _: () = assert!(
        std::mem::size_of::<graphite::Context>()
            == std::mem::size_of::<NonNull<skia_bindings::skgpu_graphite_Context>>()
    );
    const _: () = assert!(
        std::mem::size_of::<graphite::ContextOptions>()
            == std::mem::size_of::<skia_bindings::skgpu_graphite_ContextOptions>()
    );

    // SAFETY: `instance`, `device`, and `queue` are live Dawn handles retained by Skia inside
    // `C_Graphite_MakeDawnContext`. `options` has identical layout to `skgpu_graphite_ContextOptions`.
    // The returned pointer is an owned `skgpu::graphite::Context*` matching `graphite::Context`'s
    // `RefHandle` representation (`NonNull<skgpu_graphite_Context>`).
    unsafe {
        let raw_options =
            (&options as *const graphite::ContextOptions).cast::<skia_bindings::skgpu_graphite_ContextOptions>();
        let raw_context = dawn_ffi::C_Graphite_MakeDawnContext(
            instance,
            device,
            queue,
            dawn.is_yielding(),
            raw_options,
        );
        let ptr = NonNull::new(raw_context)?;
        Some(std::mem::transmute::<
            NonNull<skia_bindings::skgpu_graphite_Context>,
            graphite::Context,
        >(ptr))
    }
}

/// Builds Graphite `ContextOptions` with ordered recordings, `gpu_budget_bytes`, the shared
/// pipeline thread pool (on yielding contexts), and the pipeline caching callback.
fn ordered_recordings_options(
    gpu_budget_bytes: usize,
    is_yielding: bool,
    gate: &'static Gate,
) -> graphite::ContextOptions {
    let mut options = graphite::ContextOptions::new();
    // SAFETY: `Handle<N>` is `repr(transparent)` over `UnsafeCell<N>`, matching the native struct.
    unsafe {
        let native = &mut *(&mut options as *mut graphite::ContextOptions)
            .cast::<skia_bindings::skgpu_graphite_ContextOptions>();
        native.fRequireOrderedRecordings = true;
        native.fGpuBudgetInBytes = gpu_budget_bytes;
        #[cfg(any(target_vendor = "apple", ferro_skia_graphite_shims))]
        if is_yielding {
            native.fExecutor = gate.executor().cast();
        }
        #[cfg(not(any(target_vendor = "apple", ferro_skia_graphite_shims)))]
        let _ = (is_yielding, gate);
    }
    #[cfg(any(target_vendor = "apple", ferro_skia_graphite_shims))]
    ferroui_skia_graphite::graphite::pipeline_record::attach_caching_callback(&mut options);
    options
}

/// Maps a [`DawnTextureFormat`] to the matching Skia [`ColorType`] for Graphite surface wrapping.
pub(crate) fn color_type_for_dawn_format(format: DawnTextureFormat) -> ColorType {
    match format.to_unorm() {
        DawnTextureFormat::Rgba8Unorm => ColorType::RGBA8888,
        DawnTextureFormat::Bgra8Unorm => ColorType::BGRA8888,
        DawnTextureFormat::Rgb10a2Unorm => ColorType::RGBA1010102,
        DawnTextureFormat::Rgba16Float => ColorType::RGBAF16,
        DawnTextureFormat::R8Unorm => ColorType::Alpha8,
        DawnTextureFormat::Rg8Unorm => ColorType::R8G8UNorm,
        _ => ColorType::BGRA8888,
    }
}

/// Wraps a [`DawnTextureInfo`] into a Skia Graphite [`graphite::BackendTexture`] via the opaque
/// `C_BackendTextures_MakeDawn*` shims. Returns an invalid default `BackendTexture` when
/// `skia-bindings` was built without `FERROUI_SKIA_DAWN=1`.
pub fn graphite_backend_texture(info: &DawnTextureInfo) -> graphite::BackendTexture {
    #[cfg(not(ferro_skia_graphite_dawn))]
    {
        let _ = info;
        graphite::BackendTexture::new()
    }
    #[cfg(ferro_skia_graphite_dawn)]
    {
        use ferroui_dawn::DawnTextureAspect;
        let mut texture = graphite::BackendTexture::new();
        // SAFETY: `texture` is a valid default-constructed `BackendTexture`; we destroy it in place
        // and placement-new the Dawn backend texture (identical to `graphite_vulkan.rs`). The caller
        // guarantees the underlying `WGPUTexture` or `WGPUTextureView` outlives any wrapped surface.
        unsafe {
            let native = (&mut texture as *mut graphite::BackendTexture)
                .cast::<skia_bindings::skgpu_graphite_BackendTexture>();
            skia_bindings::C_BackendTexture_destruct(native);

            let sample_count = info.sample_count.clamp(1, u8::MAX as u32) as u8;
            let mipmapped = info.mip_level_count > 1;
            let raw_format = info.format.as_raw();
            let raw_view_format = info.effective_view_format().as_raw();
            let raw_usage = info.usage.bits();
            let raw_aspect = info.aspect.as_raw();

            if info.texture_handle != 0 {
                let is_simple_texture = info.aspect == DawnTextureAspect::All
                    && info.slice == 0
                    && raw_view_format == raw_format;
                if is_simple_texture {
                    dawn_ffi::C_BackendTextures_MakeDawn(native, info.texture_ptr());
                } else {
                    dawn_ffi::C_BackendTextures_MakeDawnWithInfo(
                        native,
                        info.pixel_size.width,
                        info.pixel_size.height,
                        sample_count,
                        mipmapped,
                        raw_format,
                        raw_view_format,
                        raw_usage,
                        raw_aspect,
                        info.slice,
                        info.texture_ptr(),
                    );
                }
            } else if info.texture_view_handle != 0 {
                dawn_ffi::C_BackendTextures_MakeDawnTextureView(
                    native,
                    info.pixel_size.width,
                    info.pixel_size.height,
                    sample_count,
                    mipmapped,
                    raw_format,
                    raw_view_format,
                    raw_usage,
                    raw_aspect,
                    info.slice,
                    info.texture_view_ptr(),
                );
            } else {
                // Re-construct an invalid default `BackendTexture` so Drop runs on initialized memory.
                dawn_ffi::C_BackendTextures_MakeDawn(native, std::ptr::null_mut());
            }
        }
        texture
    }
}

struct AsyncReadBox {
    on_complete: Box<dyn FnOnce(Option<AsyncReadPixelsResult>)>,
}

unsafe extern "C" fn async_read_trampoline(
    user_context: *mut c_void,
    success: bool,
    pixels: *const c_void,
    row_bytes: usize,
    width: c_int,
    height: c_int,
) {
    if user_context.is_null() {
        return;
    }
    // SAFETY: `user_context` was allocated via `Box::into_raw(Box::new(AsyncReadBox { .. }))` and
    // Skia invokes the callback at most once.
    let callback = unsafe { Box::from_raw(user_context.cast::<AsyncReadBox>()) };
    let result = if success && !pixels.is_null() && width > 0 && height > 0 && row_bytes > 0 {
        let total_bytes = row_bytes.saturating_mul(height as usize);
        // SAFETY: Skia guarantees `pixels` is valid for `row_bytes * height` bytes during callback.
        let slice = unsafe { std::slice::from_raw_parts(pixels.cast::<u8>(), total_bytes) };
        Some(AsyncReadPixelsResult {
            pixels: slice.to_vec(),
            row_bytes,
            width,
            height,
        })
    } else {
        None
    };
    (callback.on_complete)(result);
}

/// Enqueues a non-yielding asynchronous surface readback (`C_Context_asyncReadPixels`).
///
/// The caller must submit non-blocking work (`context.submit(None)`) after calling this function
/// and poll `checkAsyncWorkCompletion` + Dawn device/instance events until `on_complete` fires.
pub fn context_async_read_pixels(
    context: &mut graphite::Context,
    surface: &mut Surface,
    dst_info: &ImageInfo,
    src_origin: (i32, i32),
    on_complete: impl FnOnce(Option<AsyncReadPixelsResult>) + 'static,
) {
    const _: () = assert!(
        std::mem::size_of::<ImageInfo>() == std::mem::size_of::<skia_bindings::SkImageInfo>()
    );
    const _: () = assert!(
        std::mem::size_of::<Surface>() == std::mem::size_of::<*mut skia_bindings::SkSurface>()
    );
    let boxed = Box::into_raw(Box::new(AsyncReadBox {
        on_complete: Box::new(on_complete),
    }));
    // SAFETY: `context`, `surface`, and `dst_info` are transparent handles over their native
    // Skia counterparts; `boxed` is reclaimed exactly once in `async_read_trampoline`.
    unsafe {
        let raw_context =
            *(context as *mut graphite::Context).cast::<*mut skia_bindings::skgpu_graphite_Context>();
        let raw_surface = *(surface as *mut Surface).cast::<*mut skia_bindings::SkSurface>();
        let raw_info = (dst_info as *const ImageInfo).cast::<skia_bindings::SkImageInfo>();
        dawn_ffi::C_Context_asyncReadPixels(
            raw_context,
            raw_surface,
            raw_info,
            src_origin.0,
            src_origin.1,
            Some(async_read_trampoline),
            boxed.cast::<c_void>(),
        );
    }
}

/// Boxed-callback adapter registered into `ferroui-skia-graphite` so
/// [`ferroui_skia_graphite::GraphiteGrContext::async_read_pixels`] dispatches without a direct
/// crate dependency on Dawn.
pub(crate) fn context_async_read_pixels_boxed(
    context: &mut graphite::Context,
    surface: &mut Surface,
    info: &ImageInfo,
    src_origin: (i32, i32),
    on_complete: Box<dyn FnOnce(Option<AsyncReadPixelsResult>)>,
) {
    context_async_read_pixels(context, surface, info, src_origin, on_complete);
}

/// Standalone Graphite context and recorder over a Dawn platform graphics context, mirroring
/// `GraphiteVulkanContext`.
pub struct GraphiteDawnContext {
    recorder: graphite::Recorder,
    context: graphite::Context,
    // After the context, which waits for the jobs that hold it.
    gate: ContextGate,
    dawn: Rc<dyn IDawnPlatformGraphicsContext>,
}

impl GraphiteDawnContext {
    /// Creates a Graphite Dawn context and recorder with the default GPU budget.
    pub fn new(dawn: Rc<dyn IDawnPlatformGraphicsContext>) -> Option<Self> {
        let current = dawn.ensure_current();
        let budget = ferroui_skia_graphite::default_graphite_gpu_budget(None);
        let context = make_context_with_budget(&*dawn, budget);
        let made = context.and_then(|context| {
            let (mut context, gate) = context.into_parts();
            context.make_recorder(None).map(|recorder| (recorder, context, gate))
        });
        current.dispose();
        let (recorder, context, gate) = made?;
        Some(Self { recorder, context, gate, dawn })
    }

    /// Mutable access to the Graphite recorder for drawing.
    pub fn recorder(&mut self) -> &mut graphite::Recorder {
        &mut self.recorder
    }

    /// Wraps a Dawn texture (or texture view) into a Graphite [`Surface`].
    pub fn wrap_texture(
        &mut self,
        info: &DawnTextureInfo,
        color_type: ColorType,
        props: &SurfaceProps,
    ) -> Option<Surface> {
        let backend = graphite_backend_texture(info);
        graphite::surfaces::wrap_backend_texture(
            &mut self.recorder,
            &backend,
            color_type,
            ColorSpace::new_srgb(),
            Some(props),
        )
    }

    /// Creates an offscreen Graphite render target surface owned by this recorder.
    pub fn make_surface(&mut self, info: &ImageInfo, props: &SurfaceProps) -> Option<Surface> {
        graphite::surfaces::render_target(
            &mut self.recorder,
            info,
            skia_safe::gpu::Mipmapped::No,
            Some(props),
            None,
        )
    }

    /// Snaps the recorder, inserts the recording, and submits non-blocking work to the Dawn queue.
    pub fn flush(&mut self) -> bool {
        let Some(mut recording) = self.gate.get().compiling(|| self.recorder.snap()) else {
            return self.context.submit(None);
        };
        let info = InsertRecordingInfo::new(&mut recording);
        let inserted = self.gate.get().compiling(|| self.context.insert_recording(&info)) == graphite::InsertStatus::Success;
        inserted && self.context.submit(None)
    }

    /// Enqueues a non-yielding async readback and submits non-blocking work.
    pub fn read_pixels_async(
        &mut self,
        surface: &mut Surface,
        info: &ImageInfo,
        src_origin: (i32, i32),
        on_complete: impl FnOnce(Option<AsyncReadPixelsResult>) + 'static,
    ) {
        let _ = self.flush();
        let context = &mut self.context;
        self.gate.get().compiling(|| context_async_read_pixels(context, surface, info, src_origin, on_complete));
        let _ = self.context.submit(None);
    }

    /// Pumps Dawn events and Graphite async work completion without blocking.
    pub fn poll(&mut self) {
        self.dawn.tick();
        // SAFETY: `self.context` is an owned live `graphite::Context`.
        unsafe {
            let raw = *(&mut self.context as *mut graphite::Context)
                .cast::<*mut skia_bindings::skgpu_graphite_Context>();
            (*raw).checkAsyncWorkCompletion();
        }
    }

    /// Reads back pixels by driving [`read_pixels_async`](Self::read_pixels_async) and pumping
    /// Dawn + Graphite completions (native yielding contexts only).
    #[cfg(not(target_os = "emscripten"))]
    pub fn read_pixels(
        &mut self,
        surface: &mut Surface,
        info: &ImageInfo,
        src_origin: (i32, i32),
    ) -> Option<AsyncReadPixelsResult> {
        use std::sync::{Arc, Mutex};
        let slot: Arc<Mutex<Option<Option<AsyncReadPixelsResult>>>> = Arc::new(Mutex::new(None));
        let slot_cb = slot.clone();
        self.read_pixels_async(surface, info, src_origin, move |result| {
            *slot_cb.lock().unwrap_or_else(|e| e.into_inner()) = Some(result);
        });
        for _ in 0..4096 {
            self.poll();
            if let Some(done) = slot.lock().unwrap_or_else(|e| e.into_inner()).take() {
                return done;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        None
    }

    /// Whether the underlying Dawn device or Graphite context was lost.
    pub fn is_lost(&self) -> bool {
        self.dawn.is_lost() || self.context.is_device_lost()
    }
}

// -----------------------------------------------------------------------------
// Native Dawn runtime bridge (desktop & mobile; excluded on Emscripten)
// -----------------------------------------------------------------------------

#[cfg(not(target_os = "emscripten"))]
mod native_runtime {
    use super::*;
    use ferroui_rendering_contracts::platform::IOptionalFeatureProvider;
    use ferroui_rendering_contracts::reactive::IDisposable;
    use ferroui_rendering_contracts::PixelSize;
    use ferroui_dawn::{
        DawnAdapterInfo, DawnBackendType, DawnCompositeAlphaMode, DawnContext, DawnError,
        DawnLimits, DawnOffscreenTexture, DawnOptions, DawnPlatformSpecificOptions,
        DawnPresentMode, DawnSurfaceAcquireError, DawnTextureFormat, DawnTextureUsage,
        IDawnDevice, IDawnDeviceFactory,
    };
    use std::any::{Any, TypeId};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Condvar, Mutex, Weak};
    use std::thread::ThreadId;

    struct ReentrantLockState {
        owner: Option<ThreadId>,
        depth: usize,
    }

    struct ReentrantLock {
        state: Mutex<ReentrantLockState>,
        cv: Condvar,
    }

    impl ReentrantLock {
        fn new() -> Self {
            Self {
                state: Mutex::new(ReentrantLockState { owner: None, depth: 0 }),
                cv: Condvar::new(),
            }
        }

        fn acquire(self: &Arc<Self>) -> Rc<dyn IDisposable> {
            let current = std::thread::current().id();
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            while state.owner.is_some() && state.owner != Some(current) {
                state = self.cv.wait(state).unwrap_or_else(|e| e.into_inner());
            }
            state.owner = Some(current);
            state.depth += 1;
            Rc::new(ReentrantLockGuard {
                lock: self.clone(),
                released: AtomicBool::new(false),
            })
        }

        fn release(&self) {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if state.depth > 0 {
                state.depth -= 1;
                if state.depth == 0 {
                    state.owner = None;
                    self.cv.notify_one();
                }
            }
        }
    }

    struct ReentrantLockGuard {
        lock: Arc<ReentrantLock>,
        released: AtomicBool,
    }

    impl IDisposable for ReentrantLockGuard {
        fn dispose(&self) {
            if !self.released.swap(true, Ordering::AcqRel) {
                self.lock.release();
            }
        }
    }

    impl Drop for ReentrantLockGuard {
        fn drop(&mut self) {
            self.dispose();
        }
    }

    struct RawHandles {
        instance: usize,
        adapter: usize,
        device: usize,
        queue: usize,
    }

    /// Native Dawn device backed by `skia-bindings`'s isolated `C_Dawn_NativeCreateDevice` bridge.
    ///
    /// Shared across desktop and mobile platforms (`Windows`, `macOS`, `iOS`, `Linux`, `Android`)
    /// and offscreen headless harnesses.
    pub struct NativeDawnDevice {
        handles: RawHandles,
        backend_type: DawnBackendType,
        adapter_info: DawnAdapterInfo,
        limits: DawnLimits,
        yielding: bool,
        lock: Arc<ReentrantLock>,
        disposed: AtomicBool,
        self_weak: Weak<NativeDawnDevice>,
    }

    // SAFETY: Dawn handles are created with `ImplicitDeviceSynchronization` where supported and
    // serialized via `lock` / Dawn's internal thread-safe refcounting.
    unsafe impl Send for NativeDawnDevice {}
    unsafe impl Sync for NativeDawnDevice {}

    impl NativeDawnDevice {
        /// Creates a native Dawn device honoring `options` (including backend fallback order,
        /// power preference, validation toggle, and unsafe APIs toggle).
        pub fn new(options: &DawnOptions) -> Result<Arc<Self>, DawnError> {
            let resolved_backends = options.resolved_backend_priority();
            let power_pref = options.power_preference.to_wgpu_power_preference();
            let enable_validation = options.enable_validation;
            let allow_unsafe_apis = options.allow_unsafe_apis;

            let candidates: Vec<u32> = if resolved_backends.is_empty() {
                vec![0]
            } else {
                resolved_backends
                    .iter()
                    .map(|backend| backend.to_wgpu_backend_type())
                    .collect()
            };

            for requested_backend in candidates {
                let mut instance: *mut c_void = std::ptr::null_mut();
                let mut adapter: *mut c_void = std::ptr::null_mut();
                let mut device: *mut c_void = std::ptr::null_mut();
                let mut queue: *mut c_void = std::ptr::null_mut();
                let mut actual_backend: u32 = 0;
                let mut vendor_id: u32 = 0;
                let mut device_id: u32 = 0;
                let mut max_tex_dim_2d: u32 = 0;

                // SAFETY: all output pointers point to valid local variables on the stack.
                let created = unsafe {
                    dawn_ffi::C_Dawn_NativeCreateDevice(
                        requested_backend,
                        power_pref,
                        enable_validation,
                        allow_unsafe_apis,
                        &mut instance,
                        &mut adapter,
                        &mut device,
                        &mut queue,
                        &mut actual_backend,
                        &mut vendor_id,
                        &mut device_id,
                        &mut max_tex_dim_2d,
                    )
                };
                if !created {
                    continue;
                }

                let backend_type = DawnBackendType::from_wgpu_backend_type(actual_backend)
                    .unwrap_or(DawnBackendType::Auto);
                let adapter_info = DawnAdapterInfo {
                    backend_type,
                    vendor_id,
                    device_id,
                    ..Default::default()
                };
                let mut limits = DawnLimits::default();
                if max_tex_dim_2d > 0 {
                    limits.max_texture_dimension_2d = max_tex_dim_2d;
                }
                let yielding = options.yielding && backend_type != DawnBackendType::WebGPU;

                return Ok(Arc::new_cyclic(|weak| Self {
                    handles: RawHandles {
                        instance: instance as usize,
                        adapter: adapter as usize,
                        device: device as usize,
                        queue: queue as usize,
                    },
                    backend_type,
                    adapter_info,
                    limits,
                    yielding,
                    lock: Arc::new(ReentrantLock::new()),
                    disposed: AtomicBool::new(false),
                    self_weak: weak.clone(),
                }));
            }

            Err(DawnError::new(
                "Unable to initialize a native Dawn adapter/device for any requested backend",
            ))
        }

        fn release_handles(&self) {
            if self.disposed.swap(true, Ordering::AcqRel) {
                return;
            }
            // Release in reverse dependency order: queue -> device -> adapter -> instance.
            release_object(OBJECT_QUEUE, self.handles.queue as *mut c_void);
            release_object(OBJECT_DEVICE, self.handles.device as *mut c_void);
            release_object(OBJECT_ADAPTER, self.handles.adapter as *mut c_void);
            release_object(OBJECT_INSTANCE, self.handles.instance as *mut c_void);
        }
    }

    impl Drop for NativeDawnDevice {
        fn drop(&mut self) {
            self.release_handles();
        }
    }

    impl IOptionalFeatureProvider for NativeDawnDevice {
        fn try_get_feature(&self, _feature_type: TypeId) -> Option<Rc<dyn Any>> {
            None
        }
    }

    impl IDawnDevice for NativeDawnDevice {
        fn instance_handle(&self) -> *mut c_void {
            if self.disposed.load(Ordering::Acquire) {
                std::ptr::null_mut()
            } else {
                self.handles.instance as *mut c_void
            }
        }

        fn adapter_handle(&self) -> *mut c_void {
            if self.disposed.load(Ordering::Acquire) {
                std::ptr::null_mut()
            } else {
                self.handles.adapter as *mut c_void
            }
        }

        fn device_handle(&self) -> *mut c_void {
            if self.disposed.load(Ordering::Acquire) {
                std::ptr::null_mut()
            } else {
                self.handles.device as *mut c_void
            }
        }

        fn queue_handle(&self) -> *mut c_void {
            if self.disposed.load(Ordering::Acquire) {
                std::ptr::null_mut()
            } else {
                self.handles.queue as *mut c_void
            }
        }

        fn backend_type(&self) -> DawnBackendType {
            self.backend_type
        }

        fn adapter_info(&self) -> DawnAdapterInfo {
            self.adapter_info.clone()
        }

        fn limits(&self) -> DawnLimits {
            self.limits
        }

        fn is_yielding(&self) -> bool {
            self.yielding
        }

        fn is_lost(&self) -> bool {
            if self.disposed.load(Ordering::Acquire) {
                return true;
            }
            // SAFETY: `self.handles.device` is live while `disposed == false`.
            unsafe { dawn_ffi::C_Dawn_NativeDeviceIsLost(self.handles.device as *mut c_void) }
        }

        fn lock(&self) -> Rc<dyn IDisposable> {
            self.lock.acquire()
        }

        fn tick(&self) {
            if self.disposed.load(Ordering::Acquire) {
                return;
            }
            device_tick(self.handles.device as *mut c_void);
            instance_process_events(self.handles.instance as *mut c_void);
        }

        fn create_offscreen_texture(
            &self,
            size: PixelSize,
            format: DawnTextureFormat,
            usage: DawnTextureUsage,
        ) -> Result<DawnOffscreenTexture, DawnError> {
            if self.is_lost() {
                return Err(DawnError::new("Cannot create an offscreen texture on a lost Dawn device"));
            }
            if size.width <= 0 || size.height <= 0 {
                return Err(DawnError::new(format!(
                    "Invalid offscreen Dawn texture dimensions {size}"
                )));
            }
            let owner = self
                .self_weak
                .upgrade()
                .ok_or_else(|| DawnError::new("Dawn device has already been dropped"))?;
            // SAFETY: `self.handles.device` is live and non-null.
            let raw_tex = unsafe {
                dawn_ffi::C_Dawn_NativeCreateOffscreenTexture(
                    self.handles.device as *mut c_void,
                    size.width as u32,
                    size.height as u32,
                    format.as_raw(),
                    usage.bits(),
                )
            };
            if raw_tex.is_null() {
                return Err(DawnError::new(format!(
                    "Dawn failed to create {size} offscreen texture ({format:?})"
                )));
            }
            DawnOffscreenTexture::new(
                owner,
                raw_tex,
                size,
                format,
                usage,
                Some(Box::new(|info| {
                    release_object(OBJECT_TEXTURE, info.texture_ptr());
                })),
            )
        }

        fn dispose(&self) {
            self.release_handles();
        }
    }

    /// [`IDawnDeviceFactory`] implementation backed by [`NativeDawnDevice`].
    pub struct NativeDawnDeviceFactory {
        options: DawnOptions,
        use_shared_device: bool,
        shared_device: Mutex<Option<Arc<dyn IDawnDevice>>>,
    }

    impl Default for NativeDawnDeviceFactory {
        fn default() -> Self {
            Self::new(DawnOptions::default())
        }
    }

    impl NativeDawnDeviceFactory {
        /// Creates a factory sharing one lazily-initialized native Dawn device across contexts.
        pub fn new(options: DawnOptions) -> Self {
            Self {
                options,
                use_shared_device: true,
                shared_device: Mutex::new(None),
            }
        }

        /// Creates a factory that allocates a dedicated native Dawn device per context.
        pub fn per_context(options: DawnOptions) -> Self {
            Self {
                options,
                use_shared_device: false,
                shared_device: Mutex::new(None),
            }
        }
    }

    impl IDawnDeviceFactory for NativeDawnDeviceFactory {
        fn uses_shared_device(&self) -> bool {
            self.use_shared_device
        }

        fn get_shared_device(
            &self,
            _platform_options: &DawnPlatformSpecificOptions,
        ) -> Arc<dyn IDawnDevice> {
            assert!(
                self.use_shared_device,
                "NativeDawnDeviceFactory is configured for per-context devices"
            );
            let mut slot = self.shared_device.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(existing) = slot.as_ref().filter(|device| !device.is_lost()) {
                return existing.clone();
            }
            let created: Arc<dyn IDawnDevice> = NativeDawnDevice::new(&self.options)
                .unwrap_or_else(|err| panic!("Failed to create shared native Dawn device: {err}"));
            *slot = Some(created.clone());
            created
        }

        fn create_device(
            &self,
            _platform_options: &DawnPlatformSpecificOptions,
        ) -> Result<Arc<dyn IDawnDevice>, DawnError> {
            assert!(
                !self.use_shared_device,
                "NativeDawnDeviceFactory is configured for a shared device"
            );
            Ok(NativeDawnDevice::new(&self.options)?)
        }
    }

    /// Convenience helper creating a [`NativeDawnDevice`] wrapped in a [`DawnContext`].
    pub fn create_native_dawn_context(options: &DawnOptions) -> Result<Rc<DawnContext>, DawnError> {
        let device = NativeDawnDevice::new(options)?;
        DawnContext::with_surface_options(
            device,
            &DawnPlatformSpecificOptions::default(),
            options.present_mode,
            options.alpha_mode,
        )
    }

    /// Creates an [`ferroui_dawn::offscreen::OffscreenDawnGraphics`] backed by a real
    /// [`NativeDawnDeviceFactory`] configured from environment overrides (`FERROUI_DAWN_*`).
    pub fn native_offscreen_dawn_graphics() -> Arc<ferroui_dawn::offscreen::OffscreenDawnGraphics> {
        let options = DawnOptions::default().with_env_overrides();
        let platform_options = DawnPlatformSpecificOptions::default();
        let factory = Arc::new(NativeDawnDeviceFactory::new(options.clone()));
        Arc::new(ferroui_dawn::offscreen::OffscreenDawnGraphics::with_device_factory(
            options,
            platform_options,
            factory,
        ))
    }

    /// Creates an [`ferroui_dawn::offscreen::OffscreenDawnSurface`] wired with real Graphite Dawn
    /// GPU queue completion (`wait_for_shared_dawn_device`) and, under
    /// [`ferroui_dawn::offscreen::OffscreenDawnPresentation::Kept`], real premultiplied RGBA8888
    /// pixel readback (`readback_shared_dawn_texture`).
    pub fn native_offscreen_dawn_surface(
        size: PixelSize,
        scaling: f64,
        presentation: ferroui_dawn::offscreen::OffscreenDawnPresentation,
    ) -> Arc<ferroui_dawn::offscreen::OffscreenDawnSurface> {
        let readback = if presentation == ferroui_dawn::offscreen::OffscreenDawnPresentation::Kept {
            Some(Arc::new(super::super::readback_shared_dawn_texture)
                as Arc<dyn Fn(&DawnTextureInfo) -> Option<Vec<u8>> + Send + Sync>)
        } else {
            None
        };
        ferroui_dawn::offscreen::OffscreenDawnSurface::with_format_and_readback(
            size,
            scaling,
            DawnTextureFormat::Bgra8Unorm,
            presentation,
            Some(Arc::new(super::super::wait_for_shared_dawn_device)),
            readback,
        )
    }

    /// Safe RAII wrapper around a native `WGPUSurface` created through the `skia-bindings` bridge.
    ///
    /// Used by desktop/mobile platform crates (`Win32`, `macOS`, `iOS`, `Linux`, `Android`) to
    /// configure, acquire textures from, and present Dawn surfaces without linking Dawn C++ headers.
    pub struct NativeDawnSurface {
        handle: *mut c_void,
    }

    impl NativeDawnSurface {
        /// Creates a Dawn surface bound to a `CAMetalLayer*` (macOS / iOS).
        ///
        /// # Safety
        /// `ca_metal_layer` must be a valid `CAMetalLayer*` that outlives the returned surface.
        pub unsafe fn from_metal_layer(
            wgpu_instance: *mut c_void,
            ca_metal_layer: *mut c_void,
        ) -> Option<Self> {
            let handle =
                unsafe { dawn_ffi::C_Dawn_NativeCreateSurfaceMetalLayer(wgpu_instance, ca_metal_layer) };
            (!handle.is_null()).then_some(Self { handle })
        }

        /// Creates a Dawn surface bound to a Win32 `(HINSTANCE, HWND)` pair.
        ///
        /// # Safety
        /// `hwnd` must be a valid Win32 window handle that outlives the returned surface.
        pub unsafe fn from_win32_hwnd(
            wgpu_instance: *mut c_void,
            hinstance: *mut c_void,
            hwnd: *mut c_void,
        ) -> Option<Self> {
            let handle =
                unsafe { dawn_ffi::C_Dawn_NativeCreateSurfaceWin32Hwnd(wgpu_instance, hinstance, hwnd) };
            (!handle.is_null()).then_some(Self { handle })
        }

        /// Creates a Dawn surface bound to an X11 `(Display*, Window)` pair.
        ///
        /// # Safety
        /// `display` and `window` must remain valid while the surface is alive.
        pub unsafe fn from_xlib(
            wgpu_instance: *mut c_void,
            display: *mut c_void,
            window: u64,
        ) -> Option<Self> {
            let handle =
                unsafe { dawn_ffi::C_Dawn_NativeCreateSurfaceXlib(wgpu_instance, display, window) };
            (!handle.is_null()).then_some(Self { handle })
        }

        /// Creates a Dawn surface bound to a Wayland `(wl_display*, wl_surface*)` pair.
        ///
        /// # Safety
        /// `wl_display` and `wl_surface` must remain valid while the surface is alive.
        pub unsafe fn from_wayland(
            wgpu_instance: *mut c_void,
            wl_display: *mut c_void,
            wl_surface: *mut c_void,
        ) -> Option<Self> {
            let handle =
                unsafe { dawn_ffi::C_Dawn_NativeCreateSurfaceWayland(wgpu_instance, wl_display, wl_surface) };
            (!handle.is_null()).then_some(Self { handle })
        }

        /// Creates a Dawn surface bound to an Android `ANativeWindow*`.
        ///
        /// # Safety
        /// `a_native_window` must remain valid while the surface is alive.
        pub unsafe fn from_android(
            wgpu_instance: *mut c_void,
            a_native_window: *mut c_void,
        ) -> Option<Self> {
            let handle =
                unsafe { dawn_ffi::C_Dawn_NativeCreateSurfaceAndroid(wgpu_instance, a_native_window) };
            (!handle.is_null()).then_some(Self { handle })
        }

        /// Raw `WGPUSurface` handle.
        pub fn handle(&self) -> *mut c_void {
            self.handle
        }

        /// Configures the surface swapchain for rendering on `wgpu_device`.
        pub fn configure(
            &self,
            wgpu_device: *mut c_void,
            size: PixelSize,
            format: DawnTextureFormat,
            usage: DawnTextureUsage,
            present_mode: DawnPresentMode,
            alpha_mode: DawnCompositeAlphaMode,
        ) -> Result<(), DawnError> {
            if size.width <= 0 || size.height <= 0 {
                return Err(DawnError::new(format!("Invalid surface size {size}")));
            }
            // SAFETY: `self.handle` is owned and live; `wgpu_device` is provided by the caller.
            let ok = unsafe {
                dawn_ffi::C_Dawn_NativeSurfaceConfigure(
                    self.handle,
                    wgpu_device,
                    size.width as u32,
                    size.height as u32,
                    format.as_raw(),
                    usage.bits(),
                    present_mode.to_wgpu_present_mode(),
                    alpha_mode.to_wgpu_composite_alpha_mode(),
                )
            };
            if ok {
                Ok(())
            } else {
                Err(DawnError::new("Failed to configure native Dawn surface"))
            }
        }

        /// Acquires the current swapchain `WGPUTexture` (caller releases via
        /// `release_object(OBJECT_TEXTURE, ptr)` after present).
        pub fn get_current_texture(&self) -> Result<*mut c_void, DawnSurfaceAcquireError> {
            let mut status: u32 = 0;
            // SAFETY: `self.handle` is owned and live.
            let texture = unsafe {
                dawn_ffi::C_Dawn_NativeSurfaceGetCurrentTexture(self.handle, &mut status)
            };
            if !texture.is_null() {
                return Ok(texture);
            }
            Err(match status {
                3 => DawnSurfaceAcquireError::NotReady, // Timeout
                4 => DawnSurfaceAcquireError::Outdated,
                5 => DawnSurfaceAcquireError::Lost,
                other => DawnSurfaceAcquireError::Other(DawnError::new(format!(
                    "SurfaceGetCurrentTexture failed with status {other}"
                ))),
            })
        }

        /// Presents the currently acquired swapchain texture.
        pub fn present(&self) -> Result<(), DawnError> {
            // SAFETY: `self.handle` is owned and live.
            if unsafe { dawn_ffi::C_Dawn_NativeSurfacePresent(self.handle) } {
                Ok(())
            } else {
                Err(DawnError::new("Failed to present native Dawn surface"))
            }
        }

        /// Unconfigures the surface swapchain.
        pub fn unconfigure(&self) {
            // SAFETY: `self.handle` is owned and live.
            unsafe { dawn_ffi::C_Dawn_NativeSurfaceUnconfigure(self.handle) };
        }
    }

    impl Drop for NativeDawnSurface {
        fn drop(&mut self) {
            if !self.handle.is_null() {
                self.unconfigure();
                release_object(OBJECT_SURFACE, self.handle);
                self.handle = std::ptr::null_mut();
            }
        }
    }
}

#[cfg(not(target_os = "emscripten"))]
pub use native_runtime::{
    create_native_dawn_context, native_offscreen_dawn_graphics, native_offscreen_dawn_surface,
    NativeDawnDevice, NativeDawnDeviceFactory, NativeDawnSurface,
};
