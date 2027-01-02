//! Renderer-neutral WebGPU / ProGPU zero-copy [`TextureRenderer`] adapter.
//!
//! Allows custom WebGPU / ProGPU renderers (3D viewports, CAD engines, media filters, shader
//! pipelines) to lease GPU textures zero-copy into [`TextureRendererHost`] and
//! [`CompositionDrawingSurface`] with strict `FrameError::CpuTransferForbidden` guarantees
//! and deterministic [`GpuCompletion`] retirement.

use crate::frames::{
    DeviceIdentity, FrameAlpha, FrameBudget, FrameColor, FrameError, FrameFormat, FrameIdentity,
    FrameLease, FrameMetadata, FramePlane, FrameRegion, FrameRotation, GpuCompletion,
    HdrMasteringMetadata,
};
use crate::{MediaError, MediaErrorKind, MediaFuture, RendererViewport, TextureRenderer};
use ferroui_graphics_contracts::platform::{
    KnownPlatformGraphicsExternalImageHandleTypes as HandleTypes, LeasedPlatformHandle,
    PlatformGraphicsExternalImageDmaBufProperties, PlatformGraphicsExternalImageFormat,
    PlatformGraphicsExternalImageProperties,
};
use std::any::Any;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

const DRM_FORMAT_ABGR8888: u32 = 0x3432_4241;
const DRM_FORMAT_ARGB8888: u32 = 0x3432_5241;
const DRM_FORMAT_NV12: u32 = 0x3231_564e;
const DRM_FORMAT_P010: u32 = 0x3031_3050;

fn unsupported(message: impl Into<String>) -> MediaError {
    MediaError::new(MediaErrorKind::Unsupported, message)
}

/// Default maximum texture dimension admitted by [`WebGpuTextureRenderer`].
pub const DEFAULT_WEBGPU_RENDERER_MAX_DIMENSION: u32 = 8192;

/// Native external handle and GPU resource pin produced by a custom WebGPU / ProGPU renderer.
pub struct WebGpuExternalHandle {
    /// Canonical FerroUI external-image handle type (e.g.
    /// `KnownPlatformGraphicsExternalImageHandleTypes::SAME_DEVICE_WEBGPU_TEXTURE`,
    /// `IO_SURFACE_REF`, `DMA_BUF_FILE_DESCRIPTOR`, `ANDROID_HARDWARE_BUFFER`,
    /// `D3D11_TEXTURE_NT_HANDLE`, `DAWN_SHARED_TEXTURE_MEMORY`, or `BROWSER_TRANSFERRED_FRAME`).
    pub handle_type: &'static str,
    /// Primary GPU handle (`WGPUTextureView`, `IOSurfaceRef`, DMA-BUF fd, `AHardwareBuffer*`,
    /// DXGI shared `HANDLE`, `WGPUSharedTextureMemory`, or Browser `VideoFrame` ID).
    pub primary_handle: isize,
    /// Optional secondary/chroma plane handle or `WGPUTextureView` for planar `NV12` / `P010`.
    pub secondary_handle: Option<isize>,
    /// True if native texel `(0, 0)` is top-left; false if bottom-left.
    pub top_left_origin: bool,
    /// Primary plane row stride in bytes (`0` defaults to tight packed width).
    pub stride_bytes: u64,
    /// Optional chroma plane row stride in bytes for `NV12` / `P010`.
    pub chroma_stride_bytes: Option<u64>,
    /// Actual retained native GPU allocation size in bytes (`0` defaults to minimum tight plane size).
    pub retained_bytes: u64,
    /// Opaque GPU resource pin kept alive inside the [`FrameLease`] until GPU reads retire.
    pub resource: Arc<dyn Any + Send + Sync>,
}

/// Immutable output descriptor returned by a [`WebGpuTextureRender`] implementation.
pub struct WebGpuRenderedFrame {
    pub handle: WebGpuExternalHandle,
    pub format: FrameFormat,
    pub color: FrameColor,
    pub alpha: FrameAlpha,
    pub rotation: FrameRotation,
    pub mirrored: bool,
    pub timestamp: Duration,
    pub hdr_mastering: Option<HdrMasteringMetadata>,
}

impl WebGpuRenderedFrame {
    /// Convenience builder for a standard top-left premultiplied sRGB same-device WebGPU texture.
    pub fn same_device_rgba8(
        texture_view_handle: isize,
        resource: Arc<dyn Any + Send + Sync>,
    ) -> Self {
        Self {
            handle: WebGpuExternalHandle {
                handle_type: HandleTypes::SAME_DEVICE_WEBGPU_TEXTURE,
                primary_handle: texture_view_handle,
                secondary_handle: None,
                top_left_origin: true,
                stride_bytes: 0,
                chroma_stride_bytes: None,
                retained_bytes: 0,
                resource,
            },
            format: FrameFormat::Rgba8,
            color: FrameColor::Srgb,
            alpha: FrameAlpha::Premultiplied,
            rotation: FrameRotation::None,
            mirrored: false,
            timestamp: Duration::ZERO,
            hdr_mastering: None,
        }
    }
}

/// Typed resource stored inside a [`FrameLease`] produced by [`WebGpuTextureRenderer`].
///
/// Downstream importers (`CompositionDrawingSurface`, ProGPU, ProGPU.Rust) downcast
/// `frame.resource::<WebGpuLeasedTexture>()` (or call [`Self::from_frame`]) to construct
/// [`LeasedPlatformHandle`] and [`PlatformGraphicsExternalImageProperties`] without CPU copies.
pub struct WebGpuLeasedTexture {
    handle_type: &'static str,
    primary_handle: isize,
    secondary_handle: Option<isize>,
    top_left_origin: bool,
    stride_bytes: u64,
    chroma_stride_bytes: Option<u64>,
    device_generation: u64,
    hdr_mastering: Option<HdrMasteringMetadata>,
    owner: Arc<dyn Any + Send + Sync>,
    active_leases: Arc<AtomicUsize>,
}

impl Drop for WebGpuLeasedTexture {
    fn drop(&mut self) {
        self.active_leases.fetch_sub(1, Ordering::AcqRel);
    }
}

impl WebGpuLeasedTexture {
    /// Extracts the [`WebGpuLeasedTexture`] stored inside `frame`, if present.
    pub fn from_frame(frame: &FrameLease) -> Option<&Self> {
        frame.resource::<Self>()
    }

    /// Canonical FerroUI external-image handle type string.
    pub const fn handle_type(&self) -> &'static str {
        self.handle_type
    }

    /// Primary native GPU handle.
    pub const fn primary_handle(&self) -> isize {
        self.primary_handle
    }

    /// Full lossless 64-bit bit pattern of the primary native GPU handle.
    pub const fn primary_handle_u64(&self) -> u64 {
        self.primary_handle as u64
    }

    /// Optional secondary/chroma GPU handle for planar `NV12` / `P010` outputs.
    pub const fn secondary_handle(&self) -> Option<isize> {
        self.secondary_handle
    }

    /// Full lossless 64-bit bit pattern of the secondary/chroma GPU handle, if present.
    pub const fn secondary_handle_u64(&self) -> Option<u64> {
        match self.secondary_handle {
            Some(handle) => Some(handle as u64),
            None => None,
        }
    }

    /// True if native texel `(0, 0)` is top-left; false if bottom-left.
    pub const fn top_left_origin(&self) -> bool {
        self.top_left_origin
    }

    /// Primary plane row stride in bytes.
    pub const fn stride_bytes(&self) -> u64 {
        self.stride_bytes
    }

    /// Optional chroma plane row stride in bytes for planar `NV12` / `P010`.
    pub const fn chroma_stride_bytes(&self) -> Option<u64> {
        self.chroma_stride_bytes
    }

    /// Admitted device generation when this texture was leased.
    pub const fn device_generation(&self) -> u64 {
        self.device_generation
    }

    /// Optional HDR10 static mastering metadata (`MaxCLL` / `MaxFALL`).
    pub const fn hdr_mastering(&self) -> Option<HdrMasteringMetadata> {
        self.hdr_mastering
    }

    /// Borrows the retained producer GPU resource owner.
    pub fn owner(&self) -> &Arc<dyn Any + Send + Sync> {
        &self.owner
    }

    /// Builds a zero-copy [`LeasedPlatformHandle`] pinning `frame` so the backing GPU resource
    /// outlives import and consumption by `ICompositionGpuInterop` / `FerroUI.Render`.
    pub fn to_leased_platform_handle(frame: &FrameLease) -> Result<LeasedPlatformHandle, FrameError> {
        if !frame.is_current() {
            return Err(FrameError::StaleGeneration);
        }
        let leased = Self::from_frame(frame).ok_or(FrameError::MissingImporter)?;
        Ok(LeasedPlatformHandle::new(
            leased.primary_handle,
            Some(leased.handle_type),
            frame.clone(),
        ))
    }

    /// Builds [`PlatformGraphicsExternalImageProperties`] matching `frame`'s metadata and
    /// multi-plane strides/offsets without truncating 64-bit native handles into `i32`.
    pub fn to_external_image_properties(
        frame: &FrameLease,
    ) -> Result<PlatformGraphicsExternalImageProperties, FrameError> {
        if !frame.is_current() {
            return Err(FrameError::StaleGeneration);
        }
        let leased = Self::from_frame(frame).ok_or(FrameError::MissingImporter)?;
        let meta = frame.metadata();
        let format = match meta.format {
            FrameFormat::Bgra8 => PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm,
            FrameFormat::Rgba8 | FrameFormat::Nv12 | FrameFormat::P010 => {
                PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm
            }
        };
        let dma_buf_properties = if leased.handle_type == HandleTypes::DMA_BUF_FILE_DESCRIPTOR
            || matches!(meta.format, FrameFormat::Nv12 | FrameFormat::P010)
        {
            let drm_format = match meta.format {
                FrameFormat::Rgba8 => DRM_FORMAT_ABGR8888,
                FrameFormat::Bgra8 => DRM_FORMAT_ARGB8888,
                FrameFormat::Nv12 => DRM_FORMAT_NV12,
                FrameFormat::P010 => DRM_FORMAT_P010,
            };
            let plane_fds = if leased.handle_type == HandleTypes::DMA_BUF_FILE_DESCRIPTOR {
                let fd0 = i32::try_from(leased.primary_handle).unwrap_or(-1);
                if meta.planes.len() >= 2 {
                    let fd1 = leased
                        .secondary_handle
                        .and_then(|h| i32::try_from(h).ok())
                        .unwrap_or(fd0);
                    Some(vec![fd0, fd1])
                } else {
                    Some(vec![fd0])
                }
            } else {
                None
            };
            let plane_strides: Vec<u32> = meta.planes.iter().map(|p| p.stride as u32).collect();
            let plane_offsets: Vec<u32> = meta.planes.iter().map(|p| p.offset as u32).collect();
            Some(PlatformGraphicsExternalImageDmaBufProperties {
                drm_format,
                drm_modifier: 0,
                plane_count: meta.planes.len() as i32,
                plane_fds,
                plane_strides: Some(plane_strides),
                plane_offsets: Some(plane_offsets),
            })
        } else {
            None
        };
        Ok(PlatformGraphicsExternalImageProperties {
            width: meta.width as i32,
            height: meta.height as i32,
            format,
            memory_size: meta.retained_bytes,
            memory_offset: meta.planes.first().map(|p| p.offset).unwrap_or(0),
            top_left_origin: leased.top_left_origin,
            vulkan_properties: None,
            dma_buf_properties,
        })
    }
}

/// Borrowed per-frame encoding context passed to [`WebGpuTextureRender::render_frame`].
pub struct WebGpuRenderContext<'a> {
    viewport: RendererViewport,
    device: &'a DeviceIdentity,
    device_generation: u64,
    completion: &'a GpuCompletion,
    inputs: &'a [FrameLease],
}

impl<'a> WebGpuRenderContext<'a> {
    /// Target viewport pixel dimensions and renderer generation.
    pub const fn viewport(&self) -> RendererViewport {
        self.viewport
    }

    /// Admitted GPU device identity matching the compositor interop context.
    pub const fn device(&self) -> &DeviceIdentity {
        self.device
    }

    /// Admitted GPU graphics-resource generation.
    pub const fn device_generation(&self) -> u64 {
        self.device_generation
    }

    /// GPU completion token to signal strictly after actual GPU submission finishes.
    pub const fn completion(&self) -> &GpuCompletion {
        self.completion
    }

    /// Input frames validated against the active device and retained by the host.
    pub const fn inputs(&self) -> &'a [FrameLease] {
        self.inputs
    }

    /// Borrows the [`WebGpuLeasedTexture`] of input `index` for chained zero-copy GPU pipelines.
    pub fn input_leased_texture(&self, index: usize) -> Option<&WebGpuLeasedTexture> {
        self.inputs.get(index).and_then(WebGpuLeasedTexture::from_frame)
    }

    /// Validates an input [`FrameLease`] against this device/generation and retains it on
    /// [`completion`](Self::completion) so it cannot be recycled while GPU reads are in flight.
    pub fn retain_input(&self, frame: &FrameLease) -> Result<(), MediaError> {
        if !frame.is_current() {
            return Err(MediaError::cancelled());
        }
        if frame.metadata().device.as_ref() != Some(self.device)
            || frame.metadata().device_generation != self.device_generation
        {
            return Err(unsupported("Incompatible or retired WebGPU renderer input"));
        }
        self.completion
            .retain(frame.clone())
            .map_err(|error| unsupported(error.to_string()))
    }

    /// Returns the canonical error when a caller attempts forbidden CPU pixel readback.
    pub fn forbid_cpu_readback(&self) -> MediaError {
        unsupported(FrameError::CpuTransferForbidden.to_string())
    }
}

/// Client-owned WebGPU / ProGPU rendering callback plugged into [`WebGpuTextureRenderer`].
///
/// Implementations must encode directly on the admitted GPU device, never read pixels back to
/// the CPU, and signal `context.completion().complete()` only after GPU submission completes
/// (or mark it indeterminate if completion becomes unknown).
pub trait WebGpuTextureRender: Send + Sync {
    fn render_frame(&self, context: &WebGpuRenderContext<'_>) -> MediaFuture<WebGpuRenderedFrame>;
}

/// Configuration binding a [`WebGpuTextureRenderer`] to a compositor interop device/generation.
#[derive(Clone)]
pub struct WebGpuTextureRendererConfig {
    pub device: DeviceIdentity,
    pub device_generation: u64,
    pub supported_handle_types: Vec<String>,
    pub budget: FrameBudget,
    pub source: u64,
    pub max_dimension: u32,
}

impl WebGpuTextureRendererConfig {
    /// Creates a configuration with default `max_dimension` (`8192`).
    pub fn new(
        device: DeviceIdentity,
        device_generation: u64,
        supported_handle_types: Vec<String>,
        budget: FrameBudget,
        source: u64,
    ) -> Self {
        Self {
            device,
            device_generation,
            supported_handle_types,
            budget,
            source,
            max_dimension: DEFAULT_WEBGPU_RENDERER_MAX_DIMENSION,
        }
    }
}

/// Zero-copy [`TextureRenderer`] implementation for custom WebGPU / ProGPU producers.
///
/// Bridges custom WebGPU/ProGPU rendering pipelines directly into [`TextureRendererHost`] and
/// [`CompositionDrawingSurface`] without any CPU pixel copy or `WriteableBitmap` staging.
pub struct WebGpuTextureRenderer {
    device: DeviceIdentity,
    device_generation: u64,
    supported_handle_types: Vec<String>,
    budget: FrameBudget,
    source: u64,
    max_dimension: u32,
    sequence: AtomicU64,
    active_leases: Arc<AtomicUsize>,
    client: Arc<dyn WebGpuTextureRender>,
}

impl WebGpuTextureRenderer {
    /// Creates a new [`WebGpuTextureRenderer`] if at least one supported zero-copy handle type
    /// is advertised by the compositor.
    pub fn new(
        config: WebGpuTextureRendererConfig,
        client: Arc<dyn WebGpuTextureRender>,
    ) -> Result<Self, MediaError> {
        if config.supported_handle_types.is_empty() {
            return Err(unsupported(
                "No admitted WebGPU external texture handle types for renderer",
            ));
        }
        if config.max_dimension == 0 {
            return Err(unsupported("WebGPU renderer max_dimension must be positive"));
        }
        Ok(Self {
            device: config.device,
            device_generation: config.device_generation,
            supported_handle_types: config.supported_handle_types,
            budget: config.budget,
            source: config.source,
            max_dimension: config.max_dimension,
            sequence: AtomicU64::new(1),
            active_leases: Arc::new(AtomicUsize::new(0)),
            client,
        })
    }

    /// Number of live [`WebGpuLeasedTexture`] leases currently retained across the mailbox and
    /// active GPU completions.
    pub fn active_lease_count(&self) -> usize {
        self.active_leases.load(Ordering::Acquire)
    }

    /// Admitted device identity.
    pub fn device(&self) -> &DeviceIdentity {
        &self.device
    }

    /// Admitted device generation.
    pub const fn device_generation(&self) -> u64 {
        self.device_generation
    }

    /// Advertised external-image handle types accepted from the client renderer.
    pub fn supported_handle_types(&self) -> &[String] {
        &self.supported_handle_types
    }

    fn next_sequence(&self) -> u64 {
        let mut current = self.sequence.load(Ordering::Acquire);
        loop {
            let next = current
                .checked_add(1)
                .expect("WebGPU renderer frame sequence exhausted");
            match self.sequence.compare_exchange_weak(
                current,
                next,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(previous) => return previous,
                Err(actual) => current = actual,
            }
        }
    }
}

struct PreSubmitCompletionGuard(Option<GpuCompletion>);

impl PreSubmitCompletionGuard {
    fn disarm(&mut self) {
        self.0.take();
    }
}

impl Drop for PreSubmitCompletionGuard {
    fn drop(&mut self) {
        if let Some(completion) = self.0.take() {
            completion.complete();
        }
    }
}

fn build_planes_and_bytes(
    width: u32,
    height: u32,
    format: FrameFormat,
    stride_bytes: u64,
    chroma_stride_bytes: Option<u64>,
    retained_bytes: u64,
) -> Result<(Vec<FramePlane>, u64), MediaError> {
    let w = u64::from(width);
    let h = u64::from(height);
    match format {
        FrameFormat::Rgba8 | FrameFormat::Bgra8 => {
            let min_stride = w.saturating_mul(4);
            let stride = if stride_bytes == 0 { min_stride } else { stride_bytes };
            if stride < min_stride {
                return Err(unsupported("WebGPU frame stride is smaller than row width"));
            }
            let length = stride.saturating_mul(h);
            let total = retained_bytes.max(length);
            Ok((vec![FramePlane { offset: 0, stride, length }], total))
        }
        FrameFormat::Nv12 => {
            if width < 2 || height < 2 || (width & 1) != 0 || (height & 1) != 0 {
                return Err(unsupported("NV12 WebGPU frame requires even dimensions >= 2"));
            }
            let y_stride = if stride_bytes == 0 { w } else { stride_bytes };
            let uv_stride = chroma_stride_bytes.unwrap_or(w);
            if y_stride < w || uv_stride < w {
                return Err(unsupported("NV12 plane stride is smaller than row width"));
            }
            let y_len = y_stride.saturating_mul(h);
            let uv_len = uv_stride.saturating_mul(h / 2);
            let total = retained_bytes.max(y_len.saturating_add(uv_len));
            Ok((
                vec![
                    FramePlane { offset: 0, stride: y_stride, length: y_len },
                    FramePlane { offset: y_len, stride: uv_stride, length: uv_len },
                ],
                total,
            ))
        }
        FrameFormat::P010 => {
            if width < 2 || height < 2 || (width & 1) != 0 || (height & 1) != 0 {
                return Err(unsupported("P010 WebGPU frame requires even dimensions >= 2"));
            }
            let min_stride = w.saturating_mul(2);
            let y_stride = if stride_bytes == 0 { min_stride } else { stride_bytes };
            let uv_stride = chroma_stride_bytes.unwrap_or(min_stride);
            if y_stride < min_stride || uv_stride < min_stride {
                return Err(unsupported("P010 plane stride is smaller than row width"));
            }
            let y_len = y_stride.saturating_mul(h);
            let uv_len = uv_stride.saturating_mul(h / 2);
            let total = retained_bytes.max(y_len.saturating_add(uv_len));
            Ok((
                vec![
                    FramePlane { offset: 0, stride: y_stride, length: y_len },
                    FramePlane { offset: y_len, stride: uv_stride, length: uv_len },
                ],
                total,
            ))
        }
    }
}

impl TextureRenderer for WebGpuTextureRenderer {
    fn render(
        &self,
        viewport: RendererViewport,
        inputs: Vec<FrameLease>,
        completion: GpuCompletion,
    ) -> MediaFuture<FrameLease> {
        let mut pre_submit = PreSubmitCompletionGuard(Some(completion.clone()));

        if self.budget.quarantined_reads() > 0 {
            return Box::pin(async move {
                let _guard = pre_submit;
                Err(unsupported("WebGPU renderer GPU completion is indeterminate"))
            });
        }
        if viewport.width == 0
            || viewport.height == 0
            || viewport.width > self.max_dimension
            || viewport.height > self.max_dimension
        {
            return Box::pin(async move {
                let _guard = pre_submit;
                Err(unsupported("WebGPU renderer viewport dimensions out of range"))
            });
        }
        if inputs.iter().any(|input| !input.is_current()) {
            return Box::pin(async move {
                let _guard = pre_submit;
                Err(MediaError::cancelled())
            });
        }
        if inputs.iter().any(|input| {
            input.metadata().device.as_ref() != Some(&self.device)
                || input.metadata().device_generation != self.device_generation
        }) {
            return Box::pin(async move {
                let _guard = pre_submit;
                Err(unsupported("Incompatible or retired WebGPU renderer input"))
            });
        }

        let sequence = self.next_sequence();
        let device = self.device.clone();
        let device_generation = self.device_generation;
        let supported_handle_types = self.supported_handle_types.clone();
        let budget = self.budget.clone();
        let source = self.source;
        let max_dimension = self.max_dimension;
        let active_leases = self.active_leases.clone();
        let client = self.client.clone();

        // Client is invoked synchronously so GPU commands can be submitted immediately;
        // once `render_frame` begins, GPU work may be in flight so disarm pre-submit completion.
        let ctx = WebGpuRenderContext {
            viewport,
            device: &device,
            device_generation,
            completion: &completion,
            inputs: &inputs,
        };
        pre_submit.disarm();
        let pending = client.render_frame(&ctx);

        Box::pin(async move {
            let rendered = pending.await?;

            if !supported_handle_types
                .iter()
                .any(|supported| supported == rendered.handle.handle_type)
            {
                return Err(unsupported(format!(
                    "WebGPU handle type '{}' is not admitted by the compositor",
                    rendered.handle.handle_type
                )));
            }
            let handle_valid = if rendered.handle.handle_type == HandleTypes::DMA_BUF_FILE_DESCRIPTOR
            {
                rendered.handle.primary_handle >= 0
            } else {
                rendered.handle.primary_handle != 0
            };
            if !handle_valid {
                return Err(unsupported("WebGPU rendered frame returned an invalid GPU handle"));
            }
            if matches!(rendered.format, FrameFormat::Nv12 | FrameFormat::P010) {
                if rendered.color == FrameColor::Srgb {
                    return Err(unsupported(
                        "Planar NV12/P010 WebGPU frame cannot use sRGB color space",
                    ));
                }
                if rendered.handle.handle_type == HandleTypes::SAME_DEVICE_WEBGPU_TEXTURE
                    && rendered
                        .handle
                        .secondary_handle
                        .is_none_or(|handle| handle == 0)
                {
                    return Err(unsupported(
                        "Planar same-device WebGPU frame requires a non-zero chroma texture view",
                    ));
                }
            }
            if !matches!(rendered.alpha, FrameAlpha::Opaque | FrameAlpha::Premultiplied) {
                return Err(unsupported(
                    "WebGPU renderer output must be opaque or premultiplied alpha",
                ));
            }
            if rendered.color == FrameColor::Unsupported {
                return Err(unsupported("WebGPU renderer returned an unsupported color space"));
            }
            if let Some(mastering) = rendered.hdr_mastering {
                if !mastering.is_valid() {
                    return Err(unsupported("WebGPU renderer returned invalid HDR mastering metadata"));
                }
            }

            let (planes, retained_bytes) = build_planes_and_bytes(
                viewport.width,
                viewport.height,
                rendered.format,
                rendered.handle.stride_bytes,
                rendered.handle.chroma_stride_bytes,
                rendered.handle.retained_bytes,
            )?;
            let effective_stride = planes.first().map(|p| p.stride).unwrap_or(0);
            let effective_chroma_stride = planes.get(1).map(|p| p.stride);

            let metadata = FrameMetadata {
                identity: FrameIdentity {
                    source,
                    generation: viewport.generation,
                    sequence,
                },
                width: viewport.width,
                height: viewport.height,
                visible: FrameRegion {
                    x: 0,
                    y: 0,
                    width: viewport.width,
                    height: viewport.height,
                },
                format: rendered.format,
                color: rendered.color,
                alpha: rendered.alpha,
                rotation: rendered.rotation,
                mirrored: rendered.mirrored,
                top_left_origin: rendered.handle.top_left_origin,
                timestamp: rendered.timestamp,
                device: Some(device),
                device_generation,
                planes,
                retained_bytes,
            };
            metadata
                .validate(max_dimension)
                .map_err(|error| unsupported(error.to_string()))?;

            let reservation = budget.reserve(metadata).map_err(|error| {
                if error == FrameError::BudgetExceeded {
                    MediaError::cancelled()
                } else {
                    unsupported(error.to_string())
                }
            })?;

            active_leases.fetch_add(1, Ordering::AcqRel);
            let leased = WebGpuLeasedTexture {
                handle_type: rendered.handle.handle_type,
                primary_handle: rendered.handle.primary_handle,
                secondary_handle: rendered.handle.secondary_handle,
                top_left_origin: rendered.handle.top_left_origin,
                stride_bytes: effective_stride,
                chroma_stride_bytes: effective_chroma_stride,
                device_generation,
                hdr_mastering: rendered.hdr_mastering,
                owner: rendered.handle.resource,
                active_leases,
            };
            let frame = reservation.lease(leased);

            match completion.retain(frame.clone()) {
                Ok(()) | Err(FrameError::CompletionAlreadySignaled) => {}
                Err(error) => {
                    return Err(MediaError::new(
                        MediaErrorKind::NativeFailure,
                        error.to_string(),
                    ));
                }
            }

            Ok(frame)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frames::{FrameBudgetLimits, GpuCompletionStatus};
    use crate::TextureRendererHost;
    use std::future::Future;
    use std::pin::Pin;
    use std::rc::Rc;
    use std::sync::atomic::AtomicUsize;
    use std::sync::Mutex;
    use std::task::{Context, Poll, Wake, Waker};

    struct NoopWaker;
    impl Wake for NoopWaker {
        fn wake(self: Arc<Self>) {}
    }

    fn poll_once<T>(future: &mut Pin<Box<dyn Future<Output = T>>>) -> Poll<T> {
        let waker = Waker::from(Arc::new(NoopWaker));
        future.as_mut().poll(&mut Context::from_waker(&waker))
    }

    struct DropPin(Arc<AtomicUsize>);
    impl Drop for DropPin {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    struct MockWebGpuClient {
        handle_type: &'static str,
        primary: isize,
        secondary: Option<isize>,
        format: FrameFormat,
        color: FrameColor,
        alpha: FrameAlpha,
        hdr_mastering: Option<HdrMasteringMetadata>,
        completions: Mutex<Vec<GpuCompletion>>,
        drops: Arc<AtomicUsize>,
    }

    impl WebGpuTextureRender for MockWebGpuClient {
        fn render_frame(&self, context: &WebGpuRenderContext<'_>) -> MediaFuture<WebGpuRenderedFrame> {
            self.completions
                .lock()
                .unwrap()
                .push(context.completion().clone());
            let frame = WebGpuRenderedFrame {
                handle: WebGpuExternalHandle {
                    handle_type: self.handle_type,
                    primary_handle: self.primary,
                    secondary_handle: self.secondary,
                    top_left_origin: true,
                    stride_bytes: 0,
                    chroma_stride_bytes: None,
                    retained_bytes: 0,
                    resource: Arc::new(DropPin(self.drops.clone())),
                },
                format: self.format,
                color: self.color,
                alpha: self.alpha,
                rotation: FrameRotation::None,
                mirrored: false,
                timestamp: Duration::from_millis(16),
                hdr_mastering: self.hdr_mastering,
            };
            Box::pin(async move { Ok(frame) })
        }
    }

    #[test]
    fn webgpu_texture_renderer_leases_same_device_rgba8_and_retires_after_gpu_completion() {
        let budget = FrameBudget::new(FrameBudgetLimits::default());
        let drops = Arc::new(AtomicUsize::new(0));
        let client = Arc::new(MockWebGpuClient {
            handle_type: HandleTypes::SAME_DEVICE_WEBGPU_TEXTURE,
            primary: 0xDEAD_BEEF,
            secondary: None,
            format: FrameFormat::Rgba8,
            color: FrameColor::Srgb,
            alpha: FrameAlpha::Premultiplied,
            hdr_mastering: None,
            completions: Mutex::new(Vec::new()),
            drops: drops.clone(),
        });
        let config = WebGpuTextureRendererConfig::new(
            DeviceIdentity::Context(7),
            2,
            vec![HandleTypes::SAME_DEVICE_WEBGPU_TEXTURE.to_string()],
            budget.clone(),
            42,
        );
        let renderer = Rc::new(WebGpuTextureRenderer::new(config, client.clone()).unwrap());
        let host = TextureRendererHost::new(renderer, 42);
        host.resize(128.0, 64.0, 1.0, 8192).unwrap();
        host.set_active(true);

        let mut pending = host.render(vec![]).expect("render scheduled");
        assert!(poll_once(&mut pending).is_pending());
        assert_eq!(budget.usage().frames, 1);
        assert_eq!(drops.load(Ordering::SeqCst), 0);

        // Signal GPU completion -> mailbox publishes zero-copy leased texture
        let completion = client.completions.lock().unwrap()[0].clone();
        assert_eq!(completion.status(), GpuCompletionStatus::Pending);
        completion.complete();
        assert!(matches!(poll_once(&mut pending), Poll::Ready(Ok(()))));

        let published = host.output().latest().expect("frame published");
        let leased = published
            .resource::<WebGpuLeasedTexture>()
            .expect("WebGpuLeasedTexture stored");
        assert_eq!(leased.handle_type(), HandleTypes::SAME_DEVICE_WEBGPU_TEXTURE);
        assert_eq!(leased.primary_handle(), 0xDEAD_BEEF);
        assert_eq!(published.counters().snapshot().preview.attempts, 0);

        // Dropping published frame and clearing mailbox releases GPU owner pin
        drop(published);
        host.clear_output();
        assert_eq!(drops.load(Ordering::SeqCst), 1);
        assert_eq!(budget.usage().frames, 0);
    }

    #[test]
    fn webgpu_texture_renderer_supports_planar_p010_hdr_and_rejects_unadmitted_handles() {
        let budget = FrameBudget::new(FrameBudgetLimits::default());
        let drops = Arc::new(AtomicUsize::new(0));
        let client = Arc::new(MockWebGpuClient {
            handle_type: HandleTypes::SAME_DEVICE_WEBGPU_TEXTURE,
            primary: 0x1001,
            secondary: Some(0x1002),
            format: FrameFormat::P010,
            color: FrameColor::Bt2020PqLimited,
            alpha: FrameAlpha::Opaque,
            hdr_mastering: Some(HdrMasteringMetadata {
                max_cll_nits: 1000.0,
                max_fall_nits: 400.0,
            }),
            completions: Mutex::new(Vec::new()),
            drops: drops.clone(),
        });
        let config = WebGpuTextureRendererConfig::new(
            DeviceIdentity::Uuid(vec![1; 16]),
            5,
            vec![HandleTypes::SAME_DEVICE_WEBGPU_TEXTURE.to_string()],
            budget.clone(),
            99,
        );
        let renderer = Rc::new(WebGpuTextureRenderer::new(config, client.clone()).unwrap());
        let host = TextureRendererHost::new(renderer, 99);
        host.resize(1920.0, 1080.0, 1.0, 8192).unwrap();
        host.set_active(true);

        let mut pending = host.render(vec![]).expect("p010 render scheduled");
        assert!(poll_once(&mut pending).is_pending());
        client.completions.lock().unwrap()[0].complete();
        assert!(matches!(poll_once(&mut pending), Poll::Ready(Ok(()))));

        let frame = host.output().latest().expect("p010 published");
        assert_eq!(frame.metadata().format, FrameFormat::P010);
        assert_eq!(frame.metadata().color, FrameColor::Bt2020PqLimited);
        assert_eq!(frame.metadata().planes.len(), 2);
        let leased = frame.resource::<WebGpuLeasedTexture>().unwrap();
        assert_eq!(leased.secondary_handle(), Some(0x1002));
        assert_eq!(leased.hdr_mastering().unwrap().max_cll_nits, 1000.0);

        // Unadmitted handle type is rejected cleanly
        let bad_client = Arc::new(MockWebGpuClient {
            handle_type: HandleTypes::IO_SURFACE_REF,
            primary: 0x2001,
            secondary: None,
            format: FrameFormat::Bgra8,
            color: FrameColor::Srgb,
            alpha: FrameAlpha::Premultiplied,
            hdr_mastering: None,
            completions: Mutex::new(Vec::new()),
            drops: Arc::new(AtomicUsize::new(0)),
        });
        let bad_cfg = WebGpuTextureRendererConfig::new(
            DeviceIdentity::Uuid(vec![1; 16]),
            5,
            vec![HandleTypes::SAME_DEVICE_WEBGPU_TEXTURE.to_string()],
            budget,
            100,
        );
        let bad_renderer = WebGpuTextureRenderer::new(bad_cfg, bad_client).unwrap();
        let completion = GpuCompletion::new();
        let mut fut = bad_renderer.render(
            RendererViewport { width: 64, height: 64, generation: 1 },
            vec![],
            completion,
        );
        let res = poll_once(&mut fut);
        assert!(matches!(res, Poll::Ready(Err(ref e)) if e.kind == MediaErrorKind::Unsupported));
    }

    #[test]
    fn webgpu_leased_texture_tracks_active_leases_and_builds_zero_copy_import_properties() {
        use ferroui_graphics_contracts::platform::IPlatformHandle;

        let budget = FrameBudget::new(FrameBudgetLimits::default());
        let drops = Arc::new(AtomicUsize::new(0));
        let high_primary = 0x0000_7FFF_8000_1111_u64 as isize;
        let high_chroma = 0x0000_7FFF_8000_2222_u64 as isize;
        let client = Arc::new(MockWebGpuClient {
            handle_type: HandleTypes::SAME_DEVICE_WEBGPU_TEXTURE,
            primary: high_primary,
            secondary: Some(high_chroma),
            format: FrameFormat::Nv12,
            color: FrameColor::Rec709Limited,
            alpha: FrameAlpha::Opaque,
            hdr_mastering: None,
            completions: Mutex::new(Vec::new()),
            drops: drops.clone(),
        });
        let config = WebGpuTextureRendererConfig::new(
            DeviceIdentity::Context(11),
            4,
            vec![HandleTypes::SAME_DEVICE_WEBGPU_TEXTURE.to_string()],
            budget.clone(),
            77,
        );
        let renderer = Rc::new(WebGpuTextureRenderer::new(config, client.clone()).unwrap());
        assert_eq!(renderer.active_lease_count(), 0);

        let host = TextureRendererHost::new(renderer.clone(), 77);
        host.resize(640.0, 360.0, 1.0, 8192).unwrap();
        host.set_active(true);

        let mut pending = host.render(vec![]).expect("nv12 render");
        assert!(poll_once(&mut pending).is_pending());
        assert_eq!(renderer.active_lease_count(), 1);
        client.completions.lock().unwrap()[0].complete();
        assert!(matches!(poll_once(&mut pending), Poll::Ready(Ok(()))));

        let frame = host.output().latest().expect("nv12 frame");
        let leased = WebGpuLeasedTexture::from_frame(&frame).expect("leased texture");
        assert_eq!(leased.primary_handle_u64(), 0x0000_7FFF_8000_1111);
        assert_eq!(leased.secondary_handle_u64(), Some(0x0000_7FFF_8000_2222));
        assert_eq!(leased.stride_bytes(), 640);
        assert_eq!(leased.chroma_stride_bytes(), Some(640));
        assert_eq!(leased.device_generation(), 4);
        assert!(leased.top_left_origin());

        let platform_handle = WebGpuLeasedTexture::to_leased_platform_handle(&frame)
            .expect("leased platform handle");
        assert_eq!(platform_handle.handle(), high_primary);
        assert_eq!(
            platform_handle.handle_descriptor(),
            Some(HandleTypes::SAME_DEVICE_WEBGPU_TEXTURE)
        );
        let props = WebGpuLeasedTexture::to_external_image_properties(&frame)
            .expect("external image props");
        assert_eq!(props.width, 640);
        assert_eq!(props.height, 360);
        let dma = props.dma_buf_properties.expect("planar layout props");
        assert_eq!(dma.plane_count, 2);
        // Same-device 64-bit texture handles must NOT be truncated into i32 plane_fds.
        assert_eq!(dma.plane_fds, None);

        // Dropping platform handle, frame, and mailbox output releases the active lease count to 0.
        drop(platform_handle);
        drop(frame);
        host.clear_output();
        assert_eq!(renderer.active_lease_count(), 0);
        assert_eq!(drops.load(Ordering::SeqCst), 1);
    }
}
