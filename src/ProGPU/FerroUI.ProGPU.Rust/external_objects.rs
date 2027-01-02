//! Pure-Rust zero-copy external texture and synchronization interop for `ferroui-progpu-rust`.
//!
//! Backs [`IExternalObjectsRenderInterfaceContextFeature`] with ProGPU.Rust's
//! [`ExternalTextureLeaseDescriptor`] and [`ExternalTextureLeaseTracker`], supporting platform
//! handle validation across `IOSurfaceRef`, Linux `DMA-BUF` (packed RGB + dual-plane NV12/P010),
//! Android `AHardwareBuffer`, Windows DXGI NT/global shared handles (`IDXGIKeyedMutex` and
//! `Direct3D12FenceNtHandle`), Dawn `SharedTextureMemory` + `SharedFence`, and same-device
//! `wgpu::TextureView` (`ProGPU.SameDevice.WebGPUTexture`) with zero CPU readback
//! (`FrameError::CpuTransferForbidden`).

use crate::device::ExternalImage;
use crate::gpu::Gpu;
use ferroui_rendering_contracts::media::imaging::BitmapEncoderOptions;
use ferroui_rendering_contracts::platform::{
    IBitmapImpl, IExternalObjectsRenderInterfaceContextFeature, IPlatformHandle,
    IPlatformRenderInterfaceImportedImage, IPlatformRenderInterfaceImportedObject,
    IPlatformRenderInterfaceImportedSemaphore,
    KnownPlatformGraphicsExternalImageHandleTypes as HandleTypes,
    KnownPlatformGraphicsExternalSemaphoreHandleTypes as SemaphoreTypes,
    PlatformGraphicsContextLostError, PlatformGraphicsDrmFormat,
    PlatformGraphicsExternalImageFormat, PlatformGraphicsExternalImageProperties, SharedBitmapImpl,
};
use ferroui_rendering_contracts::rendering::composition::frames::{
    FrameAlpha, FrameColor, FrameError, FrameFormat, FrameLease, FrameRegion, FrameRotation,
};
use ferroui_rendering_contracts::rendering::composition::{
    CompositionGpuImportedImageSynchronizationCapabilities,
    ICompositionImportableSharedGpuContextImage,
};
use ferroui_rendering_contracts::{PixelSize, Vector};
pub use progpu::native_scene::engine::video::{
    drm_fourcc, ExternalColorSpace, ExternalFenceDescriptor, ExternalFenceKind,
    ExternalPixelFormat, ExternalPlaneDescriptor, ExternalTextureBindingRole,
    ExternalTextureHandleKind, ExternalTextureLeaseDescriptor, ExternalTextureLeaseTracker,
    ExternalTextureSceneBinding, ExternalTextureShaderUniforms, ExternalTextureValidationError,
};
use std::any::Any;
use std::io::{self, Write};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Maximum external frame side accepted by `ferroui-progpu-rust`.
pub const MAX_EXTERNAL_FRAME_SIDE: u32 = 8192;

static NEXT_EXTERNAL_RESOURCE_ID: AtomicU64 = AtomicU64::new(0x0100_0000_0000_0001);
static NEXT_EXTERNAL_SUBMISSION: AtomicU64 = AtomicU64::new(0);

fn next_resource_id() -> u64 {
    NEXT_EXTERNAL_RESOURCE_ID.fetch_add(1, Ordering::Relaxed)
}

/// Allocates the next monotonic GPU queue submission index for external-texture retirement.
pub(crate) fn next_external_submission() -> u64 {
    NEXT_EXTERNAL_SUBMISSION.fetch_add(1, Ordering::AcqRel) + 1
}

/// Returns the highest GPU queue submission index allocated so far.
pub(crate) fn current_external_submission() -> u64 {
    NEXT_EXTERNAL_SUBMISSION.load(Ordering::Acquire)
}

#[inline]
const fn rotation_to_quarter_turns(rotation: FrameRotation) -> u8 {
    match rotation {
        FrameRotation::None => 0,
        FrameRotation::Clockwise90 => 1,
        FrameRotation::Clockwise180 => 2,
        FrameRotation::Clockwise270 => 3,
    }
}

#[inline]
const fn quarter_turns_to_rotation(turns: u8) -> FrameRotation {
    match turns & 0x3 {
        1 => FrameRotation::Clockwise90,
        2 => FrameRotation::Clockwise180,
        3 => FrameRotation::Clockwise270,
        _ => FrameRotation::None,
    }
}

/// Same-device `wgpu::TextureView` lease carrier for zero-copy `ProGPU.SameDevice.WebGPUTexture`
/// composition on `ferroui-progpu-rust`.
#[derive(Clone, Debug)]
pub struct ProGpuRustSameDeviceTexture {
    pub primary: wgpu::TextureView,
    pub chroma: Option<wgpu::TextureView>,
    pub width: u32,
    pub height: u32,
    pub pixel_format: ExternalPixelFormat,
    pub color_space: ExternalColorSpace,
    pub top_left_origin: bool,
    pub premultiplied_alpha: bool,
    pub hdr_max_luminance_nits: f32,
    pub hdr_max_fall_nits: f32,
}

impl ProGpuRustSameDeviceTexture {
    /// Wraps a packed single-plane same-device `wgpu::TextureView` (`Rgba8`, `Bgra8`, `Rgba16F`).
    pub fn new_packed(
        primary: wgpu::TextureView,
        width: u32,
        height: u32,
        pixel_format: ExternalPixelFormat,
        color_space: ExternalColorSpace,
    ) -> Self {
        Self {
            primary,
            chroma: None,
            width,
            height,
            pixel_format,
            color_space,
            top_left_origin: true,
            premultiplied_alpha: true,
            hdr_max_luminance_nits: 0.0,
            hdr_max_fall_nits: 0.0,
        }
    }

    /// Wraps a dual-plane same-device `wgpu::TextureView` pair (`Nv12` or `P010`).
    pub fn new_planar(
        luma: wgpu::TextureView,
        chroma: wgpu::TextureView,
        width: u32,
        height: u32,
        pixel_format: ExternalPixelFormat,
        color_space: ExternalColorSpace,
    ) -> Self {
        Self {
            primary: luma,
            chroma: Some(chroma),
            width,
            height,
            pixel_format,
            color_space,
            top_left_origin: true,
            premultiplied_alpha: false,
            hdr_max_luminance_nits: 0.0,
            hdr_max_fall_nits: 0.0,
        }
    }

    /// Builds and validates an [`ExternalTextureLeaseDescriptor`] for this same-device view.
    pub fn to_lease_descriptor(
        &self,
        resource_id: u64,
        generation: u64,
    ) -> Result<ExternalTextureLeaseDescriptor, ExternalTextureValidationError> {
        let primary_tag = (&self.primary as *const wgpu::TextureView) as usize;
        let mut desc = ExternalTextureLeaseDescriptor::new(
            resource_id,
            generation,
            ExternalTextureHandleKind::SameDeviceView,
            self.pixel_format,
            self.width,
            self.height,
            primary_tag.max(1),
        );
        if let Some(chroma) = &self.chroma {
            desc.secondary_handle = ((chroma as *const wgpu::TextureView) as usize).max(1);
        }
        desc.color_space = self.color_space;
        desc.origin_bottom_left = !self.top_left_origin;
        desc.premultiplied_alpha = self.premultiplied_alpha;
        desc.hdr_max_luminance_nits = self.hdr_max_luminance_nits;
        desc.hdr_max_fall_nits = self.hdr_max_fall_nits;
        desc.validate()?;
        Ok(desc)
    }
}

/// [`IPlatformHandle`] wrapper carrying a same-device [`ProGpuRustSameDeviceTexture`] for
/// [`HandleTypes::SAME_DEVICE_WEBGPU_TEXTURE`].
pub struct ProGpuRustSameDeviceTextureHandle {
    id: isize,
    texture: Arc<ProGpuRustSameDeviceTexture>,
}

impl ProGpuRustSameDeviceTextureHandle {
    /// Wraps a same-device texture in a platform handle suitable for `import_image`.
    pub fn new(texture: Arc<ProGpuRustSameDeviceTexture>) -> Self {
        let raw = next_resource_id() as isize;
        let id = if raw == 0 { 1 } else { raw };
        Self { id, texture }
    }

    /// Borrows the underlying same-device texture views and format metadata.
    pub fn texture(&self) -> &Arc<ProGpuRustSameDeviceTexture> {
        &self.texture
    }
}

impl IPlatformHandle for ProGpuRustSameDeviceTextureHandle {
    fn handle(&self) -> isize {
        self.id
    }

    fn handle_descriptor(&self) -> Option<&str> {
        Some(HandleTypes::SAME_DEVICE_WEBGPU_TEXTURE)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// Maps a FerroUI handle descriptor string to ProGPU.Rust's [`ExternalTextureHandleKind`].
pub fn handle_kind_from_descriptor(descriptor: Option<&str>) -> ExternalTextureHandleKind {
    match descriptor {
        Some(HandleTypes::IO_SURFACE_REF) => ExternalTextureHandleKind::IOSurface,
        Some(HandleTypes::DMA_BUF_FILE_DESCRIPTOR) => ExternalTextureHandleKind::DmaBuf,
        Some(HandleTypes::ANDROID_HARDWARE_BUFFER) => ExternalTextureHandleKind::AHardwareBuffer,
        Some(HandleTypes::D3D11_TEXTURE_NT_HANDLE)
        | Some(HandleTypes::D3D11_TEXTURE_GLOBAL_SHARED_HANDLE)
        | Some(HandleTypes::SHARED_D3D11_TEXTURE) => ExternalTextureHandleKind::DxgiSharedHandle,
        Some(HandleTypes::DAWN_SHARED_TEXTURE_MEMORY) => {
            ExternalTextureHandleKind::DawnSharedMemory
        }
        Some(HandleTypes::SAME_DEVICE_WEBGPU_TEXTURE) => ExternalTextureHandleKind::SameDeviceView,
        Some(HandleTypes::BROWSER_TRANSFERRED_FRAME) => ExternalTextureHandleKind::WebGpuVideoFrame,
        _ => ExternalTextureHandleKind::None,
    }
}

/// Maps a FerroUI semaphore descriptor string to ProGPU.Rust's [`ExternalFenceKind`].
pub fn fence_kind_from_descriptor(descriptor: Option<&str>) -> ExternalFenceKind {
    match descriptor {
        Some(SemaphoreTypes::METAL_SHARED_EVENT) => ExternalFenceKind::MetalSharedEvent,
        Some(SemaphoreTypes::ANDROID_SYNC_FD) => ExternalFenceKind::SyncFd,
        Some(SemaphoreTypes::DIRECT3D12_FENCE_NT_HANDLE) => ExternalFenceKind::D3D12FenceNtHandle,
        Some(SemaphoreTypes::DAWN_SHARED_FENCE) => ExternalFenceKind::DawnSharedFence,
        _ => ExternalFenceKind::None,
    }
}

/// Resolves the [`ExternalPixelFormat`] from FerroUI external image properties (including DMA-BUF fourcc).
pub fn pixel_format_from_properties(
    properties: &PlatformGraphicsExternalImageProperties,
) -> ExternalPixelFormat {
    if let Some(dma) = &properties.dma_buf_properties {
        match dma.drm_format {
            drm_fourcc::NV12 => return ExternalPixelFormat::Nv12,
            drm_fourcc::P010 => return ExternalPixelFormat::P010,
            drm_fourcc::ABGR16161616F => return ExternalPixelFormat::Rgba16F,
            drm_fourcc::XRGB8888 | drm_fourcc::ARGB8888 => return ExternalPixelFormat::Bgra8,
            drm_fourcc::XBGR8888 | drm_fourcc::ABGR8888 => return ExternalPixelFormat::Rgba8,
            _ => {}
        }
    }
    match properties.format {
        PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm => ExternalPixelFormat::Rgba8,
        PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm => ExternalPixelFormat::Bgra8,
    }
}

/// Converts a FerroUI [`FrameColor`] into ProGPU.Rust's [`ExternalColorSpace`].
pub fn external_color_space_from_frame(color: FrameColor) -> ExternalColorSpace {
    match color {
        FrameColor::Srgb | FrameColor::Unsupported => ExternalColorSpace::Srgb,
        FrameColor::Rec709Limited => ExternalColorSpace::Bt709Limited,
        FrameColor::Rec709Full => ExternalColorSpace::Bt709Full,
        FrameColor::Bt2020PqLimited => ExternalColorSpace::Bt2020PqLimited,
        FrameColor::Bt2020PqFull => ExternalColorSpace::Bt2020PqFull,
    }
}

/// Validates and converts an [`IPlatformHandle`] + [`PlatformGraphicsExternalImageProperties`]
/// into a ProGPU.Rust [`ExternalTextureLeaseDescriptor`].
pub fn descriptor_from_platform_handle(
    handle: &dyn IPlatformHandle,
    properties: &PlatformGraphicsExternalImageProperties,
    resource_id: u64,
    generation: u64,
) -> Result<ExternalTextureLeaseDescriptor, ExternalTextureValidationError> {
    if properties.width <= 0
        || properties.height <= 0
        || properties.width as u32 > MAX_EXTERNAL_FRAME_SIDE
        || properties.height as u32 > MAX_EXTERNAL_FRAME_SIDE
    {
        return Err(ExternalTextureValidationError::InvalidDimensions);
    }
    let width = properties.width as u32;
    let height = properties.height as u32;

    if let Some(same_dev) = handle
        .as_any()
        .downcast_ref::<ProGpuRustSameDeviceTextureHandle>()
    {
        let mut desc = same_dev.texture().to_lease_descriptor(resource_id, generation)?;
        if desc.width != width || desc.height != height {
            return Err(ExternalTextureValidationError::InvalidDimensions);
        }
        desc.origin_bottom_left = !properties.top_left_origin;
        desc.validate()?;
        return Ok(desc);
    }

    let handle_kind = handle_kind_from_descriptor(handle.handle_descriptor());
    let pixel_format = pixel_format_from_properties(properties);
    let raw_handle = handle.handle();
    let primary_handle = if handle_kind == ExternalTextureHandleKind::DmaBuf {
        0
    } else if raw_handle == 0 {
        0
    } else {
        raw_handle as usize
    };

    let mut desc = ExternalTextureLeaseDescriptor::new(
        resource_id,
        generation,
        handle_kind,
        pixel_format,
        width,
        height,
        primary_handle,
    );
    desc.origin_bottom_left = !properties.top_left_origin;

    if handle_kind == ExternalTextureHandleKind::DmaBuf {
        let Some(dma) = &properties.dma_buf_properties else {
            return Err(ExternalTextureValidationError::InvalidDmaBufDescriptor);
        };
        if dma.drm_format == 0 {
            return Err(ExternalTextureValidationError::InvalidDmaBufDescriptor);
        }
        let plane_count = if dma.plane_count <= 0 {
            if pixel_format.is_planar() {
                2
            } else {
                1
            }
        } else {
            dma.plane_count as u32
        };
        if plane_count == 0 || plane_count > 4 {
            return Err(ExternalTextureValidationError::InvalidDmaBufDescriptor);
        }
        desc.drm_fourcc = dma.drm_format;
        desc.drm_modifier = dma.drm_modifier;
        desc.plane_count = plane_count;
        for plane in 0..plane_count as usize {
            let fd = dma
                .plane_fds
                .as_ref()
                .and_then(|fds| fds.get(plane).copied())
                .unwrap_or(raw_handle as i32);
            let default_stride = match (pixel_format, plane) {
                (ExternalPixelFormat::Nv12, 0) => width,
                (ExternalPixelFormat::Nv12, _) => width,
                (ExternalPixelFormat::P010, _) => width.saturating_mul(2),
                (ExternalPixelFormat::Rgba16F, _) => width.saturating_mul(8),
                _ => width.saturating_mul(4),
            };
            let stride = dma
                .plane_strides
                .as_ref()
                .and_then(|strides| strides.get(plane).copied())
                .unwrap_or(default_stride);
            let offset = dma
                .plane_offsets
                .as_ref()
                .and_then(|offsets| offsets.get(plane).copied())
                .map(u64::from)
                .unwrap_or_else(|| if plane == 0 { properties.memory_offset } else { 0 });
            desc.planes[plane] = ExternalPlaneDescriptor {
                fd_or_handle: i64::from(fd),
                offset_bytes: offset,
                stride_bytes: stride,
                plane_index: plane as u32,
            };
        }
    }

    desc.validate()?;
    Ok(desc)
}

/// Zero-copy shared GPU frame bitmap for `ferroui-progpu-rust`, retaining its producer
/// [`FrameLease`] until [`ExternalTextureLeaseTracker`] confirms GPU submission retirement.
///
/// CPU readback (`IBitmapImpl::save`) is unconditionally forbidden (`FrameError::CpuTransferForbidden`).
pub struct ProGpuRustSharedFrameBitmap {
    resource_id: u64,
    generation: u64,
    pixel_size: PixelSize,
    visible: FrameRegion,
    rotation: FrameRotation,
    mirrored: bool,
    opaque: bool,
    descriptor: ExternalTextureLeaseDescriptor,
    shader_uniforms: ExternalTextureShaderUniforms,
    same_device_views: Option<Arc<ProGpuRustSameDeviceTexture>>,
    tracker: Mutex<ExternalTextureLeaseTracker>,
    frame: Mutex<Option<FrameLease>>,
    disposed: AtomicBool,
}

impl ProGpuRustSharedFrameBitmap {
    /// Constructs a validated zero-copy shared frame bitmap retaining an optional [`FrameLease`].
    pub fn new(
        mut descriptor: ExternalTextureLeaseDescriptor,
        same_device_views: Option<Arc<ProGpuRustSameDeviceTexture>>,
        frame: Option<FrameLease>,
    ) -> Result<Self, ExternalTextureValidationError> {
        let (visible, rotation, mirrored, opaque) = if let Some(lease) = &frame {
            let m = lease.metadata();
            descriptor.rotation_quarter_turns = rotation_to_quarter_turns(m.rotation);
            descriptor.flip_x = m.mirrored;
            descriptor.origin_bottom_left = !m.top_left_origin;
            descriptor.premultiplied_alpha = m.alpha != FrameAlpha::Straight;
            (m.visible, m.rotation, m.mirrored, m.alpha == FrameAlpha::Opaque)
        } else {
            (
                FrameRegion {
                    x: 0,
                    y: 0,
                    width: descriptor.width,
                    height: descriptor.height,
                },
                quarter_turns_to_rotation(descriptor.rotation_quarter_turns),
                descriptor.flip_x,
                descriptor.pixel_format.is_planar(),
            )
        };
        let shader_uniforms = descriptor.compute_shader_uniforms()?;
        let (disp_w, disp_h) = match rotation {
            FrameRotation::Clockwise90 | FrameRotation::Clockwise270 => {
                (visible.height.max(1), visible.width.max(1))
            }
            FrameRotation::None | FrameRotation::Clockwise180 => {
                (visible.width.max(1), visible.height.max(1))
            }
        };
        let pixel_size = PixelSize::new(disp_w as i32, disp_h as i32);
        Ok(Self {
            resource_id: descriptor.resource_id,
            generation: descriptor.generation,
            pixel_size,
            visible,
            rotation,
            mirrored,
            opaque,
            descriptor,
            shader_uniforms,
            same_device_views,
            tracker: Mutex::new(ExternalTextureLeaseTracker::new()),
            frame: Mutex::new(frame),
            disposed: AtomicBool::new(false),
        })
    }

    /// Scene external image resource ID.
    pub const fn resource_id(&self) -> u64 {
        self.resource_id
    }

    /// Monotonic context/frame generation.
    pub const fn generation(&self) -> u64 {
        self.generation
    }

    /// Visible crop sub-region within the raw texture storage.
    pub const fn visible_region(&self) -> FrameRegion {
        self.visible
    }

    /// Clockwise display rotation carried from `FrameMetadata`.
    pub const fn rotation(&self) -> FrameRotation {
        self.rotation
    }

    /// Horizontal mirror flag carried from `FrameMetadata`.
    pub const fn mirrored(&self) -> bool {
        self.mirrored
    }

    /// Whether the frame alpha channel is guaranteed opaque (`FrameAlpha::Opaque`).
    pub const fn is_opaque(&self) -> bool {
        self.opaque
    }

    /// Whether `IBitmapImpl::dispose` has been called on this bitmap.
    pub fn is_disposed(&self) -> bool {
        self.disposed.load(Ordering::Acquire)
    }

    /// Returns `true` when this frame can be sampled directly as a zero-copy packed RGB texture
    /// without running a GPU orientation/crop/YUV/HDR conversion pass.
    pub fn is_direct_passthrough_rgb(&self) -> bool {
        let Some(views) = self.same_device_views.as_ref() else {
            return false;
        };
        !self.descriptor.pixel_format.is_planar()
            && self.descriptor.pixel_format != ExternalPixelFormat::Rgba16F
            && self.descriptor.color_space == ExternalColorSpace::Srgb
            && !self.descriptor.origin_bottom_left
            && self.descriptor.premultiplied_alpha
            && !self.opaque
            && self.rotation == FrameRotation::None
            && !self.mirrored
            && self.visible.x == 0
            && self.visible.y == 0
            && self.visible.width == views.width
            && self.visible.height == views.height
    }

    /// Immutable external texture lease descriptor validated by ProGPU.Rust.
    pub const fn descriptor(&self) -> ExternalTextureLeaseDescriptor {
        self.descriptor
    }

    /// Precomputed single-pass shader uniforms (BT.601/709/2020-PQ + UV orientation transform).
    pub const fn shader_uniforms(&self) -> ExternalTextureShaderUniforms {
        self.shader_uniforms
    }

    /// Same-device `wgpu::TextureView`s if bound directly on `ProGpuDevice`.
    pub fn same_device_views(&self) -> Option<&Arc<ProGpuRustSameDeviceTexture>> {
        self.same_device_views.as_ref()
    }

    /// Builds a zero-copy [`ExternalImage`] binding for `ProGpuEngine::bind_external_images`
    /// when a same-device `wgpu::TextureView` is attached and not disposed.
    pub fn external_image(&self) -> Option<ExternalImage> {
        if self.disposed.load(Ordering::Acquire) {
            return None;
        }
        let views = self.same_device_views.as_ref()?;
        Some(ExternalImage {
            resource_id: self.resource_id,
            generation: self.generation,
            view: views.primary.clone(),
            width: views.width,
            height: views.height,
        })
    }

    /// Begins a scoped GPU read access with an explicit acquire fence.
    pub fn begin_gpu_access(&self, fence: ExternalFenceDescriptor) -> Result<(), &'static str> {
        if self.disposed.load(Ordering::Acquire) {
            return Err("shared frame bitmap has been disposed");
        }
        let mut tracker = self.tracker.lock().unwrap_or_else(|e| e.into_inner());
        tracker.begin_access(fence)
    }

    /// Ends the active GPU read access scope and records the submitted queue index.
    pub fn end_gpu_access(&self, submission_index: u64) -> Result<(), &'static str> {
        let mut tracker = self.tracker.lock().unwrap_or_else(|e| e.into_inner());
        tracker.end_access(submission_index)
    }

    /// Returns `true` when no GPU access is active and `completed_submission_index` has retired
    /// every submission that sampled this frame.
    pub fn is_retired(&self, completed_submission_index: u64) -> bool {
        let tracker = self.tracker.lock().unwrap_or_else(|e| e.into_inner());
        tracker.is_retired(completed_submission_index)
    }

    /// Releases the retained producer [`FrameLease`] once `completed_submission_index` retires.
    /// Returns `true` when the frame is retired (whether just released or already released).
    pub fn try_retire(&self, completed_submission_index: u64) -> bool {
        let retired = {
            let tracker = self.tracker.lock().unwrap_or_else(|e| e.into_inner());
            tracker.is_retired(completed_submission_index)
        };
        if retired {
            self.frame.lock().unwrap_or_else(|e| e.into_inner()).take();
        }
        retired
    }

    /// Whether a producer [`FrameLease`] is still retained by this bitmap.
    pub fn has_retained_frame(&self) -> bool {
        self.frame
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_some()
    }

    /// Snapshot of the underlying [`ExternalTextureLeaseTracker`].
    pub fn tracker_snapshot(&self) -> ExternalTextureLeaseTracker {
        *self.tracker.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl IBitmapImpl for ProGpuRustSharedFrameBitmap {
    fn dpi(&self) -> Vector {
        Vector::new(96.0, 96.0)
    }

    fn pixel_size(&self) -> PixelSize {
        self.pixel_size
    }

    fn version(&self) -> i32 {
        1
    }

    fn save(&self, _stream: &mut dyn Write, _options: &BitmapEncoderOptions) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            format!(
                "GPU frame export requires an explicit counted capture ({})",
                FrameError::CpuTransferForbidden
            ),
        ))
    }

    fn dispose(&self) {
        self.disposed.store(true, Ordering::Release);
        let can_release_now = {
            let tracker = self.tracker.lock().unwrap_or_else(|e| e.into_inner());
            !tracker.is_access_active() && tracker.last_submission_index() == 0
        };
        if can_release_now {
            self.frame.lock().unwrap_or_else(|e| e.into_inner()).take();
        }
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// Imported cross-API synchronization semaphore backed by [`ExternalFenceDescriptor`].
pub struct ProGpuRustImportedSemaphore {
    kind: ExternalFenceKind,
    raw_handle: u64,
    last_wait_value: AtomicU64,
    last_signal_value: AtomicU64,
    wait_count: AtomicU64,
    signal_count: AtomicU64,
    disposed: AtomicBool,
}

impl ProGpuRustImportedSemaphore {
    /// Validates and wraps a platform semaphore handle (`MetalSharedEvent`, `AndroidSyncFd`,
    /// `Direct3D12FenceNtHandle`, or `Dawn.SharedFence`).
    pub fn from_handle(handle: &dyn IPlatformHandle) -> Result<Self, ExternalTextureValidationError> {
        let kind = fence_kind_from_descriptor(handle.handle_descriptor());
        let raw = handle.handle();
        let raw_handle = match kind {
            ExternalFenceKind::None | ExternalFenceKind::DxgiKeyedMutex => {
                return Err(ExternalTextureValidationError::InvalidFenceDescriptor);
            }
            ExternalFenceKind::SyncFd => {
                if raw < 0 {
                    return Err(ExternalTextureValidationError::InvalidFenceDescriptor);
                }
                raw as u64
            }
            ExternalFenceKind::MetalSharedEvent
            | ExternalFenceKind::D3D12FenceNtHandle
            | ExternalFenceKind::DawnSharedFence => {
                if raw == 0 {
                    return Err(ExternalTextureValidationError::InvalidFenceDescriptor);
                }
                raw as u64
            }
        };
        Ok(Self {
            kind,
            raw_handle,
            last_wait_value: AtomicU64::new(0),
            last_signal_value: AtomicU64::new(0),
            wait_count: AtomicU64::new(0),
            signal_count: AtomicU64::new(0),
            disposed: AtomicBool::new(false),
        })
    }

    /// Synchronization fence kind.
    pub const fn kind(&self) -> ExternalFenceKind {
        self.kind
    }

    /// Native fence handle or `sync_fd`.
    pub const fn raw_handle(&self) -> u64 {
        self.raw_handle
    }

    /// Whether this semaphore has been disposed.
    pub fn is_disposed(&self) -> bool {
        self.disposed.load(Ordering::Acquire)
    }

    /// Builds an [`ExternalFenceDescriptor`] for a given timeline/event value.
    pub fn to_fence_descriptor(&self, signal_value: u64) -> Option<ExternalFenceDescriptor> {
        if self.is_disposed() {
            return None;
        }
        Some(ExternalFenceDescriptor {
            kind: self.kind,
            handle_or_fd: self.raw_handle,
            signal_value,
            timeout_ns: 0,
        })
    }

    /// Records a wait operation on this semaphore.
    pub fn record_wait(&self, value: u64) -> Result<ExternalFenceDescriptor, &'static str> {
        let Some(desc) = self.to_fence_descriptor(value) else {
            return Err("imported semaphore has been disposed");
        };
        self.last_wait_value.store(value, Ordering::Release);
        self.wait_count.fetch_add(1, Ordering::AcqRel);
        Ok(desc)
    }

    /// Records a signal operation on this semaphore.
    pub fn record_signal(&self, value: u64) -> Result<ExternalFenceDescriptor, &'static str> {
        let Some(desc) = self.to_fence_descriptor(value) else {
            return Err("imported semaphore has been disposed");
        };
        self.last_signal_value.store(value, Ordering::Release);
        self.signal_count.fetch_add(1, Ordering::AcqRel);
        Ok(desc)
    }

    /// Last timeline/event value waited on.
    pub fn last_wait_value(&self) -> u64 {
        self.last_wait_value.load(Ordering::Acquire)
    }

    /// Last timeline/event value signaled.
    pub fn last_signal_value(&self) -> u64 {
        self.last_signal_value.load(Ordering::Acquire)
    }

    /// Total recorded wait operations.
    pub fn wait_count(&self) -> u64 {
        self.wait_count.load(Ordering::Acquire)
    }

    /// Total recorded signal operations.
    pub fn signal_count(&self) -> u64 {
        self.signal_count.load(Ordering::Acquire)
    }
}

impl IPlatformRenderInterfaceImportedObject for ProGpuRustImportedSemaphore {
    fn dispose(&self) {
        self.disposed.store(true, Ordering::Release);
    }
}

impl IPlatformRenderInterfaceImportedSemaphore for ProGpuRustImportedSemaphore {
    fn as_any(&self) -> &dyn Any {
        self
    }
}

struct TrackedLease {
    bitmap: Arc<ProGpuRustSharedFrameBitmap>,
    retire_when_idle: bool,
}

/// Imported external GPU image managed by [`ProGpuRustExternalObjectsFeature`].
pub struct ProGpuRustImportedImage {
    generation: u64,
    descriptor: Result<ExternalTextureLeaseDescriptor, ExternalTextureValidationError>,
    properties: PlatformGraphicsExternalImageProperties,
    same_device_views: Option<Arc<ProGpuRustSameDeviceTexture>>,
    active_leases: Arc<Mutex<Vec<TrackedLease>>>,
    bitmap: Mutex<Option<Arc<ProGpuRustSharedFrameBitmap>>>,
    disposed: AtomicBool,
}

impl ProGpuRustImportedImage {
    fn from_handle(
        generation: u64,
        handle: Rc<dyn IPlatformHandle>,
        properties: PlatformGraphicsExternalImageProperties,
        active_leases: Arc<Mutex<Vec<TrackedLease>>>,
    ) -> Self {
        let resource_id = next_resource_id();
        let same_device_views = handle
            .as_any()
            .downcast_ref::<ProGpuRustSameDeviceTextureHandle>()
            .map(|h| h.texture().clone());
        let descriptor =
            descriptor_from_platform_handle(handle.as_ref(), &properties, resource_id, generation);
        Self {
            generation,
            descriptor,
            properties,
            same_device_views,
            active_leases,
            bitmap: Mutex::new(None),
            disposed: AtomicBool::new(false),
        }
    }

    fn unavailable(generation: u64, active_leases: Arc<Mutex<Vec<TrackedLease>>>) -> Self {
        Self {
            generation,
            descriptor: Err(ExternalTextureValidationError::UnsupportedHandleKind),
            properties: PlatformGraphicsExternalImageProperties::default(),
            same_device_views: None,
            active_leases,
            bitmap: Mutex::new(None),
            disposed: AtomicBool::new(false),
        }
    }

    /// Validated [`ExternalTextureLeaseDescriptor`], if the platform handle passed validation.
    pub fn descriptor(
        &self,
    ) -> Result<ExternalTextureLeaseDescriptor, ExternalTextureValidationError> {
        self.descriptor
    }

    fn track_bitmap(&self, bitmap: &Arc<ProGpuRustSharedFrameBitmap>) {
        self.active_leases
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(TrackedLease {
                bitmap: bitmap.clone(),
                retire_when_idle: false,
            });
    }
}

impl IPlatformRenderInterfaceImportedObject for ProGpuRustImportedImage {
    fn dispose(&self) {
        self.disposed.store(true, Ordering::Release);
        if let Some(bitmap) = self.bitmap.lock().unwrap_or_else(|e| e.into_inner()).take() {
            bitmap.dispose();
        }
    }
}

impl IPlatformRenderInterfaceImportedImage for ProGpuRustImportedImage {
    fn acquire_shared_bitmap(&self, frame: FrameLease) -> Result<Arc<SharedBitmapImpl>, FrameError> {
        if self.disposed.load(Ordering::Acquire) {
            return Err(FrameError::StaleGeneration);
        }
        let m = frame.metadata();
        m.validate(MAX_EXTERNAL_FRAME_SIDE)?;
        if !frame.is_current() || m.device_generation != self.generation {
            return Err(FrameError::StaleGeneration);
        }
        if m.width as i32 != self.properties.width
            || m.height as i32 != self.properties.height
            || m.top_left_origin != self.properties.top_left_origin
        {
            return Err(FrameError::InvalidDimensions);
        }
        let mut desc = self.descriptor.map_err(|err| match err {
            ExternalTextureValidationError::InvalidDimensions
            | ExternalTextureValidationError::OddPlanarDimensions => FrameError::InvalidDimensions,
            ExternalTextureValidationError::UnsupportedPixelFormat
            | ExternalTextureValidationError::InvalidUnfilterablePlanarFlag => {
                FrameError::UnsupportedFormat
            }
            _ => FrameError::MissingImporter,
        })?;
        let expected_format = match m.format {
            FrameFormat::Rgba8 => ExternalPixelFormat::Rgba8,
            FrameFormat::Bgra8 => ExternalPixelFormat::Bgra8,
            FrameFormat::Nv12 => ExternalPixelFormat::Nv12,
            FrameFormat::P010 => ExternalPixelFormat::P010,
        };
        if desc.pixel_format != expected_format
            && !(desc.pixel_format == ExternalPixelFormat::Rgba16F
                && m.format == FrameFormat::Rgba8)
        {
            return Err(FrameError::UnsupportedFormat);
        }
        if m.alpha == FrameAlpha::Straight && !desc.pixel_format.is_planar() {
            return Err(FrameError::UnsupportedFormat);
        }
        desc.color_space = external_color_space_from_frame(m.color);
        desc.premultiplied_alpha = m.alpha != FrameAlpha::Straight;
        desc.origin_bottom_left = !m.top_left_origin;
        desc.rotation_quarter_turns = rotation_to_quarter_turns(m.rotation);
        desc.flip_x = m.mirrored;
        desc.validate().map_err(|_| FrameError::UnsupportedFormat)?;

        if let Some(existing) = self.bitmap.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            return Ok(existing.clone() as Arc<SharedBitmapImpl>);
        }

        frame.counters().gpu_import();
        let bitmap = Arc::new(
            ProGpuRustSharedFrameBitmap::new(desc, self.same_device_views.clone(), Some(frame))
                .map_err(|_| FrameError::MissingImporter)?,
        );
        self.track_bitmap(&bitmap);
        *self.bitmap.lock().unwrap_or_else(|e| e.into_inner()) = Some(bitmap.clone());
        Ok(bitmap as Arc<SharedBitmapImpl>)
    }

    fn snapshot_with_keyed_mutex(
        &self,
        acquire_index: u32,
        release_index: u32,
    ) -> Arc<SharedBitmapImpl> {
        let mut desc = self
            .descriptor
            .expect("snapshot_with_keyed_mutex requires a validated DXGI external texture handle");
        assert_eq!(
            desc.handle_kind,
            ExternalTextureHandleKind::DxgiSharedHandle,
            "snapshot_with_keyed_mutex is only valid for DXGI shared handles"
        );
        desc.uses_keyed_mutex = true;
        desc.acquire_key = u64::from(acquire_index);
        desc.release_key = u64::from(release_index);
        let fence = ExternalFenceDescriptor {
            kind: ExternalFenceKind::DxgiKeyedMutex,
            handle_or_fd: desc.primary_handle as u64,
            signal_value: u64::from(acquire_index),
            timeout_ns: 0,
        };
        desc.acquire_fence = fence;
        let bitmap = Arc::new(
            ProGpuRustSharedFrameBitmap::new(desc, self.same_device_views.clone(), None)
                .expect("validated DXGI keyed-mutex descriptor"),
        );
        let _ = bitmap.begin_gpu_access(fence);
        let _ = bitmap.end_gpu_access(next_external_submission());
        self.track_bitmap(&bitmap);
        bitmap
    }

    fn snapshot_with_semaphores(
        &self,
        wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
    ) -> Arc<SharedBitmapImpl> {
        self.try_snapshot_with_timeline_semaphores(wait_for_semaphore, 0, signal_semaphore, 0)
            .expect("snapshot_with_semaphores failed on disposed or invalid external image")
    }

    fn snapshot_with_timeline_semaphores(
        &self,
        wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        wait_for_value: u64,
        signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        signal_value: u64,
    ) -> Arc<SharedBitmapImpl> {
        self.try_snapshot_with_timeline_semaphores(
            wait_for_semaphore,
            wait_for_value,
            signal_semaphore,
            signal_value,
        )
        .expect("snapshot_with_timeline_semaphores failed on disposed or invalid external image")
    }

    fn try_snapshot_with_timeline_semaphores(
        &self,
        wait_for_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        wait_for_value: u64,
        signal_semaphore: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>,
        signal_value: u64,
    ) -> Result<Arc<SharedBitmapImpl>, PlatformGraphicsContextLostError> {
        if self.disposed.load(Ordering::Acquire) {
            return Err(PlatformGraphicsContextLostError);
        }
        let mut desc = self
            .descriptor
            .map_err(|_| PlatformGraphicsContextLostError)?;
        let wait_sem = wait_for_semaphore
            .as_any()
            .downcast_ref::<ProGpuRustImportedSemaphore>()
            .ok_or(PlatformGraphicsContextLostError)?;
        let signal_sem = signal_semaphore
            .as_any()
            .downcast_ref::<ProGpuRustImportedSemaphore>()
            .ok_or(PlatformGraphicsContextLostError)?;

        let wait_fence = wait_sem
            .record_wait(wait_for_value)
            .map_err(|_| PlatformGraphicsContextLostError)?;
        desc.acquire_fence = wait_fence;

        let bitmap = Arc::new(
            ProGpuRustSharedFrameBitmap::new(desc, self.same_device_views.clone(), None)
                .map_err(|_| PlatformGraphicsContextLostError)?,
        );
        bitmap
            .begin_gpu_access(wait_fence)
            .map_err(|_| PlatformGraphicsContextLostError)?;
        let submission = next_external_submission();
        bitmap
            .end_gpu_access(submission)
            .map_err(|_| PlatformGraphicsContextLostError)?;
        signal_sem
            .record_signal(signal_value)
            .map_err(|_| PlatformGraphicsContextLostError)?;
        self.track_bitmap(&bitmap);
        Ok(bitmap)
    }

    fn snapshot_with_automatic_sync(&self) -> Arc<SharedBitmapImpl> {
        let desc = self
            .descriptor
            .expect("snapshot_with_automatic_sync requires a validated external texture handle");
        let bitmap = Arc::new(
            ProGpuRustSharedFrameBitmap::new(desc, self.same_device_views.clone(), None)
                .expect("validated external texture descriptor"),
        );
        let _ = bitmap.begin_gpu_access(ExternalFenceDescriptor::default());
        let _ = bitmap.end_gpu_access(next_external_submission());
        self.track_bitmap(&bitmap);
        bitmap
    }
}

/// Pure-Rust ProGPU [`IExternalObjectsRenderInterfaceContextFeature`] backed by
/// [`ExternalTextureLeaseDescriptor`] and [`ExternalTextureLeaseTracker`].
pub struct ProGpuRustExternalObjectsFeature {
    gpu: Option<Rc<Gpu>>,
    generation: u64,
    completed_submission: AtomicU64,
    active_leases: Arc<Mutex<Vec<TrackedLease>>>,
}

impl ProGpuRustExternalObjectsFeature {
    /// Creates an external-objects interop feature bound to `gpu` and monotonic `generation`.
    pub(crate) fn new(gpu: Rc<Gpu>, generation: u64) -> Self {
        Self {
            gpu: Some(gpu),
            generation,
            completed_submission: AtomicU64::new(0),
            active_leases: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Creates a headless validation/tracking instance (used in unit tests without a GPU adapter).
    #[cfg(test)]
    pub(crate) fn new_headless(generation: u64) -> Self {
        Self {
            gpu: None,
            generation,
            completed_submission: AtomicU64::new(0),
            active_leases: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Registers a leased external bitmap for queue-submission retirement polling.
    pub fn track_lease(&self, bitmap: Arc<ProGpuRustSharedFrameBitmap>) {
        self.active_leases
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(TrackedLease {
                bitmap,
                retire_when_idle: true,
            });
    }

    /// Returns whether any tracked leases are currently registered.
    pub(crate) fn has_tracked_leases(&self) -> bool {
        !self
            .active_leases
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_empty()
    }

    /// Returns whether any tracked lease is disposed/dropped and still awaiting GPU retirement.
    pub(crate) fn has_pending_retirements(&self) -> bool {
        let leases = self.active_leases.lock().unwrap_or_else(|e| e.into_inner());
        leases.iter().any(|entry| {
            entry.retire_when_idle
                || entry.bitmap.is_disposed()
                || Arc::strong_count(&entry.bitmap) == 1
        })
    }

    /// Advances the completed queue submission counter and releases retired [`FrameLease`] owners.
    /// Returns `true` if any active leases still await GPU completion.
    pub fn poll_retired(&self, completed_submission_index: u64) -> bool {
        if let Some(gpu) = self.gpu.as_ref() {
            gpu.device().poll_nonblocking();
        }
        self.completed_submission
            .fetch_max(completed_submission_index, Ordering::AcqRel);
        let completed = self.completed_submission.load(Ordering::Acquire);
        let mut leases = self.active_leases.lock().unwrap_or_else(|e| e.into_inner());
        leases.retain(|entry| {
            let ready_to_retire = entry.retire_when_idle
                || entry.bitmap.is_disposed()
                || Arc::strong_count(&entry.bitmap) == 1;
            if ready_to_retire {
                !entry.bitmap.try_retire(completed)
            } else {
                true
            }
        });
        !leases.is_empty()
    }
}

impl IExternalObjectsRenderInterfaceContextFeature for ProGpuRustExternalObjectsFeature {
    fn shared_context_id(&self) -> Option<u64> {
        Some(self.generation)
    }

    fn shared_context_generation(&self) -> u64 {
        self.generation
    }

    fn supported_image_handle_types(&self) -> Vec<String> {
        // Advertise strictly the image handle types backed by an implemented GPU importer.
        vec![HandleTypes::SAME_DEVICE_WEBGPU_TEXTURE.to_string()]
    }

    fn supported_semaphore_types(&self) -> Vec<String> {
        let mut types = vec![SemaphoreTypes::DAWN_SHARED_FENCE.to_string()];
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        {
            types.push(SemaphoreTypes::METAL_SHARED_EVENT.to_string());
        }
        #[cfg(any(target_os = "linux", target_os = "android"))]
        {
            types.push(SemaphoreTypes::ANDROID_SYNC_FD.to_string());
        }
        #[cfg(windows)]
        {
            types.push(SemaphoreTypes::DIRECT3D12_FENCE_NT_HANDLE.to_string());
        }
        types
    }

    fn supported_dma_buf_formats(&self) -> Option<Vec<PlatformGraphicsDrmFormat>> {
        // Raw DMA-BUF fd -> wgpu::Texture import is not yet implemented on pure-Rust wgpu;
        // do not advertise unimplemented DRM formats.
        None
    }

    fn import_image(
        &self,
        handle: Rc<dyn IPlatformHandle>,
        properties: PlatformGraphicsExternalImageProperties,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
        Rc::new(ProGpuRustImportedImage::from_handle(
            self.generation,
            handle,
            properties,
            self.active_leases.clone(),
        ))
    }

    fn import_shared_image(
        &self,
        _image: Arc<dyn ICompositionImportableSharedGpuContextImage>,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedImage> {
        Rc::new(ProGpuRustImportedImage::unavailable(
            self.generation,
            self.active_leases.clone(),
        ))
    }

    fn import_semaphore(
        &self,
        handle: Rc<dyn IPlatformHandle>,
    ) -> Rc<dyn IPlatformRenderInterfaceImportedSemaphore> {
        let sem = ProGpuRustImportedSemaphore::from_handle(handle.as_ref()).unwrap_or_else(|_| {
            ProGpuRustImportedSemaphore {
                kind: ExternalFenceKind::None,
                raw_handle: 0,
                last_wait_value: AtomicU64::new(0),
                last_signal_value: AtomicU64::new(0),
                wait_count: AtomicU64::new(0),
                signal_count: AtomicU64::new(0),
                disposed: AtomicBool::new(true),
            }
        });
        Rc::new(sem)
    }

    fn get_synchronization_capabilities(
        &self,
        image_handle_type: &str,
    ) -> CompositionGpuImportedImageSynchronizationCapabilities {
        match image_handle_type {
            HandleTypes::SAME_DEVICE_WEBGPU_TEXTURE => {
                CompositionGpuImportedImageSynchronizationCapabilities::AUTOMATIC
            }
            _ => CompositionGpuImportedImageSynchronizationCapabilities::empty(),
        }
    }

    fn device_uuid(&self) -> Option<Vec<u8>> {
        None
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
    use std::time::Duration;

    fn test_frame(
        width: u32,
        height: u32,
        format: FrameFormat,
        color: FrameColor,
        generation: u64,
    ) -> FrameLease {
        let budget = FrameBudget::new(FrameBudgetLimits::default());
        let bytes = u64::from(width) * u64::from(height) * 4;
        let metadata = FrameMetadata {
            identity: FrameIdentity {
                source: 7,
                generation: 1,
                sequence: 1,
            },
            width,
            height,
            visible: FrameRegion {
                x: 0,
                y: 0,
                width,
                height,
            },
            format,
            color,
            alpha: if matches!(format, FrameFormat::Nv12 | FrameFormat::P010) {
                FrameAlpha::Opaque
            } else {
                FrameAlpha::Premultiplied
            },
            rotation: FrameRotation::None,
            mirrored: false,
            top_left_origin: true,
            timestamp: Duration::ZERO,
            device: None,
            device_generation: generation,
            planes: vec![FramePlane {
                offset: 0,
                stride: u64::from(width) * 4,
                length: bytes,
            }],
            retained_bytes: bytes,
        };
        budget.lease(metadata, ()).expect("frame lease")
    }

    #[test]
    fn validates_all_platform_handle_kinds_and_dmabuf_p010() {
        let base_props = PlatformGraphicsExternalImageProperties {
            width: 1920,
            height: 1080,
            format: PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm,
            top_left_origin: true,
            ..Default::default()
        };

        // IOSurface
        let ios = PlatformHandle::new(0x1001, Some(HandleTypes::IO_SURFACE_REF));
        let ios_desc = descriptor_from_platform_handle(&ios, &base_props, 10, 1).unwrap();
        assert_eq!(ios_desc.handle_kind, ExternalTextureHandleKind::IOSurface);
        assert_eq!(ios_desc.pixel_format, ExternalPixelFormat::Bgra8);

        // DMA-BUF P010 dual-plane
        let dmabuf = PlatformHandle::new(14, Some(HandleTypes::DMA_BUF_FILE_DESCRIPTOR));
        let p010_props = PlatformGraphicsExternalImageProperties {
            width: 3840,
            height: 2160,
            format: PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm,
            top_left_origin: true,
            dma_buf_properties: Some(PlatformGraphicsExternalImageDmaBufProperties {
                drm_format: drm_fourcc::P010,
                drm_modifier: 0,
                plane_count: 2,
                plane_fds: Some(vec![14, 14]),
                plane_strides: Some(vec![7680, 7680]),
                plane_offsets: Some(vec![0, 7680 * 2160]),
            }),
            ..Default::default()
        };
        let p010_desc = descriptor_from_platform_handle(&dmabuf, &p010_props, 11, 2).unwrap();
        assert_eq!(p010_desc.handle_kind, ExternalTextureHandleKind::DmaBuf);
        assert_eq!(p010_desc.pixel_format, ExternalPixelFormat::P010);
        assert_eq!(p010_desc.plane_count, 2);

        // AHardwareBuffer
        let ahb = PlatformHandle::new(0x2002, Some(HandleTypes::ANDROID_HARDWARE_BUFFER));
        let ahb_desc = descriptor_from_platform_handle(&ahb, &base_props, 12, 1).unwrap();
        assert_eq!(
            ahb_desc.handle_kind,
            ExternalTextureHandleKind::AHardwareBuffer
        );

        // DXGI Shared Handle
        let dxgi = PlatformHandle::new(0x3003, Some(HandleTypes::D3D11_TEXTURE_NT_HANDLE));
        let dxgi_desc = descriptor_from_platform_handle(&dxgi, &base_props, 13, 1).unwrap();
        assert_eq!(
            dxgi_desc.handle_kind,
            ExternalTextureHandleKind::DxgiSharedHandle
        );

        // Dawn SharedTextureMemory
        let dawn = PlatformHandle::new(0x4004, Some(HandleTypes::DAWN_SHARED_TEXTURE_MEMORY));
        let dawn_desc = descriptor_from_platform_handle(&dawn, &base_props, 14, 1).unwrap();
        assert_eq!(
            dawn_desc.handle_kind,
            ExternalTextureHandleKind::DawnSharedMemory
        );

        // Null handle fails closed
        let null_ios = PlatformHandle::new(0, Some(HandleTypes::IO_SURFACE_REF));
        assert_eq!(
            descriptor_from_platform_handle(&null_ios, &base_props, 15, 1),
            Err(ExternalTextureValidationError::MissingPrimaryHandle)
        );
    }

    #[test]
    fn shared_frame_bitmap_forbids_cpu_readback_and_retires_after_submission() {
        let feature = ProGpuRustExternalObjectsFeature::new_headless(5);
        assert!(feature
            .supported_image_handle_types()
            .iter()
            .any(|t| t == HandleTypes::SAME_DEVICE_WEBGPU_TEXTURE));
        assert!(feature
            .supported_semaphore_types()
            .iter()
            .any(|t| t == SemaphoreTypes::DAWN_SHARED_FENCE));

        let handle: Rc<dyn IPlatformHandle> =
            Rc::new(PlatformHandle::new(0x5555, Some(HandleTypes::DAWN_SHARED_TEXTURE_MEMORY)));
        let props = PlatformGraphicsExternalImageProperties {
            width: 1280,
            height: 720,
            format: PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm,
            top_left_origin: true,
            ..Default::default()
        };
        let imported = feature.import_image(handle, props);
        let frame = test_frame(1280, 720, FrameFormat::Rgba8, FrameColor::Srgb, 5);
        let bitmap = imported
            .acquire_shared_bitmap(frame)
            .expect("zero-copy shared bitmap");

        // Zero CPU readback invariant preserved!
        let mut sink = Vec::new();
        let err = bitmap
            .save(
                &mut sink,
                &BitmapEncoderOptions::Png(
                    ferroui_rendering_contracts::media::imaging::PngBitmapEncoderOptions::default(),
                ),
            )
            .expect_err("CPU readback must be forbidden");
        assert_eq!(err.kind(), io::ErrorKind::Unsupported);
        assert!(sink.is_empty());

        // Lease tracker retains FrameLease until GPU submission retires.
        let concrete = bitmap
            .as_any()
            .downcast_ref::<ProGpuRustSharedFrameBitmap>()
            .expect("ProGpuRustSharedFrameBitmap");
        assert!(concrete.has_retained_frame());
        concrete
            .begin_gpu_access(ExternalFenceDescriptor {
                kind: ExternalFenceKind::DawnSharedFence,
                handle_or_fd: 0x9001,
                signal_value: 3,
                timeout_ns: 0,
            })
            .expect("begin_gpu_access");
        assert!(!concrete.try_retire(99));
        assert!(concrete.has_retained_frame());
        concrete.end_gpu_access(10).expect("end_gpu_access");
        assert!(!concrete.try_retire(9));
        assert!(concrete.has_retained_frame());
        assert!(concrete.try_retire(10));
        assert!(!concrete.has_retained_frame());
    }

    #[test]
    fn timeline_semaphore_snapshot_tracks_wait_and_signal_values() {
        let feature = ProGpuRustExternalObjectsFeature::new_headless(9);
        let img = feature.import_image(
            Rc::new(PlatformHandle::new(
                0xCAFE,
                Some(HandleTypes::DAWN_SHARED_TEXTURE_MEMORY),
            )),
            PlatformGraphicsExternalImageProperties {
                width: 640,
                height: 360,
                format: PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm,
                top_left_origin: true,
                ..Default::default()
            },
        );
        let wait_sem = feature.import_semaphore(Rc::new(PlatformHandle::new(
            0x7001,
            Some(SemaphoreTypes::DAWN_SHARED_FENCE),
        )));
        let signal_sem = feature.import_semaphore(Rc::new(PlatformHandle::new(
            0x7002,
            Some(SemaphoreTypes::DAWN_SHARED_FENCE),
        )));

        let snap = img
            .try_snapshot_with_timeline_semaphores(&wait_sem, 11, &signal_sem, 12)
            .expect("timeline snapshot");
        assert_eq!(snap.pixel_size(), PixelSize::new(640, 360));

        let wait_concrete = wait_sem
            .as_any()
            .downcast_ref::<ProGpuRustImportedSemaphore>()
            .unwrap();
        let signal_concrete = signal_sem
            .as_any()
            .downcast_ref::<ProGpuRustImportedSemaphore>()
            .unwrap();
        assert_eq!(wait_concrete.wait_count(), 1);
        assert_eq!(wait_concrete.last_wait_value(), 11);
        assert_eq!(signal_concrete.signal_count(), 1);
        assert_eq!(signal_concrete.last_signal_value(), 12);

        img.dispose();
        assert!(img
            .try_snapshot_with_timeline_semaphores(&wait_sem, 13, &signal_sem, 14)
            .is_err());
    }

    #[test]
    fn supported_handle_types_and_capabilities_match_implemented_importers() {
        let feature = ProGpuRustExternalObjectsFeature::new_headless(11);
        assert_eq!(
            feature.supported_image_handle_types(),
            vec![HandleTypes::SAME_DEVICE_WEBGPU_TEXTURE.to_string()],
            "only actually implemented image importers may be advertised"
        );
        assert!(
            feature.supported_dma_buf_formats().is_none(),
            "unimplemented DMA-BUF importer must not advertise DRM formats"
        );
        assert_eq!(
            feature.get_synchronization_capabilities(HandleTypes::SAME_DEVICE_WEBGPU_TEXTURE),
            CompositionGpuImportedImageSynchronizationCapabilities::AUTOMATIC
        );
        assert!(feature
            .get_synchronization_capabilities(HandleTypes::DMA_BUF_FILE_DESCRIPTOR)
            .is_empty());
        assert!(feature
            .get_synchronization_capabilities(HandleTypes::IO_SURFACE_REF)
            .is_empty());

        // Verify poll_retired retires disposed leases once their GPU submission completes.
        let img = feature.import_image(
            Rc::new(PlatformHandle::new(
                0xBEEF,
                Some(HandleTypes::DAWN_SHARED_TEXTURE_MEMORY),
            )),
            PlatformGraphicsExternalImageProperties {
                width: 64,
                height: 64,
                format: PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm,
                top_left_origin: true,
                ..Default::default()
            },
        );
        let frame = test_frame(64, 64, FrameFormat::Rgba8, FrameColor::Srgb, 11);
        let bmp = img.acquire_shared_bitmap(frame).expect("acquire");
        let concrete = bmp
            .as_any()
            .downcast_ref::<ProGpuRustSharedFrameBitmap>()
            .unwrap();
        concrete
            .begin_gpu_access(ExternalFenceDescriptor::default())
            .expect("begin");
        concrete.end_gpu_access(42).expect("end");
        bmp.dispose();
        assert!(
            concrete.has_retained_frame(),
            "disposing while GPU submission 42 is in flight must retain FrameLease"
        );
        assert!(feature.poll_retired(41), "submission 42 is still pending at 41");
        assert!(concrete.has_retained_frame());
        assert!(!feature.poll_retired(42), "submission 42 should retire and drain active leases");
        assert!(!concrete.has_retained_frame());
    }
}
