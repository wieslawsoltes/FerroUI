//! Skia Ganesh GPU backend for FerroUI (`#2423`).
//!
//! Provides [`GaneshGrContext`] and modular GPU drivers behind opt-in features:
//! - `gl`: OpenGL / OpenGL ES / ANGLE / WebGL2 ([`open_gl::GlSkiaGpu`])
//! - `vulkan`: Vulkan ([`vulkan::VulkanSkiaGpu`])
//! - `metal`: Apple Metal ([`metal::GaneshMetalSkiaGpu`]) — works standalone on macOS/iOS with
//!   zero `RUSTFLAGS`.

mod ganesh_gr_context;
#[cfg(all(target_vendor = "apple", feature = "metal"))]
pub mod metal;
#[cfg(feature = "gl")]
pub mod open_gl;
#[cfg(feature = "vulkan")]
pub mod vulkan;

pub use ganesh_gr_context::GaneshGrContext;

#[cfg(any(feature = "gl", feature = "vulkan", all(target_vendor = "apple", feature = "metal")))]
use ferroui_base::platform::{IOptionalFeatureProvider, IPlatformGraphicsContext};
#[cfg(feature = "app-builder")]
use ferroui_base::{FerroLocator, LocatorExtensions};
#[cfg(feature = "app-builder")]
use ferroui_controls::AppBuilder;
#[cfg(any(feature = "gl", feature = "vulkan", all(target_vendor = "apple", feature = "metal")))]
use ferroui_skia_core::gpu::{
    register_gpu_factory, ISkiaGpu, ISkiaGpuFactory, SkiaGpuCreateOptions,
    SkiaGpuFactoryCapabilities,
};
#[cfg(feature = "app-builder")]
use ferroui_skia_core::{SkiaOptions, SkiaPlatform};
#[cfg(any(feature = "gl", feature = "vulkan", all(target_vendor = "apple", feature = "metal")))]
use std::rc::Rc;
#[cfg(any(feature = "gl", feature = "vulkan", all(target_vendor = "apple", feature = "metal")))]
use std::sync::Arc;

/// Factory creating [`open_gl::GlSkiaGpu`] for OpenGL / GLES / WebGL contexts.
#[cfg(feature = "gl")]
pub struct GaneshGlGpuFactory;

#[cfg(feature = "gl")]
impl ISkiaGpuFactory for GaneshGlGpuFactory {
    fn id(&self) -> &'static str {
        "ganesh-gl"
    }

    fn priority(&self) -> i32 {
        100
    }

    fn capabilities(&self) -> SkiaGpuFactoryCapabilities {
        SkiaGpuFactoryCapabilities { open_gl: true, ganesh: true, ..SkiaGpuFactoryCapabilities::default() }
    }

    fn try_create_gpu(
        &self,
        graphics_context: &Rc<dyn IPlatformGraphicsContext>,
        options: SkiaGpuCreateOptions,
    ) -> Option<Rc<dyn ISkiaGpu>> {
        let features: &dyn IOptionalFeatureProvider = &**graphics_context;
        let gl = features.try_get::<dyn ferroui_opengl::IGlContext>()?;
        Some(open_gl::GlSkiaGpu::new(gl, options.max_resource_bytes, options.use_stencil_buffers))
    }
}

/// Factory creating [`vulkan::VulkanSkiaGpu`] for Vulkan contexts.
#[cfg(feature = "vulkan")]
pub struct GaneshVulkanGpuFactory;

#[cfg(feature = "vulkan")]
impl ISkiaGpuFactory for GaneshVulkanGpuFactory {
    fn id(&self) -> &'static str {
        "ganesh-vulkan"
    }

    fn priority(&self) -> i32 {
        100
    }

    fn capabilities(&self) -> SkiaGpuFactoryCapabilities {
        SkiaGpuFactoryCapabilities { vulkan: true, ganesh: true, ..SkiaGpuFactoryCapabilities::default() }
    }

    fn try_create_gpu(
        &self,
        graphics_context: &Rc<dyn IPlatformGraphicsContext>,
        options: SkiaGpuCreateOptions,
    ) -> Option<Rc<dyn ISkiaGpu>> {
        let features: &dyn IOptionalFeatureProvider = &**graphics_context;
        let vulkan = features.try_get::<dyn ferroui_vulkan::IVulkanPlatformGraphicsContext>()?;
        Some(vulkan::VulkanSkiaGpu::new(
            vulkan,
            options.max_resource_bytes,
            options.use_stencil_buffers,
        ))
    }
}

/// Factory creating [`metal::GaneshMetalSkiaGpu`] for Apple Metal devices.
#[cfg(all(target_vendor = "apple", feature = "metal"))]
pub struct GaneshMetalGpuFactory;

#[cfg(all(target_vendor = "apple", feature = "metal"))]
impl ISkiaGpuFactory for GaneshMetalGpuFactory {
    fn id(&self) -> &'static str {
        "ganesh-metal"
    }

    fn priority(&self) -> i32 {
        100
    }

    fn capabilities(&self) -> SkiaGpuFactoryCapabilities {
        SkiaGpuFactoryCapabilities { metal: true, ganesh: true, ..SkiaGpuFactoryCapabilities::default() }
    }

    fn try_create_gpu(
        &self,
        graphics_context: &Rc<dyn IPlatformGraphicsContext>,
        options: SkiaGpuCreateOptions,
    ) -> Option<Rc<dyn ISkiaGpu>> {
        let features: &dyn IOptionalFeatureProvider = &**graphics_context;
        let device = features.try_get::<dyn ferroui_metal::IMetalDevice>()?;
        Some(metal::GaneshMetalSkiaGpu::new(
            device,
            options.max_resource_bytes,
            options.use_stencil_buffers,
        ))
    }
}

/// Registers all Skia Ganesh GPU factories enabled by this crate's Cargo features.
pub fn register_factories() {
    #[cfg(feature = "gl")]
    {
        register_gpu_factory(Arc::new(GaneshGlGpuFactory));
        #[cfg(feature = "media3d")]
        open_gl::scene3d::register();
    }
    #[cfg(feature = "vulkan")]
    {
        register_gpu_factory(Arc::new(GaneshVulkanGpuFactory));
        #[cfg(feature = "media3d")]
        vulkan::scene3d::register();
    }
    #[cfg(all(target_vendor = "apple", feature = "metal"))]
    {
        register_gpu_factory(Arc::new(GaneshMetalGpuFactory));
    }
}

/// Application builder extension enabling Skia Ganesh rendering (`#2423`).
#[cfg(feature = "app-builder")]
pub trait SkiaGaneshApplicationExtensions {
    /// Registers compiled Skia Ganesh GPU factories and initializes [`SkiaPlatform`].
    fn use_skia_ganesh(&self) -> AppBuilder;
}

#[cfg(feature = "app-builder")]
impl SkiaGaneshApplicationExtensions for AppBuilder {
    fn use_skia_ganesh(&self) -> AppBuilder {
        self.use_rendering_subsystem(
            || {
                register_factories();
                let options = FerroLocator::current().get_service::<SkiaOptions>();
                SkiaPlatform::initialize_with_options(options.as_deref().copied().unwrap_or_default());
            },
            "Skia (Ganesh)",
        )
    }
}
