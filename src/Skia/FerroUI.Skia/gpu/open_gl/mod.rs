//! Rendering with OpenGL, OpenGL ES, and WebGL through Skia's Ganesh backend.
//!
//! When `ferroui-skia-ganesh/gl` is compiled for the target, this module re-exports the Ganesh
//! OpenGL driver (`GlSkiaGpu`, `GlRenderTarget`, `FboSkiaSurface`,
//! `GlSkiaExternalObjectsFeature`, `GlSkiaSharedTextureForComposition`). On targets without Ganesh
//! OpenGL (such as Apple Graphite), the plain OpenGL option contract and shared texture handle
//! remain available for backwards compatibility.

#[cfg(ferro_skia_has_ganesh_gl)]
pub use ferroui_skia_ganesh::open_gl::{
    FboSkiaSurface, GlRenderTarget, GlSkiaExternalObjectsFeature, GlSkiaGpu,
    GlSkiaImportedImage, GlSkiaImportedSemaphore, GlSkiaSharedTextureForComposition,
};

pub use ferroui_opengl::features::IGlSkiaSpecificOptionsFeature;

#[cfg(not(ferro_skia_has_ganesh_gl))]
mod gl_skia_shared_texture_for_composition;
#[cfg(not(ferro_skia_has_ganesh_gl))]
pub use gl_skia_shared_texture_for_composition::GlSkiaSharedTextureForComposition;
