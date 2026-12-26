//! Skia Graphite on Google Dawn / WebGPU (`#2416`, `#2423`).
//!
//! Supports both yielding native Dawn (`TimedWaitAny`, pipelined band layers, lock-free queue
//! synchronization) and non-yielding browser WebGPU (`emdawnwebgpu`, zero blocking waits).

mod graphite_dawn;
mod graphite_dawn_external_objects_feature;
mod graphite_dawn_gpu;
#[cfg(feature = "media3d")]
pub(crate) mod scene3d;

pub use ferroui_skia_graphite::AsyncReadPixelsResult;
pub use graphite_dawn::{
    context_async_read_pixels, device_tick, graphite_backend_texture, instance_process_events,
    instance_wait_any, native_queue_wait_idle, release_object, set_native_procs,
    GraphiteDawnContext, OBJECT_ADAPTER, OBJECT_BUFFER, OBJECT_DEVICE, OBJECT_INSTANCE,
    OBJECT_QUEUE, OBJECT_SURFACE, OBJECT_TEXTURE, OBJECT_TEXTURE_VIEW,
};
#[cfg(not(target_os = "emscripten"))]
pub use graphite_dawn::{
    create_native_dawn_context, native_offscreen_dawn_graphics, native_offscreen_dawn_surface,
    NativeDawnDevice, NativeDawnDeviceFactory, NativeDawnSurface,
};
pub use graphite_dawn_external_objects_feature::GraphiteDawnExternalObjectsFeature;
pub use graphite_dawn_gpu::{DawnLayerTexture, GraphiteDawnRenderTarget, GraphiteDawnSkiaGpu};
#[cfg(not(target_os = "emscripten"))]
pub use graphite_dawn_gpu::{readback_shared_dawn_texture, wait_for_shared_dawn_device};

use ferroui_base::platform::{IOptionalFeatureProvider, IPlatformGraphicsContext};
#[cfg(feature = "app-builder")]
use ferroui_base::{FerroLocator, LocatorExtensions};
#[cfg(feature = "app-builder")]
use ferroui_controls::AppBuilder;
use ferroui_dawn::IDawnPlatformGraphicsContext;
use ferroui_skia_core::gpu::{
    register_gpu_factory, ISkiaGpu, ISkiaGpuFactory, SkiaGpuCreateOptions,
    SkiaGpuFactoryCapabilities,
};
use ferroui_skia_core::SkiaGpuBackendPreference;
#[cfg(feature = "app-builder")]
use ferroui_skia_core::{SkiaOptions, SkiaPlatform};
use std::rc::Rc;
use std::sync::Arc;

/// Whether an explicit backend override string (typically `FERROUI_SKIA_BACKEND`) selects Dawn.
pub fn selects_dawn(asked: Option<&str>) -> bool {
    asked.is_some_and(|value| {
        SkiaGpuBackendPreference::from_env_str(value) == Some(SkiaGpuBackendPreference::Dawn)
    })
}

/// Factory creating [`GraphiteDawnSkiaGpu`] for Dawn / WebGPU platform graphics contexts.
pub struct GraphiteDawnGpuFactory;

impl ISkiaGpuFactory for GraphiteDawnGpuFactory {
    fn id(&self) -> &'static str {
        "graphite-dawn"
    }

    fn priority(&self) -> i32 {
        300
    }

    fn capabilities(&self) -> SkiaGpuFactoryCapabilities {
        SkiaGpuFactoryCapabilities { dawn: true, graphite: true, ..SkiaGpuFactoryCapabilities::default() }
    }

    fn try_create_gpu(
        &self,
        graphics_context: &Rc<dyn IPlatformGraphicsContext>,
        options: SkiaGpuCreateOptions,
    ) -> Option<Rc<dyn ISkiaGpu>> {
        let features: &dyn IOptionalFeatureProvider = &**graphics_context;
        let dawn = features.try_get::<dyn IDawnPlatformGraphicsContext>()?;
        GraphiteDawnSkiaGpu::try_new(dawn, options.max_resource_bytes)
            .map(|gpu| gpu as Rc<dyn ISkiaGpu>)
    }
}

/// Registers the Graphite Dawn GPU factory and async pixel-readback hook with `ferroui-skia-core`
/// and `ferroui-skia-graphite`.
pub fn register_factories() {
    ferroui_skia_graphite::register_async_read_pixels_hook(graphite_dawn::context_async_read_pixels_boxed);
    register_gpu_factory(Arc::new(GraphiteDawnGpuFactory));
    #[cfg(feature = "media3d")]
    scene3d::register();
}

/// Application builder extension enabling Skia Graphite Dawn rendering (`#2423`).
#[cfg(feature = "app-builder")]
pub trait SkiaDawnApplicationExtensions {
    /// Registers the Graphite Dawn GPU factory and initializes [`SkiaPlatform`].
    fn use_skia_dawn(&self) -> AppBuilder;
}

#[cfg(feature = "app-builder")]
impl SkiaDawnApplicationExtensions for AppBuilder {
    fn use_skia_dawn(&self) -> AppBuilder {
        self.use_rendering_subsystem(
            || {
                register_factories();
                let options = FerroLocator::current().get_service::<SkiaOptions>();
                SkiaPlatform::initialize_with_options(options.as_deref().copied().unwrap_or_default());
            },
            "Skia (Graphite Dawn)",
        )
    }
}
