//! External objects (external images and semaphores) imported into a Graphite Vulkan context (#2403).

use super::graphite_backend_texture;
use crate::graphite::GraphiteGrContext;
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
    feature: Option<Rc<dyn IVulkanContextExternalObjectsFeature>>,
    /// Zero-copy `AHardwareBuffer` frame import on Android (#1754, #1759).
    #[cfg(target_os = "android")]
    ahb: Option<Rc<ferroui_vulkan::android_hardware_buffer::VulkanAhbImporter>>,
    generation: u64,
    closed: Arc<AtomicBool>,
}

impl GraphiteVulkanExternalObjectsFeature {
    pub fn new(
        gr_context: Rc<GraphiteGrContext>,
        context: Rc<dyn IVulkanPlatformGraphicsContext>,
        feature: Rc<dyn IVulkanContextExternalObjectsFeature>,
    ) -> Self {
        Self::try_new_with_closed(gr_context, context, Some(feature), Arc::new(AtomicBool::new(false)))
            .expect("feature is Some")
    }

    pub(crate) fn try_new_with_closed(
        gr_context: Rc<GraphiteGrContext>,
        context: Rc<dyn IVulkanPlatformGraphicsContext>,
        feature: Option<Rc<dyn IVulkanContextExternalObjectsFeature>>,
        closed: Arc<AtomicBool>,
    ) -> Option<Self> {
        #[cfg(target_os = "android")]
        let ahb = ferroui_vulkan::android_hardware_buffer::VulkanAhbImporter::new(context.clone()).map(Rc::new);
        let has_any = feature.is_some() || {
            #[cfg(target_os = "android")]
            {
                ahb.is_some()
            }
            #[cfg(not(target_os = "android"))]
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
            #[cfg(target_os = "android")]
            ahb,
            generation: NEXT_GENERATION.fetch_add(1, Ordering::Relaxed),
            closed,
        })
    }

    pub(crate) fn release_frames(&self, lost: bool) {
        #[cfg(target_os = "android")]
        if let Some(importer) = &self.ahb {
            if lost {
                importer.abandon();
            } else {
                importer.release_all();
            }
        }
        #[cfg(not(target_os = "android"))]
        let _ = lost;
    }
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
                return Rc::new(GraphiteVulkanAhbImage::new(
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
        Rc::new(GraphiteVulkanImportedImage {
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
        Rc::new(GraphiteVulkanImportedSemaphore { inner: RefCell::new(Some(feature.import_semaphore(handle))) })
    }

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
        #[cfg(target_os = "android")]
        if self.ahb.is_some()
            && image_handle_type
                == ferroui_rendering_contracts::platform::KnownPlatformGraphicsExternalImageHandleTypes::ANDROID_HARDWARE_BUFFER
        {
            return CompositionGpuImportedImageSynchronizationCapabilities::AUTOMATIC;
        }
        self.feature
            .as_ref()
            .map_or_else(CompositionGpuImportedImageSynchronizationCapabilities::empty, |f| {
                f.get_synchronization_capabilities(image_handle_type)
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
        None
    }

    fn device_luid(&self) -> Option<Vec<u8>> {
        self.feature.as_ref().and_then(|f| f.device_luid())
    }

    fn supported_image_handle_types(&self) -> Vec<String> {
        #[allow(unused_mut)]
        let mut types = self.feature.as_ref().map_or_else(Vec::new, |f| f.supported_image_handle_types());
        #[cfg(target_os = "android")]
        if self.ahb.is_some() {
            types.push(
                ferroui_rendering_contracts::platform::KnownPlatformGraphicsExternalImageHandleTypes::ANDROID_HARDWARE_BUFFER.into(),
            );
        }
        types
    }

    fn supported_semaphore_types(&self) -> Vec<String> {
        self.feature.as_ref().map_or_else(Vec::new, |f| f.supported_semaphore_types())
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
        ferroui_rendering_contracts::refuse!(
            NotSupported,
            ferroui_rendering_contracts::platform::refused_bitmap(),
            "Specified method is not supported."
        )
    }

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
            ferroui_rendering_contracts::refuse!(
                State,
                return ferroui_rendering_contracts::platform::refused_bitmap(),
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

#[cfg(target_os = "android")]
struct GraphiteVulkanAhbImage {
    gr_context: Rc<GraphiteGrContext>,
    importer: Rc<ferroui_vulkan::android_hardware_buffer::VulkanAhbImporter>,
    generation: u64,
    imported: Result<Arc<ferroui_vulkan::android_hardware_buffer::VulkanAhbImage>, String>,
    source: Option<ferroui_rendering_contracts::rendering::composition::frames::FrameLease>,
    properties: PlatformGraphicsExternalImageProperties,
}

#[cfg(target_os = "android")]
impl GraphiteVulkanAhbImage {
    fn new(
        gr_context: Rc<GraphiteGrContext>,
        importer: Rc<ferroui_vulkan::android_hardware_buffer::VulkanAhbImporter>,
        generation: u64,
        raw_ahb: *const std::ffi::c_void,
        source: Option<ferroui_rendering_contracts::rendering::composition::frames::FrameLease>,
        properties: PlatformGraphicsExternalImageProperties,
    ) -> Self {
        importer.collect(gr_context.flush_count());
        let (width, height) = (properties.width.max(0) as u32, properties.height.max(0) as u32);
        // SAFETY: `source` (from `LeasedPlatformHandle`) retains the `HardwareBuffer` refcount.
        let imported = unsafe { importer.import(raw_ahb, (width, height)) };
        Self { gr_context, importer, generation, imported, source, properties }
    }
}

#[cfg(target_os = "android")]
impl IPlatformRenderInterfaceImportedObject for GraphiteVulkanAhbImage {
    fn dispose(&self) {}
}

#[cfg(target_os = "android")]
impl IPlatformRenderInterfaceImportedImage for GraphiteVulkanAhbImage {
    fn acquire_shared_bitmap(
        &self,
        frame: ferroui_rendering_contracts::rendering::composition::frames::FrameLease,
    ) -> Result<Arc<SharedBitmapImpl>, ferroui_rendering_contracts::rendering::composition::frames::FrameError> {
        use ferroui_rendering_contracts::rendering::composition::frames::{
            DeviceIdentity, FrameAlpha, FrameColor, FrameError, FrameFormat,
        };
        use ferroui_skia_core::leased_gpu_bitmap::{frame_color_filter, LeasedGpuBitmap};
        use ferroui_vulkan::ash::vk::{self as ash_vk, Handle};
        use ferroui_vulkan::VulkanImageInfo;

        let m = frame.metadata();
        m.validate(8192)?;
        if !frame.is_current() || m.device_generation != self.generation {
            return Err(FrameError::StaleGeneration);
        }
        if m.device.as_ref() != Some(&DeviceIdentity::Uuid(self.importer.device_uuid().to_vec())) {
            return Err(FrameError::DeviceMismatch);
        }
        if let Some(source) = &self.source {
            if !source.same_storage(&frame) {
                return Err(FrameError::DeviceMismatch);
            }
        }
        if m.width as i32 != self.properties.width
            || m.height as i32 != self.properties.height
            || !m.top_left_origin
        {
            return Err(FrameError::InvalidDimensions);
        }
        let imported = self.imported.as_ref().map_err(|_| FrameError::MissingImporter)?;
        let color_type = match (m.format, imported.format()) {
            (FrameFormat::Rgba8, ash_vk::Format::R8G8B8A8_UNORM) => ColorType::RGBA8888,
            (FrameFormat::Bgra8, ash_vk::Format::B8G8R8A8_UNORM) => ColorType::BGRA8888,
            _ => return Err(FrameError::UnsupportedFormat),
        };
        frame_color_filter(m.color)?;
        if m.color == FrameColor::Rec709Full && m.alpha != FrameAlpha::Opaque {
            return Err(FrameError::UnsupportedColor);
        }
        let alpha_type = match m.alpha {
            FrameAlpha::Opaque => skia_safe::AlphaType::Opaque,
            FrameAlpha::Premultiplied => skia_safe::AlphaType::Premul,
            FrameAlpha::Straight => return Err(FrameError::UnsupportedFormat),
        };
        self.importer.collect(self.gr_context.flush_count());
        let (width, height) = imported.size();
        let info = VulkanImageInfo {
            handle: imported.image().as_raw(),
            memory_handle: imported.memory().as_raw(),
            memory_size: imported.allocation_size(),
            format: imported.format().as_raw() as u32,
            tiling: ash_vk::ImageTiling::OPTIMAL.as_raw() as u32,
            usage_flags: ash_vk::ImageUsageFlags::SAMPLED.as_raw(),
            // Preserve externally-written AHardwareBuffer pixels (UNDEFINED may discard contents).
            layout: ash_vk::ImageLayout::GENERAL.as_raw() as u32,
            pixel_size: ferroui_rendering_contracts::PixelSize::new(width as i32, height as i32),
            level_count: 1,
            sample_count: 1,
            is_protected: false,
            view_handle: 0,
        };
        let backend_texture = graphite_backend_texture(&info, self.importer.external_queue_family_index());
        let image = self
            .gr_context
            .with_recorder(|recorder| {
                graphite::images::wrap_texture(recorder, &backend_texture, color_type, alpha_type, None).or_else(|| {
                    let fallback = graphite_backend_texture(&info, ash_vk::QUEUE_FAMILY_IGNORED);
                    graphite::images::wrap_texture(recorder, &fallback, color_type, alpha_type, None)
                })
            })
            .ok_or(FrameError::MissingImporter)?;
        let color = m.color;
        let context = self.gr_context.frame_context_id().ok_or(FrameError::MissingSynchronization)?;
        frame.counters().gpu_import();
        Ok(Arc::new(LeasedGpuBitmap::with_owner(image, frame, context, color, imported.clone())))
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
