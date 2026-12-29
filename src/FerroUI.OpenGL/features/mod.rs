//! Features of an OpenGL context that are built on extensions of OpenGL and EGL.

mod external_object_imports;
mod external_objects_open_gl_extension_feature;
mod i_gl_skia_specific_options_feature;
#[cfg(feature = "webgl")]
mod i_web_gl_canvas_feature;

pub(crate) use external_object_imports::{file_descriptor, ImportedImageTexture, ImportedSemaphore};
pub use external_object_imports::{ExternalObjectImportError, ExternalObjectImports, ImportedImage};
pub use external_objects_open_gl_extension_feature::ExternalObjectsOpenGlExtensionFeature;
pub use i_gl_skia_specific_options_feature::IGlSkiaSpecificOptionsFeature;
#[cfg(feature = "webgl")]
pub use i_web_gl_canvas_feature::IWebGlCanvasFeature;
