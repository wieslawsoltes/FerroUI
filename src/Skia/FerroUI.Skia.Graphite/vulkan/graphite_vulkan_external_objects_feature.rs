//! External objects (external images and semaphores) imported into a Graphite Vulkan context (#2403).

use super::graphite_backend_texture;
use crate::graphite::GraphiteGrContext;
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
use skia_safe::gpu::{graphite, Mipmapped};
use skia_safe::{ColorSpace, ColorType};
use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// Imports external Vulkan images and semaphores into a Graphite Vulkan GPU context.
pub struct GraphiteVulkanExternalObjectsFeature {
    gr_context: Rc<GraphiteGrContext>,
    context: Rc<dyn IVulkanPlatformGraphicsContext>,
    feature: Rc<dyn IVulkanContextExternalObjectsFeature>,
}

impl GraphiteVulkanExternalObjectsFeature {
    pub fn new(
        gr_context: Rc<GraphiteGrContext>,
        context: Rc<dyn IVulkanPlatformGraphicsContext>,
        feature: Rc<dyn IVulkanContextExternalObjectsFeature>,
    ) -> Self {
        Self { gr_context, context, feature }
    }
}

impl IExternalObjectsRenderInterfaceContextFeature for GraphiteVulkanExternalObjectsFeature {
    fn import_image(
        &self,
        handle: Rc<dyn IPlatformHandle>,
        properties: PlatformGraphicsExternalImageProperties,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
        Rc::new(GraphiteVulkanImportedImage {
            gr_context: self.gr_context.clone(),
            context: self.context.clone(),
            inner: RefCell::new(Some(self.feature.import_image(handle, properties.clone()))),
            properties,
        })
    }

    fn import_semaphore(&self, handle: Rc<dyn IPlatformHandle>) -> Rc<dyn IPlatformRenderInterfaceImportedSemaphore> {
        Rc::new(GraphiteVulkanImportedSemaphore { inner: RefCell::new(Some(self.feature.import_semaphore(handle))) })
    }

    fn import_shared_image(
        &self,
        _image: Arc<dyn ICompositionImportableSharedGpuContextImage>,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
        ferroui_base::refuse!(
            NotSupported,
            ferroui_base::platform::refused_image(),
            "Specified method is not supported."
        )
    }

    fn get_synchronization_capabilities(
        &self,
        image_handle_type: &str,
    ) -> CompositionGpuImportedImageSynchronizationCapabilities {
        self.feature.get_synchronization_capabilities(image_handle_type)
    }

    fn device_uuid(&self) -> Option<Vec<u8>> {
        self.feature.device_uuid()
    }

    fn device_luid(&self) -> Option<Vec<u8>> {
        self.feature.device_luid()
    }

    fn supported_image_handle_types(&self) -> Vec<String> {
        self.feature.supported_image_handle_types()
    }

    fn supported_semaphore_types(&self) -> Vec<String> {
        self.feature.supported_semaphore_types()
    }
}

struct GraphiteVulkanImportedSemaphore {
    inner: RefCell<Option<Rc<dyn IVulkanExternalSemaphore>>>,
}

impl IPlatformRenderInterfaceImportedObject for GraphiteVulkanImportedSemaphore {
    fn dispose(&self) {
        if let Some(inner) = self.inner.borrow_mut().take() {
            inner.dispose();
        }
    }
}

impl IPlatformRenderInterfaceImportedSemaphore for GraphiteVulkanImportedSemaphore {
    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The imported semaphore behind the contract, none where another backend imported it or it is disposed.
fn imported_semaphore(
    semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
) -> Option<Rc<dyn IVulkanExternalSemaphore>> {
    semaphore.as_any().downcast_ref::<GraphiteVulkanImportedSemaphore>()?.inner.borrow().clone()
}

struct GraphiteVulkanImportedImage {
    gr_context: Rc<GraphiteGrContext>,
    context: Rc<dyn IVulkanPlatformGraphicsContext>,
    inner: RefCell<Option<Rc<dyn IVulkanExternalImage>>>,
    properties: PlatformGraphicsExternalImageProperties,
}

impl IPlatformRenderInterfaceImportedObject for GraphiteVulkanImportedImage {
    fn dispose(&self) {
        if let Some(inner) = self.inner.borrow_mut().take() {
            inner.dispose();
        }
    }
}

impl IPlatformRenderInterfaceImportedImage for GraphiteVulkanImportedImage {
    fn snapshot_with_keyed_mutex(&self, _acquire_index: u32, _release_index: u32) -> Arc<SharedBitmapImpl> {
        ferroui_base::refuse!(
            NotSupported,
            ferroui_base::platform::refused_bitmap(),
            "Specified method is not supported."
        )
    }

    fn snapshot_with_semaphores(
        &self,
        wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
    ) -> Arc<SharedBitmapImpl> {
        let Some(inner) = self.inner.borrow().clone() else {
            ferroui_base::refuse!(
                State,
                return ferroui_base::platform::refused_bitmap(),
                "The imported image has been disposed."
            )
        };
        let (Some(wait), Some(signal)) = (imported_semaphore(wait_for_semaphore), imported_semaphore(signal_semaphore))
        else {
            ferroui_base::refuse!(
                Argument,
                return ferroui_base::platform::refused_bitmap(),
                "The semaphore was not imported by the Graphite Vulkan Skia GPU."
            )
        };
        let info = inner.info();

        wait.submit_wait_semaphore();
        let queue_family = self.context.device().graphics_queue_family_index();
        let backend_texture = graphite_backend_texture(&info, queue_family);
        let color_type = if self.properties.format == PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm {
            ColorType::RGBA8888
        } else {
            ColorType::BGRA8888
        };
        let surface = self.gr_context.with_recorder(|recorder| {
            graphite::surfaces::wrap_backend_texture(
                recorder,
                &backend_texture,
                color_type,
                ColorSpace::new_srgb(),
                None,
            )
        });
        let image = surface
            .as_ref()
            .and_then(|surface| graphite::surfaces::as_image_copy(surface, None, Mipmapped::No));
        let Some(image) = image else {
            ferroui_base::refuse!(
                State,
                return ferroui_base::platform::refused_bitmap(),
                "Unable to snapshot the external Vulkan image on Graphite."
            )
        };
        self.gr_context.flush();
        drop(surface);
        drop(backend_texture);
        signal.submit_signal_semaphore();

        Arc::new(ImmutableBitmap::from_image(image, None))
    }

    fn snapshot_with_timeline_semaphores(
        &self,
        _wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        _wait_for_value: u64,
        _signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        _signal_value: u64,
    ) -> Arc<SharedBitmapImpl> {
        ferroui_base::refuse!(
            NotSupported,
            ferroui_base::platform::refused_bitmap(),
            "Specified method is not supported."
        )
    }

    fn snapshot_with_automatic_sync(&self) -> Arc<SharedBitmapImpl> {
        ferroui_base::refuse!(
            NotSupported,
            ferroui_base::platform::refused_bitmap(),
            "Specified method is not supported."
        )
    }
}
