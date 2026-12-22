//! Features of an OpenGL context that are built on extensions of OpenGL and EGL.

mod external_object_imports;
mod external_objects_open_gl_extension_feature;

pub(crate) use external_object_imports::{file_descriptor, ImportedImageTexture, ImportedSemaphore};
pub use external_object_imports::{ExternalObjectImportError, ExternalObjectImports, ImportedImage};
pub use external_objects_open_gl_extension_feature::ExternalObjectsOpenGlExtensionFeature;
