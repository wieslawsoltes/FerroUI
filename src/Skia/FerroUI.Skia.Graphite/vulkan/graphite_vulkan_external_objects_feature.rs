//! External objects (external images and semaphores) imported into a Graphite Vulkan context (#2403).

use super::graphite_backend_texture;
use crate::graphite::GraphiteGrContext;
use ferroui_skia_core::gpu::ISkiaGrContext;
use ferroui_skia_core::leased_gpu_bitmap::LeasedGpuBitmap;
use ferroui_skia_core::ImmutableBitmap;
use ferroui_base::platform::{
    IExternalObjectsRenderInterfaceContextFeature, IPlatformHandle, IPlatformRenderInterfaceImportedImage,
    IPlatformRenderInterfaceImportedObject, IPlatformRenderInterfaceImportedSemaphore,
    KnownPlatformGraphicsExternalImageHandleTypes, LeasedPlatformHandle, PlatformGraphicsExternalImageFormat,
    PlatformGraphicsExternalImageProperties, SharedBitmapImpl,
};
use ferroui_base::rendering::composition::frames::{
    DeviceIdentity, FrameAlpha, FrameColor, FrameError, FrameFormat, FrameLease,
};
use ferroui_base::rendering::composition::{
    CompositionGpuImportedImageSynchronizationCapabilities, ICompositionImportableSharedGpuContextImage,
};
use ferroui_vulkan::{
    IVulkanContextExternalObjectsFeature, IVulkanExternalImage, IVulkanExternalSemaphore,
    IVulkanPlatformGraphicsContext, VulkanLeasedImage,
};
use skia_safe::gpu::{graphite, Mipmapped};
use skia_safe::{AlphaType, ColorSpace, ColorType};
use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

static NEXT_GENERATION: AtomicU64 = AtomicU64::new(1);
const MAX_FRAME_SIDE: u32 = 8192;

/// Imports external Vulkan images and semaphores into a Graphite Vulkan GPU context.
pub struct GraphiteVulkanExternalObjectsFeature {
    gr_context: Rc<GraphiteGrContext>,
    context: Rc<dyn IVulkanPlatformGraphicsContext>,
    feature: Rc<dyn IVulkanContextExternalObjectsFeature>,
    generation: u64,
    closed: Arc<AtomicBool>,
}

impl GraphiteVulkanExternalObjectsFeature {
    pub fn new(
        gr_context: Rc<GraphiteGrContext>,
        context: Rc<dyn IVulkanPlatformGraphicsContext>,
        feature: Rc<dyn IVulkanContextExternalObjectsFeature>,
    ) -> Self {
        Self::new_with_closed(gr_context, context, feature, Arc::new(AtomicBool::new(false)))
    }

    pub(crate) fn new_with_closed(
        gr_context: Rc<GraphiteGrContext>,
        context: Rc<dyn IVulkanPlatformGraphicsContext>,
        feature: Rc<dyn IVulkanContextExternalObjectsFeature>,
        closed: Arc<AtomicBool>,
    ) -> Self {
        Self {
            gr_context,
            context,
            feature,
            generation: NEXT_GENERATION.fetch_add(1, Ordering::Relaxed),
            closed,
        }
    }

    pub(crate) fn release_frames(&self, _lost: bool) {}
}

impl IExternalObjectsRenderInterfaceContextFeature for GraphiteVulkanExternalObjectsFeature {
    fn import_image(
        &self,
        handle: Rc<dyn IPlatformHandle>,
        properties: PlatformGraphicsExternalImageProperties,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
        if handle.handle_descriptor() == Some(KnownPlatformGraphicsExternalImageHandleTypes::D3D11_TEXTURE_NT_HANDLE)
            && handle.as_any().is::<LeasedPlatformHandle>()
        {
            let leased = VulkanLeasedImage::import_d3d11_nt_handle(
                &*self.context,
                handle.handle(),
                &properties,
                self.closed.clone(),
            );
            return Rc::new(GraphiteVulkanLeasedNtImage {
                gr_context: self.gr_context.clone(),
                generation: self.generation,
                device_luid: self.feature.device_luid(),
                device_uuid: self.feature.device_uuid(),
                leased,
                properties,
            });
        }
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
        panic!("Specified method is not supported.");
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

    fn shared_context_generation(&self) -> u64 {
        self.generation
    }
}

struct GraphiteVulkanLeasedNtImage {
    gr_context: Rc<GraphiteGrContext>,
    generation: u64,
    device_luid: Option<Vec<u8>>,
    device_uuid: Option<Vec<u8>>,
    leased: Result<Arc<VulkanLeasedImage>, String>,
    properties: PlatformGraphicsExternalImageProperties,
}

impl IPlatformRenderInterfaceImportedObject for GraphiteVulkanLeasedNtImage {
    fn dispose(&self) {}
}

impl IPlatformRenderInterfaceImportedImage for GraphiteVulkanLeasedNtImage {
    fn acquire_shared_bitmap(&self, frame: FrameLease) -> Result<Arc<SharedBitmapImpl>, FrameError> {
        let m = frame.metadata();
        m.validate(MAX_FRAME_SIDE)?;
        if !frame.is_current() || m.device_generation != self.generation {
            return Err(FrameError::StaleGeneration);
        }
        let device_matches = match &m.device {
            Some(DeviceIdentity::Luid(luid)) => self.device_luid.as_ref() == Some(luid),
            Some(DeviceIdentity::Uuid(uuid)) => self.device_uuid.as_ref() == Some(uuid),
            _ => false,
        };
        if !device_matches {
            return Err(FrameError::DeviceMismatch);
        }
        if m.width as i32 != self.properties.width
            || m.height as i32 != self.properties.height
            || !m.top_left_origin
            || !self.properties.top_left_origin
        {
            return Err(FrameError::InvalidDimensions);
        }
        let color_type = match (m.format, self.properties.format) {
            (FrameFormat::Bgra8, PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm) => ColorType::BGRA8888,
            (FrameFormat::Rgba8, PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm) => ColorType::RGBA8888,
            _ => return Err(FrameError::UnsupportedFormat),
        };
        match m.color {
            FrameColor::Srgb => {}
            FrameColor::Rec709Full if m.alpha == FrameAlpha::Opaque => {}
            _ => return Err(FrameError::UnsupportedColor),
        }
        let alpha_type = match m.alpha {
            FrameAlpha::Opaque => AlphaType::Opaque,
            FrameAlpha::Premultiplied => AlphaType::Premul,
            FrameAlpha::Straight => return Err(FrameError::UnsupportedFormat),
        };
        let leased = self.leased.as_ref().map_err(|_| FrameError::MissingImporter)?;
        let info = leased.info();
        let backend_tex = graphite_backend_texture(&info, ferroui_vulkan::ash::vk::QUEUE_FAMILY_EXTERNAL);
        let image = self
            .gr_context
            .with_recorder(|recorder| {
                graphite::images::wrap_texture(recorder, &backend_tex, color_type, alpha_type, None).or_else(|| {
                    let fallback = graphite_backend_texture(&info, ferroui_vulkan::ash::vk::QUEUE_FAMILY_IGNORED);
                    graphite::images::wrap_texture(recorder, &fallback, color_type, alpha_type, None)
                })
            })
            .ok_or(FrameError::MissingImporter)?;
        let color = m.color;
        let context = self.gr_context.frame_context_id().ok_or(FrameError::MissingSynchronization)?;
        frame.counters().gpu_import();
        Ok(Arc::new(LeasedGpuBitmap::with_owner(image, frame, context, color, leased.clone())))
    }

    fn snapshot_with_keyed_mutex(&self, _acquire_index: u32, _release_index: u32) -> Arc<SharedBitmapImpl> {
        panic!("Specified method is not supported.");
    }

    fn snapshot_with_semaphores(
        &self,
        _wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        _signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
    ) -> Arc<SharedBitmapImpl> {
        panic!("Specified method is not supported.");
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

struct GraphiteVulkanImportedSemaphore {
    inner: RefCell<Option<Rc<dyn IVulkanExternalSemaphore>>>,
}

impl GraphiteVulkanImportedSemaphore {
    fn inner(&self) -> Rc<dyn IVulkanExternalSemaphore> {
        self.inner
            .borrow()
            .clone()
            .unwrap_or_else(|| panic!("Cannot access a disposed object.\nObject name: 'IVulkanExternalSemaphore'."))
    }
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

fn imported_semaphore(
    semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
) -> &GraphiteVulkanImportedSemaphore {
    semaphore
        .as_any()
        .downcast_ref::<GraphiteVulkanImportedSemaphore>()
        .unwrap_or_else(|| panic!("The semaphore was not imported by the Graphite Vulkan Skia GPU."))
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
        panic!("Specified method is not supported.");
    }

    fn snapshot_with_semaphores(
        &self,
        wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
    ) -> Arc<SharedBitmapImpl> {
        let inner = self.inner.borrow().clone().unwrap_or_else(|| panic!("The imported image has been disposed."));
        let info = inner.info();

        imported_semaphore(wait_for_semaphore).inner().submit_wait_semaphore();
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
        let surface =
            surface.unwrap_or_else(|| panic!("Unable to create a Graphite surface for the external Vulkan image."));
        let image = graphite::surfaces::as_image_copy(&surface, None, Mipmapped::No)
            .unwrap_or_else(|| panic!("Unable to snapshot the external Vulkan image on Graphite."));
        self.gr_context.flush();
        drop(surface);
        drop(backend_texture);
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
