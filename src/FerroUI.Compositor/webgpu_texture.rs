//! Zero-copy WebGPU / ProGPU external texture presentation directly onto
//! [`CompositionDrawingSurface`].
//!
//! Mirrors [`CompositionGlTexture`] semantics while supporting the full cross-platform WebGPU
//! external-texture matrix with zero CPU readback (`FrameError::CpuTransferForbidden`):
//! - Packed RGB formats: `RGBA8`, `BGRA8`, `RGBA16Float`
//! - Dual-plane 4:2:0 YUV formats: `NV12` (`R8Unorm` + `RG8Unorm`), `P010` (`R16Unorm` + `RG16Unorm`)
//! - Native OS handles: Apple `IOSurfaceRef`, Linux `DMA-BUF`, Android `AHardwareBuffer`,
//!   Windows `DXGI` shared handles, Dawn `SharedTextureMemory`, same-device `WGPUTextureView`,
//!   and Browser WebGPU `VideoFrame` / `GPUExternalTexture` leases.

use super::server::ServerObjectId;
use super::{
    CompositionDrawingSurface, CompositionGpuImportedImageSynchronizationCapabilities,
    ICompositionGpuInterop, ICompositionImportedGpuImage, ICompositionImportedGpuSemaphore,
    ICompositionObject, ICompositionSurface, ServerJobTask,
};
use crate::frames::{
    DeviceIdentity, FrameAlpha, FrameColor, FrameError, FrameFormat, FrameIdentity, FrameLease,
    FrameMetadata, FramePlane, FrameRegion, FrameRotation, GpuCompletion, HdrMasteringMetadata,
};
use crate::platform::{
    IPlatformHandle, KnownPlatformGraphicsExternalImageHandleTypes as HandleTypes,
    LeasedPlatformHandle, PlatformGraphicsExternalImageDmaBufProperties,
    PlatformGraphicsExternalImageFormat, PlatformGraphicsExternalImageProperties, PlatformHandle,
    SharedBitmapImpl,
};
use crate::reactive::IDisposable;
use crate::utilities::RefCounted;
use crate::PixelSize;
use ferroui_rendering_contracts::rendering::composition::effects::wgsl_effect_graph::{
    PlanarYuvVideoFilterPreset, WgslPixelFormat, WgslTransferFunction, WgslYuvColorSpace,
};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

/// Maximum external texture dimension accepted by [`WebGpuExternalTextureDescriptor`].
pub const MAX_WEBGPU_EXTERNAL_TEXTURE_SIDE: u32 = 16384;

const DRM_FORMAT_XRGB8888: u32 = 0x3432_5258;
const DRM_FORMAT_ARGB8888: u32 = 0x3432_5241;
const DRM_FORMAT_XBGR8888: u32 = 0x3432_4258;
const DRM_FORMAT_ABGR8888: u32 = 0x3432_4241;
const DRM_FORMAT_NV12: u32 = 0x3231_564e;
const DRM_FORMAT_P010: u32 = 0x3031_3050;
const DRM_FORMAT_ABGR16161616F: u32 = 0x4834_4241;

/// Native external memory or same-device handle kind accepted by [`CompositionWebGpuTexture`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WebGpuExternalHandleKind {
    /// Apple `IOSurfaceRef` (macOS / iOS Metal).
    IOSurface,
    /// Linux / Vulkan explicit-modifier `DMA-BUF` file descriptor.
    DmaBuf,
    /// Android `AHardwareBuffer*` (API 29+ Vulkan / Dawn / EGL).
    AHardwareBuffer,
    /// Windows DXGI NT shared handle (`D3D11_RESOURCE_MISC_SHARED_NTHANDLE`).
    DxgiSharedHandle,
    /// Windows DXGI legacy global shared handle (`D3D11_RESOURCE_MISC_SHARED[_KEYEDMUTEX]`).
    DxgiGlobalSharedHandle,
    /// Google Dawn `WGPUSharedTextureMemory`.
    DawnSharedTextureMemory,
    /// Same-device WebGPU `WGPUTextureView` belonging to ProGPU's active device.
    SameDeviceTextureView,
    /// Browser WebCodecs `VideoFrame` / WebGPU `GPUExternalTexture` transfer ID.
    BrowserExternalVideoFrame,
}

impl WebGpuExternalHandleKind {
    /// Returns the canonical FerroUI external-image handle descriptor string.
    pub const fn handle_type(self) -> &'static str {
        match self {
            Self::IOSurface => HandleTypes::IO_SURFACE_REF,
            Self::DmaBuf => HandleTypes::DMA_BUF_FILE_DESCRIPTOR,
            Self::AHardwareBuffer => HandleTypes::ANDROID_HARDWARE_BUFFER,
            Self::DxgiSharedHandle => HandleTypes::D3D11_TEXTURE_NT_HANDLE,
            Self::DxgiGlobalSharedHandle => HandleTypes::D3D11_TEXTURE_GLOBAL_SHARED_HANDLE,
            Self::DawnSharedTextureMemory => HandleTypes::DAWN_SHARED_TEXTURE_MEMORY,
            Self::SameDeviceTextureView => HandleTypes::SAME_DEVICE_WEBGPU_TEXTURE,
            Self::BrowserExternalVideoFrame => HandleTypes::BROWSER_TRANSFERRED_FRAME,
        }
    }

    /// Maps a canonical FerroUI handle descriptor string back to a [`WebGpuExternalHandleKind`].
    pub fn from_handle_type(handle_type: &str) -> Option<Self> {
        match handle_type {
            HandleTypes::IO_SURFACE_REF => Some(Self::IOSurface),
            HandleTypes::DMA_BUF_FILE_DESCRIPTOR => Some(Self::DmaBuf),
            HandleTypes::ANDROID_HARDWARE_BUFFER => Some(Self::AHardwareBuffer),
            HandleTypes::D3D11_TEXTURE_NT_HANDLE => Some(Self::DxgiSharedHandle),
            HandleTypes::D3D11_TEXTURE_GLOBAL_SHARED_HANDLE => Some(Self::DxgiGlobalSharedHandle),
            HandleTypes::DAWN_SHARED_TEXTURE_MEMORY => Some(Self::DawnSharedTextureMemory),
            HandleTypes::SAME_DEVICE_WEBGPU_TEXTURE => Some(Self::SameDeviceTextureView),
            HandleTypes::BROWSER_TRANSFERRED_FRAME => Some(Self::BrowserExternalVideoFrame),
            _ => None,
        }
    }
}

/// Pixel format of a zero-copy WebGPU external texture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum WebGpuExternalPixelFormat {
    #[default]
    Rgba8,
    Bgra8,
    Rgba16Float,
    Nv12,
    P010,
}

impl WebGpuExternalPixelFormat {
    /// Whether this format is semi-planar 4:2:0 (`PRIMARY` luma + `CHROMA` UV).
    pub const fn is_planar(self) -> bool {
        matches!(self, Self::Nv12 | Self::P010)
    }

    /// Number of memory planes expected by the GPU importer.
    pub const fn plane_count(self) -> u32 {
        if self.is_planar() {
            2
        } else {
            1
        }
    }

    /// Maps to [`FrameFormat`] when directly representable in portable frame metadata.
    pub const fn to_frame_format(self) -> Option<FrameFormat> {
        match self {
            Self::Rgba8 => Some(FrameFormat::Rgba8),
            Self::Bgra8 => Some(FrameFormat::Bgra8),
            Self::Nv12 => Some(FrameFormat::Nv12),
            Self::P010 => Some(FrameFormat::P010),
            Self::Rgba16Float => None,
        }
    }

    /// Canonical [`PlatformGraphicsExternalImageFormat`] carried in external image properties.
    pub const fn to_external_image_format(self) -> PlatformGraphicsExternalImageFormat {
        match self {
            Self::Bgra8 => PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm,
            Self::Rgba8 | Self::Rgba16Float | Self::Nv12 | Self::P010 => {
                PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm
            }
        }
    }

    /// Canonical DRM fourcc code for explicit multi-plane and HDR metadata transport.
    pub const fn default_drm_fourcc(self, opaque: bool) -> u32 {
        match self {
            Self::Rgba8 => {
                if opaque {
                    DRM_FORMAT_XBGR8888
                } else {
                    DRM_FORMAT_ABGR8888
                }
            }
            Self::Bgra8 => {
                if opaque {
                    DRM_FORMAT_XRGB8888
                } else {
                    DRM_FORMAT_ARGB8888
                }
            }
            Self::Rgba16Float => DRM_FORMAT_ABGR16161616F,
            Self::Nv12 => DRM_FORMAT_NV12,
            Self::P010 => DRM_FORMAT_P010,
        }
    }

    /// Minimum tight byte size for a frame of `width × height` pixels.
    pub const fn minimum_byte_size(self, width: u32, height: u32) -> u64 {
        let w = width as u64;
        let h = height as u64;
        match self {
            Self::Rgba8 | Self::Bgra8 => w.saturating_mul(h).saturating_mul(4),
            Self::Rgba16Float => w.saturating_mul(h).saturating_mul(8),
            Self::Nv12 => w.saturating_mul(h).saturating_mul(3) / 2,
            Self::P010 => w.saturating_mul(h).saturating_mul(3),
        }
    }
}

/// Color space & transfer function of a zero-copy WebGPU external texture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum WebGpuExternalColorSpace {
    #[default]
    Srgb,
    Bt601Limited,
    Bt601Full,
    Bt709Limited,
    Bt709Full,
    Bt2020PqLimited,
    Bt2020PqFull,
}

impl WebGpuExternalColorSpace {
    /// True when the surface carries SMPTE ST.2084 PQ HDR10 luminance.
    pub const fn is_hdr_pq(self) -> bool {
        matches!(self, Self::Bt2020PqLimited | Self::Bt2020PqFull)
    }

    /// True when the surface uses ITU-R BT.601 colorimetry.
    pub const fn is_bt601(self) -> bool {
        matches!(self, Self::Bt601Limited | Self::Bt601Full)
    }

    /// True when the color space uses full-range `[0, 255]` / `[0, 1]` quantization.
    pub const fn is_full_range(self) -> bool {
        matches!(self, Self::Srgb | Self::Bt601Full | Self::Bt709Full | Self::Bt2020PqFull)
    }

    /// Maps into lossless WGSL YUV colorimetry (preserving BT.601 distinct from BT.709).
    pub const fn to_wgsl_yuv_color_space(self) -> WgslYuvColorSpace {
        match self {
            Self::Bt601Limited | Self::Bt601Full => WgslYuvColorSpace::Bt601,
            Self::Srgb | Self::Bt709Limited | Self::Bt709Full => WgslYuvColorSpace::Bt709,
            Self::Bt2020PqLimited | Self::Bt2020PqFull => WgslYuvColorSpace::Bt2020,
        }
    }

    /// Maps into the canonical WGSL electro-optical transfer function.
    pub const fn to_wgsl_transfer_function(self) -> WgslTransferFunction {
        match self {
            Self::Srgb => WgslTransferFunction::Srgb,
            Self::Bt601Limited | Self::Bt601Full | Self::Bt709Limited | Self::Bt709Full => {
                WgslTransferFunction::Bt709
            }
            Self::Bt2020PqLimited | Self::Bt2020PqFull => WgslTransferFunction::Pq,
        }
    }

    /// Maps into portable [`FrameColor`] without silently collapsing BT.601 into Rec.709.
    pub const fn to_frame_color(self) -> FrameColor {
        match self {
            Self::Srgb => FrameColor::Srgb,
            Self::Bt601Limited | Self::Bt601Full => FrameColor::Unsupported,
            Self::Bt709Limited => FrameColor::Rec709Limited,
            Self::Bt709Full => FrameColor::Rec709Full,
            Self::Bt2020PqLimited => FrameColor::Bt2020PqLimited,
            Self::Bt2020PqFull => FrameColor::Bt2020PqFull,
        }
    }
}

/// Synchronization strategy used when presenting a [`WebGpuExternalTextureLease`] onto a
/// [`CompositionDrawingSurface`].
pub enum WebGpuExternalSyncMode {
    /// Backend automatic synchronization (e.g., same-device view, implicit fence, or browser frame).
    Automatic,
    /// Windows DXGI keyed mutex acquire/release keys.
    KeyedMutex { acquire_key: u32, release_key: u32 },
    /// Binary external semaphores (`ANDROID_SYNC_FD` / opaque POSIX FD).
    Semaphores {
        wait: Rc<dyn ICompositionImportedGpuSemaphore>,
        signal: Rc<dyn ICompositionImportedGpuSemaphore>,
    },
    /// Timeline external semaphores (`MTLSharedEvent` / `DIRECT3D12_FENCE_NT_HANDLE` / `DAWN_SHARED_FENCE`).
    TimelineSemaphores {
        wait: Rc<dyn ICompositionImportedGpuSemaphore>,
        wait_value: u64,
        signal: Rc<dyn ICompositionImportedGpuSemaphore>,
        signal_value: u64,
    },
    /// Direct immutable shared frame lease with explicit producer GPU readiness completion.
    SharedFrame {
        frame: FrameLease,
        producer_ready: GpuCompletion,
    },
}

/// Immutable description of an external GPU allocation presented by [`CompositionWebGpuTexture`].
#[derive(Clone, Debug, PartialEq)]
pub struct WebGpuExternalTextureDescriptor {
    pub handle_kind: WebGpuExternalHandleKind,
    pub pixel_format: WebGpuExternalPixelFormat,
    pub color_space: WebGpuExternalColorSpace,
    pub width: u32,
    pub height: u32,
    /// Primary native handle (`IOSurfaceRef`, DMA-BUF fd, `AHardwareBuffer*`, DXGI `HANDLE`,
    /// `WGPUSharedTextureMemory`, same-device `WGPUTextureView`, or Browser `VideoFrame` ID).
    pub primary_handle: isize,
    /// Optional secondary/chroma plane handle or `WGPUTextureView` (required for planar same-device views).
    pub secondary_handle: Option<isize>,
    pub top_left_origin: bool,
    pub premultiplied_alpha: bool,
    pub opaque: bool,
    pub rotation: FrameRotation,
    pub mirrored: bool,
    pub memory_size: u64,
    pub memory_offset: u64,
    pub dma_buf_properties: Option<PlatformGraphicsExternalImageDmaBufProperties>,
    pub hdr_mastering: Option<HdrMasteringMetadata>,
    pub device_generation: u64,
}

impl WebGpuExternalTextureDescriptor {
    /// Creates a baseline top-left premultiplied descriptor for a single-plane or planar handle.
    pub fn new(
        handle_kind: WebGpuExternalHandleKind,
        pixel_format: WebGpuExternalPixelFormat,
        width: u32,
        height: u32,
        primary_handle: isize,
    ) -> Self {
        let color_space = if pixel_format == WebGpuExternalPixelFormat::P010 {
            WebGpuExternalColorSpace::Bt2020PqLimited
        } else if pixel_format.is_planar() {
            WebGpuExternalColorSpace::Bt709Limited
        } else {
            WebGpuExternalColorSpace::Srgb
        };
        Self {
            handle_kind,
            pixel_format,
            color_space,
            width,
            height,
            primary_handle,
            secondary_handle: None,
            top_left_origin: true,
            premultiplied_alpha: true,
            opaque: pixel_format.is_planar(),
            rotation: FrameRotation::None,
            mirrored: false,
            memory_size: pixel_format.minimum_byte_size(width, height),
            memory_offset: 0,
            dma_buf_properties: None,
            hdr_mastering: None,
            device_generation: 1,
        }
    }

    /// Validates dimensions, handle invariants, planar alignment, color space, and HDR metadata.
    pub fn validate(&self) -> Result<(), FrameError> {
        if self.width == 0
            || self.height == 0
            || self.width > MAX_WEBGPU_EXTERNAL_TEXTURE_SIDE
            || self.height > MAX_WEBGPU_EXTERNAL_TEXTURE_SIDE
        {
            return Err(FrameError::InvalidDimensions);
        }
        if self.pixel_format.is_planar() {
            if self.width < 2
                || self.height < 2
                || (self.width & 1) != 0
                || (self.height & 1) != 0
            {
                return Err(FrameError::InvalidDimensions);
            }
            if self.color_space == WebGpuExternalColorSpace::Srgb {
                return Err(FrameError::UnsupportedColor);
            }
        }
        if let Some(mastering) = self.hdr_mastering {
            if !mastering.is_valid() {
                return Err(FrameError::UnsupportedColor);
            }
        }
        match self.handle_kind {
            WebGpuExternalHandleKind::DmaBuf => {
                if self.primary_handle < 0 {
                    return Err(FrameError::MissingImporter);
                }
                let Some(dma) = &self.dma_buf_properties else {
                    return Err(FrameError::InvalidPlanes);
                };
                if dma.drm_format == 0 || dma.plane_count <= 0 {
                    return Err(FrameError::InvalidPlanes);
                }
                if self.pixel_format.is_planar() && dma.plane_count < 2 {
                    return Err(FrameError::InvalidPlanes);
                }
            }
            WebGpuExternalHandleKind::SameDeviceTextureView => {
                if self.primary_handle == 0 {
                    return Err(FrameError::MissingImporter);
                }
                if self.pixel_format.is_planar()
                    && self.secondary_handle.is_none_or(|handle| handle == 0)
                {
                    return Err(FrameError::InvalidPlanes);
                }
            }
            WebGpuExternalHandleKind::IOSurface
            | WebGpuExternalHandleKind::AHardwareBuffer
            | WebGpuExternalHandleKind::DxgiSharedHandle
            | WebGpuExternalHandleKind::DxgiGlobalSharedHandle
            | WebGpuExternalHandleKind::DawnSharedTextureMemory
            | WebGpuExternalHandleKind::BrowserExternalVideoFrame => {
                if self.primary_handle == 0 {
                    return Err(FrameError::MissingImporter);
                }
            }
        }
        Ok(())
    }

    /// Creates a descriptor from lossless 64-bit native handles.
    pub fn with_u64_handles(
        handle_kind: WebGpuExternalHandleKind,
        pixel_format: WebGpuExternalPixelFormat,
        width: u32,
        height: u32,
        primary_handle: u64,
        secondary_handle: Option<u64>,
    ) -> Self {
        let mut desc = Self::new(
            handle_kind,
            pixel_format,
            width,
            height,
            primary_handle as isize,
        );
        desc.secondary_handle = secondary_handle.map(|h| h as isize);
        desc
    }

    /// Returns the full lossless 64-bit bit-pattern of the primary native handle.
    pub const fn primary_handle_u64(&self) -> u64 {
        self.primary_handle as u64
    }

    /// Returns the full lossless 64-bit bit-pattern of the secondary/chroma handle, if present.
    pub const fn secondary_handle_u64(&self) -> Option<u64> {
        match self.secondary_handle {
            Some(handle) => Some(handle as u64),
            None => None,
        }
    }

    /// Canonical [`FrameAlpha`] mode derived from `opaque` and `premultiplied_alpha`.
    pub const fn to_frame_alpha(&self) -> FrameAlpha {
        if self.opaque {
            FrameAlpha::Opaque
        } else if self.premultiplied_alpha {
            FrameAlpha::Premultiplied
        } else {
            FrameAlpha::Straight
        }
    }

    /// Builds complete portable [`FrameMetadata`] forwarding orientation, mirroring, origin,
    /// alpha, planar layout, and colorimetry.
    pub fn to_frame_metadata(
        &self,
        identity: FrameIdentity,
        timestamp: Duration,
        device: Option<DeviceIdentity>,
    ) -> Result<FrameMetadata, FrameError> {
        self.validate()?;
        let format = self
            .pixel_format
            .to_frame_format()
            .ok_or(FrameError::UnsupportedFormat)?;
        let w = u64::from(self.width);
        let h = u64::from(self.height);
        let planes = match self.pixel_format {
            WebGpuExternalPixelFormat::Rgba8 | WebGpuExternalPixelFormat::Bgra8 => {
                let stride = w.saturating_mul(4);
                let length = stride.saturating_mul(h);
                vec![FramePlane { offset: self.memory_offset, stride, length }]
            }
            WebGpuExternalPixelFormat::Nv12 => {
                let y_len = w.saturating_mul(h);
                let uv_len = y_len / 2;
                vec![
                    FramePlane { offset: 0, stride: w, length: y_len },
                    FramePlane { offset: y_len, stride: w, length: uv_len },
                ]
            }
            WebGpuExternalPixelFormat::P010 => {
                let stride = w.saturating_mul(2);
                let y_len = stride.saturating_mul(h);
                let uv_len = y_len / 2;
                vec![
                    FramePlane { offset: 0, stride, length: y_len },
                    FramePlane { offset: y_len, stride, length: uv_len },
                ]
            }
            WebGpuExternalPixelFormat::Rgba16Float => return Err(FrameError::UnsupportedFormat),
        };
        let retained_bytes = self
            .memory_size
            .max(self.pixel_format.minimum_byte_size(self.width, self.height));
        Ok(FrameMetadata {
            identity,
            width: self.width,
            height: self.height,
            visible: FrameRegion { x: 0, y: 0, width: self.width, height: self.height },
            format,
            color: self.color_space.to_frame_color(),
            alpha: self.to_frame_alpha(),
            rotation: self.rotation,
            mirrored: self.mirrored,
            top_left_origin: self.top_left_origin,
            timestamp,
            device,
            device_generation: self.device_generation,
            planes,
            retained_bytes,
        })
    }

    /// Builds a lossless [`PlanarYuvVideoFilterPreset`] for planar NV12/P010 descriptors,
    /// preserving BT.601 vs BT.709 vs BT.2020 colorimetry, full/limited range, and HDR mastering
    /// luminance metadata.
    pub fn to_planar_yuv_wgsl_preset(
        &self,
        output_format: WgslPixelFormat,
    ) -> Option<PlanarYuvVideoFilterPreset> {
        if !self.pixel_format.is_planar() {
            return None;
        }
        let is_p010 = self.pixel_format == WebGpuExternalPixelFormat::P010;
        let is_hdr = self.color_space.is_hdr_pq();
        let hdr_max_nits = self
            .hdr_mastering
            .map(|m| m.max_cll_nits.max(200.0))
            .unwrap_or(1000.0);
        Some(PlanarYuvVideoFilterPreset {
            is_p010,
            color_space: self.color_space.to_wgsl_yuv_color_space(),
            transfer_function: self.color_space.to_wgsl_transfer_function(),
            full_range: self.color_space.is_full_range(),
            apply_pq_tonemap: is_hdr,
            output_scrgb: output_format == WgslPixelFormat::Rgba16Float,
            hdr_max_nits,
            output_format,
            ..PlanarYuvVideoFilterPreset::default()
        })
    }

    /// Converts this descriptor into [`PlatformGraphicsExternalImageProperties`] for
    /// [`ICompositionGpuInterop::import_image`].
    pub fn to_image_properties(&self) -> Result<PlatformGraphicsExternalImageProperties, FrameError> {
        self.validate()?;
        let memory_size = if self.memory_size > 0 {
            self.memory_size
        } else {
            self.pixel_format.minimum_byte_size(self.width, self.height)
        };
        let dma_buf_properties = if let Some(explicit) = &self.dma_buf_properties {
            Some(explicit.clone())
        } else if self.pixel_format.is_planar()
            || self.pixel_format == WebGpuExternalPixelFormat::Rgba16Float
        {
            let plane_count = self.pixel_format.plane_count() as i32;
            // Only populate POSIX `i32` plane_fds for genuine DMA-BUF handles; never truncate
            // 64-bit native handles (`IOSurfaceRef`, `AHardwareBuffer*`, `HANDLE`,
            // `WGPUTextureView`, `WGPUSharedTextureMemory`) into `i32`.
            let plane_fds = if self.handle_kind == WebGpuExternalHandleKind::DmaBuf {
                self.secondary_handle.map(|chroma| {
                    vec![
                        i32::try_from(self.primary_handle).unwrap_or(-1),
                        i32::try_from(chroma).unwrap_or(-1),
                    ]
                })
            } else {
                None
            };
            let (plane_strides, plane_offsets) = match self.pixel_format {
                WebGpuExternalPixelFormat::Nv12 => (
                    Some(vec![self.width, self.width]),
                    Some(vec![0, self.width.saturating_mul(self.height)]),
                ),
                WebGpuExternalPixelFormat::P010 => (
                    Some(vec![self.width.saturating_mul(2), self.width.saturating_mul(2)]),
                    Some(vec![0, self.width.saturating_mul(self.height).saturating_mul(2)]),
                ),
                WebGpuExternalPixelFormat::Rgba16Float => {
                    (Some(vec![self.width.saturating_mul(8)]), Some(vec![0]))
                }
                _ => (None, None),
            };
            Some(PlatformGraphicsExternalImageDmaBufProperties {
                drm_format: self.pixel_format.default_drm_fourcc(self.opaque),
                drm_modifier: 0,
                plane_count,
                plane_fds,
                plane_strides,
                plane_offsets,
            })
        } else {
            None
        };
        Ok(PlatformGraphicsExternalImageProperties {
            width: self.width as i32,
            height: self.height as i32,
            format: self.pixel_format.to_external_image_format(),
            memory_size,
            memory_offset: self.memory_offset,
            top_left_origin: self.top_left_origin,
            vulkan_properties: None,
            dma_buf_properties,
        })
    }

    /// Wraps the primary handle into an [`IPlatformHandle`], pinning `frame` inside a
    /// [`LeasedPlatformHandle`] when supplied so backing GPU memory outlives the import.
    pub fn build_platform_handle(
        &self,
        frame: Option<FrameLease>,
    ) -> Result<Rc<dyn IPlatformHandle>, FrameError> {
        self.validate()?;
        let descriptor = Some(self.handle_kind.handle_type());
        match frame {
            Some(lease) => Ok(Rc::new(LeasedPlatformHandle::new(
                self.primary_handle,
                descriptor,
                lease,
            ))),
            None => Ok(Rc::new(PlatformHandle::new(self.primary_handle, descriptor))),
        }
    }

    /// Dimensions as [`PixelSize`].
    pub const fn pixel_size(&self) -> PixelSize {
        PixelSize::new(self.width as i32, self.height as i32)
    }
}

/// Zero-copy WebGPU / ProGPU external texture bound directly to a [`CompositionDrawingSurface`].
///
/// Manages lazy import through [`ICompositionGpuInterop`], enforces single active draw/present
/// lease exclusivity, forwards zero-copy synchronization (automatic, keyed mutex, binary/timeline
/// semaphores, or direct [`FrameLease`] publication), and strictly forbids CPU readback.
pub struct CompositionWebGpuTexture {
    this: Weak<CompositionWebGpuTexture>,
    interop: Rc<dyn ICompositionGpuInterop>,
    surface: CompositionDrawingSurface,
    descriptor: RefCell<WebGpuExternalTextureDescriptor>,
    imported: RefCell<Option<Rc<dyn ICompositionImportedGpuImage>>>,
    active_lease: RefCell<Option<Rc<WebGpuExternalTextureLease>>>,
    last_present: RefCell<Option<ServerJobTask<()>>>,
    generation: Cell<u64>,
    disposed: Cell<bool>,
}

impl CompositionWebGpuTexture {
    /// Creates a zero-copy external texture binding for `surface` over `interop`.
    ///
    /// Fails immediately without allocating GPU resources when `descriptor` is invalid, `interop`
    /// is lost, or the active backend does not advertise `descriptor.handle_kind`.
    pub fn new(
        interop: Rc<dyn ICompositionGpuInterop>,
        surface: CompositionDrawingSurface,
        descriptor: WebGpuExternalTextureDescriptor,
    ) -> Result<Rc<Self>, FrameError> {
        descriptor.validate()?;
        if interop.is_lost() {
            return Err(FrameError::StaleGeneration);
        }
        let wanted = descriptor.handle_kind.handle_type();
        if !interop
            .supported_image_handle_types()
            .iter()
            .any(|supported| supported == wanted)
        {
            return Err(FrameError::MissingImporter);
        }
        let generation = interop.shared_context_generation().max(1);
        Ok(Rc::new_cyclic(|this| Self {
            this: this.clone(),
            interop,
            surface,
            descriptor: RefCell::new(descriptor),
            imported: RefCell::new(None),
            active_lease: RefCell::new(None),
            last_present: RefCell::new(None),
            generation: Cell::new(generation),
            disposed: Cell::new(false),
        }))
    }

    /// Presents an already-imported shared GPU bitmap directly onto `surface` with zero CPU copy.
    pub fn present_shared_bitmap(
        surface: &CompositionDrawingSurface,
        bitmap: &RefCounted<SharedBitmapImpl>,
    ) -> ServerJobTask<()> {
        surface.update_with_shared_bitmap(bitmap)
    }

    /// The underlying [`CompositionDrawingSurface`] presented by this external texture.
    pub fn surface(&self) -> &CompositionDrawingSurface {
        &self.surface
    }

    /// Current pixel dimensions of the external texture.
    pub fn size(&self) -> PixelSize {
        self.descriptor.borrow().pixel_size()
    }

    /// Snapshot of the current [`WebGpuExternalTextureDescriptor`].
    pub fn descriptor(&self) -> WebGpuExternalTextureDescriptor {
        self.descriptor.borrow().clone()
    }

    /// Full lossless 64-bit primary native handle.
    pub fn primary_handle_u64(&self) -> u64 {
        self.descriptor.borrow().primary_handle_u64()
    }

    /// Full lossless 64-bit secondary/chroma native handle, if present.
    pub fn secondary_handle_u64(&self) -> Option<u64> {
        self.descriptor.borrow().secondary_handle_u64()
    }

    /// Orientation metadata `(rotation, mirrored, top_left_origin)` of the current frame.
    pub fn orientation(&self) -> (FrameRotation, bool, bool) {
        let d = self.descriptor.borrow();
        (d.rotation, d.mirrored, d.top_left_origin)
    }

    /// Optional HDR10 mastering luminance metadata of the current frame.
    pub fn hdr_mastering(&self) -> Option<HdrMasteringMetadata> {
        self.descriptor.borrow().hdr_mastering
    }

    /// Alpha representation derived from the current descriptor.
    pub fn alpha_mode(&self) -> FrameAlpha {
        self.descriptor.borrow().to_frame_alpha()
    }

    /// Color space & transfer function of the current descriptor.
    pub fn color_space(&self) -> WebGpuExternalColorSpace {
        self.descriptor.borrow().color_space
    }

    /// Planar YUV WGSL preset forwarding BT.601/BT.709/BT.2020 colorimetry, range, and HDR nits.
    pub fn to_planar_yuv_wgsl_preset(
        &self,
        output_format: WgslPixelFormat,
    ) -> Option<PlanarYuvVideoFilterPreset> {
        self.descriptor.borrow().to_planar_yuv_wgsl_preset(output_format)
    }

    /// Current descriptor / interop generation.
    pub fn generation(&self) -> u64 {
        self.generation.get()
    }

    /// Synchronization capabilities advertised by the active backend for this texture's handle kind.
    pub fn synchronization_capabilities(&self) -> CompositionGpuImportedImageSynchronizationCapabilities {
        let handle_type = self.descriptor.borrow().handle_kind.handle_type();
        self.interop.get_synchronization_capabilities(handle_type)
    }

    /// Whether this texture is alive, not currently leased, and its previous present succeeded.
    pub fn is_ready_for_draw(&self) -> bool {
        !self.disposed.get()
            && !self.interop.is_lost()
            && self.active_lease.borrow().is_none()
            && self
                .last_present
                .borrow()
                .as_ref()
                .is_none_or(|task| task.is_completed_successfully())
    }

    /// Replaces the backing external handle descriptor (e.g. on swapchain/video frame rotation),
    /// retiring any cached imported image and advancing [`generation`](Self::generation).
    pub fn update_descriptor(
        &self,
        descriptor: WebGpuExternalTextureDescriptor,
    ) -> Result<Option<ServerJobTask<()>>, FrameError> {
        if self.disposed.get() || self.interop.is_lost() {
            return Err(FrameError::StaleGeneration);
        }
        if self.active_lease.borrow().is_some() {
            return Err(FrameError::ProducerNotReady);
        }
        descriptor.validate()?;
        let wanted = descriptor.handle_kind.handle_type();
        if !self
            .interop
            .supported_image_handle_types()
            .iter()
            .any(|supported| supported == wanted)
        {
            return Err(FrameError::MissingImporter);
        }
        *self.descriptor.borrow_mut() = descriptor;
        self.generation.set(self.generation.get().saturating_add(1));
        let previous = self.imported.borrow_mut().take();
        Ok(previous.map(|img| img.dispose_async()))
    }

    /// Begins an exclusive zero-copy draw/present lease for the current frame.
    pub fn try_begin_lease(self: &Rc<Self>) -> Result<Rc<WebGpuExternalTextureLease>, FrameError> {
        if self.disposed.get() || self.interop.is_lost() {
            return Err(FrameError::StaleGeneration);
        }
        if self.active_lease.borrow().is_some() {
            return Err(FrameError::ProducerNotReady);
        }
        if let Some(last) = self.last_present.borrow().as_ref() {
            if !last.is_completed_successfully() {
                return Err(FrameError::ProducerNotReady);
            }
        }
        let owner = self.this.upgrade().ok_or(FrameError::StaleGeneration)?;
        let lease = Rc::new(WebGpuExternalTextureLease {
            texture: RefCell::new(Some(owner)),
            descriptor: self.descriptor.borrow().clone(),
            generation: self.generation.get(),
        });
        *self.active_lease.borrow_mut() = Some(lease.clone());
        Ok(lease)
    }

    /// Direct convenience path: imports lazily if needed and publishes an immutable [`FrameLease`]
    /// onto the bound [`CompositionDrawingSurface`] with zero CPU readback.
    pub fn present_shared_frame(
        &self,
        frame: FrameLease,
        producer_ready: GpuCompletion,
    ) -> Result<ServerJobTask<()>, FrameError> {
        if self.disposed.get() || self.interop.is_lost() || !frame.is_current() {
            return Err(FrameError::StaleGeneration);
        }
        if self.active_lease.borrow().is_some() {
            return Err(FrameError::ProducerNotReady);
        }
        let imported = self.ensure_imported(Some(frame.clone()))?;
        let task = self
            .surface
            .update_shared_frame_async(&*imported, frame, producer_ready);
        *self.last_present.borrow_mut() = Some(task.clone());
        Ok(task)
    }

    /// CPU readback is strictly forbidden on zero-copy external textures.
    pub fn forbid_cpu_readback(&self) -> Result<(), FrameError> {
        Err(FrameError::CpuTransferForbidden)
    }

    /// Disposes this texture, discarding any active lease and asynchronously releasing the
    /// imported GPU image on the compositor render thread.
    pub fn dispose(&self) -> Option<ServerJobTask<()>> {
        if self.disposed.replace(true) {
            return None;
        }
        if let Some(active) = self.active_lease.borrow_mut().take() {
            active.texture.borrow_mut().take();
        }
        self.imported
            .borrow_mut()
            .take()
            .map(|imported| imported.dispose_async())
    }

    fn is_active_lease(&self, lease: &WebGpuExternalTextureLease) -> bool {
        self.active_lease
            .borrow()
            .as_ref()
            .is_some_and(|active| std::ptr::eq(Rc::as_ptr(active), lease))
    }

    fn ensure_imported(
        &self,
        frame: Option<FrameLease>,
    ) -> Result<Rc<dyn ICompositionImportedGpuImage>, FrameError> {
        if let Some(existing) = self.imported.borrow().as_ref() {
            if !existing.is_lost() {
                return Ok(existing.clone());
            }
        }
        if self.interop.is_lost() {
            return Err(FrameError::StaleGeneration);
        }
        let desc = self.descriptor.borrow().clone();
        let props = desc.to_image_properties()?;
        let handle = desc.build_platform_handle(frame)?;
        let imported = self.interop.import_image(handle, props);
        *self.imported.borrow_mut() = Some(imported.clone());
        Ok(imported)
    }

    fn present_lease(
        &self,
        lease: &WebGpuExternalTextureLease,
        sync: WebGpuExternalSyncMode,
    ) -> Result<ServerJobTask<()>, FrameError> {
        if !self.is_active_lease(lease) {
            return Err(FrameError::StaleGeneration);
        }
        let _ended = self.active_lease.borrow_mut().take();
        if self.disposed.get() || self.interop.is_lost() {
            return Err(FrameError::StaleGeneration);
        }
        let frame_for_import = match &sync {
            WebGpuExternalSyncMode::SharedFrame { frame, .. } => Some(frame.clone()),
            _ => None,
        };
        let imported = self.ensure_imported(frame_for_import)?;
        let task = match sync {
            WebGpuExternalSyncMode::Automatic => self.surface.update_async(&*imported),
            WebGpuExternalSyncMode::KeyedMutex { acquire_key, release_key } => {
                self.surface
                    .update_with_keyed_mutex_async(&*imported, acquire_key, release_key)
            }
            WebGpuExternalSyncMode::Semaphores { wait, signal } => {
                self.surface
                    .update_with_semaphores_async(&*imported, &*wait, &*signal)
            }
            WebGpuExternalSyncMode::TimelineSemaphores {
                wait,
                wait_value,
                signal,
                signal_value,
            } => self.surface.update_with_timeline_semaphores_async(
                &*imported,
                &*wait,
                wait_value,
                &*signal,
                signal_value,
            ),
            WebGpuExternalSyncMode::SharedFrame { frame, producer_ready } => {
                if !frame.is_current() {
                    return Err(FrameError::StaleGeneration);
                }
                self.surface
                    .update_shared_frame_async(&*imported, frame, producer_ready)
            }
        };
        *self.last_present.borrow_mut() = Some(task.clone());
        Ok(task)
    }

    fn discard_lease(&self, lease: &WebGpuExternalTextureLease) {
        if !self.is_active_lease(lease) {
            return;
        }
        let ended = self.active_lease.borrow_mut().take();
        drop(ended);
    }
}

impl ICompositionObject for CompositionWebGpuTexture {
    fn server(&self) -> ServerObjectId {
        ICompositionObject::server(&**self.surface)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn into_any_rc(self: Rc<Self>) -> Rc<dyn Any> {
        self
    }
}

impl ICompositionSurface for CompositionWebGpuTexture {}

/// Exclusive zero-copy draw/present lease acquired from [`CompositionWebGpuTexture::try_begin_lease`].
///
/// Dropping a lease without presenting automatically discards the session so the owning
/// [`CompositionWebGpuTexture`] becomes ready for the next frame.
pub struct WebGpuExternalTextureLease {
    texture: RefCell<Option<Rc<CompositionWebGpuTexture>>>,
    descriptor: WebGpuExternalTextureDescriptor,
    generation: u64,
}

impl WebGpuExternalTextureLease {
    /// Snapshot of the external texture descriptor bound to this lease.
    pub fn descriptor(&self) -> &WebGpuExternalTextureDescriptor {
        &self.descriptor
    }

    /// Texture dimensions in physical pixels.
    pub const fn size(&self) -> PixelSize {
        self.descriptor.pixel_size()
    }

    /// Generation captured when this lease was opened.
    pub const fn generation(&self) -> u64 {
        self.generation
    }

    /// Whether this lease is still active (neither presented nor discarded).
    pub fn is_active(&self) -> bool {
        self.texture.borrow().is_some()
    }

    /// Presents the external texture onto its [`CompositionDrawingSurface`] using automatic sync.
    pub fn present_async(&self) -> Result<ServerJobTask<()>, FrameError> {
        self.present_with_sync_async(WebGpuExternalSyncMode::Automatic)
    }

    /// Presents the external texture onto its [`CompositionDrawingSurface`] using explicit sync.
    pub fn present_with_sync_async(
        &self,
        sync: WebGpuExternalSyncMode,
    ) -> Result<ServerJobTask<()>, FrameError> {
        let texture = self
            .texture
            .borrow_mut()
            .take()
            .ok_or(FrameError::StaleGeneration)?;
        texture.present_lease(self, sync)
    }

    /// Presents an immutable [`FrameLease`] zero-copy onto the [`CompositionDrawingSurface`].
    pub fn present_shared_frame_async(
        &self,
        frame: FrameLease,
        producer_ready: GpuCompletion,
    ) -> Result<ServerJobTask<()>, FrameError> {
        self.present_with_sync_async(WebGpuExternalSyncMode::SharedFrame {
            frame,
            producer_ready,
        })
    }

    /// CPU readback is strictly forbidden on zero-copy external texture leases.
    pub fn forbid_cpu_readback(&self) -> Result<(), FrameError> {
        Err(FrameError::CpuTransferForbidden)
    }

    /// Ends the lease without presenting.
    pub fn discard(&self) {
        if let Some(texture) = self.texture.borrow_mut().take() {
            texture.discard_lease(self);
        }
    }
}

impl IDisposable for WebGpuExternalTextureLease {
    fn dispose(&self) {
        self.discard();
    }
}

impl Drop for WebGpuExternalTextureLease {
    fn drop(&mut self) {
        self.discard();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composition_interop::CompositionInterop;
    use crate::frames::{
        DeviceIdentity, FrameAlpha, FrameBudget, FrameBudgetLimits, FrameIdentity, FrameMetadata,
        FramePlane, FrameRegion,
    };
    use crate::platform::{
        IExternalObjectsRenderInterfaceContextFeature, IPlatformRenderInterfaceImportedImage,
        IPlatformRenderInterfaceImportedObject, IPlatformRenderInterfaceImportedSemaphore,
        KnownPlatformGraphicsExternalSemaphoreHandleTypes as SemaphoreTypes,
        PlatformGraphicsDrmFormat,
    };
    use crate::test_compositor::TestCompositor;
    use crate::ICompositionImportableSharedGpuContextImage;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    struct FakeImportedImage {
        acquires: Arc<AtomicUsize>,
        snapshots: Arc<AtomicUsize>,
        disposes: Arc<AtomicUsize>,
    }

    impl IPlatformRenderInterfaceImportedObject for FakeImportedImage {
        fn dispose(&self) {
            self.disposes.fetch_add(1, Ordering::SeqCst);
        }
    }

    impl IPlatformRenderInterfaceImportedImage for FakeImportedImage {
        fn acquire_shared_bitmap(&self, frame: FrameLease) -> Result<Arc<SharedBitmapImpl>, FrameError> {
            self.acquires.fetch_add(1, Ordering::SeqCst);
            let _ = frame;
            Err(FrameError::MissingImporter)
        }

        fn snapshot_with_keyed_mutex(&self, _: u32, _: u32) -> Arc<SharedBitmapImpl> {
            self.snapshots.fetch_add(1, Ordering::SeqCst);
            panic!("unused in unit test")
        }

        fn snapshot_with_semaphores(
            &self,
            _: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
            _: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        ) -> Arc<SharedBitmapImpl> {
            panic!("unused in unit test")
        }

        fn snapshot_with_timeline_semaphores(
            &self,
            _: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
            _: u64,
            _: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
            _: u64,
        ) -> Arc<SharedBitmapImpl> {
            panic!("unused in unit test")
        }

        fn snapshot_with_automatic_sync(&self) -> Arc<SharedBitmapImpl> {
            self.snapshots.fetch_add(1, Ordering::SeqCst);
            panic!("unused in unit test")
        }
    }

    struct FakeExternalFeature {
        supported_handles: Vec<String>,
        imports: Arc<AtomicUsize>,
        acquires: Arc<AtomicUsize>,
        snapshots: Arc<AtomicUsize>,
        disposes: Arc<AtomicUsize>,
    }

    impl IExternalObjectsRenderInterfaceContextFeature for FakeExternalFeature {
        fn shared_context_generation(&self) -> u64 {
            3
        }

        fn supported_image_handle_types(&self) -> Vec<String> {
            self.supported_handles.clone()
        }

        fn supported_semaphore_types(&self) -> Vec<String> {
            vec![SemaphoreTypes::DAWN_SHARED_FENCE.to_string()]
        }

        fn supported_dma_buf_formats(&self) -> Option<Vec<PlatformGraphicsDrmFormat>> {
            Some(vec![
                PlatformGraphicsDrmFormat::new(DRM_FORMAT_NV12, 0),
                PlatformGraphicsDrmFormat::new(DRM_FORMAT_P010, 0),
            ])
        }

        fn import_image(
            &self,
            _handle: Rc<dyn IPlatformHandle>,
            _properties: PlatformGraphicsExternalImageProperties,
        ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
            self.imports.fetch_add(1, Ordering::SeqCst);
            Rc::new(FakeImportedImage {
                acquires: self.acquires.clone(),
                snapshots: self.snapshots.clone(),
                disposes: self.disposes.clone(),
            })
        }

        fn import_shared_image(
            &self,
            _image: Arc<dyn ICompositionImportableSharedGpuContextImage>,
        ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
            panic!("unused")
        }

        fn import_semaphore(
            &self,
            _handle: Rc<dyn IPlatformHandle>,
        ) -> Rc<dyn IPlatformRenderInterfaceImportedSemaphore> {
            panic!("unused")
        }

        fn get_synchronization_capabilities(
            &self,
            _image_handle_type: &str,
        ) -> CompositionGpuImportedImageSynchronizationCapabilities {
            CompositionGpuImportedImageSynchronizationCapabilities::AUTOMATIC
                | CompositionGpuImportedImageSynchronizationCapabilities::TIMELINE_SEMAPHORES
        }

        fn device_uuid(&self) -> Option<Vec<u8>> {
            Some(vec![0xAA; 16])
        }

        fn device_luid(&self) -> Option<Vec<u8>> {
            None
        }
    }

    #[test]
    fn descriptor_validates_all_handle_kinds_and_planar_formats() {
        // Packed RGBA8 / BGRA8 / RGBA16F across OS handle kinds
        for (kind, fmt) in [
            (WebGpuExternalHandleKind::IOSurface, WebGpuExternalPixelFormat::Bgra8),
            (WebGpuExternalHandleKind::AHardwareBuffer, WebGpuExternalPixelFormat::Rgba8),
            (WebGpuExternalHandleKind::DxgiSharedHandle, WebGpuExternalPixelFormat::Rgba16Float),
            (WebGpuExternalHandleKind::DawnSharedTextureMemory, WebGpuExternalPixelFormat::Rgba16Float),
            (WebGpuExternalHandleKind::BrowserExternalVideoFrame, WebGpuExternalPixelFormat::Rgba8),
        ] {
            let desc = WebGpuExternalTextureDescriptor::new(kind, fmt, 1920, 1080, 0x1000);
            assert!(desc.validate().is_ok(), "{kind:?} / {fmt:?} must validate");
            assert_eq!(WebGpuExternalHandleKind::from_handle_type(kind.handle_type()), Some(kind));
        }

        // Planar NV12 and P010 same-device views require chroma handle and even dimensions
        let mut nv12 = WebGpuExternalTextureDescriptor::new(
            WebGpuExternalHandleKind::SameDeviceTextureView,
            WebGpuExternalPixelFormat::Nv12,
            1920,
            1080,
            0x2001,
        );
        assert_eq!(nv12.validate(), Err(FrameError::InvalidPlanes));
        nv12.secondary_handle = Some(0x2002);
        assert!(nv12.validate().is_ok());
        let props = nv12.to_image_properties().expect("NV12 props");
        let dma = props.dma_buf_properties.expect("planar metadata");
        assert_eq!(dma.drm_format, DRM_FORMAT_NV12);
        assert_eq!(dma.plane_count, 2);

        let mut p010 = WebGpuExternalTextureDescriptor::new(
            WebGpuExternalHandleKind::SameDeviceTextureView,
            WebGpuExternalPixelFormat::P010,
            3840,
            2160,
            0x3001,
        );
        p010.secondary_handle = Some(0x3002);
        p010.hdr_mastering = Some(HdrMasteringMetadata { max_cll_nits: 1000.0, max_fall_nits: 400.0 });
        assert!(p010.validate().is_ok());
        assert!(p010.color_space.is_hdr_pq());

        // Odd planar dims must fail closed
        let mut odd = p010.clone();
        odd.width = 1921;
        assert_eq!(odd.validate(), Err(FrameError::InvalidDimensions));

        // DMA-BUF requires explicit dma_buf_properties and non-negative fd
        let mut dmabuf = WebGpuExternalTextureDescriptor::new(
            WebGpuExternalHandleKind::DmaBuf,
            WebGpuExternalPixelFormat::P010,
            1280,
            720,
            12,
        );
        assert_eq!(dmabuf.validate(), Err(FrameError::InvalidPlanes));
        dmabuf.dma_buf_properties = Some(PlatformGraphicsExternalImageDmaBufProperties {
            drm_format: DRM_FORMAT_P010,
            drm_modifier: 0,
            plane_count: 2,
            plane_fds: Some(vec![12, 12]),
            plane_strides: Some(vec![2560, 2560]),
            plane_offsets: Some(vec![0, 2560 * 720]),
        });
        assert!(dmabuf.validate().is_ok());
    }

    #[test]
    fn composition_webgpu_texture_enforces_lease_exclusivity_and_forbids_cpu_readback() {
        let host = TestCompositor::new();
        let imports = Arc::new(AtomicUsize::new(0));
        let acquires = Arc::new(AtomicUsize::new(0));
        let snapshots = Arc::new(AtomicUsize::new(0));
        let disposes = Arc::new(AtomicUsize::new(0));
        let feature = Rc::new(FakeExternalFeature {
            supported_handles: vec![
                HandleTypes::SAME_DEVICE_WEBGPU_TEXTURE.to_string(),
                HandleTypes::DAWN_SHARED_TEXTURE_MEMORY.to_string(),
            ],
            imports: imports.clone(),
            acquires: acquires.clone(),
            snapshots: snapshots.clone(),
            disposes: disposes.clone(),
        });
        let interop: Rc<dyn ICompositionGpuInterop> =
            CompositionInterop::new(&host.compositor, feature);
        let surface = host.compositor.create_drawing_surface();

        // Unsupported handle kind fails closed
        let unsupported = WebGpuExternalTextureDescriptor::new(
            WebGpuExternalHandleKind::IOSurface,
            WebGpuExternalPixelFormat::Bgra8,
            64,
            64,
            0x4444,
        );
        assert_eq!(
            CompositionWebGpuTexture::new(interop.clone(), surface.clone(), unsupported).err(),
            Some(FrameError::MissingImporter)
        );

        let desc = WebGpuExternalTextureDescriptor::new(
            WebGpuExternalHandleKind::SameDeviceTextureView,
            WebGpuExternalPixelFormat::Rgba8,
            64,
            64,
            0x5555,
        );
        let texture = CompositionWebGpuTexture::new(interop, surface, desc).expect("same-device texture");
        assert!(texture.is_ready_for_draw());
        assert_eq!(texture.generation(), 3);
        assert_eq!(texture.forbid_cpu_readback(), Err(FrameError::CpuTransferForbidden));

        // Exclusive lease semantics: second concurrent lease fails with ProducerNotReady
        let lease = texture.try_begin_lease().expect("first lease");
        assert!(!texture.is_ready_for_draw());
        assert_eq!(lease.forbid_cpu_readback(), Err(FrameError::CpuTransferForbidden));
        assert_eq!(texture.try_begin_lease().err(), Some(FrameError::ProducerNotReady));

        // Discarding lease restores readiness without touching importer
        lease.discard();
        assert!(!lease.is_active());
        assert!(texture.is_ready_for_draw());
        assert_eq!(imports.load(Ordering::SeqCst), 0);

        // Presenting a shared frame lazily imports and invokes surface update
        let budget = FrameBudget::new(FrameBudgetLimits::default());
        let meta = FrameMetadata {
            identity: FrameIdentity { source: 1, generation: 1, sequence: 1 },
            width: 64,
            height: 64,
            visible: FrameRegion { x: 0, y: 0, width: 64, height: 64 },
            format: FrameFormat::Rgba8,
            color: FrameColor::Srgb,
            alpha: FrameAlpha::Premultiplied,
            rotation: FrameRotation::None,
            mirrored: false,
            top_left_origin: true,
            timestamp: Duration::ZERO,
            device: Some(DeviceIdentity::Uuid(vec![0xAA; 16])),
            device_generation: 3,
            planes: vec![FramePlane { offset: 0, stride: 256, length: 64 * 256 }],
            retained_bytes: 64 * 256,
        };
        let frame_lease = budget.lease(meta, ()).unwrap();
        let ready = GpuCompletion::new();
        ready.complete();

        let lease2 = texture.try_begin_lease().expect("second lease");
        let _task = lease2
            .present_shared_frame_async(frame_lease, ready)
            .expect("present_shared_frame_async queued");
        host.run_jobs();
        assert_eq!(imports.load(Ordering::SeqCst), 1);
        assert_eq!(acquires.load(Ordering::SeqCst), 1);

        // Disposal prevents new leases and disposes imported server object
        let _dispose_task = texture.dispose();
        host.run_jobs();
        assert_eq!(disposes.load(Ordering::SeqCst), 1);
        assert_eq!(texture.try_begin_lease().err(), Some(FrameError::StaleGeneration));
    }

    #[test]
    fn composition_webgpu_texture_preserves_64bit_handles_bt601_metadata_and_surface_brush() {
        let host = TestCompositor::new();
        let feature = Rc::new(FakeExternalFeature {
            supported_handles: vec![HandleTypes::SAME_DEVICE_WEBGPU_TEXTURE.to_string()],
            imports: Arc::new(AtomicUsize::new(0)),
            acquires: Arc::new(AtomicUsize::new(0)),
            snapshots: Arc::new(AtomicUsize::new(0)),
            disposes: Arc::new(AtomicUsize::new(0)),
        });
        let interop: Rc<dyn ICompositionGpuInterop> =
            CompositionInterop::new(&host.compositor, feature);
        let surface = host.compositor.create_drawing_surface();

        let high_primary: u64 = 0x0000_7FFF_8000_1234;
        let high_chroma: u64 = 0x0000_7FFF_8000_5678;
        let mut desc = WebGpuExternalTextureDescriptor::with_u64_handles(
            WebGpuExternalHandleKind::SameDeviceTextureView,
            WebGpuExternalPixelFormat::Nv12,
            1920,
            1080,
            high_primary,
            Some(high_chroma),
        );
        desc.color_space = WebGpuExternalColorSpace::Bt601Limited;
        desc.rotation = FrameRotation::Clockwise90;
        desc.mirrored = true;
        desc.top_left_origin = false;
        desc.opaque = false;
        desc.premultiplied_alpha = false;
        desc.hdr_mastering = Some(HdrMasteringMetadata { max_cll_nits: 1200.0, max_fall_nits: 350.0 });

        // 64-bit handles must survive intact and NEVER be truncated into i32 plane_fds.
        assert_eq!(desc.primary_handle_u64(), high_primary);
        assert_eq!(desc.secondary_handle_u64(), Some(high_chroma));
        let props = desc.to_image_properties().expect("props");
        let dma = props.dma_buf_properties.expect("planar props");
        assert_eq!(dma.plane_fds, None);

        // BT.601 colorimetry must NOT collapse to Rec.709.
        assert!(desc.color_space.is_bt601());
        assert_eq!(desc.color_space.to_frame_color(), FrameColor::Unsupported);
        assert_eq!(desc.color_space.to_wgsl_yuv_color_space(), WgslYuvColorSpace::Bt601);

        let preset = desc
            .to_planar_yuv_wgsl_preset(WgslPixelFormat::Rgba8Unorm)
            .expect("planar YUV preset");
        assert_eq!(preset.color_space, WgslYuvColorSpace::Bt601);
        assert!(!preset.full_range);
        assert!((preset.hdr_max_nits - 1200.0).abs() < 1e-3);

        let meta = desc
            .to_frame_metadata(
                FrameIdentity { source: 7, generation: 2, sequence: 9 },
                Duration::from_millis(16),
                None,
            )
            .expect("frame metadata");
        assert_eq!(meta.rotation, FrameRotation::Clockwise90);
        assert!(meta.mirrored);
        assert!(!meta.top_left_origin);
        assert_eq!(meta.alpha, FrameAlpha::Straight);
        assert_eq!(meta.color, FrameColor::Unsupported);

        let texture =
            CompositionWebGpuTexture::new(interop, surface.clone(), desc).expect("texture");
        assert_eq!(texture.primary_handle_u64(), high_primary);
        assert_eq!(texture.secondary_handle_u64(), Some(high_chroma));
        assert_eq!(texture.orientation(), (FrameRotation::Clockwise90, true, false));
        assert_eq!(texture.alpha_mode(), FrameAlpha::Straight);
        assert_eq!(texture.color_space(), WebGpuExternalColorSpace::Bt601Limited);
        assert_eq!(
            texture.hdr_mastering(),
            Some(HdrMasteringMetadata { max_cll_nits: 1200.0, max_fall_nits: 350.0 })
        );

        // CompositionWebGpuTexture directly implements ICompositionSurface for CompositionSurfaceBrush.
        let surface_trait: Rc<dyn ICompositionSurface> = texture.clone();
        assert_eq!(surface_trait.server(), ICompositionObject::server(&**surface));
        let brush = host.compositor.create_surface_brush_with_surface(surface_trait);
        assert!(brush.surface().is_some());
    }
}
