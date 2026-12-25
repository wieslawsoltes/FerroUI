//! Rendering with Apple Metal on Skia's Ganesh backend (`#2423`).
//!
//! Works cleanly without `RUSTFLAGS="--cfg ferro_skia_apple_ganesh"` — apps wanting Ganesh on
//! macOS/iOS depend directly on `ferroui-skia-ganesh` with `features = ["gl", "metal"]`.

mod auto_release_pool;
mod frame_completion;
mod ganesh_metal_external_objects_feature;
mod ganesh_metal_gpu;

pub use auto_release_pool::AutoReleasePool;
pub use ganesh_metal_external_objects_feature::{
    GaneshMetalExternalObjectsFeature, ImportedImage, ImportedSemaphore,
};
pub use ganesh_metal_gpu::{
    GaneshMetalRenderSession, GaneshMetalRenderTarget, GaneshMetalSkiaGpu,
};

#[cfg(all(test, target_os = "macos"))]
mod tests;
