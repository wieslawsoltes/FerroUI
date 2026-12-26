//! Zero-copy Android `AHardwareBuffer` frame import on Skia Ganesh over Vulkan (`#1754`, `#1759`).
//!
//! Borrows an `AHardwareBuffer*` via `VK_ANDROID_external_memory_android_hardware_buffer`
//! (`ferroui_vulkan::android_hardware_buffer::VulkanAhbImporter`) directly as a Ganesh `SkImage`
//! without CPU readback or intermediate copy. The imported `VkImage` + `VkDeviceMemory` and the
//! producer's `FrameLease` (retaining `AHardwareBuffer` refcount) stay alive until the GPU reads
//! complete and the queue fence retires them.

use crate::GaneshGrContext;
use ferroui_rendering_contracts::platform::{
    IPlatformRenderInterfaceImportedImage, IPlatformRenderInterfaceImportedObject,
    IPlatformRenderInterfaceImportedSemaphore, PlatformGraphicsExternalImageProperties, SharedBitmapImpl,
};
use ferroui_rendering_contracts::rendering::composition::frames::{
    DeviceIdentity, FrameAlpha, FrameColor, FrameError, FrameFormat, FrameLease,
};
use ferroui_skia_core::gpu::ISkiaGrContext;
use ferroui_skia_core::leased_gpu_bitmap::{frame_color_filter, LeasedGpuBitmap};
use ferroui_vulkan::android_hardware_buffer::{VulkanAhbImage, VulkanAhbImporter};
use ferroui_vulkan::ash::vk::{self as ash_vk, Handle};
use skia_safe::gpu::{backend_textures, images, vk, BackendTexture, Protected, SurfaceOrigin};
use skia_safe::{AlphaType, ColorType};
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::Arc;

const MAX_FRAME_SIDE: u32 = 8192;

fn ahb_backend_texture(imported: &VulkanAhbImage, queue_family: u32) -> Option<BackendTexture> {
    let format = match imported.format() {
        ash_vk::Format::R8G8B8A8_UNORM => vk::Format::R8G8B8A8_UNORM,
        ash_vk::Format::B8G8R8A8_UNORM => vk::Format::B8G8R8A8_UNORM,
        _ => return None,
    };
    let (width, height) = imported.size();
    // SAFETY: `image` and `memory` belong to the Ganesh context's Vulkan device and stay alive in
    // `LeasedGpuBitmap`'s owner until the graphics queue finishes reading them.
    unsafe {
        let alloc = vk::Alloc::from_device_memory(
            imported.memory().as_raw() as usize as _,
            0,
            imported.allocation_size(),
            vk::AllocFlag::empty(),
        );
        let mut info = vk::ImageInfo::new(
            imported.image().as_raw() as usize as _,
            alloc,
            vk::ImageTiling::OPTIMAL,
            // An imported AHardwareBuffer already contains the producer's rendered pixels;
            // wrapping as UNDEFINED lets Vulkan discard its contents on layout transition.
            vk::ImageLayout::GENERAL,
            format,
            1,
            queue_family,
            None,
            Protected::No,
            None,
        );
        info.image_usage_flags = 0;
        info.sample_count = 1;
        Some(backend_textures::make_vk((width as i32, height as i32), &info, ""))
    }
}

/// An Android `AHardwareBuffer` frame imported into the Vulkan device of a Ganesh context.
pub(super) struct AhbImage {
    gr: Rc<GaneshGrContext>,
    importer: Rc<VulkanAhbImporter>,
    generation: u64,
    imported: Result<Arc<VulkanAhbImage>, String>,
    source: Option<FrameLease>,
    properties: PlatformGraphicsExternalImageProperties,
}

impl AhbImage {
    pub(super) fn new(
        gr: Rc<GaneshGrContext>,
        importer: Rc<VulkanAhbImporter>,
        generation: u64,
        raw_ahb: *const c_void,
        source: Option<FrameLease>,
        properties: PlatformGraphicsExternalImageProperties,
    ) -> Self {
        importer.collect(gr.flush_count());
        let (width, height) = (properties.width.max(0) as u32, properties.height.max(0) as u32);
        // SAFETY: `source` (from `LeasedPlatformHandle`) retains the `HardwareBuffer` refcount
        // across this import and through the returned `LeasedGpuBitmap` retirement.
        let imported = unsafe { importer.import(raw_ahb, (width, height)) };
        Self { gr, importer, generation, imported, source, properties }
    }
}

impl IPlatformRenderInterfaceImportedObject for AhbImage {
    fn dispose(&self) {}
}

impl IPlatformRenderInterfaceImportedImage for AhbImage {
    fn acquire_shared_bitmap(&self, frame: FrameLease) -> Result<Arc<SharedBitmapImpl>, FrameError> {
        let m = frame.metadata();
        m.validate(MAX_FRAME_SIDE)?;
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
            || m.top_left_origin != self.properties.top_left_origin
        {
            return Err(FrameError::InvalidDimensions);
        }
        let imported = self.imported.as_ref().map_err(|error| {
            if let Some(log) =
                ferroui_rendering_contracts::logging::Logger::try_get(ferroui_rendering_contracts::logging::LogEventLevel::Warning, "Vulkan")
            {
                log.log_with_values(None, "Vulkan Ganesh AHB import failed: {Error}", &[error]);
            }
            FrameError::MissingImporter
        })?;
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
            FrameAlpha::Opaque => AlphaType::Opaque,
            FrameAlpha::Premultiplied => AlphaType::Premul,
            FrameAlpha::Straight => return Err(FrameError::UnsupportedFormat),
        };
        self.importer.collect(self.gr.flush_count());
        let backend =
            ahb_backend_texture(imported, self.importer.external_queue_family_index()).ok_or(FrameError::MissingImporter)?;
        let origin = if self.properties.top_left_origin { SurfaceOrigin::TopLeft } else { SurfaceOrigin::BottomLeft };
        let image = self
            .gr
            .with_context(|context| {
                images::borrow_texture_from(context, &backend, origin, color_type, alpha_type, None).or_else(|| {
                    let fallback = ahb_backend_texture(imported, ash_vk::QUEUE_FAMILY_IGNORED)?;
                    images::borrow_texture_from(context, &fallback, origin, color_type, alpha_type, None)
                })
            })
            .ok_or_else(|| {
                if let Some(log) =
                    ferroui_rendering_contracts::logging::Logger::try_get(ferroui_rendering_contracts::logging::LogEventLevel::Warning, "Vulkan")
                {
                    log.log(None, "Vulkan Ganesh borrow_texture_from returned None for AHB image");
                }
                FrameError::MissingImporter
            })?;
        let color = m.color;
        let context = self.gr.frame_context_id().ok_or(FrameError::MissingSynchronization)?;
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
