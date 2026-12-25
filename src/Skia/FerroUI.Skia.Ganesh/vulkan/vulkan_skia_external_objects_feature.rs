use super::sk_image_info;
use crate::GaneshGrContext;
use ferroui_skia_core::gpu::ISkiaGrContext;
use ferroui_skia_core::ImmutableBitmap;
use ferroui_base::platform::{
    IExternalObjectsRenderInterfaceContextFeature, IPlatformHandle, IPlatformRenderInterfaceImportedImage,
    IPlatformRenderInterfaceImportedObject, IPlatformRenderInterfaceImportedSemaphore,
    PlatformGraphicsExternalImageFormat, PlatformGraphicsExternalImageProperties, SharedBitmapImpl,
};
use ferroui_base::rendering::composition::{
    CompositionGpuImportedImageSynchronizationCapabilities, ICompositionImportableSharedGpuContextImage,
};
use ferroui_vulkan::{
    IVulkanContextExternalObjectsFeature, IVulkanExternalImage, IVulkanExternalSemaphore,
    IVulkanPlatformGraphicsContext,
};
use skia_safe::gpu::{backend_render_targets, surfaces, SurfaceOrigin};
use skia_safe::{ColorSpace, ColorType};
use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// Imports images and semaphores that were created outside of the framework
/// into the Ganesh context of a Vulkan Skia GPU.
// The original holds its `VulkanSkiaGpu`; the GPU owns the feature here, so
// the feature holds what it reads of the GPU instead: the two contexts.
pub struct VulkanSkiaExternalObjectsFeature {
    gr_context: Rc<GaneshGrContext>,
    context: Rc<dyn IVulkanPlatformGraphicsContext>,
    feature: Rc<dyn IVulkanContextExternalObjectsFeature>,
    /// The import of the DMA-BUF frames of producers, when it is turned on (#575, `dma_buf_frames.rs`).
    #[cfg(target_os = "linux")]
    dma_buf: Option<Rc<ferroui_vulkan::dma_buf::VulkanDmaBufImporter>>,
    /// A frame made for another device of the process is refused.
    #[cfg(target_os = "linux")]
    generation: u64,
}

/// The generations of the feature.
#[cfg(target_os = "linux")]
static NEXT_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl VulkanSkiaExternalObjectsFeature {
    pub fn new(
        gr_context: Rc<GaneshGrContext>,
        context: Rc<dyn IVulkanPlatformGraphicsContext>,
        feature: Rc<dyn IVulkanContextExternalObjectsFeature>,
    ) -> Self {
        #[cfg(target_os = "linux")]
        let dma_buf = ferroui_vulkan::dma_buf::VulkanDmaBufImporter::new(context.clone()).map(Rc::new);
        Self {
            gr_context,
            context,
            feature,
            #[cfg(target_os = "linux")]
            dma_buf,
            #[cfg(target_os = "linux")]
            generation: NEXT_GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        }
    }

    /// Releases what the import of frames holds on the device: `lost` when the device is lost.
    /// After the Ganesh context, whose work on the queue may read the frames.
    pub(crate) fn release_frames(&self, lost: bool) {
        #[cfg(target_os = "linux")]
        if let Some(importer) = &self.dma_buf {
            if lost {
                importer.abandon();
            } else {
                importer.release_all();
            }
        }
        #[cfg(not(target_os = "linux"))]
        let _ = lost;
    }
}

impl IExternalObjectsRenderInterfaceContextFeature for VulkanSkiaExternalObjectsFeature {
    fn import_image(
        &self,
        handle: Rc<dyn IPlatformHandle>,
        properties: PlatformGraphicsExternalImageProperties,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
        #[cfg(target_os = "linux")]
        if handle.handle_descriptor()
            == Some(ferroui_base::platform::KnownPlatformGraphicsExternalImageHandleTypes::DMA_BUF_FILE_DESCRIPTOR)
        {
            if let Some(importer) = &self.dma_buf {
                return Rc::new(super::dma_buf_frames::DmaBufImage::new(
                    self.gr_context.clone(),
                    importer.clone(),
                    self.generation,
                    handle.handle() as i32,
                    properties,
                ));
            }
        }
        Rc::new(Image {
            gr_context: self.gr_context.clone(),
            context: self.context.clone(),
            inner: RefCell::new(Some(self.feature.import_image(handle, properties.clone()))),
            properties,
        })
    }

    fn import_semaphore(&self, handle: Rc<dyn IPlatformHandle>) -> Rc<dyn IPlatformRenderInterfaceImportedSemaphore> {
        Rc::new(Semaphore { inner: RefCell::new(Some(self.feature.import_semaphore(handle))) })
    }

    /// # Panics
    /// Always: images of a context of the framework are not shared with a
    /// Vulkan device.
    fn import_shared_image(
        &self,
        _image: Arc<dyn ICompositionImportableSharedGpuContextImage>,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
        panic!("Specified method is not supported.");
    }

    fn get_synchronization_capabilities(
        &self,
        image_handle_type: &str,
    ) -> CompositionGpuImportedImageSynchronizationCapabilities {
        #[cfg(target_os = "linux")]
        let has_dma_buf = self.dma_buf.is_some();
        #[cfg(not(target_os = "linux"))]
        let has_dma_buf = false;
        sync_capabilities_for(has_dma_buf, image_handle_type, |kind| {
            self.feature.get_synchronization_capabilities(kind)
        })
    }

    fn device_uuid(&self) -> Option<Vec<u8>> {
        self.feature.device_uuid()
    }

    fn device_luid(&self) -> Option<Vec<u8>> {
        self.feature.device_luid()
    }

    fn supported_image_handle_types(&self) -> Vec<String> {
        #[allow(unused_mut)]
        let mut types = self.feature.supported_image_handle_types();
        #[cfg(target_os = "linux")]
        if self.dma_buf.is_some() {
            use ferroui_base::platform::KnownPlatformGraphicsExternalImageHandleTypes as Handles;
            types.push(Handles::DMA_BUF_FILE_DESCRIPTOR.into());
        }
        types
    }

    #[cfg(target_os = "linux")]
    fn shared_context_generation(&self) -> u64 {
        self.generation
    }

    #[cfg(target_os = "linux")]
    fn supported_dma_buf_formats(&self) -> Option<Vec<ferroui_base::platform::PlatformGraphicsDrmFormat>> {
        self.dma_buf.as_ref().map(|importer| importer.formats().to_vec())
    }

    fn supported_semaphore_types(&self) -> Vec<String> {
        self.feature.supported_semaphore_types()
    }
}

struct Semaphore {
    inner: RefCell<Option<Rc<dyn IVulkanExternalSemaphore>>>,
}

impl Semaphore {
    /// # Panics
    /// Panics when the semaphore has been disposed.
    fn inner(&self) -> Rc<dyn IVulkanExternalSemaphore> {
        self.inner
            .borrow()
            .clone()
            .unwrap_or_else(|| panic!("Cannot access a disposed object.\nObject name: 'IVulkanExternalSemaphore'."))
    }
}

impl IPlatformRenderInterfaceImportedObject for Semaphore {
    fn dispose(&self) {
        if let Some(inner) = self.inner.borrow_mut().take() {
            inner.dispose();
        }
    }
}

impl IPlatformRenderInterfaceImportedSemaphore for Semaphore {
    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The imported semaphore behind the contract (the cast of the original).
fn imported_semaphore(semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>) -> &Semaphore {
    semaphore
        .as_any()
        .downcast_ref::<Semaphore>()
        .unwrap_or_else(|| panic!("The semaphore was not imported by the Vulkan Skia GPU."))
}

struct Image {
    gr_context: Rc<GaneshGrContext>,
    context: Rc<dyn IVulkanPlatformGraphicsContext>,
    inner: RefCell<Option<Rc<dyn IVulkanExternalImage>>>,
    properties: PlatformGraphicsExternalImageProperties,
}

impl IPlatformRenderInterfaceImportedObject for Image {
    fn dispose(&self) {
        if let Some(inner) = self.inner.borrow_mut().take() {
            inner.dispose();
        }
    }
}

impl IPlatformRenderInterfaceImportedImage for Image {
    fn snapshot_with_keyed_mutex(&self, _acquire_index: u32, _release_index: u32) -> Arc<SharedBitmapImpl> {
        panic!("Specified method is not supported.");
    }

    /// # Panics
    /// Panics when the image has been disposed, when a semaphore was not
    /// imported by this backend and when Skia cannot wrap the image (the
    /// exceptions of the original).
    fn snapshot_with_semaphores(
        &self,
        wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
    ) -> Arc<SharedBitmapImpl> {
        let inner = self.inner.borrow().clone().unwrap_or_else(|| panic!("The imported image has been disposed."));
        let info = inner.info();

        // No reset of the context (reviewed with the kept window surface): Ganesh on Vulkan keeps no state of the API
        // that the submission of the semaphore changes. The image is wrapped for each snapshot (each import is
        // another image) and flushed once, below, before the semaphore is signalled.
        imported_semaphore(wait_for_semaphore).inner().submit_wait_semaphore();
        let image_info = sk_image_info(&info, self.context.device().graphics_queue_family_index());
        let render_target =
            backend_render_targets::make_vk((self.properties.width, self.properties.height), &image_info);
        let surface = self.gr_context.with_context(|context| {
            surfaces::wrap_backend_render_target(
                context,
                &render_target,
                if self.properties.top_left_origin { SurfaceOrigin::TopLeft } else { SurfaceOrigin::BottomLeft },
                if self.properties.format == PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm {
                    ColorType::RGBA8888
                } else {
                    ColorType::BGRA8888
                },
                ColorSpace::new_srgb(),
                None,
            )
        });
        let mut surface =
            surface.unwrap_or_else(|| panic!("Surface can't be created with the provided render target"));
        let image = surface.image_snapshot();
        self.gr_context.flush();
        //surface.Canvas.Flush();
        drop(surface);
        drop(render_target);
        imported_semaphore(signal_semaphore).inner().submit_signal_semaphore();

        Arc::new(ImmutableBitmap::from_image(image, None))
    }

    fn snapshot_with_timeline_semaphores(
        &self,
        _wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        _wait_for_value: u64,
        _signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        _signal_value: u64,
    ) -> Arc<SharedBitmapImpl> {
        panic!("Specified method is not supported.");
    }

    fn snapshot_with_automatic_sync(&self) -> Arc<SharedBitmapImpl> {
        panic!("Specified method is not supported.");
    }
}

fn sync_capabilities_for(
    has_dma_buf: bool,
    image_handle_type: &str,
    inner: impl FnOnce(&str) -> CompositionGpuImportedImageSynchronizationCapabilities,
) -> CompositionGpuImportedImageSynchronizationCapabilities {
    if has_dma_buf
        && image_handle_type
            == ferroui_base::platform::KnownPlatformGraphicsExternalImageHandleTypes::DMA_BUF_FILE_DESCRIPTOR
    {
        return CompositionGpuImportedImageSynchronizationCapabilities::empty();
    }
    inner(image_handle_type)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_base::platform::KnownPlatformGraphicsExternalImageHandleTypes as Handles;

    #[test]
    fn dma_buf_sync_capabilities_do_not_panic_when_advertised() {
        let caps = sync_capabilities_for(true, Handles::DMA_BUF_FILE_DESCRIPTOR, |_| {
            panic!("inner VulkanExternalObjectsFeature does not know DMA_BUF_FILE_DESCRIPTOR")
        });
        assert_eq!(caps, CompositionGpuImportedImageSynchronizationCapabilities::empty());

        let opaque = sync_capabilities_for(true, Handles::VULKAN_OPAQUE_POSIX_FILE_DESCRIPTOR, |_| {
            CompositionGpuImportedImageSynchronizationCapabilities::SEMAPHORES
        });
        assert_eq!(opaque, CompositionGpuImportedImageSynchronizationCapabilities::SEMAPHORES);
    }
}
