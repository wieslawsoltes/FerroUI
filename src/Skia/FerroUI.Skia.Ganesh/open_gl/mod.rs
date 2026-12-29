//! Rendering with OpenGL, OpenGL ES, ANGLE, and WebGL2 through Skia's Ganesh backend (`#2423`).

mod fbo_skia_surface;
mod gl_render_target;
mod gl_skia_external_objects_feature;
mod gl_skia_gpu;
mod gl_skia_shared_texture_for_composition;
#[cfg(feature = "media3d")]
pub(crate) mod scene3d;

#[cfg(test)]
mod tests;

pub use fbo_skia_surface::FboSkiaSurface;
pub use ferroui_opengl::features::IGlSkiaSpecificOptionsFeature;
pub use gl_render_target::GlRenderTarget;
pub use gl_skia_external_objects_feature::{
    GlSkiaExternalObjectsFeature, GlSkiaImportedImage, GlSkiaImportedSemaphore,
};
pub use gl_skia_gpu::GlSkiaGpu;
pub use gl_skia_shared_texture_for_composition::GlSkiaSharedTextureForComposition;
