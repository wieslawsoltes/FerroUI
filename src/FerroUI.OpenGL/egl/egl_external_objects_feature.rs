use super::egl_external_objects_feature_drm::DmaBufImports;
use super::EglContext;
use crate::entry_points::GetProcAddress;
use crate::features::{ExternalObjectImports, ImportedImageTexture, ImportedSemaphore};
use crate::{
    IGlContext, IGlContextExternalObjectsFeature, IGlExportableExternalImageTexture, IGlExternalImageTexture,
    IGlExternalSemaphore, OpenGlError,
};
use ferroui_rendering_contracts::platform::{
    IPlatformHandle, PlatformGraphicsDrmFormat, PlatformGraphicsExternalImageFormat,
    PlatformGraphicsExternalImageProperties,
};
use ferroui_rendering_contracts::rendering::composition::CompositionGpuImportedImageSynchronizationCapabilities;
use ferroui_rendering_contracts::PixelSize;
use std::rc::{Rc, Weak};

/// The external objects feature of an EGL context: what the extensions of OpenGL offer, and
/// the import of the images of its display: dma-buf images through
/// `EGL_EXT_image_dma_buf_import`, and the hardware buffers of Android.
///
/// The part of the class that imports the images of the display (the second file of the
/// partial class of the original) is in `egl_external_objects_feature_drm.rs`.
// The context holds the feature among its features, so the feature refers to its context
// weakly: the original holds the context, which a garbage collector allows.
pub(crate) struct EglExternalObjectsFeature {
    context: Weak<EglContext>,
    imports: Rc<ExternalObjectImports>,
}

impl EglExternalObjectsFeature {
    /// Creates the feature for a context that is current; `None` when the context can
    /// neither import images of its display nor has the extensions of OpenGL for external
    /// objects.
    pub(crate) fn try_create(context: &Rc<EglContext>) -> Option<Rc<EglExternalObjectsFeature>> {
        let gl = context.gl_interface();
        let extensions = gl.get_extensions();
        let dma_buf = DmaBufImports::try_create(context.display().egl_interface(), context.display().handle());
        let get_proc_address: GetProcAddress = Rc::new(move |name: &str| gl.get_proc_address(name));
        // SAFETY: the loader is the one of the interface of the context, which is current;
        // the feature uses what it finds on the thread of the context.
        let imports = unsafe { ExternalObjectImports::try_create(&get_proc_address, &extensions, dma_buf) }?;
        Some(Rc::new(Self { context: Rc::downgrade(context), imports: Rc::new(imports) }))
    }

    /// The context, which is there for as long as something can be imported into it.
    fn context(&self) -> Result<Rc<dyn IGlContext>, OpenGlError> {
        match self.context.upgrade() {
            Some(context) => Ok(context),
            None => Err(OpenGlError::new("Cannot access a disposed object. Object name: 'EglContext'.")),
        }
    }
}

impl IGlContextExternalObjectsFeature for EglExternalObjectsFeature {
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
        if DmaBufImports::is_image_type(Some(type_)) {
            return DmaBufImports::image_formats();
        }
        self.imports.image_formats(type_)
    }

    // Declared in the second file of the partial class of the original (`SupportedDmaBufFormats`);
    // it is a member of the contract, so it is implemented with the others.
    fn supported_dma_buf_formats(&self) -> Option<Vec<PlatformGraphicsDrmFormat>> {
        // A feature that outlived its context has nothing to ask.
        self.context.upgrade()?;
        self.imports.dma_buf_formats()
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
        let context = self.context()?;
        let image = self.imports.import_image(handle.handle(), handle.handle_descriptor(), &properties, false)?;
        Ok(ImportedImageTexture::of_handle(context, self.imports.clone(), image, properties, &*handle))
    }

    fn import_semaphore(&self, handle: Rc<dyn IPlatformHandle>) -> Result<Rc<dyn IGlExternalSemaphore>, OpenGlError> {
        let context = self.context()?;
        let semaphore = self.imports.import_semaphore(handle.handle(), handle.handle_descriptor())?;
        Ok(ImportedSemaphore::new(context, self.imports.clone(), semaphore))
    }

    fn get_synchronization_capabilities(
        &self,
        image_handle_type: &str,
    ) -> CompositionGpuImportedImageSynchronizationCapabilities {
        if DmaBufImports::is_image_type(Some(image_handle_type)) {
            return CompositionGpuImportedImageSynchronizationCapabilities::AUTOMATIC;
        }
        self.imports.synchronization_capabilities(image_handle_type)
    }

    fn device_luid(&self) -> Option<Vec<u8>> {
        self.imports.device_luid().map(<[u8]>::to_vec)
    }

    fn device_uuid(&self) -> Option<Vec<u8>> {
        self.imports.device_uuid().map(<[u8]>::to_vec)
    }
}
