use super::sk_image_info;
use crate::GaneshGrContext;
use ferroui_skia_core::gpu::ISkiaGrContext;
use ferroui_skia_core::leased_gpu_bitmap::LeasedGpuBitmap;
use ferroui_skia_core::ImmutableBitmap;
use ferroui_rendering_contracts::platform::{
    IExternalObjectsRenderInterfaceContextFeature, IPlatformHandle, IPlatformRenderInterfaceImportedImage,
    IPlatformRenderInterfaceImportedObject, IPlatformRenderInterfaceImportedSemaphore,
    KnownPlatformGraphicsExternalImageHandleTypes, LeasedPlatformHandle, PlatformGraphicsExternalImageFormat,
    PlatformGraphicsExternalImageProperties, SharedBitmapImpl,
};
use ferroui_rendering_contracts::rendering::composition::frames::{
    DeviceIdentity, FrameAlpha, FrameColor, FrameError, FrameFormat, FrameLease,
};
use ferroui_rendering_contracts::rendering::composition::{
    CompositionGpuImportedImageSynchronizationCapabilities, ICompositionImportableSharedGpuContextImage,
};
use ferroui_vulkan::{
    IVulkanContextExternalObjectsFeature, IVulkanExternalImage, IVulkanExternalSemaphore,
    IVulkanPlatformGraphicsContext, VulkanLeasedImage,
};
use skia_safe::gpu::{backend_render_targets, backend_textures, images, surfaces, SurfaceOrigin};
use skia_safe::{AlphaType, ColorSpace, ColorType};
use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

/// Imports images and semaphores that were created outside of the framework
/// into the Ganesh context of a Vulkan Skia GPU.
// The original holds its `VulkanSkiaGpu`; the GPU owns the feature here, so
// the feature holds what it reads of the GPU instead: the two contexts.
pub struct VulkanSkiaExternalObjectsFeature {
    gr_context: Rc<GaneshGrContext>,
    context: Rc<dyn IVulkanPlatformGraphicsContext>,
    feature: Option<Rc<dyn IVulkanContextExternalObjectsFeature>>,
    /// The import of the DMA-BUF frames of producers, when it is turned on (#575, `dma_buf_frames.rs`).
    #[cfg(target_os = "linux")]
    dma_buf: Option<Rc<ferroui_vulkan::dma_buf::VulkanDmaBufImporter>>,
    /// Zero-copy `AHardwareBuffer` frame import on Android (#1754, `ahb_frames.rs`).
    #[cfg(target_os = "android")]
    ahb: Option<Rc<ferroui_vulkan::android_hardware_buffer::VulkanAhbImporter>>,
    /// A frame made for another device of the process is refused.
    generation: u64,
    /// Shared device-teardown flag so leased images dropped after teardown skip `vkDestroyImage`.
    closed: Arc<AtomicBool>,
}

/// The generations of the feature.
static NEXT_GENERATION: AtomicU64 = AtomicU64::new(1);

const MAX_FRAME_SIDE: u32 = 8192;

impl VulkanSkiaExternalObjectsFeature {
    pub fn new(
        gr_context: Rc<GaneshGrContext>,
        context: Rc<dyn IVulkanPlatformGraphicsContext>,
        feature: Rc<dyn IVulkanContextExternalObjectsFeature>,
    ) -> Self {
        Self::try_new_with_closed(gr_context, context, Some(feature), Arc::new(AtomicBool::new(false)))
            .expect("feature is Some")
    }

    pub(crate) fn try_new_with_closed(
        gr_context: Rc<GaneshGrContext>,
        context: Rc<dyn IVulkanPlatformGraphicsContext>,
        feature: Option<Rc<dyn IVulkanContextExternalObjectsFeature>>,
        closed: Arc<AtomicBool>,
    ) -> Option<Self> {
        #[cfg(target_os = "linux")]
        let dma_buf = ferroui_vulkan::dma_buf::VulkanDmaBufImporter::new(context.clone()).map(Rc::new);
        #[cfg(target_os = "android")]
        let ahb = ferroui_vulkan::android_hardware_buffer::VulkanAhbImporter::new(context.clone()).map(Rc::new);
        let has_any = feature.is_some() || {
            #[cfg(target_os = "linux")]
            {
                dma_buf.is_some()
            }
            #[cfg(target_os = "android")]
            {
                ahb.is_some()
            }
            #[cfg(not(any(target_os = "linux", target_os = "android")))]
            {
                false
            }
        };
        if !has_any {
            return None;
        }
        Some(Self {
            gr_context,
            context,
            feature,
            #[cfg(target_os = "linux")]
            dma_buf,
            #[cfg(target_os = "android")]
            ahb,
            generation: NEXT_GENERATION.fetch_add(1, Ordering::Relaxed),
            closed,
        })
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
        #[cfg(target_os = "android")]
        if let Some(importer) = &self.ahb {
            if lost {
                importer.abandon();
            } else {
                importer.release_all();
            }
        }
        #[cfg(not(any(target_os = "linux", target_os = "android")))]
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
            == Some(ferroui_rendering_contracts::platform::KnownPlatformGraphicsExternalImageHandleTypes::DMA_BUF_FILE_DESCRIPTOR)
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
        if handle.handle_descriptor() == Some(KnownPlatformGraphicsExternalImageHandleTypes::D3D11_TEXTURE_NT_HANDLE)
            && handle.as_any().is::<LeasedPlatformHandle>()
        {
            let leased = VulkanLeasedImage::import_d3d11_nt_handle(
                &*self.context,
                handle.handle(),
                &properties,
                self.closed.clone(),
            );
            return Rc::new(LeasedWin32NtImage {
                gr_context: self.gr_context.clone(),
                generation: self.generation,
                device_luid: self.device_luid(),
                device_uuid: self.device_uuid(),
                leased,
                properties,
            });
        }
        #[cfg(target_os = "android")]
        if handle.handle_descriptor()
            == Some(ferroui_rendering_contracts::platform::KnownPlatformGraphicsExternalImageHandleTypes::ANDROID_HARDWARE_BUFFER)
        {
            if let Some(importer) = &self.ahb {
                let source = handle
                    .as_any()
                    .downcast_ref::<ferroui_rendering_contracts::platform::LeasedPlatformHandle>()
                    .map(|leased| leased.frame().clone());
                return Rc::new(super::ahb_frames::AhbImage::new(
                    self.gr_context.clone(),
                    importer.clone(),
                    self.generation,
                    handle.handle() as *const std::ffi::c_void,
                    source,
                    properties,
                ));
            }
        }
        let Some(feature) = &self.feature else {
            ferroui_rendering_contracts::refuse!(
                NotSupported,
                return ferroui_rendering_contracts::platform::refused_image(),
                "Importing this platform handle is not supported."
            )
        };
        Rc::new(Image {
            gr_context: self.gr_context.clone(),
            context: self.context.clone(),
            inner: RefCell::new(Some(feature.import_image(handle, properties.clone()))),
            properties,
        })
    }

    fn import_semaphore(&self, handle: Rc<dyn IPlatformHandle>) -> Rc<dyn IPlatformRenderInterfaceImportedSemaphore> {
        let Some(feature) = &self.feature else {
            ferroui_rendering_contracts::refuse!(
                NotSupported,
                return ferroui_rendering_contracts::platform::refused_semaphore(),
                "Importing semaphores is not supported."
            )
        };
        Rc::new(Semaphore { inner: RefCell::new(Some(feature.import_semaphore(handle))) })
    }

    /// # Panics
    /// Always: images of a context of the framework are not shared with a
    /// Vulkan device.
    fn import_shared_image(
        &self,
        _image: Arc<dyn ICompositionImportableSharedGpuContextImage>,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
        ferroui_rendering_contracts::refuse!(
            NotSupported,
            ferroui_rendering_contracts::platform::refused_image(),
            "Specified method is not supported."
        )
    }

    fn get_synchronization_capabilities(
        &self,
        image_handle_type: &str,
    ) -> CompositionGpuImportedImageSynchronizationCapabilities {
        #[cfg(target_os = "linux")]
        let has_dma_buf = self.dma_buf.is_some();
        #[cfg(not(target_os = "linux"))]
        let has_dma_buf = false;
        #[cfg(target_os = "android")]
        let has_ahb = self.ahb.is_some();
        #[cfg(not(target_os = "android"))]
        let has_ahb = false;
        sync_capabilities_for(has_dma_buf, has_ahb, image_handle_type, |kind| {
            self.feature
                .as_ref()
                .map_or_else(CompositionGpuImportedImageSynchronizationCapabilities::empty, |f| {
                    f.get_synchronization_capabilities(kind)
                })
        })
    }

    fn device_uuid(&self) -> Option<Vec<u8>> {
        if let Some(uuid) = self.feature.as_ref().and_then(|f| f.device_uuid()) {
            return Some(uuid);
        }
        #[cfg(target_os = "android")]
        if let Some(importer) = &self.ahb {
            return Some(importer.device_uuid().to_vec());
        }
        #[cfg(target_os = "linux")]
        if let Some(importer) = &self.dma_buf {
            return Some(importer.device_uuid().to_vec());
        }
        None
    }

    fn device_luid(&self) -> Option<Vec<u8>> {
        self.feature.as_ref().and_then(|f| f.device_luid())
    }

    fn supported_image_handle_types(&self) -> Vec<String> {
        #[allow(unused_mut)]
        let mut types = self.feature.as_ref().map_or_else(Vec::new, |f| f.supported_image_handle_types());
        #[cfg(target_os = "linux")]
        if self.dma_buf.is_some() {
            use ferroui_rendering_contracts::platform::KnownPlatformGraphicsExternalImageHandleTypes as Handles;
            types.push(Handles::DMA_BUF_FILE_DESCRIPTOR.into());
        }
        #[cfg(target_os = "android")]
        if self.ahb.is_some() {
            use ferroui_rendering_contracts::platform::KnownPlatformGraphicsExternalImageHandleTypes as Handles;
            types.push(Handles::ANDROID_HARDWARE_BUFFER.into());
        }
        types
    }

    fn shared_context_generation(&self) -> u64 {
        self.generation
    }

    #[cfg(target_os = "linux")]
    fn supported_dma_buf_formats(&self) -> Option<Vec<ferroui_rendering_contracts::platform::PlatformGraphicsDrmFormat>> {
        self.dma_buf.as_ref().map(|importer| importer.formats().to_vec())
    }

    fn supported_semaphore_types(&self) -> Vec<String> {
        self.feature.as_ref().map_or_else(Vec::new, |f| f.supported_semaphore_types())
    }
}

struct Semaphore {
    inner: RefCell<Option<Rc<dyn IVulkanExternalSemaphore>>>,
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

/// The imported semaphore behind the contract (the cast of the original), none where another backend imported it or it is disposed.
fn imported_semaphore(
    semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
) -> Option<Rc<dyn IVulkanExternalSemaphore>> {
    semaphore.as_any().downcast_ref::<Semaphore>()?.inner.borrow().clone()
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
        ferroui_rendering_contracts::refuse!(
            NotSupported,
            ferroui_rendering_contracts::platform::refused_bitmap(),
            "Specified method is not supported."
        )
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
        let Some(inner) = self.inner.borrow().clone() else {
            ferroui_rendering_contracts::refuse!(
                State,
                return ferroui_rendering_contracts::platform::refused_bitmap(),
                "The imported image has been disposed."
            )
        };
        let (Some(wait), Some(signal)) = (imported_semaphore(wait_for_semaphore), imported_semaphore(signal_semaphore))
        else {
            ferroui_rendering_contracts::refuse!(
                Argument,
                return ferroui_rendering_contracts::platform::refused_bitmap(),
                "The semaphore was not imported by the Vulkan Skia GPU."
            )
        };
        let info = inner.info();

        // No reset of the context (reviewed with the kept window surface): Ganesh on Vulkan keeps no state of the API
        // that the submission of the semaphore changes. The image is wrapped for each snapshot (each import is
        // another image) and flushed once, below, before the semaphore is signalled.
        wait.submit_wait_semaphore();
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
        let Some(mut surface) = surface else {
            ferroui_rendering_contracts::refuse!(
                State,
                return ferroui_rendering_contracts::platform::refused_bitmap(),
                "Surface can't be created with the provided render target"
            )
        };
        let image = surface.image_snapshot();
        self.gr_context.flush();
        //surface.Canvas.Flush();
        drop(surface);
        drop(render_target);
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
        ferroui_rendering_contracts::refuse!(
            NotSupported,
            ferroui_rendering_contracts::platform::refused_bitmap(),
            "Specified method is not supported."
        )
    }

    fn snapshot_with_automatic_sync(&self) -> Arc<SharedBitmapImpl> {
        ferroui_rendering_contracts::refuse!(
            NotSupported,
            ferroui_rendering_contracts::platform::refused_bitmap(),
            "Specified method is not supported."
        )
    }
}

struct LeasedWin32NtImage {
    gr_context: Rc<GaneshGrContext>,
    generation: u64,
    device_luid: Option<Vec<u8>>,
    device_uuid: Option<Vec<u8>>,
    leased: Result<Arc<VulkanLeasedImage>, String>,
    properties: PlatformGraphicsExternalImageProperties,
}

impl IPlatformRenderInterfaceImportedObject for LeasedWin32NtImage {
    fn dispose(&self) {}
}

impl IPlatformRenderInterfaceImportedImage for LeasedWin32NtImage {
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
            || m.top_left_origin != self.properties.top_left_origin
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
        let leased = self.leased.as_ref().map_err(|error| {
            if let Some(log) =
                ferroui_rendering_contracts::logging::Logger::try_get(ferroui_rendering_contracts::logging::LogEventLevel::Warning, "Vulkan")
            {
                log.log_with_values(None, "Vulkan Ganesh D3D11 NT import failed: {Error}", &[error]);
            }
            FrameError::MissingImporter
        })?;
        let info = leased.info();
        let origin = if self.properties.top_left_origin { SurfaceOrigin::TopLeft } else { SurfaceOrigin::BottomLeft };
        // SAFETY: `leased` keeps `VkImage` and `VkDeviceMemory` alive in `LeasedGpuBitmap::with_owner`
        // until the Vulkan queue fence in `VulkanFrameCompletionQueue` signals completion.
        // Leave `image_usage_flags = 0` so Skia Ganesh infers texturable usage without rejecting
        // external read-only images lacking `TRANSFER_DST`. Prefer `QUEUE_FAMILY_EXTERNAL` so
        // Ganesh emits the external-memory acquire barrier; fall back to `QUEUE_FAMILY_IGNORED`
        // if the Ganesh context was created without external-queue tracking.
        let mut vk_info = sk_image_info(&info, ferroui_vulkan::ash::vk::QUEUE_FAMILY_EXTERNAL);
        vk_info.image_usage_flags = 0;
        let backend_tex = unsafe {
            backend_textures::make_vk((self.properties.width, self.properties.height), &vk_info, "")
        };
        let image = self
            .gr_context
            .with_context(|context| {
                images::borrow_texture_from(context, &backend_tex, origin, color_type, alpha_type, None).or_else(|| {
                    let mut fallback_info = sk_image_info(&info, ferroui_vulkan::ash::vk::QUEUE_FAMILY_IGNORED);
                    fallback_info.image_usage_flags = 0;
                    let fallback_tex = unsafe {
                        backend_textures::make_vk((self.properties.width, self.properties.height), &fallback_info, "")
                    };
                    images::borrow_texture_from(context, &fallback_tex, origin, color_type, alpha_type, None)
                })
            })
            .ok_or(FrameError::MissingImporter)?;
        let color = m.color;
        let context = self.gr_context.frame_context_id().ok_or(FrameError::MissingSynchronization)?;
        frame.counters().gpu_import();
        Ok(Arc::new(LeasedGpuBitmap::with_owner(image, frame, context, color, leased.clone())))
    }

    fn snapshot_with_keyed_mutex(&self, _acquire_index: u32, _release_index: u32) -> Arc<SharedBitmapImpl> {
        ferroui_rendering_contracts::refuse!(
            NotSupported,
            ferroui_rendering_contracts::platform::refused_bitmap(),
            "Specified method is not supported."
        )
    }

    fn snapshot_with_semaphores(
        &self,
        _wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        _signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
    ) -> Arc<SharedBitmapImpl> {
        ferroui_rendering_contracts::refuse!(
            NotSupported,
            ferroui_rendering_contracts::platform::refused_bitmap(),
            "Specified method is not supported."
        )
    }

    fn snapshot_with_timeline_semaphores(
        &self,
        _wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        _wait_for_value: u64,
        _signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        _signal_value: u64,
    ) -> Arc<SharedBitmapImpl> {
        ferroui_rendering_contracts::refuse!(
            NotSupported,
            ferroui_rendering_contracts::platform::refused_bitmap(),
            "Specified method is not supported."
        )
    }

    fn snapshot_with_automatic_sync(&self) -> Arc<SharedBitmapImpl> {
        ferroui_rendering_contracts::refuse!(
            NotSupported,
            ferroui_rendering_contracts::platform::refused_bitmap(),
            "Specified method is not supported."
        )
    }
}

pub(super) fn sync_capabilities_for(
    has_dma_buf: bool,
    has_ahb: bool,
    image_handle_type: &str,
    inner: impl FnOnce(&str) -> CompositionGpuImportedImageSynchronizationCapabilities,
) -> CompositionGpuImportedImageSynchronizationCapabilities {
    // Ganesh adds DMA-BUF to the native handle list. DmaBufImage only supports
    // acquire_shared_bitmap with producer readiness checked by the compositor;
    // none of its four snapshot methods is supported, including automatic sync.
    if has_dma_buf
        && image_handle_type
            == ferroui_rendering_contracts::platform::KnownPlatformGraphicsExternalImageHandleTypes::DMA_BUF_FILE_DESCRIPTOR
    {
        return CompositionGpuImportedImageSynchronizationCapabilities::empty();
    }
    if has_ahb
        && image_handle_type
            == ferroui_rendering_contracts::platform::KnownPlatformGraphicsExternalImageHandleTypes::ANDROID_HARDWARE_BUFFER
    {
        return CompositionGpuImportedImageSynchronizationCapabilities::AUTOMATIC;
    }
    inner(image_handle_type)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_rendering_contracts::platform::KnownPlatformGraphicsExternalImageHandleTypes as Handles;

    #[test]
    fn dma_buf_sync_capabilities_do_not_panic_when_advertised() {
        let caps = sync_capabilities_for(true, false, Handles::DMA_BUF_FILE_DESCRIPTOR, |_| {
            panic!("inner VulkanExternalObjectsFeature does not know DMA_BUF_FILE_DESCRIPTOR")
        });
        assert_eq!(caps, CompositionGpuImportedImageSynchronizationCapabilities::empty());

        let ahb = sync_capabilities_for(false, true, Handles::ANDROID_HARDWARE_BUFFER, |_| {
            panic!("inner VulkanExternalObjectsFeature does not know ANDROID_HARDWARE_BUFFER")
        });
        assert_eq!(ahb, CompositionGpuImportedImageSynchronizationCapabilities::AUTOMATIC);

        let opaque = sync_capabilities_for(true, true, Handles::VULKAN_OPAQUE_POSIX_FILE_DESCRIPTOR, |_| {
            CompositionGpuImportedImageSynchronizationCapabilities::SEMAPHORES
        });
        assert_eq!(opaque, CompositionGpuImportedImageSynchronizationCapabilities::SEMAPHORES);
    }
}
