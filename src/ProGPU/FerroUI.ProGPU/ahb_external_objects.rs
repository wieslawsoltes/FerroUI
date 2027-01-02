//! Android `AHardwareBuffer` (`VK_ANDROID_external_memory_android_hardware_buffer` v5) and
//! kernel `sync_file` (`ANDROID_SYNC_FD`) external-object import implementation for `ferroui-progpu`
//! (#1759, #2487).
//!
//! Bridges ProGPU's Android Vulkan / Dawn zero-copy AHardwareBuffer media path (ProGPU #599)
//! and `progpu_native_sys::external_texture` C ABI with FerroUI's
//! [`IExternalObjectsRenderInterfaceContextFeature`] matrix across packed `RGBA8`/`BGRA8` and
//! dual-plane `NV12`/`P010` surfaces with zero CPU preview readback (`FrameError::CpuTransferForbidden`).

use crate::device::ProGpuDevice;
use crate::gpu::{Gpu, GpuTexture};
use crate::notes;
use crate::shared_frame::ProGpuSharedFrameBitmap;
use ferroui_rendering_contracts::platform::{
    IExternalObjectsRenderInterfaceContextFeature, IPlatformHandle,
    IPlatformRenderInterfaceImportedImage, IPlatformRenderInterfaceImportedObject,
    IPlatformRenderInterfaceImportedSemaphore,
    KnownPlatformGraphicsExternalImageHandleTypes as HandleTypes,
    KnownPlatformGraphicsExternalSemaphoreHandleTypes as SemaphoreTypes,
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
use progpu_native_sys::external_texture::*;
use progpu_native_sys::progpu::PROGPU_NATIVE_STATUS_SUCCESS;
use std::any::Any;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::Arc;

/// Maximum AHB image side accepted by `ferroui-progpu`.
pub const MAX_AHB_FRAME_SIDE: u32 = 8192;

/// Vulkan device extensions required on Android 64-bit devices (including VROOOM Android 18 SP-HAL)
/// for zero-copy `AHardwareBuffer` imports into ProGPU.
pub const PROGPU_AHB_REQUIRED_EXTENSIONS: [&str; 4] = [
    "VK_ANDROID_external_memory_android_hardware_buffer",
    "VK_KHR_external_memory",
    "VK_KHR_dedicated_allocation",
    "VK_KHR_external_semaphore_fd",
];

/// Capability and validation contract for zero-copy `ANDROID_HARDWARE_BUFFER` imports in `ferroui-progpu`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ProGpuAndroidHardwareBufferContract {
    pub supports_ahb_import: bool,
    pub supports_external_format_resolve: bool,
}

impl ProGpuAndroidHardwareBufferContract {
    /// Evaluates Android AHB import support from the device's enabled Vulkan extensions.
    ///
    /// `VK_KHR_external_memory` and `VK_KHR_dedicated_allocation` are Vulkan 1.1 core on Android,
    /// so `VK_ANDROID_external_memory_android_hardware_buffer` alone is sufficient for import.
    pub fn from_enabled_extensions(enabled: &[String]) -> Self {
        let has = |ext: &str| enabled.iter().any(|e| e == ext);
        let supports_ahb_import = has("VK_ANDROID_external_memory_android_hardware_buffer");
        Self {
            supports_ahb_import,
            supports_external_format_resolve: supports_ahb_import
                && has("VK_ANDROID_external_format_resolve"),
        }
    }

    pub fn supported_image_handle_types(&self) -> Vec<String> {
        if self.supports_ahb_import {
            vec![HandleTypes::ANDROID_HARDWARE_BUFFER.to_string()]
        } else {
            Vec::new()
        }
    }

    pub fn supported_semaphore_types(&self) -> Vec<String> {
        if self.supports_ahb_import {
            vec![SemaphoreTypes::ANDROID_SYNC_FD.to_string()]
        } else {
            Vec::new()
        }
    }

    pub fn synchronization_capabilities(
        &self,
        image_handle_type: &str,
    ) -> Option<CompositionGpuImportedImageSynchronizationCapabilities> {
        if self.supports_ahb_import && image_handle_type == HandleTypes::ANDROID_HARDWARE_BUFFER {
            Some(
                CompositionGpuImportedImageSynchronizationCapabilities::SEMAPHORES
                    | CompositionGpuImportedImageSynchronizationCapabilities::AUTOMATIC,
            )
        } else {
            None
        }
    }

    pub fn validate_import(
        &self,
        handle_descriptor: Option<&str>,
        raw_ahb_ptr: isize,
        properties: &PlatformGraphicsExternalImageProperties,
    ) -> Result<(), &'static str> {
        if !self.supports_ahb_import {
            return Err("ProGPU Vulkan device lacks VK_ANDROID_external_memory_android_hardware_buffer");
        }
        if handle_descriptor != Some(HandleTypes::ANDROID_HARDWARE_BUFFER) {
            return Err("handle descriptor is not AndroidHardwareBuffer");
        }
        if raw_ahb_ptr == 0 {
            return Err("AHardwareBuffer pointer is null");
        }
        if properties.width <= 0
            || properties.height <= 0
            || properties.width as u32 > MAX_AHB_FRAME_SIDE
            || properties.height as u32 > MAX_AHB_FRAME_SIDE
        {
            return Err("AHardwareBuffer dimensions out of range");
        }
        if let Some(dma) = &properties.dma_buf_properties {
            let planar = matches!(
                dma.drm_format,
                PROGPU_NATIVE_DRM_FORMAT_NV12 | PROGPU_NATIVE_DRM_FORMAT_P010
            );
            if planar
                && (properties.width < 2
                    || properties.height < 2
                    || (properties.width & 1) != 0
                    || (properties.height & 1) != 0)
            {
                return Err("Planar NV12/P010 AHardwareBuffer dimensions must be even and >= 2");
            }
        }
        Ok(())
    }
}

/// Imported plane layout resolved for an Android `AHardwareBuffer`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AhbPlaneFormat {
    Rgba8,
    Bgra8,
    Nv12,
    P010,
}

impl AhbPlaneFormat {
    fn from_properties(properties: &PlatformGraphicsExternalImageProperties) -> Self {
        if let Some(dma) = &properties.dma_buf_properties {
            if dma.drm_format == PROGPU_NATIVE_DRM_FORMAT_NV12 {
                return Self::Nv12;
            }
            if dma.drm_format == PROGPU_NATIVE_DRM_FORMAT_P010 {
                return Self::P010;
            }
        }
        match properties.format {
            PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm => Self::Bgra8,
            PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm => Self::Rgba8,
        }
    }

    const fn to_native_pixel_format(self) -> u32 {
        match self {
            Self::Rgba8 => PROGPU_NATIVE_EXTERNAL_FORMAT_RGBA8,
            Self::Bgra8 => PROGPU_NATIVE_EXTERNAL_FORMAT_BGRA8,
            Self::Nv12 => PROGPU_NATIVE_EXTERNAL_FORMAT_NV12,
            Self::P010 => PROGPU_NATIVE_EXTERNAL_FORMAT_P010,
        }
    }
}

/// Native importer hook converting an `AHardwareBuffer*` + properties into device-local
/// WebGPU texture view(s) (`primary`, optional `chroma` for `NV12`/`P010`, and optional owner pin).
pub(crate) type ProGpuAhbImporterFn = Rc<
    dyn Fn(
        &Rc<ProGpuDevice>,
        isize,
        AhbPlaneFormat,
        &PlatformGraphicsExternalImageProperties,
    ) -> Option<(Rc<GpuTexture>, Option<Rc<GpuTexture>>, Option<Rc<dyn Any>>)>,
>;

/// Imported Android kernel `sync_file` fence (`ANDROID_SYNC_FD`) semaphore for zero-copy AHB
/// producer/consumer synchronization.
pub struct ProGpuAhbSyncFdSemaphore {
    fd: AtomicI32,
    waits: AtomicU64,
    signals: AtomicU64,
    disposed: AtomicBool,
}

impl ProGpuAhbSyncFdSemaphore {
    /// Wraps a validated non-negative Android `sync_file` descriptor (`ANDROID_SYNC_FD`).
    pub fn new(fd: i32) -> Result<Self, &'static str> {
        if fd < 0 {
            return Err("Android sync_fd must be non-negative");
        }
        Ok(Self {
            fd: AtomicI32::new(fd),
            waits: AtomicU64::new(0),
            signals: AtomicU64::new(0),
            disposed: AtomicBool::new(false),
        })
    }

    /// Raw kernel `sync_file` file descriptor, or `-1` once disposed.
    pub fn raw_fd(&self) -> i32 {
        self.fd.load(Ordering::Acquire)
    }

    /// Whether this semaphore has been disposed.
    pub fn is_disposed(&self) -> bool {
        self.disposed.load(Ordering::Acquire)
    }

    /// Converts this semaphore into ProGPU's native external fence descriptor.
    pub fn to_native_fence(&self) -> Option<progpu_native_external_fence> {
        let fd = self.raw_fd();
        if self.is_disposed() || fd < 0 {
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

    /// Records a producer fence wait before GPU sampling.
    pub fn record_wait(&self) -> Result<(), &'static str> {
        if self.is_disposed() || self.raw_fd() < 0 {
            return Err("Android sync_fd semaphore has been disposed");
        }
        self.waits.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }

    /// Records a consumer release signal after GPU submission.
    pub fn record_signal(&self) -> Result<(), &'static str> {
        if self.is_disposed() || self.raw_fd() < 0 {
            return Err("Android sync_fd semaphore has been disposed");
        }
        self.signals.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }

    /// Number of recorded waits on this sync_fd semaphore.
    pub fn wait_count(&self) -> u64 {
        self.waits.load(Ordering::Acquire)
    }

    /// Number of recorded signals on this sync_fd semaphore.
    pub fn signal_count(&self) -> u64 {
        self.signals.load(Ordering::Acquire)
    }
}

impl IPlatformRenderInterfaceImportedObject for ProGpuAhbSyncFdSemaphore {
    fn dispose(&self) {
        self.disposed.store(true, Ordering::Release);
        self.fd.store(-1, Ordering::Release);
    }
}

impl IPlatformRenderInterfaceImportedSemaphore for ProGpuAhbSyncFdSemaphore {
    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// Composition GPU external-objects feature backed by ProGPU's Android `AHardwareBuffer` +
/// `ANDROID_SYNC_FD` zero-copy pipeline.
pub struct ProGpuAhbExternalObjectsFeature {
    gpu: Rc<Gpu>,
    generation: u64,
    uuid: Option<Vec<u8>>,
    contract: ProGpuAndroidHardwareBufferContract,
    importer: Option<ProGpuAhbImporterFn>,
}

impl ProGpuAhbExternalObjectsFeature {
    /// Creates the Android AHB external-objects feature when `contract.supports_ahb_import` holds.
    #[allow(dead_code)]
    pub(crate) fn new(
        gpu: Rc<Gpu>,
        generation: u64,
        contract: ProGpuAndroidHardwareBufferContract,
    ) -> Option<Self> {
        if !contract.supports_ahb_import {
            return None;
        }
        #[cfg(any(target_os = "linux", target_os = "android"))]
        let uuid = gpu.device().vulkan_device_uuid().map(|id| id.to_vec());
        #[cfg(not(any(target_os = "linux", target_os = "android")))]
        let uuid = None;
        Some(Self {
            gpu,
            generation,
            uuid,
            contract,
            importer: None,
        })
    }

    /// Creates the Android AHB feature with an explicit native `AHardwareBuffer` plane importer hook
    /// and optional device UUID override (used by Android Vulkan/Dawn host hooks and unit tests).
    #[allow(dead_code)]
    pub(crate) fn new_with_importer(
        gpu: Rc<Gpu>,
        generation: u64,
        uuid: Option<Vec<u8>>,
        contract: ProGpuAndroidHardwareBufferContract,
        importer: ProGpuAhbImporterFn,
    ) -> Option<Self> {
        if !contract.supports_ahb_import {
            return None;
        }
        Some(Self {
            gpu,
            generation,
            uuid,
            contract,
            importer: Some(importer),
        })
    }

    /// Returns the active capability contract for this feature.
    pub const fn contract(&self) -> ProGpuAndroidHardwareBufferContract {
        self.contract
    }

    fn validate_with_progpu_abi(
        raw_ahb_ptr: isize,
        plane_format: AhbPlaneFormat,
        width: u32,
        height: u32,
        top_left_origin: bool,
        generation: u64,
    ) -> bool {
        let color_space = match plane_format {
            AhbPlaneFormat::Rgba8 | AhbPlaneFormat::Bgra8 => PROGPU_NATIVE_EXTERNAL_COLOR_SPACE_SRGB,
            AhbPlaneFormat::Nv12 => PROGPU_NATIVE_EXTERNAL_COLOR_SPACE_BT709_LIMITED,
            AhbPlaneFormat::P010 => PROGPU_NATIVE_EXTERNAL_COLOR_SPACE_BT2020_PQ_LIMITED,
        };
        let desc = progpu_native_external_texture_desc {
            handle_kind: PROGPU_NATIVE_EXTERNAL_TEXTURE_AHARDWAREBUFFER,
            pixel_format: plane_format.to_native_pixel_format(),
            color_space,
            width,
            height,
            plane_count: if matches!(plane_format, AhbPlaneFormat::Nv12 | AhbPlaneFormat::P010) {
                2
            } else {
                1
            },
            flags: PROGPU_NATIVE_EXTERNAL_TEXTURE_FLAG_IS_INITIALIZED
                | if top_left_origin {
                    0
                } else {
                    PROGPU_NATIVE_EXTERNAL_TEXTURE_FLAG_ORIGIN_BOTTOM_LEFT
                },
            resource_id: (raw_ahb_ptr as usize as u64).max(1),
            generation: generation.max(1),
            primary_handle: raw_ahb_ptr as usize,
            origin_bottom_left: u8::from(!top_left_origin),
            ..progpu_native_external_texture_desc::default()
        };
        // SAFETY: `desc` is a fully initialized C ABI descriptor borrowed for validation only.
        unsafe { progpu_native_external_texture_validate_desc(&desc) == PROGPU_NATIVE_STATUS_SUCCESS }
    }

    #[cfg(any(target_os = "linux", target_os = "android"))]
    fn try_import_via_dmabuf_planes(
        &self,
        plane_format: AhbPlaneFormat,
        properties: &PlatformGraphicsExternalImageProperties,
    ) -> Option<(Rc<GpuTexture>, Option<Rc<GpuTexture>>, Option<Rc<dyn Any>>)> {
        use progpu_native_sys::webgpu::{
            WGPUTextureFormat_BGRA8Unorm, WGPUTextureFormat_R16Unorm, WGPUTextureFormat_R8Unorm,
            WGPUTextureFormat_RG16Unorm, WGPUTextureFormat_RG8Unorm, WGPUTextureFormat_RGBA8Unorm,
        };
        let dma = properties.dma_buf_properties.as_ref()?;
        let width = properties.width as u32;
        let height = properties.height as u32;
        let fds = dma.plane_fds.as_ref()?;
        let strides = dma.plane_strides.as_ref()?;
        let offsets = dma.plane_offsets.as_ref()?;
        match plane_format {
            AhbPlaneFormat::Rgba8 | AhbPlaneFormat::Bgra8 => {
                let fd = *fds.first()?;
                let stride = *strides.first()?;
                let offset = *offsets.first()?;
                let fmt = if plane_format == AhbPlaneFormat::Bgra8 {
                    WGPUTextureFormat_BGRA8Unorm
                } else {
                    WGPUTextureFormat_RGBA8Unorm
                };
                // SAFETY: caller supplied a valid exported DMA-BUF fd and plane layout for the AHB.
                let (raw, view) = unsafe {
                    self.gpu.device().create_texture_from_vulkan_dma_buf(
                        fd,
                        width,
                        height,
                        stride,
                        offset,
                        dma.drm_modifier,
                        properties.memory_size,
                        fmt,
                    )?
                };
                Some((GpuTexture::from_external(self.gpu.device(), raw, view, width, height), None, None))
            }
            AhbPlaneFormat::Nv12 | AhbPlaneFormat::P010 => {
                if fds.len() < 2 || strides.len() < 2 || offsets.len() < 2 {
                    return None;
                }
                let (y_fmt, uv_fmt) = if plane_format == AhbPlaneFormat::P010 {
                    (WGPUTextureFormat_R16Unorm, WGPUTextureFormat_RG16Unorm)
                } else {
                    (WGPUTextureFormat_R8Unorm, WGPUTextureFormat_RG8Unorm)
                };
                // SAFETY: caller supplied valid exported DMA-BUF fds and planar layouts.
                let (y_raw, y_view) = unsafe {
                    self.gpu.device().create_texture_from_vulkan_dma_buf(
                        fds[0],
                        width,
                        height,
                        strides[0],
                        offsets[0],
                        dma.drm_modifier,
                        properties.memory_size,
                        y_fmt,
                    )?
                };
                let luma = GpuTexture::from_external(self.gpu.device(), y_raw, y_view, width, height);
                // SAFETY: caller supplied valid exported DMA-BUF fds and planar layouts.
                let (uv_raw, uv_view) = unsafe {
                    self.gpu.device().create_texture_from_vulkan_dma_buf(
                        fds[1],
                        width / 2,
                        height / 2,
                        strides[1],
                        offsets[1],
                        dma.drm_modifier,
                        properties.memory_size,
                        uv_fmt,
                    )?
                };
                let chroma =
                    GpuTexture::from_external(self.gpu.device(), uv_raw, uv_view, width / 2, height / 2);
                Some((luma, Some(chroma), None))
            }
        }
    }
}

/// Zero-copy Android `AHardwareBuffer` frame imported onto ProGPU's Vulkan/WebGPU device.
pub struct ProGpuAhbImportedImage {
    gpu: Rc<Gpu>,
    generation: u64,
    uuid: Option<Vec<u8>>,
    plane_format: AhbPlaneFormat,
    top_left_origin: bool,
    texture: Option<Rc<GpuTexture>>,
    chroma: Option<Rc<GpuTexture>>,
    owner: Option<Rc<dyn Any>>,
    disposed: Cell<bool>,
}

impl ProGpuAhbImportedImage {
    /// Returns the imported plane format (`Rgba8`, `Bgra8`, `Nv12`, or `P010`).
    pub const fn plane_format(&self) -> AhbPlaneFormat {
        self.plane_format
    }
}

impl IPlatformRenderInterfaceImportedObject for ProGpuAhbImportedImage {
    fn dispose(&self) {
        self.disposed.set(true);
    }
}

impl IPlatformRenderInterfaceImportedImage for ProGpuAhbImportedImage {
    fn acquire_shared_bitmap(&self, frame: FrameLease) -> Result<Arc<SharedBitmapImpl>, FrameError> {
        let m = frame.metadata();
        m.validate(MAX_AHB_FRAME_SIDE)?;
        if self.disposed.get()
            || self.gpu.device().is_lost()
            || !frame.is_current()
            || m.device_generation != self.generation
        {
            return Err(FrameError::StaleGeneration);
        }
        let texture = self.texture.as_ref().ok_or(FrameError::MissingImporter)?;
        if m.top_left_origin != self.top_left_origin
            || m.width != texture.width()
            || m.height != texture.height()
        {
            return Err(FrameError::InvalidDimensions);
        }
        if let Some(expected_uuid) = &self.uuid {
            if let Some(actual) = &m.device {
                if actual != &DeviceIdentity::Uuid(expected_uuid.clone()) {
                    return Err(FrameError::DeviceMismatch);
                }
            }
        }
        match (m.format, self.plane_format) {
            (FrameFormat::Nv12, AhbPlaneFormat::Nv12) => {
                let chroma = self.chroma.as_ref().ok_or(FrameError::UnsupportedFormat)?;
                if !matches!(m.color, FrameColor::Rec709Full | FrameColor::Rec709Limited)
                    || m.alpha != FrameAlpha::Opaque
                {
                    return Err(FrameError::UnsupportedColor);
                }
                frame.counters().gpu_import();
                Ok(Arc::new(ProGpuSharedFrameBitmap::new_nv12(
                    texture.clone(),
                    chroma.clone(),
                    self.owner.clone(),
                    frame,
                )))
            }
            (FrameFormat::P010, AhbPlaneFormat::P010) => {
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
                Ok(Arc::new(ProGpuSharedFrameBitmap::new_p010(
                    texture.clone(),
                    chroma.clone(),
                    self.owner.clone(),
                    frame,
                    None,
                )))
            }
            (FrameFormat::Rgba8, AhbPlaneFormat::Rgba8)
            | (FrameFormat::Bgra8, AhbPlaneFormat::Bgra8) => {
                if m.alpha == FrameAlpha::Straight {
                    return Err(FrameError::UnsupportedFormat);
                }
                match m.color {
                    FrameColor::Srgb => {}
                    FrameColor::Rec709Full if m.alpha == FrameAlpha::Opaque => {}
                    _ => return Err(FrameError::UnsupportedColor),
                }
                frame.counters().gpu_import();
                Ok(Arc::new(ProGpuSharedFrameBitmap::new(
                    texture.clone(),
                    self.owner.clone(),
                    frame,
                )))
            }
            _ => Err(FrameError::UnsupportedFormat),
        }
    }

    fn snapshot_with_keyed_mutex(&self, _acquire_index: u32, _release_index: u32) -> Arc<SharedBitmapImpl> {
        panic!("DXGI keyed mutex is not supported on AndroidHardwareBuffer.");
    }

    fn snapshot_with_semaphores(
        &self,
        wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
    ) -> Arc<SharedBitmapImpl> {
        assert!(!self.disposed.get() && !self.gpu.device().is_lost(), "AHB context lost or disposed");
        let wait = wait_for_semaphore
            .as_any()
            .downcast_ref::<ProGpuAhbSyncFdSemaphore>()
            .expect("Expected ProGpuAhbSyncFdSemaphore wait handle");
        let signal = signal_semaphore
            .as_any()
            .downcast_ref::<ProGpuAhbSyncFdSemaphore>()
            .expect("Expected ProGpuAhbSyncFdSemaphore signal handle");
        wait.record_wait().expect("AHB wait sync_fd invalid");
        let source = self
            .texture
            .as_ref()
            .expect("AHB imported image has no backing GPU texture");
        let converted = match (&self.chroma, self.plane_format) {
            (Some(chroma), AhbPlaneFormat::P010) => self
                .gpu
                .convert_p010_texture(source, chroma, true, true, !self.top_left_origin)
                .expect("AHB P010 GPU conversion failed"),
            (Some(chroma), _) => self
                .gpu
                .convert_nv12_texture(source, chroma, true, !self.top_left_origin)
                .expect("AHB planar GPU conversion failed"),
            (None, _) => self
                .gpu
                .convert_frame_texture(source, false, !self.top_left_origin, false)
                .expect("AHB RGB GPU conversion failed"),
        };
        signal.record_signal().expect("AHB signal sync_fd invalid");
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
        panic!("Timeline semaphores are not supported on AndroidSyncFd; use snapshot_with_semaphores.");
    }

    fn snapshot_with_automatic_sync(&self) -> Arc<SharedBitmapImpl> {
        assert!(!self.disposed.get() && !self.gpu.device().is_lost(), "AHB context lost or disposed");
        let source = self
            .texture
            .as_ref()
            .expect("AHB imported image has no backing GPU texture");
        let converted = match (&self.chroma, self.plane_format) {
            (Some(chroma), AhbPlaneFormat::P010) => self
                .gpu
                .convert_p010_texture(source, chroma, true, true, !self.top_left_origin)
                .expect("AHB P010 GPU conversion failed"),
            (Some(chroma), _) => self
                .gpu
                .convert_nv12_texture(source, chroma, true, !self.top_left_origin)
                .expect("AHB planar GPU conversion failed"),
            (None, _) => self
                .gpu
                .convert_frame_texture(source, false, !self.top_left_origin, false)
                .expect("AHB RGB GPU conversion failed"),
        };
        let size = PixelSize::new(converted.width() as i32, converted.height() as i32);
        Arc::new(ProGpuSharedFrameBitmap::new_converted(
            converted,
            size,
            self.chroma.is_some(),
        ))
    }
}

impl IExternalObjectsRenderInterfaceContextFeature for ProGpuAhbExternalObjectsFeature {
    fn shared_context_generation(&self) -> u64 {
        self.generation
    }

    fn supported_image_handle_types(&self) -> Vec<String> {
        self.contract.supported_image_handle_types()
    }

    fn supported_semaphore_types(&self) -> Vec<String> {
        self.contract.supported_semaphore_types()
    }

    fn import_image(
        &self,
        handle: Rc<dyn IPlatformHandle>,
        properties: PlatformGraphicsExternalImageProperties,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
        let raw_ptr = handle.handle();
        if let Err(reason) =
            self.contract
                .validate_import(handle.handle_descriptor(), raw_ptr, &properties)
        {
            panic!("Invalid AndroidHardwareBuffer import: {reason}");
        }
        let plane_format = AhbPlaneFormat::from_properties(&properties);
        let width = properties.width as u32;
        let height = properties.height as u32;
        let abi_valid = Self::validate_with_progpu_abi(
            raw_ptr,
            plane_format,
            width,
            height,
            properties.top_left_origin,
            self.generation,
        );
        let imported = if abi_valid {
            if let Some(importer) = &self.importer {
                importer(self.gpu.device(), raw_ptr, plane_format, &properties)
            } else {
                #[cfg(any(target_os = "linux", target_os = "android"))]
                {
                    self.try_import_via_dmabuf_planes(plane_format, &properties)
                }
                #[cfg(not(any(target_os = "linux", target_os = "android")))]
                {
                    None
                }
            }
        } else {
            None
        };
        let (texture, chroma, owner) = match imported {
            Some((primary, secondary, owner)) => (Some(primary), secondary, owner),
            None => {
                notes::note_once(
                    "progpu-ahb-media-import-failed",
                    "ProGPU could not import an AndroidHardwareBuffer frame onto its Vulkan/WebGPU device",
                );
                (None, None, None)
            }
        };
        Rc::new(ProGpuAhbImportedImage {
            gpu: self.gpu.clone(),
            generation: self.generation,
            uuid: self.uuid.clone(),
            plane_format,
            top_left_origin: properties.top_left_origin,
            texture,
            chroma,
            owner,
            disposed: Cell::new(false),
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
            panic!("Importing this semaphore handle is not supported by ProGpuAhbExternalObjectsFeature");
        }
        let fd = i32::try_from(handle.handle()).expect("AndroidSyncFd handle out of i32 range");
        let sem = ProGpuAhbSyncFdSemaphore::new(fd).expect("Invalid AndroidSyncFd semaphore fd");
        Rc::new(sem)
    }

    fn get_synchronization_capabilities(
        &self,
        image_handle_type: &str,
    ) -> CompositionGpuImportedImageSynchronizationCapabilities {
        self.contract
            .synchronization_capabilities(image_handle_type)
            .unwrap_or_default()
    }

    fn device_uuid(&self) -> Option<Vec<u8>> {
        self.uuid.clone()
    }

    fn device_luid(&self) -> Option<Vec<u8>> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_rendering_contracts::platform::{
        PlatformGraphicsExternalImageDmaBufProperties, PlatformHandle,
    };
    use ferroui_rendering_contracts::rendering::composition::frames::{
        FrameBudget, FrameBudgetLimits, FrameIdentity, FrameMetadata, FramePlane, FrameRegion,
        FrameRotation,
    };
    use progpu_native_sys::webgpu::{
        WGPUTextureFormat_BGRA8Unorm, WGPUTextureFormat_R16Unorm, WGPUTextureFormat_R8Unorm,
        WGPUTextureFormat_RG16Unorm, WGPUTextureFormat_RG8Unorm, WGPUTextureFormat_RGBA8Unorm,
    };
    use std::time::Duration;

    fn ahb_contract() -> ProGpuAndroidHardwareBufferContract {
        let exts: Vec<String> = PROGPU_AHB_REQUIRED_EXTENSIONS
            .iter()
            .copied()
            .chain(["VK_ANDROID_external_format_resolve"])
            .map(str::to_string)
            .collect();
        ProGpuAndroidHardwareBufferContract::from_enabled_extensions(&exts)
    }

    #[test]
    fn progpu_ahb_contract_validates_zero_copy_android_imports() {
        let contract = ahb_contract();
        assert!(contract.supports_ahb_import);
        assert!(contract.supports_external_format_resolve);
        assert_eq!(
            contract.supported_image_handle_types(),
            vec![HandleTypes::ANDROID_HARDWARE_BUFFER]
        );
        assert_eq!(
            contract.supported_semaphore_types(),
            vec![SemaphoreTypes::ANDROID_SYNC_FD]
        );
        assert_eq!(
            contract.synchronization_capabilities(HandleTypes::ANDROID_HARDWARE_BUFFER),
            Some(
                CompositionGpuImportedImageSynchronizationCapabilities::SEMAPHORES
                    | CompositionGpuImportedImageSynchronizationCapabilities::AUTOMATIC
            )
        );

        let props = PlatformGraphicsExternalImageProperties {
            width: 1920,
            height: 1080,
            ..Default::default()
        };
        assert!(contract
            .validate_import(Some(HandleTypes::ANDROID_HARDWARE_BUFFER), 0x2000, &props)
            .is_ok());
        assert!(contract
            .validate_import(Some(HandleTypes::ANDROID_HARDWARE_BUFFER), 0, &props)
            .is_err());

        // Odd NV12 dimensions must be rejected
        let odd_nv12 = PlatformGraphicsExternalImageProperties {
            width: 1921,
            height: 1080,
            dma_buf_properties: Some(PlatformGraphicsExternalImageDmaBufProperties {
                drm_format: PROGPU_NATIVE_DRM_FORMAT_NV12,
                plane_count: 2,
                ..Default::default()
            }),
            ..Default::default()
        };
        assert!(contract
            .validate_import(Some(HandleTypes::ANDROID_HARDWARE_BUFFER), 0x2000, &odd_nv12)
            .is_err());
    }

    #[test]
    fn progpu_ahb_feature_imports_rgba8_bgra8_nv12_p010_and_sync_fd_zero_copy() {
        let Ok(device) = ProGpuDevice::new() else {
            return;
        };
        let gpu = Gpu::new(device);
        let uuid = vec![0x42u8; 16];
        let generation = 11u64;
        let importer: ProGpuAhbImporterFn = Rc::new(|dev, _ptr, fmt, props| {
            let w = props.width as u32;
            let h = props.height as u32;
            match fmt {
                AhbPlaneFormat::Rgba8 => {
                    Some((GpuTexture::new_with_format(dev, w, h, WGPUTextureFormat_RGBA8Unorm), None, None))
                }
                AhbPlaneFormat::Bgra8 => {
                    Some((GpuTexture::new_with_format(dev, w, h, WGPUTextureFormat_BGRA8Unorm), None, None))
                }
                AhbPlaneFormat::Nv12 => Some((
                    GpuTexture::new_with_format(dev, w, h, WGPUTextureFormat_R8Unorm),
                    Some(GpuTexture::new_with_format(dev, w / 2, h / 2, WGPUTextureFormat_RG8Unorm)),
                    None,
                )),
                AhbPlaneFormat::P010 => Some((
                    GpuTexture::new_with_format(dev, w, h, WGPUTextureFormat_R16Unorm),
                    Some(GpuTexture::new_with_format(dev, w / 2, h / 2, WGPUTextureFormat_RG16Unorm)),
                    None,
                )),
            }
        });
        let feature = ProGpuAhbExternalObjectsFeature::new_with_importer(
            gpu,
            generation,
            Some(uuid.clone()),
            ahb_contract(),
            importer,
        )
        .expect("AHB feature created");

        assert_eq!(feature.shared_context_generation(), generation);
        assert_eq!(feature.device_uuid(), Some(uuid.clone()));
        assert_eq!(feature.device_luid(), None);

        // Sync-fd semaphore import & native fence conversion
        let wait_sem = feature.import_semaphore(Rc::new(PlatformHandle::new(
            7,
            Some(SemaphoreTypes::ANDROID_SYNC_FD),
        )));
        let signal_sem = feature.import_semaphore(Rc::new(PlatformHandle::new(
            8,
            Some(SemaphoreTypes::ANDROID_SYNC_FD),
        )));
        let wait_concrete = wait_sem.as_any().downcast_ref::<ProGpuAhbSyncFdSemaphore>().unwrap();
        let fence = wait_concrete.to_native_fence().expect("valid sync_fd fence");
        assert_eq!(fence.kind, PROGPU_NATIVE_EXTERNAL_FENCE_SYNC_FD);
        assert_eq!(fence.handle_or_fd, 7);

        let budget = FrameBudget::new(FrameBudgetLimits::default());

        // Test RGBA8, NV12, and P010 zero-copy acquisitions
        for (format, color, ext_fmt, drm_fourcc) in [
            (
                FrameFormat::Rgba8,
                FrameColor::Srgb,
                PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm,
                0u32,
            ),
            (
                FrameFormat::Bgra8,
                FrameColor::Srgb,
                PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm,
                0u32,
            ),
            (
                FrameFormat::Nv12,
                FrameColor::Rec709Limited,
                PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm,
                PROGPU_NATIVE_DRM_FORMAT_NV12,
            ),
            (
                FrameFormat::P010,
                FrameColor::Bt2020PqLimited,
                PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm,
                PROGPU_NATIVE_DRM_FORMAT_P010,
            ),
        ] {
            let (w, h) = (16u32, 16u32);
            let props = PlatformGraphicsExternalImageProperties {
                width: w as i32,
                height: h as i32,
                format: ext_fmt,
                top_left_origin: true,
                dma_buf_properties: (drm_fourcc != 0).then_some(
                    PlatformGraphicsExternalImageDmaBufProperties {
                        drm_format: drm_fourcc,
                        plane_count: 2,
                        ..Default::default()
                    },
                ),
                ..Default::default()
            };
            let handle: Rc<dyn IPlatformHandle> = Rc::new(PlatformHandle::new(
                0xA100,
                Some(HandleTypes::ANDROID_HARDWARE_BUFFER),
            ));
            let imported = feature.import_image(handle, props);
            let (planes, bytes) = match format {
                FrameFormat::Rgba8 | FrameFormat::Bgra8 => (
                    vec![FramePlane { offset: 0, stride: (w * 4) as u64, length: (w * h * 4) as u64 }],
                    (w * h * 4) as u64,
                ),
                FrameFormat::Nv12 => (
                    vec![
                        FramePlane { offset: 0, stride: w as u64, length: (w * h) as u64 },
                        FramePlane { offset: (w * h) as u64, stride: w as u64, length: ((w * h) / 2) as u64 },
                    ],
                    ((w * h * 3) / 2) as u64,
                ),
                FrameFormat::P010 => (
                    vec![
                        FramePlane { offset: 0, stride: (w * 2) as u64, length: (w * h * 2) as u64 },
                        FramePlane { offset: (w * h * 2) as u64, stride: (w * 2) as u64, length: (w * h) as u64 },
                    ],
                    (w * h * 3) as u64,
                ),
            };
            let meta = FrameMetadata {
                identity: FrameIdentity { source: 1, generation: 1, sequence: 1 },
                width: w,
                height: h,
                visible: FrameRegion { x: 0, y: 0, width: w, height: h },
                format,
                color,
                alpha: FrameAlpha::Opaque,
                rotation: FrameRotation::None,
                mirrored: false,
                top_left_origin: true,
                timestamp: Duration::ZERO,
                device: Some(DeviceIdentity::Uuid(uuid.clone())),
                device_generation: generation,
                planes,
                retained_bytes: bytes,
            };
            let lease = budget.lease(meta, ()).unwrap();
            let bitmap = imported
                .acquire_shared_bitmap(lease)
                .expect("AHB zero-copy acquire_shared_bitmap");
            let shared = bitmap
                .as_any()
                .downcast_ref::<ProGpuSharedFrameBitmap>()
                .expect("ProGpuSharedFrameBitmap");
            let binding = shared
                .direct_external_binding()
                .expect("AHB direct single-pass binding");
            assert_eq!(binding.pixel_format, format);
            assert!(!shared.has_converted_texture());

            if format == FrameFormat::Rgba8 {
                let snap = imported.snapshot_with_semaphores(&wait_sem, &signal_sem);
                assert_eq!(snap.pixel_size(), PixelSize::new(w as i32, h as i32));
            }
        }
        assert_eq!(wait_concrete.wait_count(), 1);
        let sig_concrete = signal_sem
            .as_any()
            .downcast_ref::<ProGpuAhbSyncFdSemaphore>()
            .unwrap();
        assert_eq!(sig_concrete.signal_count(), 1);
        wait_sem.dispose();
        signal_sem.dispose();
        assert!(wait_concrete.is_disposed());
    }
}
