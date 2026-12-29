use super::external_object_imports::{ExternalObjectImports, ImportedImageTexture, ImportedSemaphore};
use crate::entry_points::GetProcAddress;
use crate::{
    IGlContext, IGlContextExternalObjectsFeature, IGlExportableExternalImageTexture, IGlExternalImageTexture,
    IGlExternalSemaphore, OpenGlError,
};
use ferroui_rendering_contracts::platform::{
    IPlatformHandle, PlatformGraphicsExternalImageFormat, PlatformGraphicsExternalImageProperties,
};
use ferroui_rendering_contracts::rendering::composition::CompositionGpuImportedImageSynchronizationCapabilities;
use ferroui_rendering_contracts::PixelSize;
use std::rc::Rc;

/// The external objects feature of a context that has the extensions
/// `GL_EXT_memory_object` and `GL_EXT_semaphore`: what `ExternalObjectImports` imports,
/// into this context.
pub struct ExternalObjectsOpenGlExtensionFeature {
    context: Rc<dyn IGlContext>,
    imports: Rc<ExternalObjectImports>,
}

impl ExternalObjectsOpenGlExtensionFeature {
    /// Creates the feature for a context that has the extensions; `None` for a context
    /// without them, or when the feature cannot be initialized (which is logged).
    pub fn try_create(context: &Rc<dyn IGlContext>) -> Option<Rc<ExternalObjectsOpenGlExtensionFeature>> {
        let gl = context.gl_interface();
        let extensions = gl.get_extensions();
        let get_proc_address: GetProcAddress = Rc::new(move |name: &str| gl.get_proc_address(name));
        // SAFETY: the loader is the one of the interface of the context, which is current;
        // the feature uses what it finds on the thread of the context.
        let imports = unsafe { ExternalObjectImports::try_create(&get_proc_address, &extensions, None) }?;
        Some(Rc::new(Self { context: context.clone(), imports: Rc::new(imports) }))
    }
}

impl IGlContextExternalObjectsFeature for ExternalObjectsOpenGlExtensionFeature {
    fn supported_importable_external_image_types(&self) -> Vec<String> {
        self.imports.image_types().into_iter().map(str::to_string).collect()
    }

    fn supported_exportable_external_image_types(&self) -> Vec<String> {
        Vec::new()
    }

    fn supported_importable_external_semaphore_types(&self) -> Vec<String> {
        self.imports.semaphore_types().into_iter().map(str::to_string).collect()
    }

    fn supported_exportable_external_semaphore_types(&self) -> Vec<String> {
        Vec::new()
    }

    fn get_supported_formats_for_external_memory_type(&self, type_: &str) -> Vec<PlatformGraphicsExternalImageFormat> {
        self.imports.image_formats(type_)
    }

    fn create_image(
        &self,
        _type: &str,
        _size: PixelSize,
        _format: PlatformGraphicsExternalImageFormat,
    ) -> Result<Rc<dyn IGlExportableExternalImageTexture>, OpenGlError> {
        Err(OpenGlError::new("Specified method is not supported."))
    }

    fn create_semaphore(&self, _type: &str) -> Result<Rc<dyn IGlExportableExternalImageTexture>, OpenGlError> {
        Err(OpenGlError::new("Specified method is not supported."))
    }

    fn import_image(
        &self,
        handle: Rc<dyn IPlatformHandle>,
        properties: PlatformGraphicsExternalImageProperties,
    ) -> Result<Rc<dyn IGlExternalImageTexture>, OpenGlError> {
        let image = self.imports.import_image(handle.handle(), handle.handle_descriptor(), &properties, false)?;
        Ok(ImportedImageTexture::new(self.context.clone(), self.imports.clone(), image, properties))
    }

    fn import_semaphore(&self, handle: Rc<dyn IPlatformHandle>) -> Result<Rc<dyn IGlExternalSemaphore>, OpenGlError> {
        let semaphore = self.imports.import_semaphore(handle.handle(), handle.handle_descriptor())?;
        Ok(ImportedSemaphore::new(self.context.clone(), self.imports.clone(), semaphore))
    }

    fn get_synchronization_capabilities(
        &self,
        image_handle_type: &str,
    ) -> CompositionGpuImportedImageSynchronizationCapabilities {
        self.imports.synchronization_capabilities(image_handle_type)
    }

    fn device_luid(&self) -> Option<Vec<u8>> {
        self.imports.device_luid().map(<[u8]>::to_vec)
    }

    fn device_uuid(&self) -> Option<Vec<u8>> {
        self.imports.device_uuid().map(<[u8]>::to_vec)
    }
}

#[cfg(test)]
mod tests {
    // Not ports: the upstream project has no tests of the feature.
    use super::*;
    use crate::gl_consts::GL_EXTENSIONS;
    use crate::testing::FakeGl;
    use crate::{GlInterface, GlProfileType, GlVersion};
    use ferroui_rendering_contracts::platform::{IOptionalFeatureProvider, IPlatformGraphicsContext};
    use ferroui_rendering_contracts::reactive::{Disposable, IDisposable};
    use std::any::{Any, TypeId};

    struct TestContext {
        version: GlVersion,
        gl: Rc<GlInterface>,
    }

    impl IOptionalFeatureProvider for TestContext {
        fn try_get_feature(&self, _feature_type: TypeId) -> Option<Rc<dyn Any>> {
            None
        }
    }

    impl IPlatformGraphicsContext for TestContext {
        fn is_lost(&self) -> bool {
            false
        }

        fn ensure_current(&self) -> Rc<dyn IDisposable> {
            Disposable::create(|| {})
        }

        fn dispose(&self) {}

        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    impl IGlContext for TestContext {
        fn version(&self) -> GlVersion {
            self.version
        }

        fn gl_interface(&self) -> Rc<GlInterface> {
            self.gl.clone()
        }

        fn sample_count(&self) -> i32 {
            0
        }

        fn stencil_size(&self) -> i32 {
            0
        }

        fn make_current(&self) -> Rc<dyn IDisposable> {
            Disposable::create(|| {})
        }

        fn is_shared_with(&self, _context: &dyn IGlContext) -> bool {
            false
        }

        fn can_create_shared_context(&self) -> bool {
            false
        }

        fn create_shared_context(&self, _preferred_versions: Option<&[GlVersion]>) -> Option<Rc<dyn IGlContext>> {
            None
        }
    }

    fn context(fake: &FakeGl) -> Rc<dyn IGlContext> {
        Rc::new(TestContext { version: fake.version(), gl: fake.interface() })
    }

    #[test]
    fn a_context_without_the_extensions_has_no_feature() {
        let fake = FakeGl::install(GlVersion::new(GlProfileType::OpenGLES, 2, 0));
        fake.set_string(GL_EXTENSIONS, Some("GL_OES_vertex_array_object"));

        assert!(ExternalObjectsOpenGlExtensionFeature::try_create(&context(&fake)).is_none());
    }

    #[test]
    fn a_context_without_the_entry_points_of_the_extensions_has_no_feature() {
        let fake = FakeGl::install(GlVersion::new(GlProfileType::OpenGLES, 2, 0));
        fake.set_string(GL_EXTENSIONS, Some("GL_EXT_memory_object GL_EXT_semaphore"));
        fake.remove("glCreateMemoryObjectsEXT");

        assert!(ExternalObjectsOpenGlExtensionFeature::try_create(&context(&fake)).is_none());
    }
}
