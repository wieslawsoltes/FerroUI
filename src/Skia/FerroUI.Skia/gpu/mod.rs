//! The GPU abstraction of the backend.
//!
//! [`ISkiaGpu`] turns a platform graphics context into Skia render targets and surfaces. Its Skia
//! GPU context is exposed through [`ISkiaGrContext`], which hides whether Skia runs on Graphite or
//! Ganesh.

#[cfg(feature = "dawn-interop")]
pub mod dawn;
#[cfg(ferro_skia_has_ganesh)]
pub mod ganesh {
    pub use ferroui_skia_ganesh::GaneshGrContext;
}
#[cfg(ferro_skia_has_graphite)]
pub use ferroui_skia_graphite::graphite;
#[cfg(any(ferro_skia_has_graphite_metal, ferro_skia_has_ganesh_metal))]
pub mod metal {
    #[cfg(ferro_skia_has_graphite_metal)]
    pub use ferroui_skia_graphite::metal::*;
    #[cfg(all(ferro_skia_has_graphite_metal, ferro_skia_has_ganesh_metal))]
    pub use ferroui_skia_ganesh::metal::{
        GaneshMetalExternalObjectsFeature, GaneshMetalRenderSession, GaneshMetalRenderTarget,
        GaneshMetalSkiaGpu,
    };
    #[cfg(all(ferro_skia_has_ganesh_metal, not(ferro_skia_has_graphite_metal)))]
    pub use ferroui_skia_ganesh::metal::{
        AutoReleasePool, GaneshMetalExternalObjectsFeature,
        GaneshMetalExternalObjectsFeature as SkiaMetalExternalObjectsFeature,
        GaneshMetalRenderSession, GaneshMetalRenderSession as SkiaMetalRenderSession,
        GaneshMetalRenderTarget, GaneshMetalRenderTarget as SkiaMetalRenderTarget,
        GaneshMetalSkiaGpu, GaneshMetalSkiaGpu as SkiaMetalGpu, ImportedImage, ImportedSemaphore,
    };
}
#[cfg(feature = "opengl")]
pub mod open_gl;
#[cfg(any(ferro_skia_has_ganesh_vulkan, ferro_skia_has_graphite_vulkan))]
pub mod vulkan {
    #[cfg(ferro_skia_has_ganesh_vulkan)]
    pub use ferroui_skia_ganesh::vulkan::*;
    #[cfg(ferro_skia_has_graphite_vulkan)]
    pub use ferroui_skia_graphite::vulkan::*;
}

pub use ferroui_skia_core::gpu::{
    drawable_image, has_gpu_factory, needs_mipmaps, register_gpu_factory,
    registered_gpu_factories, ISkiaGpu, ISkiaGpuFactory, ISkiaGpuRenderSession,
    ISkiaGpuRenderTarget, ISkiaGrContext, ISkiaSurface, ScopedGrContext, SkiaGpuBackend,
    SkiaGpuCreateOptions, SkiaGpuFactoryCapabilities, SkiaGpuRenderTarget, SkiaPrewarm,
    SkiaSurfaceOrigin,
};
