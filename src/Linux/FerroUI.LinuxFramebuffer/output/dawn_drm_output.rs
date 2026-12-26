//! Optional Dawn (WebGPU) DRM/KMS DMA-BUF output backend (`DawnDrmOutput`, #2420).
//!
//! Compiled only when the opt-in `dawn` feature is enabled, keeping default `/dev/fb0` software
//! and EGL/GBM `DrmOutput` builds untouched with zero runtime overhead.
//!
//! Implements [`IOutputBackend`], [`ISurfaceOrientation`], and
//! [`IDawnRenderTargetPlatformSurface`], scheduling ring-buffered GBM DMA-BUF scanout buffers
//! (`SharedTextureMemoryDmaBufDescriptor` + `drmModeAddFB2` / `drmModePageFlip`) with EGL/GBM
//! and `/dev/fb0` fallback selection.

use super::drm_output::rotated_size;
use super::IOutputBackend;
use crate::DrmOutputOptions;
use ferroui_dawn::{
    DawnBackendType, DawnCompositeAlphaMode, DawnError, DawnOffscreenTexture, DawnOptions, DawnPlatformGraphics,
    DawnPlatformSpecificOptions, DawnStatus, DawnTextureFormat, DawnTextureInfo, DawnTextureUsage, IDawnDeviceFactory,
    IDawnPlatformGraphicsContext, IDawnRenderSession, IDawnRenderTarget, IDawnRenderTargetPlatformSurface,
};
use ferroui_geometry::{PixelSize, SurfaceOrientation};
use ferroui_graphics_contracts::platform::surfaces::{IPlatformRenderSurface, IPlatformRenderSurfaceRenderTarget};
use ferroui_graphics_contracts::platform::{
    IPlatformGraphics, ISurfaceOrientation, PlatformRenderTargetState,
};
use ferroui_platform_core::{FerroLocator, LocatorExtensions};
use std::any::{Any, TypeId};
#[cfg(test)]
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};

/// Scanout presentation strategy for [`DawnDrmOutput`] (#2420).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DawnDrmPresentationMode {
    /// Allocate GBM DMA-BUF buffer objects, import into Dawn Vulkan via
    /// `SharedTextureMemoryDmaBufDescriptor`, and scan out with `drmModeAddFB2` + `drmModePageFlip`.
    #[default]
    GbmDmaBuf,
    /// Present via Dawn OpenGLES / EGL over a GBM surface when Vulkan DMA-BUF import is unavailable.
    EglGbmFallback,
    /// Fallback metadata mode indicating the caller should degrade to software `/dev/fb0` output.
    FbdevFallback,
}

/// Configuration for [`DawnDrmOutput`].
#[derive(Clone, Debug)]
pub struct DawnDrmOutputOptions {
    /// Underlying DRM connector/mode/scaling/orientation options.
    pub drm: DrmOutputOptions,
    /// Preferred scanout presentation strategy (`GbmDmaBuf` by default).
    pub presentation_mode: DawnDrmPresentationMode,
    /// Number of ring-buffered scanout buffers (clamped to `2..=4`; default `2`).
    pub swapchain_buffers: u32,
    /// Preferred swapchain pixel format (`Bgra8Unorm` matching `DRM_FORMAT_XRGB8888`/`ARGB8888`).
    pub pixel_format: DawnTextureFormat,
    /// Optional explicit [`DawnOptions`] override.
    pub dawn_options: Option<DawnOptions>,
}

impl Default for DawnDrmOutputOptions {
    fn default() -> Self {
        Self {
            drm: DrmOutputOptions::default(),
            presentation_mode: DawnDrmPresentationMode::GbmDmaBuf,
            swapchain_buffers: 2,
            pixel_format: DawnTextureFormat::Bgra8Unorm,
            dawn_options: None,
        }
    }
}

impl DawnDrmOutputOptions {
    /// Effective clamped scanout buffer count (`2..=4`).
    pub fn effective_swapchain_buffers(&self) -> u32 {
        self.swapchain_buffers.clamp(2, 4)
    }
}

/// One allocated DRM/GBM DMA-BUF scanout buffer imported into Dawn as a `WGPUTexture`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DawnDrmScanoutBuffer {
    /// Ring-buffer slot index (`0..swapchain_buffers`).
    pub slot: u32,
    /// Kernel DRM framebuffer identifier returned by `drmModeAddFB2`.
    pub fb_id: u32,
    /// Exported PRIME DMA-BUF file descriptor (`-1` for synthetic/non-PRIME buffers).
    pub dmabuf_fd: i32,
    /// Stride in bytes.
    pub stride: u32,
    /// DRM format modifier (e.g. `DRM_FORMAT_MOD_LINEAR = 0`).
    pub modifier: u64,
    /// Imported Dawn `WGPUTexture` descriptor.
    pub texture_info: DawnTextureInfo,
}

/// Native GBM/DRM + Dawn DMA-BUF scanout hooks.
///
/// Decouples kernel DRM ioctls (`drmModeAddFB2` / `drmModePageFlip`) and Dawn
/// `SharedTextureMemoryDmaBufDescriptor` import so `DawnDrmOutput` builds and tests cleanly on
/// any Unix host while wiring directly to Linux DRM/GBM on target devices.
pub trait DawnDrmScanoutHooks: Send + Sync {
    /// Allocates and imports scanout slot `slot` at `size` / `format` / `usage`.
    fn allocate_scanout_buffer(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
        slot: u32,
        size: PixelSize,
        format: DawnTextureFormat,
        usage: DawnTextureUsage,
    ) -> Result<DawnDrmScanoutBuffer, DawnError>;

    /// Submits `drmModePageFlip` (or initial `drmModeSetCrtc`) for `buffer`.
    fn page_flip(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
        buffer: &DawnDrmScanoutBuffer,
    ) -> Result<(), DawnError>;

    /// Releases a previously allocated scanout buffer and its DRM framebuffer (`drmModeRmFB`).
    fn release_scanout_buffer(&self, buffer: &DawnDrmScanoutBuffer);
}

/// Resolves Linux DRM/KMS Dawn backend priority (`Vulkan -> OpenGLES -> OpenGL`, respecting
/// `presentation_mode`).
pub fn resolve_drm_dawn_backends(
    options: &DawnOptions,
    presentation_mode: DawnDrmPresentationMode,
) -> Vec<DawnBackendType> {
    if !options.preferred_backends.is_empty() && options.preferred_backends != [DawnBackendType::Auto] {
        return options.resolved_backend_priority_for_os("linux");
    }
    match presentation_mode {
        DawnDrmPresentationMode::GbmDmaBuf => {
            vec![DawnBackendType::Vulkan, DawnBackendType::OpenGLES, DawnBackendType::OpenGL]
        }
        DawnDrmPresentationMode::EglGbmFallback => {
            vec![DawnBackendType::OpenGLES, DawnBackendType::OpenGL, DawnBackendType::Vulkan]
        }
        DawnDrmPresentationMode::FbdevFallback => Vec::new(),
    }
}

/// Normalizes [`DawnOptions`] for Linux DRM/KMS scanout.
pub fn prepare_drm_dawn_options(
    options: Option<DawnOptions>,
    presentation_mode: DawnDrmPresentationMode,
) -> DawnOptions {
    let mut opts = options.unwrap_or_default().with_env_overrides();
    let priority = resolve_drm_dawn_backends(&opts, presentation_mode);
    if !priority.is_empty() {
        opts.preferred_backends = priority;
    }
    opts.yielding = true;
    opts.alpha_mode = DawnCompositeAlphaMode::Opaque;
    opts
}

struct DawnDrmOutputState {
    weak_self: Weak<DawnDrmOutput>,
    graphics: Arc<DawnPlatformGraphics>,
    backend_priority: Vec<DawnBackendType>,
    presentation_mode: DawnDrmPresentationMode,
    resolution: PixelSize,
    orientation: SurfaceOrientation,
    pixel_format: DawnTextureFormat,
    swapchain_buffers: u32,
    scaling_bits: AtomicU64,
    next_slot: AtomicU32,
    frames_presented: AtomicU64,
    disposed: AtomicBool,
    hooks: Option<Arc<dyn DawnDrmScanoutHooks>>,
    allocated_buffers: Mutex<Vec<DawnDrmScanoutBuffer>>,
}

/// Linux DRM/KMS output backend driven by Dawn (`IDawnRenderTargetPlatformSurface`, #2420).
pub struct DawnDrmOutput {
    state: Arc<DawnDrmOutputState>,
}

impl DawnDrmOutput {
    /// Creates a [`DawnDrmOutput`] for a display `resolution` using explicit or locator-registered
    /// [`IDawnDeviceFactory`] and optional [`DawnDrmScanoutHooks`].
    pub fn try_create(
        resolution: PixelSize,
        options: DawnDrmOutputOptions,
        device_factory: Option<Arc<dyn IDawnDeviceFactory>>,
        scanout_hooks: Option<Arc<dyn DawnDrmScanoutHooks>>,
    ) -> Option<Arc<Self>> {
        if resolution.width <= 0 || resolution.height <= 0 {
            return None;
        }
        if options.presentation_mode == DawnDrmPresentationMode::FbdevFallback {
            return None;
        }
        let locator = FerroLocator::current();
        let resolved_options = prepare_drm_dawn_options(
            options
                .dawn_options
                .clone()
                .or_else(|| locator.get_service::<DawnOptions>().map(|o| (*o).clone())),
            options.presentation_mode,
        );
        let backend_priority = resolve_drm_dawn_backends(&resolved_options, options.presentation_mode);
        let factory = device_factory
            .or_else(|| locator.get_service::<Arc<dyn IDawnDeviceFactory>>().map(|f| (*f).clone()));
        let hooks = scanout_hooks
            .or_else(|| locator.get_service::<Arc<dyn DawnDrmScanoutHooks>>().map(|h| (*h).clone()));

        let graphics = DawnPlatformGraphics::try_create(
            &resolved_options,
            DawnPlatformSpecificOptions::default(),
            factory,
        )?;
        let swapchain_buffers = options.effective_swapchain_buffers();
        let scaling = sanitize_scaling(options.drm.scaling);

        let output = Arc::new_cyclic(|weak_self| Self {
            state: Arc::new(DawnDrmOutputState {
                weak_self: weak_self.clone(),
                graphics,
                backend_priority,
                presentation_mode: options.presentation_mode,
                resolution,
                orientation: options.drm.orientation,
                pixel_format: options.pixel_format,
                swapchain_buffers,
                scaling_bits: AtomicU64::new(scaling.to_bits()),
                next_slot: AtomicU32::new(0),
                frames_presented: AtomicU64::new(0),
                disposed: AtomicBool::new(false),
                hooks,
                allocated_buffers: Mutex::new(Vec::new()),
            }),
        });
        Some(output)
    }

    /// Underlying [`DawnPlatformGraphics`].
    pub fn dawn_graphics(&self) -> &Arc<DawnPlatformGraphics> {
        &self.state.graphics
    }

    /// Resolved Linux backend fallback priority.
    pub fn backend_priority(&self) -> &[DawnBackendType] {
        &self.state.backend_priority
    }

    /// Active DRM/KMS presentation mode (`GbmDmaBuf` or `EglGbmFallback`).
    pub fn presentation_mode(&self) -> DawnDrmPresentationMode {
        self.state.presentation_mode
    }

    /// Physical connector mode resolution (before applying [`SurfaceOrientation`]).
    pub fn native_resolution(&self) -> PixelSize {
        self.state.resolution
    }

    /// Number of ring-buffered scanout buffers (`2..=4`).
    pub fn swapchain_buffer_count(&self) -> u32 {
        self.state.swapchain_buffers
    }

    /// Number of page-flipped frames presented.
    pub fn frames_presented(&self) -> u64 {
        self.state.frames_presented.load(Ordering::Acquire)
    }

    /// Whether this output has been disposed.
    pub fn is_disposed(&self) -> bool {
        self.state.disposed.load(Ordering::Acquire)
    }

    /// Releases all allocated DRM/GBM scanout buffers (idempotent).
    pub fn dispose(&self) {
        if self.state.disposed.swap(true, Ordering::AcqRel) {
            return;
        }
        let buffers = std::mem::take(&mut *self.state.allocated_buffers.lock().unwrap_or_else(PoisonError::into_inner));
        if let Some(hooks) = &self.state.hooks {
            for buf in &buffers {
                hooks.release_scanout_buffer(buf);
            }
        }
    }
}

impl Drop for DawnDrmOutput {
    fn drop(&mut self) {
        self.dispose();
    }
}

impl ISurfaceOrientation for DawnDrmOutput {
    fn orientation(&self) -> SurfaceOrientation {
        self.state.orientation
    }
}

impl IPlatformRenderSurface for DawnDrmOutput {
    fn is_ready(&self) -> bool {
        !self.is_disposed()
    }

    fn try_get_surface_kind(&self, kind: TypeId) -> Option<Rc<dyn Any>> {
        if kind == TypeId::of::<dyn IDawnRenderTargetPlatformSurface>() {
            let output = self.state.weak_self.upgrade()?;
            let surface: Rc<dyn IDawnRenderTargetPlatformSurface> = Rc::new(DawnDrmRenderTargetSurface(output));
            return Some(Rc::new(surface));
        }
        None
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IOutputBackend for DawnDrmOutput {
    fn pixel_size(&self) -> PixelSize {
        rotated_size(self.state.orientation, self.state.resolution)
    }

    fn scaling(&self) -> f64 {
        f64::from_bits(self.state.scaling_bits.load(Ordering::Acquire))
    }

    fn set_scaling(&self, value: f64) {
        self.state.scaling_bits.store(sanitize_scaling(value).to_bits(), Ordering::Release);
    }

    fn as_render_surface(self: Arc<Self>) -> Arc<dyn IPlatformRenderSurface> {
        self
    }

    fn as_platform_graphics(&self) -> Option<Arc<dyn IPlatformGraphics>> {
        Some(self.state.graphics.clone() as Arc<dyn IPlatformGraphics>)
    }

    fn as_surface_orientation(&self) -> Option<&dyn ISurfaceOrientation> {
        Some(self)
    }
}

struct DawnDrmRenderTargetSurface(Arc<DawnDrmOutput>);

impl IPlatformRenderSurface for DawnDrmRenderTargetSurface {
    fn is_ready(&self) -> bool {
        self.0.is_ready()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IDawnRenderTargetPlatformSurface for DawnDrmRenderTargetSurface {
    fn create_render_target(&self, context: &Rc<dyn IDawnPlatformGraphicsContext>) -> Rc<dyn IDawnRenderTarget> {
        Rc::new(DawnDrmRenderTarget {
            output: self.0.clone(),
            context: context.clone(),
            extra_usage: Mutex::new(DawnTextureUsage::GRAPHITE_DEFAULT),
            disposed: AtomicBool::new(false),
        })
    }
}

struct DawnDrmRenderTarget {
    output: Arc<DawnDrmOutput>,
    context: Rc<dyn IDawnPlatformGraphicsContext>,
    extra_usage: Mutex<DawnTextureUsage>,
    disposed: AtomicBool,
}

impl IPlatformRenderSurfaceRenderTarget for DawnDrmRenderTarget {
    fn state(&self) -> PlatformRenderTargetState {
        if self.disposed.load(Ordering::Acquire) || self.output.is_disposed() {
            return PlatformRenderTargetState::DISPOSED;
        }
        if self.context.is_lost() {
            return PlatformRenderTargetState::CORRUPTED;
        }
        PlatformRenderTargetState::READY
    }
}

impl IDawnRenderTarget for DawnDrmRenderTarget {
    fn try_begin_draw(&self) -> Result<Rc<dyn IDawnRenderSession>, DawnError> {
        if self.disposed.load(Ordering::Acquire) || self.output.is_disposed() {
            return Err(DawnError::from_status("DawnDrmRenderTarget::try_begin_draw", DawnStatus::SurfaceLost));
        }
        if self.context.is_lost() {
            return Err(DawnError::from_status("DawnDrmRenderTarget::try_begin_draw", DawnStatus::DeviceLost));
        }
        let size = self.output.pixel_size();
        let scaling = self.output.scaling();
        let usage = *self.extra_usage.lock().unwrap_or_else(PoisonError::into_inner);
        let slot = self.output.state.next_slot.fetch_add(1, Ordering::AcqRel) % self.output.state.swapchain_buffers;

        if let Some(hooks) = &self.output.state.hooks {
            let buffer = {
                let mut allocated = self
                    .output
                    .state
                    .allocated_buffers
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                if let Some(existing) = allocated.iter().find(|b| b.slot == slot).copied() {
                    existing
                } else {
                    let created = hooks.allocate_scanout_buffer(
                        &*self.context,
                        slot,
                        size,
                        self.output.state.pixel_format,
                        usage,
                    )?;
                    allocated.push(created);
                    created
                }
            };
            return Ok(Rc::new(DawnDrmRenderSession {
                output: self.output.clone(),
                context: self.context.clone(),
                scaling,
                size,
                texture_info: buffer.texture_info,
                scanout_buffer: Some(buffer),
                fallback_texture: Mutex::new(None),
                disposed: AtomicBool::new(false),
            }));
        }

        let offscreen = self
            .context
            .create_offscreen_texture(size, self.output.state.pixel_format, usage)?;
        let texture_info = offscreen.texture_info();
        Ok(Rc::new(DawnDrmRenderSession {
            output: self.output.clone(),
            context: self.context.clone(),
            scaling,
            size,
            texture_info,
            scanout_buffer: None,
            fallback_texture: Mutex::new(Some(offscreen)),
            disposed: AtomicBool::new(false),
        }))
    }

    fn request_texture_usage(&self, usage: DawnTextureUsage) {
        let mut current = self.extra_usage.lock().unwrap_or_else(PoisonError::into_inner);
        *current = *current | usage;
    }

    fn dispose(&self) {
        self.disposed.store(true, Ordering::Release);
    }
}

struct DawnDrmRenderSession {
    output: Arc<DawnDrmOutput>,
    context: Rc<dyn IDawnPlatformGraphicsContext>,
    scaling: f64,
    size: PixelSize,
    texture_info: DawnTextureInfo,
    scanout_buffer: Option<DawnDrmScanoutBuffer>,
    fallback_texture: Mutex<Option<DawnOffscreenTexture>>,
    disposed: AtomicBool,
}

impl IDawnRenderSession for DawnDrmRenderSession {
    fn scaling(&self) -> f64 {
        self.scaling
    }

    fn size(&self) -> PixelSize {
        self.size
    }

    fn is_y_flipped(&self) -> bool {
        false
    }

    fn texture_info(&self) -> DawnTextureInfo {
        self.texture_info
    }

    fn dispose(&self) {
        if self.disposed.swap(true, Ordering::AcqRel) {
            return;
        }
        if let (Some(hooks), Some(buffer)) = (&self.output.state.hooks, &self.scanout_buffer) {
            let _ = hooks.page_flip(&*self.context, buffer);
        }
        *self.fallback_texture.lock().unwrap_or_else(PoisonError::into_inner) = None;
        self.output.state.frames_presented.fetch_add(1, Ordering::AcqRel);
    }
}

impl Drop for DawnDrmRenderSession {
    fn drop(&mut self) {
        self.dispose();
    }
}

fn sanitize_scaling(scaling: f64) -> f64 {
    if scaling.is_finite() && scaling > 0.0 { scaling } else { 1.0 }
}

const _: fn() = || {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<DawnDrmOutput>();
};

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_dawn::{try_get_dawn_render_target_surface, DawnAdapterInfo, IDawnDevice};
    use ferroui_platform_core::platform::IOptionalFeatureProvider;
    use ferroui_platform_core::{Disposable, IDisposable};

    struct StubDrmDevice {
        lost: AtomicBool,
    }

    impl IOptionalFeatureProvider for StubDrmDevice {
        fn try_get_feature(&self, _feature_type: TypeId) -> Option<Rc<dyn Any>> {
            None
        }
    }

    impl IDawnDevice for StubDrmDevice {
        fn instance_handle(&self) -> *mut c_void {
            0x6100 as *mut c_void
        }
        fn adapter_handle(&self) -> *mut c_void {
            0x6200 as *mut c_void
        }
        fn device_handle(&self) -> *mut c_void {
            0x6300 as *mut c_void
        }
        fn queue_handle(&self) -> *mut c_void {
            0x6400 as *mut c_void
        }
        fn backend_type(&self) -> DawnBackendType {
            DawnBackendType::Vulkan
        }
        fn adapter_info(&self) -> DawnAdapterInfo {
            DawnAdapterInfo {
                backend_type: DawnBackendType::Vulkan,
                device: "DRM/KMS Dawn Vulkan (Stub)".to_string(),
                ..Default::default()
            }
        }
        fn is_lost(&self) -> bool {
            self.lost.load(Ordering::Acquire)
        }
        fn lock(&self) -> Rc<dyn IDisposable> {
            Disposable::empty()
        }
        fn dispose(&self) {
            self.lost.store(true, Ordering::Release);
        }
    }

    struct StubFactory(Arc<StubDrmDevice>);

    impl IDawnDeviceFactory for StubFactory {
        fn uses_shared_device(&self) -> bool {
            true
        }
        fn create_device(&self, _options: &DawnPlatformSpecificOptions) -> Result<Arc<dyn IDawnDevice>, DawnError> {
            Ok(self.0.clone())
        }
        fn get_shared_device(&self, _options: &DawnPlatformSpecificOptions) -> Arc<dyn IDawnDevice> {
            self.0.clone()
        }
    }

    struct MockDrmHooks {
        allocated: AtomicU32,
        flips: Mutex<Vec<u32>>,
        released: AtomicU32,
    }

    impl MockDrmHooks {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                allocated: AtomicU32::new(0),
                flips: Mutex::new(Vec::new()),
                released: AtomicU32::new(0),
            })
        }
    }

    impl DawnDrmScanoutHooks for MockDrmHooks {
        fn allocate_scanout_buffer(
            &self,
            _context: &dyn IDawnPlatformGraphicsContext,
            slot: u32,
            size: PixelSize,
            format: DawnTextureFormat,
            usage: DawnTextureUsage,
        ) -> Result<DawnDrmScanoutBuffer, DawnError> {
            self.allocated.fetch_add(1, Ordering::AcqRel);
            Ok(DawnDrmScanoutBuffer {
                slot,
                fb_id: 100 + slot,
                dmabuf_fd: 10 + slot as i32,
                stride: (size.width as u32) * 4,
                modifier: 0,
                texture_info: DawnTextureInfo::from_texture(
                    (0x7000 + slot as usize) as *mut c_void,
                    size,
                    format,
                    usage,
                ),
            })
        }

        fn page_flip(
            &self,
            _context: &dyn IDawnPlatformGraphicsContext,
            buffer: &DawnDrmScanoutBuffer,
        ) -> Result<(), DawnError> {
            self.flips.lock().unwrap().push(buffer.fb_id);
            Ok(())
        }

        fn release_scanout_buffer(&self, _buffer: &DawnDrmScanoutBuffer) {
            self.released.fetch_add(1, Ordering::AcqRel);
        }
    }

    #[test]
    fn drm_dawn_backend_priority_and_fbdev_fallback() {
        let base = DawnOptions::default();
        assert_eq!(
            resolve_drm_dawn_backends(&base, DawnDrmPresentationMode::GbmDmaBuf),
            vec![DawnBackendType::Vulkan, DawnBackendType::OpenGLES, DawnBackendType::OpenGL]
        );
        assert_eq!(
            resolve_drm_dawn_backends(&base, DawnDrmPresentationMode::EglGbmFallback),
            vec![DawnBackendType::OpenGLES, DawnBackendType::OpenGL, DawnBackendType::Vulkan]
        );
        assert!(resolve_drm_dawn_backends(&base, DawnDrmPresentationMode::FbdevFallback).is_empty());

        let device = Arc::new(StubDrmDevice { lost: AtomicBool::new(false) });
        let opts = DawnDrmOutputOptions {
            presentation_mode: DawnDrmPresentationMode::FbdevFallback,
            ..Default::default()
        };
        assert!(DawnDrmOutput::try_create(PixelSize::new(1920, 1080), opts, Some(Arc::new(StubFactory(device))), None).is_none());
    }

    #[test]
    fn drm_dawn_output_rotates_geometry_ring_flips_dmabuf_and_releases_on_dispose() {
        let device = Arc::new(StubDrmDevice { lost: AtomicBool::new(false) });
        let hooks = MockDrmHooks::new();
        let mut opts = DawnDrmOutputOptions::default();
        opts.drm.orientation = SurfaceOrientation::Rotation90;
        opts.drm.scaling = 2.0;
        opts.swapchain_buffers = 2;

        let output = DawnDrmOutput::try_create(
            PixelSize::new(1920, 1080),
            opts,
            Some(Arc::new(StubFactory(device))),
            Some(hooks.clone()),
        )
        .expect("DawnDrmOutput created");

        assert_eq!(output.native_resolution(), PixelSize::new(1920, 1080));
        assert_eq!(output.pixel_size(), PixelSize::new(1080, 1920));
        assert_eq!(output.scaling(), 2.0);
        assert_eq!(output.orientation(), SurfaceOrientation::Rotation90);
        assert!(output.as_platform_graphics().is_some());
        assert!(output.as_gl_output_backend().is_none());

        let base_ctx = output.dawn_graphics().create_context();
        let ctx = base_ctx
            .try_get_feature(TypeId::of::<dyn IDawnPlatformGraphicsContext>())
            .and_then(|any| any.downcast_ref::<Rc<dyn IDawnPlatformGraphicsContext>>().cloned())
            .expect("dawn context");

        let rt_surface = try_get_dawn_render_target_surface(&*output).expect("IDawnRenderTargetPlatformSurface");
        let rt = rt_surface.create_render_target(&ctx);
        assert_eq!(rt.state(), PlatformRenderTargetState::READY);

        // 3 frames across 2 ring slots: allocates 2 GBM buffers and flips slots 0 -> 1 -> 0.
        for _ in 0..3 {
            let session = rt.try_begin_draw().expect("begin draw");
            assert_eq!(session.size(), PixelSize::new(1080, 1920));
            assert_eq!(session.scaling(), 2.0);
            session.dispose();
        }
        assert_eq!(hooks.allocated.load(Ordering::Acquire), 2);
        assert_eq!(*hooks.flips.lock().unwrap(), vec![100, 101, 100]);
        assert_eq!(output.frames_presented(), 3);

        output.dispose();
        assert_eq!(rt.state(), PlatformRenderTargetState::DISPOSED);
        assert_eq!(hooks.released.load(Ordering::Acquire), 2);
    }
}
