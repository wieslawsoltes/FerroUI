//! Linux and Android Vulkan DMA-BUF shared media frame interop (`DMA_BUF_FILE_DESCRIPTOR`) and
//! `ANDROID_SYNC_FD` semaphore synchronization for ProGPU.
//!
//! Imports explicit-modifier `XR24` (`BGRA8`), `XB24` (`RGBA8`), two-plane `NV12` (`R8` luma +
//! `RG8` chroma), and two-plane `P010` (`R16Unorm` luma + `RG16Unorm` chroma) DMA-BUFs directly
//! onto ProGPU's Vulkan WebGPU device via `wgpuDeviceCreateTextureFromVulkanDmaBuf` (including
//! `VK_QUEUE_FAMILY_FOREIGN_EXT` ownership acquisition and proper Vulkan image/memory/fence
//! teardown), wraps them as [`ProGpuSharedFrameBitmap`], and exposes zero-copy single-pass
//! bindings + lazy GPU conversion with non-blocking lease retirement.

use crate::gpu::{Gpu, GpuTexture};
use crate::notes;
use crate::shared_frame::ProGpuSharedFrameBitmap;
use ferroui_rendering_contracts::platform::{
    IExternalObjectsRenderInterfaceContextFeature, IPlatformHandle,
    IPlatformRenderInterfaceImportedImage, IPlatformRenderInterfaceImportedObject,
    IPlatformRenderInterfaceImportedSemaphore,
    KnownPlatformGraphicsExternalImageHandleTypes as HandleTypes,
    KnownPlatformGraphicsExternalSemaphoreHandleTypes as SemaphoreTypes, PlatformGraphicsDrmFormat,
    PlatformGraphicsExternalImageFormat, PlatformGraphicsExternalImageProperties, SharedBitmapImpl,
};
use ferroui_rendering_contracts::rendering::composition::frames::{
    DeviceIdentity, FrameAlpha, FrameColor, FrameError, FrameFormat, FrameLease,
};
use ferroui_rendering_contracts::rendering::composition::{
    CompositionGpuImportedImageSynchronizationCapabilities,
    ICompositionImportableSharedGpuContextImage,
};
use ferroui_rendering_contracts::PixelSize;
use progpu_native_sys::external_texture::{
    progpu_native_external_fence, PROGPU_NATIVE_DRM_FORMAT_ABGR8888,
    PROGPU_NATIVE_DRM_FORMAT_ARGB8888, PROGPU_NATIVE_DRM_FORMAT_NV12,
    PROGPU_NATIVE_DRM_FORMAT_P010, PROGPU_NATIVE_DRM_FORMAT_XBGR8888,
    PROGPU_NATIVE_DRM_FORMAT_XRGB8888, PROGPU_NATIVE_EXTERNAL_FENCE_SYNC_FD,
};
use progpu_native_sys::webgpu::*;
use std::any::Any;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::Arc;

const MAX_FRAME_SIDE: u32 = 8192;

const DRM_AR24: u32 = PROGPU_NATIVE_DRM_FORMAT_ARGB8888;
const DRM_XR24: u32 = PROGPU_NATIVE_DRM_FORMAT_XRGB8888;
const DRM_AB24: u32 = PROGPU_NATIVE_DRM_FORMAT_ABGR8888;
const DRM_XB24: u32 = PROGPU_NATIVE_DRM_FORMAT_XBGR8888;
const DRM_NV12: u32 = PROGPU_NATIVE_DRM_FORMAT_NV12;
const DRM_P010: u32 = PROGPU_NATIVE_DRM_FORMAT_P010;

#[repr(C)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}

const POLLIN: i16 = 0x0001;
const POLLERR: i16 = 0x0008;
const POLLNVAL: i16 = 0x0020;
const EINTR: i32 = 4;
const SYNC_FD_WAIT_TIMEOUT_MS: i32 = 1000;

unsafe extern "C" {
    fn poll(fds: *mut PollFd, nfds: std::ffi::c_ulong, timeout: i32) -> i32;
}

/// Imported kernel `sync_file` / DMA-BUF fence semaphore (`ANDROID_SYNC_FD`) for explicit
/// producer/consumer synchronization on Linux and Android Vulkan DMA-BUF imports.
pub struct ProGpuDmaBufSyncFdSemaphore {
    fd: AtomicI32,
    waits: AtomicU64,
    signals: AtomicU64,
    disposed: AtomicBool,
}

impl ProGpuDmaBufSyncFdSemaphore {
    /// Wraps a non-negative `sync_file` file descriptor.
    pub(crate) fn new(fd: i32) -> Result<Self, &'static str> {
        if fd < 0 {
            return Err("DMA-BUF sync_fd must be non-negative");
        }
        Ok(Self {
            fd: AtomicI32::new(fd),
            waits: AtomicU64::new(0),
            signals: AtomicU64::new(0),
            disposed: AtomicBool::new(false),
        })
    }

    /// Raw file descriptor, or `-1` once disposed.
    pub fn raw_fd(&self) -> i32 {
        self.fd.load(Ordering::Acquire)
    }

    /// Converts this semaphore into ProGPU's native external fence descriptor.
    pub fn to_native_fence(&self) -> Option<progpu_native_external_fence> {
        let fd = self.raw_fd();
        if self.disposed.load(Ordering::Acquire) || fd < 0 {
            return None;
        }
        Some(progpu_native_external_fence {
            struct_size: std::mem::size_of::<progpu_native_external_fence>() as u32,
            kind: PROGPU_NATIVE_EXTERNAL_FENCE_SYNC_FD,
            handle_or_fd: fd as u64,
            signal_value: 0,
            timeout_ns: 0,
        })
    }

    fn wait_for_producer(&self) -> Result<(), &'static str> {
        let fd = self.raw_fd();
        if self.disposed.load(Ordering::Acquire) || fd < 0 {
            return Err("DMA-BUF sync_fd semaphore has been disposed");
        }
        let mut pfd = PollFd { fd, events: POLLIN, revents: 0 };
        loop {
            // SAFETY: `pfd` is a valid stack-allocated `pollfd` array of length 1.
            let rc = unsafe { poll(&mut pfd, 1, SYNC_FD_WAIT_TIMEOUT_MS) };
            if rc > 0 {
                if (pfd.revents & POLLNVAL) != 0 {
                    return Err("DMA-BUF sync_fd is not a valid open file descriptor");
                }
                if (pfd.revents & POLLERR) != 0 {
                    return Err("DMA-BUF sync_fd signalled an error status");
                }
                if (pfd.revents & POLLIN) != 0 {
                    self.waits.fetch_add(1, Ordering::AcqRel);
                    return Ok(());
                }
                return Err("DMA-BUF sync_fd poll returned without POLLIN");
            }
            if rc == 0 {
                return Err("DMA-BUF sync_fd wait timed out");
            }
            if std::io::Error::last_os_error().raw_os_error() == Some(EINTR) {
                continue;
            }
            return Err("DMA-BUF sync_fd poll syscall failed");
        }
    }

    fn signal_consumer(&self) -> Result<(), &'static str> {
        if self.disposed.load(Ordering::Acquire) || self.raw_fd() < 0 {
            return Err("DMA-BUF sync_fd semaphore has been disposed");
        }
        self.signals.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }
}

impl IPlatformRenderInterfaceImportedObject for ProGpuDmaBufSyncFdSemaphore {
    fn dispose(&self) {
        self.disposed.store(true, Ordering::Release);
        self.fd.store(-1, Ordering::Release);
    }
}

impl IPlatformRenderInterfaceImportedSemaphore for ProGpuDmaBufSyncFdSemaphore {
    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// Composition GPU external-objects feature backed by ProGPU's Vulkan DMA-BUF WebGPU device.
pub struct ProGpuDmaBufExternalObjectsFeature {
    gpu: Rc<Gpu>,
    generation: u64,
    uuid: Vec<u8>,
    formats: Vec<PlatformGraphicsDrmFormat>,
}

impl ProGpuDmaBufExternalObjectsFeature {
    /// Creates the Vulkan DMA-BUF feature when `gpu`'s device is Vulkan and exposes at least one
    /// explicit-modifier DMA-BUF format (`XR24`, `XB24`, `NV12`, or `P010`).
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

    #[allow(clippy::too_many_arguments)]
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

    fn import_planar(
        &self,
        drm_format: u32,
        fds: [i32; 2],
        width: u32,
        height: u32,
        modifier: u64,
        planes: [(u32, u32); 2],
        memory_size: u64,
    ) -> Option<(Rc<GpuTexture>, Rc<GpuTexture>)> {
        let (luma_fmt, chroma_fmt) = match drm_format {
            DRM_NV12 => (WGPUTextureFormat_R8Unorm, WGPUTextureFormat_RG8Unorm),
            DRM_P010 => (WGPUTextureFormat_R16Unorm, WGPUTextureFormat_RG16Unorm),
            _ => return None,
        };
        if !self.formats.contains(&PlatformGraphicsDrmFormat::new(drm_format, modifier)) {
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
            luma_fmt,
        )?;
        let chroma = self.import_plane(
            fds[1],
            width / 2,
            height / 2,
            planes[1].1,
            planes[1].0,
            modifier,
            memory_size,
            chroma_fmt,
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
    is_p010: bool,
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
            if self.is_p010 {
                return Err(FrameError::UnsupportedFormat);
            }
            let chroma = self.chroma.as_ref().ok_or(FrameError::UnsupportedFormat)?;
            if !matches!(m.color, FrameColor::Rec709Full | FrameColor::Rec709Limited)
                || m.alpha != FrameAlpha::Opaque
            {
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
        if m.format == FrameFormat::P010 {
            if !self.is_p010 {
                return Err(FrameError::UnsupportedFormat);
            }
            let chroma = self.chroma.as_ref().ok_or(FrameError::UnsupportedFormat)?;
            if !matches!(
                m.color,
                FrameColor::Bt2020PqLimited
                    | FrameColor::Bt2020PqFull
                    | FrameColor::Rec709Limited
                    | FrameColor::Rec709Full
            ) || m.alpha != FrameAlpha::Opaque
            {
                return Err(FrameError::UnsupportedColor);
            }
            frame.counters().gpu_import();
            return Ok(Arc::new(ProGpuSharedFrameBitmap::new_p010(
                texture.clone(),
                chroma.clone(),
                None,
                frame,
                None,
            )));
        }
        let format_matches = matches!(
            (m.format, self.format),
            (FrameFormat::Bgra8, PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm)
                | (FrameFormat::Rgba8, PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm)
        );
        if !format_matches || self.chroma.is_some() || m.alpha == FrameAlpha::Straight {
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
        wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
    ) -> Arc<SharedBitmapImpl> {
        assert!(!self.gpu.device().is_lost(), "DMA-BUF device is lost");
        let wait = wait_for_semaphore
            .as_any()
            .downcast_ref::<ProGpuDmaBufSyncFdSemaphore>()
            .expect("Expected ProGpuDmaBufSyncFdSemaphore wait semaphore");
        let signal = signal_semaphore
            .as_any()
            .downcast_ref::<ProGpuDmaBufSyncFdSemaphore>()
            .expect("Expected ProGpuDmaBufSyncFdSemaphore signal semaphore");
        let _wait_fence = wait
            .to_native_fence()
            .expect("DMA-BUF wait sync_fd fence disposed or invalid");
        wait.wait_for_producer().expect("DMA-BUF wait sync_fd invalid");
        let source = self
            .texture
            .as_ref()
            .expect("DMA-BUF imported image has no backing GPU texture");
        let converted = match (&self.chroma, self.is_p010) {
            (Some(chroma), true) => self
                .gpu
                .convert_p010_texture(source, chroma, true, true, false)
                .expect("DMA-BUF P010 GPU conversion failed"),
            (Some(chroma), false) => self
                .gpu
                .convert_nv12_texture(source, chroma, true, false)
                .expect("DMA-BUF planar GPU conversion failed"),
            (None, _) => self
                .gpu
                .convert_frame_texture(source, false, false, false)
                .expect("DMA-BUF RGB GPU conversion failed"),
        };
        let _signal_fence = signal
            .to_native_fence()
            .expect("DMA-BUF signal sync_fd fence disposed or invalid");
        signal.signal_consumer().expect("DMA-BUF signal sync_fd invalid");
        let size = PixelSize::new(converted.width() as i32, converted.height() as i32);
        Arc::new(ProGpuSharedFrameBitmap::new_converted(
            converted,
            size,
            self.chroma.is_some(),
        ))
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
        assert!(!self.gpu.device().is_lost(), "DMA-BUF device is lost");
        let source = self
            .texture
            .as_ref()
            .expect("DMA-BUF imported image has no backing GPU texture");
        let converted = match (&self.chroma, self.is_p010) {
            (Some(chroma), true) => self
                .gpu
                .convert_p010_texture(source, chroma, true, true, false)
                .expect("DMA-BUF P010 GPU conversion failed"),
            (Some(chroma), false) => self
                .gpu
                .convert_nv12_texture(source, chroma, true, false)
                .expect("DMA-BUF planar GPU conversion failed"),
            (None, _) => self
                .gpu
                .convert_frame_texture(source, false, false, false)
                .expect("DMA-BUF RGB GPU conversion failed"),
        };
        let size = PixelSize::new(converted.width() as i32, converted.height() as i32);
        Arc::new(ProGpuSharedFrameBitmap::new_converted(
            converted,
            size,
            self.chroma.is_some(),
        ))
    }
}

impl IExternalObjectsRenderInterfaceContextFeature for ProGpuDmaBufExternalObjectsFeature {
    fn shared_context_generation(&self) -> u64 {
        self.generation
    }

    fn supported_image_handle_types(&self) -> Vec<String> {
        vec![HandleTypes::DMA_BUF_FILE_DESCRIPTOR.into()]
    }

    fn supported_semaphore_types(&self) -> Vec<String> {
        vec![SemaphoreTypes::ANDROID_SYNC_FD.into()]
    }

    fn supported_dma_buf_formats(&self) -> Option<Vec<PlatformGraphicsDrmFormat>> {
        Some(self.formats.clone())
    }

    fn import_image(
        &self,
        handle: Rc<dyn IPlatformHandle>,
        properties: PlatformGraphicsExternalImageProperties,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
        if handle.handle_descriptor() != Some(HandleTypes::DMA_BUF_FILE_DESCRIPTOR) {
            panic!("Importing this platform handle is not supported");
        }
        let width = properties.width.max(0) as u32;
        let height = properties.height.max(0) as u32;
        let mut chroma = None;
        let mut is_p010 = false;
        let texture = match &properties.dma_buf_properties {
            Some(dma) if dma.plane_count == 2 && matches!(dma.drm_format, DRM_NV12 | DRM_P010) => {
                let at = |values: &Option<Vec<u32>>, plane: usize| {
                    values.as_ref().and_then(|values| values.get(plane).copied())
                };
                let fd = |plane: usize| {
                    dma.plane_fds
                        .as_ref()
                        .and_then(|fds| fds.get(plane).copied())
                        .unwrap_or(handle.handle() as i32)
                };
                let layout = |plane: usize| {
                    Some((at(&dma.plane_offsets, plane)?, at(&dma.plane_strides, plane)?))
                };
                match (layout(0), layout(1)) {
                    (Some(luma), Some(second)) => self
                        .import_planar(
                            dma.drm_format,
                            [fd(0), fd(1)],
                            width,
                            height,
                            dma.drm_modifier,
                            [luma, second],
                            properties.memory_size,
                        )
                        .map(|(luma, second)| {
                            chroma = Some(second);
                            is_p010 = dma.drm_format == DRM_P010;
                            luma
                        }),
                    _ => None,
                }
            }
            Some(dma) if dma.plane_count == 1 => {
                let first =
                    |values: &Option<Vec<u32>>| values.as_ref().and_then(|values| values.first().copied());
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
                "ProGPU could not import a DMA-BUF frame on its Vulkan device",
            );
        }
        Rc::new(ProGpuDmaBufImportedImage {
            gpu: self.gpu.clone(),
            generation: self.generation,
            uuid: self.uuid.clone(),
            texture,
            chroma,
            is_p010,
            format: properties.format,
        })
    }

    fn import_shared_image(
        &self,
        _image: Arc<dyn ICompositionImportableSharedGpuContextImage>,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
        panic!("Specified method is not supported.");
    }

    fn import_semaphore(
        &self,
        handle: Rc<dyn IPlatformHandle>,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedSemaphore> {
        if handle.handle_descriptor() != Some(SemaphoreTypes::ANDROID_SYNC_FD) {
            panic!("Importing this semaphore handle is not supported");
        }
        let fd = i32::try_from(handle.handle()).expect("sync_fd handle out of i32 range");
        Rc::new(ProGpuDmaBufSyncFdSemaphore::new(fd).expect("Invalid sync_fd semaphore descriptor"))
    }

    fn get_synchronization_capabilities(
        &self,
        image_handle_type: &str,
    ) -> CompositionGpuImportedImageSynchronizationCapabilities {
        if image_handle_type == HandleTypes::DMA_BUF_FILE_DESCRIPTOR {
            return CompositionGpuImportedImageSynchronizationCapabilities::AUTOMATIC
                | CompositionGpuImportedImageSynchronizationCapabilities::SEMAPHORES;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::ProGpuDevice;
    use std::os::fd::AsRawFd;

    #[test]
    fn dma_buf_sync_fd_semaphore_and_handle_types_exclude_ahb() {
        let dev_null = std::fs::File::open("/dev/null").expect("open /dev/null");
        let fd = dev_null.as_raw_fd();
        let sem = ProGpuDmaBufSyncFdSemaphore::new(fd).expect("valid sync_fd");
        let fence = sem.to_native_fence().expect("native fence");
        assert_eq!(fence.kind, PROGPU_NATIVE_EXTERNAL_FENCE_SYNC_FD);
        assert_eq!(fence.handle_or_fd, fd as u64);
        assert!(sem.wait_for_producer().is_ok(), "signalled open fd must pass poll(POLLIN)");
        assert!(sem.signal_consumer().is_ok());
        sem.dispose();
        assert_eq!(sem.raw_fd(), -1);
        assert!(sem.to_native_fence().is_none());
        assert!(ProGpuDmaBufSyncFdSemaphore::new(-1).is_err());

        // Real poll(2) must reject an invalid/unopened descriptor (POLLNVAL).
        let bad = ProGpuDmaBufSyncFdSemaphore::new(999_999).expect("non-negative fd");
        assert!(
            bad.wait_for_producer().is_err(),
            "poll(2) must reject invalid fd with POLLNVAL instead of silently succeeding"
        );

        if let Ok(device) = ProGpuDevice::new() {
            let gpu = Gpu::new(device);
            if let Some(feature) = ProGpuDmaBufExternalObjectsFeature::new(gpu, 1) {
                assert_eq!(
                    feature.supported_image_handle_types(),
                    vec![HandleTypes::DMA_BUF_FILE_DESCRIPTOR]
                );
                assert!(!feature
                    .supported_image_handle_types()
                    .iter()
                    .any(|t| t == HandleTypes::ANDROID_HARDWARE_BUFFER));
                assert_eq!(
                    feature.supported_semaphore_types(),
                    vec![SemaphoreTypes::ANDROID_SYNC_FD]
                );
                assert_eq!(
                    feature.get_synchronization_capabilities(HandleTypes::ANDROID_HARDWARE_BUFFER),
                    CompositionGpuImportedImageSynchronizationCapabilities::default()
                );
                assert_eq!(
                    feature.get_synchronization_capabilities(HandleTypes::DMA_BUF_FILE_DESCRIPTOR),
                    CompositionGpuImportedImageSynchronizationCapabilities::AUTOMATIC
                        | CompositionGpuImportedImageSynchronizationCapabilities::SEMAPHORES
                );
            }
        }
    }
}
