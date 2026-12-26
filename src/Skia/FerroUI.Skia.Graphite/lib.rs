//! Skia Graphite GPU backend for FerroUI (#2423).
//!
//! Provides the core Skia Graphite context, prewarm context, pipeline precompilation, pipelined
//! multi-band frame layers (`IPipelinedLayerTexture`), and optional Metal (`metal` feature) and
//! Vulkan (`vulkan` feature) GPU drivers.

pub mod graphite;
#[cfg(all(target_vendor = "apple", feature = "metal"))]
pub mod metal;
#[cfg(feature = "vulkan")]
pub mod vulkan;

pub mod graphite_metal_ownership;
pub mod metal_libraries;

pub use graphite::{
    default_graphite_gpu_budget, register_async_read_pixels_hook, AsyncReadPixelsResult,
    FrameTarget, GraphiteGrContext, GraphitePrewarmContext, IPipelinedLayerTexture, LayerTexture,
    PipelinedLayerSurface, SharedContext,
};
pub use graphite_metal_ownership::graphite_metal_ownership_fixed;
pub use metal_libraries::register_metal_libraries;

#[cfg(feature = "app-builder")]
use ferroui_base::{FerroLocator, LocatorExtensions};
#[cfg(feature = "app-builder")]
use ferroui_controls::AppBuilder;
#[cfg(any(all(target_vendor = "apple", feature = "metal"), feature = "vulkan"))]
use ferroui_base::platform::{IOptionalFeatureProvider, IPlatformGraphicsContext};
#[cfg(any(all(target_vendor = "apple", feature = "metal"), feature = "vulkan"))]
use ferroui_skia_core::gpu::{
    register_gpu_factory, ISkiaGpu, ISkiaGpuFactory, SkiaGpuCreateOptions,
    SkiaGpuFactoryCapabilities,
};
#[cfg(feature = "app-builder")]
use ferroui_skia_core::{SkiaOptions, SkiaPlatform};
#[cfg(any(all(target_vendor = "apple", feature = "metal"), feature = "vulkan"))]
use std::rc::Rc;
#[cfg(any(all(target_vendor = "apple", feature = "metal"), feature = "vulkan"))]
use std::sync::Arc;

/// Factory creating [`metal::GraphiteMetalSkiaGpu`] for Apple Metal devices.
#[cfg(all(target_vendor = "apple", feature = "metal"))]
pub struct GraphiteMetalGpuFactory;

#[cfg(all(target_vendor = "apple", feature = "metal"))]
impl ISkiaGpuFactory for GraphiteMetalGpuFactory {
    fn id(&self) -> &'static str {
        "graphite-metal"
    }

    fn priority(&self) -> i32 {
        200
    }

    fn capabilities(&self) -> SkiaGpuFactoryCapabilities {
        SkiaGpuFactoryCapabilities { metal: true, graphite: true, ..SkiaGpuFactoryCapabilities::default() }
    }

    fn try_create_gpu(
        &self,
        graphics_context: &Rc<dyn IPlatformGraphicsContext>,
        options: SkiaGpuCreateOptions,
    ) -> Option<Rc<dyn ISkiaGpu>> {
        let features: &dyn IOptionalFeatureProvider = &**graphics_context;
        let device = features.try_get::<dyn ferroui_metal::IMetalDevice>()?;
        if !draws_with_metal() {
            return None;
        }
        Some(metal::GraphiteMetalSkiaGpu::new(device, options.max_resource_bytes, options.use_stencil_buffers))
    }
}

/// Whether a Metal device is drawn with by this crate: an application may ask for Ganesh, where that draws with Metal, too.
#[cfg(all(target_vendor = "apple", feature = "metal"))]
pub(crate) fn draws_with_metal() -> bool {
    !ferroui_skia_core::gpu::has_gpu_factory(|caps| caps.metal && caps.ganesh)
        || ferroui_skia_core::__internal::current_skia_options().effective_gpu_backend()
            != ferroui_skia_core::SkiaGpuBackendPreference::Ganesh
}

/// Factory creating [`vulkan::GraphiteVulkanSkiaGpu`] for Vulkan contexts.
#[cfg(feature = "vulkan")]
pub struct GraphiteVulkanGpuFactory;

#[cfg(feature = "vulkan")]
impl ISkiaGpuFactory for GraphiteVulkanGpuFactory {
    fn id(&self) -> &'static str {
        "graphite-vulkan"
    }

    fn priority(&self) -> i32 {
        200
    }

    fn capabilities(&self) -> SkiaGpuFactoryCapabilities {
        SkiaGpuFactoryCapabilities { vulkan: true, graphite: true, ..SkiaGpuFactoryCapabilities::default() }
    }

    fn try_create_gpu(
        &self,
        graphics_context: &Rc<dyn IPlatformGraphicsContext>,
        options: SkiaGpuCreateOptions,
    ) -> Option<Rc<dyn ISkiaGpu>> {
        let features: &dyn IOptionalFeatureProvider = &**graphics_context;
        let vulkan = features.try_get::<dyn ferroui_vulkan::IVulkanPlatformGraphicsContext>()?;
        let preference = ferroui_skia_core::__internal::current_skia_options().effective_gpu_backend();
        if !vulkan::selects_graphite_preference(preference) {
            return None;
        }
        vulkan::GraphiteVulkanSkiaGpu::try_new(vulkan, options.max_resource_bytes)
            .map(|gpu| gpu as Rc<dyn ISkiaGpu>)
    }
}

/// Registers all Skia Graphite GPU factories enabled by this crate's Cargo features.
pub fn register_factories() {
    #[cfg(all(target_vendor = "apple", feature = "metal"))]
    {
        register_gpu_factory(Arc::new(GraphiteMetalGpuFactory));
        #[cfg(feature = "media3d")]
        metal::scene3d::register();
    }
    #[cfg(feature = "vulkan")]
    {
        register_gpu_factory(Arc::new(GraphiteVulkanGpuFactory));
        #[cfg(feature = "media3d")]
        vulkan::scene3d::register();
    }
}

/// Application builder extension enabling Skia Graphite rendering (`#2423`).
#[cfg(feature = "app-builder")]
pub trait SkiaGraphiteApplicationExtensions {
    /// Registers compiled Skia Graphite GPU factories and initializes [`SkiaPlatform`].
    fn use_skia_graphite(&self) -> AppBuilder;
}

#[cfg(feature = "app-builder")]
impl SkiaGraphiteApplicationExtensions for AppBuilder {
    fn use_skia_graphite(&self) -> AppBuilder {
        self.use_rendering_subsystem(
            || {
                register_factories();
                let options = FerroLocator::current().get_service::<SkiaOptions>();
                SkiaPlatform::initialize_with_options(options.as_deref().copied().unwrap_or_default());
            },
            "Skia (Graphite)",
        )
    }
}
