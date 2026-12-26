//! Rendering with Apple Metal on Skia's Graphite backend (`#2423`).

mod auto_release_pool;
#[cfg(feature = "language-binding")]
mod context_ahead;
mod frame_completion;
#[cfg(feature = "media3d")]
pub(crate) mod scene3d;
mod shader_libraries;
mod skia_metal_external_objects_feature;
mod skia_metal_gpu;

pub use auto_release_pool::AutoReleasePool;
#[cfg(feature = "language-binding")]
#[doc(hidden)]
pub use context_ahead::MetalContextAhead;
pub use skia_metal_external_objects_feature::{
    ImportedImage, ImportedSemaphore, SkiaMetalExternalObjectsFeature,
};
pub use skia_metal_gpu::{
    GraphiteMetalRenderSession, GraphiteMetalRenderTarget, GraphiteMetalSkiaGpu,
    SkiaMetalGpu, SkiaMetalRenderSession, SkiaMetalRenderTarget,
};

#[cfg(all(test, target_os = "macos"))]
mod tests;
