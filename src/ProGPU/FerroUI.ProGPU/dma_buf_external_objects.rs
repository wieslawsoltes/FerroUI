//! Linux and Android Vulkan DMA-BUF shared media frame interop (`DMA_BUF_FILE_DESCRIPTOR`) for
//! ProGPU.
//!
//! Imports explicit-modifier `XR24` (`BGRA8`), `XB24` (`RGBA8`), and two-plane `NV12` (`R8` luma +
//! `RG8` chroma) DMA-BUFs directly onto ProGPU's Vulkan WebGPU device via
//! `wgpuDeviceCreateTextureFromVulkanDmaBuf` (including `VK_QUEUE_FAMILY_FOREIGN_EXT` ownership
//! acquisition and proper Vulkan image/memory/fence teardown), wraps them as
//! [`ProGpuSharedFrameBitmap`], and converts them on the GPU with non-blocking lease retirement.

use crate::gpu::{Gpu, GpuTexture};
use crate::notes;
use crate::shared_frame::ProGpuSharedFrameBitmap;
use ferroui_rendering_contracts::platform::{
    IExternalObjectsRenderInterfaceContextFeature, IPlatformHandle, IPlatformRenderInterfaceImportedImage,
    IPlatformRenderInterfaceImportedObject, IPlatformRenderInterfaceImportedSemaphore,
    KnownPlatformGraphicsExternalImageHandleTypes as HandleTypes, PlatformGraphicsDrmFormat,
    PlatformGraphicsExternalImageFormat, PlatformGraphicsExternalImageProperties, SharedBitmapImpl,
};
use ferroui_rendering_contracts::rendering::composition::frames::{
    DeviceIdentity, FrameAlpha, FrameColor, FrameError, FrameFormat, FrameLease,
};
use ferroui_rendering_contracts::rendering::composition::{
    CompositionGpuImportedImageSynchronizationCapabilities, ICompositionImportableSharedGpuContextImage,
};
use progpu_native_sys::webgpu::*;
use std::rc::Rc;
use std::sync::Arc;

const MAX_FRAME_SIDE: u32 = 8192;

const DRM_AR24: u32 = 0x3432_5241;
const DRM_XR24: u32 = 0x3432_5258;
const DRM_AB24: u32 = 0x3432_4241;
const DRM_XB24: u32 = 0x3432_4258;
const DRM_NV12: u32 = 0x3231_564e;

/// Composition GPU external-objects feature backed by ProGPU's Vulkan DMA-BUF WebGPU device.
pub struct ProGpuDmaBufExternalObjectsFeature {
    gpu: Rc<Gpu>,
    generation: u64,
    uuid: Vec<u8>,
    formats: Vec<PlatformGraphicsDrmFormat>,
}

impl ProGpuDmaBufExternalObjectsFeature {
    /// Creates the Vulkan DMA-BUF feature when `gpu`'s device is Vulkan and exposes at least one
    /// explicit-modifier single-plane DMA-BUF format (`XR24`, `XB24`, or `NV12`).
    pub(crate) fn new(gpu: Rc<Gpu>, generation: u64) -> Option<Self> {
        let uuid = gpu.device().vulkan_device_uuid()?;
        let mut formats = Vec::new();
        for (fourcc, modifier) in gpu.device().vulkan_dma_buf_formats() {
            formats.push(PlatformGraphicsDrmFormat::new(fourcc, modifier));
            if fourcc == DRM_XR24 {
                formats.push(PlatformGraphicsDrmFormat::new(DRM_AR24, modifier));
            } else if fourcc == DRM_XB24 {
                formats.push(PlatformGraphicsDrmFormat::new(DRM_AB24, modifier));
            }
        }
        if formats.is_empty() {
            return None;
        }
        Some(Self { gpu, generation, uuid: uuid.to_vec(), formats })
    }

    #[allow(clippy::too_many_arguments)]
    fn import_plane(
        &self,
        fd: i32,
        width: u32,
        height: u32,
        stride: u32,
        offset: u32,
        modifier: u64,
        memory_size: u64,
        format: WGPUTextureFormat,
    ) -> Option<Rc<GpuTexture>> {
        if fd < 0 || width == 0 || height == 0 || width > MAX_FRAME_SIDE || height > MAX_FRAME_SIDE {
            return None;
        }
        // SAFETY: `fd` is a live DMA-BUF descriptor whose implicit fences have signalled and whose
        // layout matches the supplied plane descriptor.
        let (raw, view) = unsafe {
            self.gpu.device().create_texture_from_vulkan_dma_buf(
                fd,
                width,
                height,
                stride,
                offset,
                modifier,
                memory_size,
                format,
            )?
        };
        Some(GpuTexture::from_external(self.gpu.device(), raw, view, width, height))
    }

    fn import_single(
        &self,
        fd: i32,
        width: u32,
        height: u32,
        drm_format: u32,
        modifier: u64,
        offset: u32,
        stride: u32,
        memory_size: u64,
    ) -> Option<Rc<GpuTexture>> {
        let wgpu_format = match drm_format {
            DRM_XR24 | DRM_AR24 => WGPUTextureFormat_BGRA8Unorm,
            DRM_XB24 | DRM_AB24 => WGPUTextureFormat_RGBA8Unorm,
            _ => return None,
        };
        if !self.formats.contains(&PlatformGraphicsDrmFormat::new(drm_format, modifier)) {
            return None;
        }
        self.import_plane(fd, width, height, stride, offset, modifier, memory_size, wgpu_format)
    }

    fn import_nv12(
        &self,
        fds: [i32; 2],
        width: u32,
        height: u32,
        modifier: u64,
        planes: [(u32, u32); 2],
        memory_size: u64,
    ) -> Option<(Rc<GpuTexture>, Rc<GpuTexture>)> {
        if !self.formats.contains(&PlatformGraphicsDrmFormat::new(DRM_NV12, modifier)) {
            return None;
        }
        if width < 2 || height < 2 || width % 2 != 0 || height % 2 != 0 {
            return None;
        }
        let luma = self.import_plane(
            fds[0],
            width,
            height,
            planes[0].1,
            planes[0].0,
            modifier,
            memory_size,
            WGPUTextureFormat_R8Unorm,
        )?;
        let chroma = self.import_plane(
            fds[1],
            width / 2,
            height / 2,
            planes[1].1,
            planes[1].0,
            modifier,
            memory_size,
            WGPUTextureFormat_RG8Unorm,
        )?;
        Some((luma, chroma))
    }
}

/// DMA-BUF frame imported on ProGPU's Vulkan device.
pub struct ProGpuDmaBufImportedImage {
    gpu: Rc<Gpu>,
    generation: u64,
    uuid: Vec<u8>,
    texture: Option<Rc<GpuTexture>>,
    chroma: Option<Rc<GpuTexture>>,
    format: PlatformGraphicsExternalImageFormat,
}

impl IPlatformRenderInterfaceImportedObject for ProGpuDmaBufImportedImage {
    fn dispose(&self) {}
}

impl IPlatformRenderInterfaceImportedImage for ProGpuDmaBufImportedImage {
    fn acquire_shared_bitmap(&self, frame: FrameLease) -> Result<Arc<SharedBitmapImpl>, FrameError> {
        let m = frame.metadata();
        m.validate(MAX_FRAME_SIDE)?;
        if self.gpu.device().is_lost() || !frame.is_current() || m.device_generation != self.generation {
            return Err(FrameError::StaleGeneration);
        }
        let texture = self.texture.as_ref().ok_or(FrameError::MissingImporter)?;
        if !m.top_left_origin || m.width != texture.width() || m.height != texture.height() {
            return Err(FrameError::InvalidDimensions);
        }
        if m.device != Some(DeviceIdentity::Uuid(self.uuid.clone())) {
            return Err(FrameError::DeviceMismatch);
        }
        if m.format == FrameFormat::Nv12 {
            let chroma = self.chroma.as_ref().ok_or(FrameError::UnsupportedFormat)?;
            if !matches!(m.color, FrameColor::Rec709Full | FrameColor::Rec709Limited) || m.alpha != FrameAlpha::Opaque {
                return Err(FrameError::UnsupportedColor);
            }
            frame.counters().gpu_import();
            return Ok(Arc::new(ProGpuSharedFrameBitmap::new_nv12(
                texture.clone(),
                chroma.clone(),
                None,
                frame,
            )));
        }
        let format_matches = matches!(
            (m.format, self.format),
            (FrameFormat::Bgra8, PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm)
                | (FrameFormat::Rgba8, PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm)
        );
        if !format_matches || m.alpha == FrameAlpha::Straight {
            return Err(FrameError::UnsupportedFormat);
        }
        match m.color {
            FrameColor::Srgb => {}
            FrameColor::Rec709Full if m.alpha == FrameAlpha::Opaque => {}
            _ => return Err(FrameError::UnsupportedColor),
        }
        frame.counters().gpu_import();
        Ok(Arc::new(ProGpuSharedFrameBitmap::new(texture.clone(), None, frame)))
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

impl IExternalObjectsRenderInterfaceContextFeature for ProGpuDmaBufExternalObjectsFeature {
    fn shared_context_generation(&self) -> u64 {
        self.generation
    }

    fn supported_image_handle_types(&self) -> Vec<String> {
        #[allow(unused_mut)]
        let mut types = vec![HandleTypes::DMA_BUF_FILE_DESCRIPTOR.into()];
        #[cfg(target_os = "android")]
        types.push(HandleTypes::ANDROID_HARDWARE_BUFFER.into());
        types
    }

    fn supported_semaphore_types(&self) -> Vec<String> {
        Vec::new()
    }

    fn supported_dma_buf_formats(&self) -> Option<Vec<PlatformGraphicsDrmFormat>> {
        Some(self.formats.clone())
    }

    fn import_image(
        &self,
        handle: Rc<dyn IPlatformHandle>,
        properties: PlatformGraphicsExternalImageProperties,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
        let descriptor = handle.handle_descriptor();
        let is_dma_buf = descriptor == Some(HandleTypes::DMA_BUF_FILE_DESCRIPTOR);
        #[cfg(target_os = "android")]
        let is_ahb = descriptor == Some(HandleTypes::ANDROID_HARDWARE_BUFFER);
        #[cfg(not(target_os = "android"))]
        let is_ahb = false;
        if !is_dma_buf && !is_ahb {
            panic!("Importing this platform handle is not supported");
        }
        let width = properties.width.max(0) as u32;
        let height = properties.height.max(0) as u32;
        let mut chroma = None;
        let texture = match &properties.dma_buf_properties {
            Some(dma) if dma.plane_count == 2 && dma.drm_format == DRM_NV12 => {
                let at = |values: &Option<Vec<u32>>, plane: usize| {
                    values.as_ref().and_then(|values| values.get(plane).copied())
                };
                let fd = |plane: usize| {
                    dma.plane_fds
                        .as_ref()
                        .and_then(|fds| fds.get(plane).copied())
                        .unwrap_or(handle.handle() as i32)
                };
                let layout = |plane: usize| Some((at(&dma.plane_offsets, plane)?, at(&dma.plane_strides, plane)?));
                match (layout(0), layout(1)) {
                    (Some(luma), Some(second)) => self
                        .import_nv12([fd(0), fd(1)], width, height, dma.drm_modifier, [luma, second], properties.memory_size)
                        .map(|(luma, second)| {
                            chroma = Some(second);
                            luma
                        }),
                    _ => None,
                }
            }
            Some(dma) if dma.plane_count == 1 => {
                let first = |values: &Option<Vec<u32>>| values.as_ref().and_then(|values| values.first().copied());
                match (first(&dma.plane_offsets), first(&dma.plane_strides)) {
                    (Some(offset), Some(stride)) => self.import_single(
                        handle.handle() as i32,
                        width,
                        height,
                        dma.drm_format,
                        dma.drm_modifier,
                        offset,
                        stride,
                        properties.memory_size,
                    ),
                    _ => None,
                }
            }
            _ => None,
        };
        if texture.is_none() {
            notes::note_once(
                "progpu-dmabuf-media-import-failed",
                "ProGPU could not import a DMA-BUF / AHardwareBuffer frame on its Vulkan device",
            );
        }
        Rc::new(ProGpuDmaBufImportedImage {
            gpu: self.gpu.clone(),
            generation: self.generation,
            uuid: self.uuid.clone(),
            texture,
            chroma,
            format: properties.format,
        })
    }

    fn import_shared_image(
        &self,
        _image: Arc<dyn ICompositionImportableSharedGpuContextImage>,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
        panic!("Specified method is not supported.");
    }

    fn import_semaphore(&self, _handle: Rc<dyn IPlatformHandle>) -> Rc<dyn IPlatformRenderInterfaceImportedSemaphore> {
        panic!("Specified method is not supported.");
    }

    fn get_synchronization_capabilities(
        &self,
        image_handle_type: &str,
    ) -> CompositionGpuImportedImageSynchronizationCapabilities {
        if image_handle_type == HandleTypes::DMA_BUF_FILE_DESCRIPTOR {
            return CompositionGpuImportedImageSynchronizationCapabilities::AUTOMATIC;
        }
        #[cfg(target_os = "android")]
        if image_handle_type == HandleTypes::ANDROID_HARDWARE_BUFFER {
            return CompositionGpuImportedImageSynchronizationCapabilities::AUTOMATIC;
        }
        CompositionGpuImportedImageSynchronizationCapabilities::default()
    }

    fn device_uuid(&self) -> Option<Vec<u8>> {
        Some(self.uuid.clone())
    }

    fn device_luid(&self) -> Option<Vec<u8>> {
        None
    }
}
