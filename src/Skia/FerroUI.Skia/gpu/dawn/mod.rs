//! Skia Graphite on Google Dawn / WebGPU (`#2416`).
//!
//! Opt-in via the `graphite-dawn` Cargo feature (or `dawn-interop` for selection helpers without
//! linking Dawn). Mirrors `gpu/vulkan/graphite_vulkan*` and supports both yielding native Dawn
//! (`TimedWaitAny`) and non-yielding browser WebGPU (`emdawnwebgpu`).

#[cfg(feature = "graphite-dawn")]
mod graphite_dawn;
#[cfg(feature = "graphite-dawn")]
mod graphite_dawn_external_objects_feature;
#[cfg(feature = "graphite-dawn")]
mod graphite_dawn_gpu;

#[cfg(feature = "graphite-dawn")]
pub use graphite_dawn::{
    context_async_read_pixels, device_tick, graphite_backend_texture, instance_process_events,
    instance_wait_any, native_queue_wait_idle, release_object, set_native_procs,
    AsyncReadPixelsResult, GraphiteDawnContext, OBJECT_ADAPTER, OBJECT_BUFFER, OBJECT_DEVICE,
    OBJECT_INSTANCE, OBJECT_QUEUE, OBJECT_SURFACE, OBJECT_TEXTURE, OBJECT_TEXTURE_VIEW,
};
#[cfg(all(feature = "graphite-dawn", not(target_os = "emscripten")))]
pub use graphite_dawn::{
    create_native_dawn_context, native_offscreen_dawn_graphics, native_offscreen_dawn_surface,
    NativeDawnDevice, NativeDawnDeviceFactory, NativeDawnSurface,
};
#[cfg(feature = "graphite-dawn")]
pub use graphite_dawn_external_objects_feature::GraphiteDawnExternalObjectsFeature;
#[cfg(feature = "graphite-dawn")]
pub use graphite_dawn_gpu::{GraphiteDawnRenderTarget, GraphiteDawnSkiaGpu};
#[cfg(all(feature = "graphite-dawn", not(target_os = "emscripten")))]
pub use graphite_dawn_gpu::{readback_shared_dawn_texture, wait_for_shared_dawn_device};

/// Whether an explicit backend override string (typically `FERROUI_SKIA_BACKEND`) selects Dawn.
pub fn selects_dawn(asked: Option<&str>) -> bool {
    asked.is_some_and(|value| {
        crate::SkiaGpuBackendPreference::from_env_str(value) == Some(crate::SkiaGpuBackendPreference::Dawn)
    })
}
