//! Optional Dawn (WebGPU over Metal) platform graphics and `CAMetalLayer` surface integration
//! for macOS (`FerroUI.Native`, #2418).
//!
//! Compiled only when the opt-in `dawn` feature is enabled, preserving zero binary-size and
//! startup overhead for default native Graphite Metal builds.
//!
//! Mirrors the cooperative live-resize architecture of `native/FerroUI.Native/src/OSX/metal.mm`
//! (`presentsWithTransaction` + main-thread generation gating) so Dawn-backed windows resize
//! glitch-free under AppKit's enclosing `CATransaction`.

use ferroui_graphics_contracts::surfaces::IPlatformRenderSurface;
use ferroui_graphics_contracts::platform::{IOptionalFeatureProvider, IPlatformGraphics, IPlatformGraphicsContext};
use ferroui_geometry::{PixelSize};
use ferroui_platform_core::{FerroLocator, LocatorExtensions};
use ferroui_dawn::{
    DawnBackendType, DawnCompositeAlphaMode, DawnError, DawnOffscreenTexture, DawnOptions, DawnPlatformGraphics,
    DawnPlatformSpecificOptions, DawnPresentMode, DawnStatus, DawnSurfaceAcquireError, DawnSurfaceConfiguration,
    DawnTextureFormat, DawnTextureInfo, IDawnDeviceFactory, IDawnPlatformGraphicsContext, IDawnPlatformSurface,
    IDawnSurfacePlatformSurfaceFactory,
};
use std::any::{Any, TypeId};
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// Dawn toggle disabled on Apple Metal matching Skia's `DawnCaps.cpp:424` (b/42240559).
pub const MACOS_DAWN_DISABLED_TOGGLES: &[&str] = &["metal_enable_command_buffer_timestamps"];

/// Preferred Dawn feature configuration for macOS Metal (#2418).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MacOSDawnAppleFeatures {
    /// Disable command-buffer timestamps on Apple Metal (`DawnCaps.cpp:424`, b/42240559).
    pub disable_command_buffer_timestamps: bool,
    /// Enable storage buffers (SSBOs) on Dawn Metal.
    pub enable_storage_buffers: bool,
}

impl Default for MacOSDawnAppleFeatures {
    fn default() -> Self {
        Self { disable_command_buffer_timestamps: true, enable_storage_buffers: true }
    }
}

/// Color space assigned to the backing `CAMetalLayer`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MacOSDawnColorSpace {
    /// `kCGColorSpaceSRGB` — matches native `MetalRenderTarget` (`metal.mm:390`) so untagged SDR
    /// Skia render targets present identically to offscreen pixels.
    #[default]
    Srgb,
    /// Wide-gamut `kCGColorSpaceDisplayP3`.
    DisplayP3,
    /// Extended linear sRGB (`kCGColorSpaceExtendedLinearSRGB`) for EDR/HDR surfaces.
    ExtendedLinearSrgb,
}

/// Configuration describing the macOS `CAMetalLayer` bound to Dawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MacOSDawnLayerConfig {
    /// Backing drawable pixel format (`BGRA8Unorm` on macOS Metal).
    pub pixel_format: DawnTextureFormat,
    /// Layer color space (`Srgb` by default).
    pub color_space: MacOSDawnColorSpace,
    /// Whether the layer is opaque (`false` by default matching `metal.mm:393`).
    pub opaque: bool,
    /// Backing size in physical device pixels.
    pub size: PixelSize,
    /// Retina backing scale factor (`contentsScale`, clamped to `> 0.0`).
    pub scaling: f64,
}

impl Default for MacOSDawnLayerConfig {
    fn default() -> Self {
        Self {
            pixel_format: DawnTextureFormat::Bgra8Unorm,
            color_space: MacOSDawnColorSpace::Srgb,
            opaque: false,
            size: PixelSize::new(1, 1),
            scaling: 1.0,
        }
    }
}

impl MacOSDawnLayerConfig {
    /// Builds a [`DawnSurfaceConfiguration`] consistent with this layer configuration.
    pub fn to_surface_configuration(&self, present_mode: DawnPresentMode) -> DawnSurfaceConfiguration {
        let mut config = DawnSurfaceConfiguration::new(
            PixelSize::new(self.size.width.max(1), self.size.height.max(1)),
            self.pixel_format,
        );
        config.present_mode = present_mode;
        config.alpha_mode =
            if self.opaque { DawnCompositeAlphaMode::Opaque } else { DawnCompositeAlphaMode::Premultiplied };
        config
    }
}

/// Frame presentation mode chosen by [`MacOSLiveResizeCoordinator::begin_frame`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MacOSDawnFrameMode {
    /// Main-thread synchronous presentation inside AppKit's enclosing `CATransaction`
    /// (`presentsWithTransaction = YES`).
    MainThreadTransaction {
        /// Monotonic transaction generation passed to
        /// [`MacOSLiveResizeCoordinator::complete_main_thread_transaction`] once the enclosing
        /// `CATransaction` commits on the main queue.
        generation: u64,
        /// Whether asynchronous off-thread frames were submitted since the previous main-thread
        /// frame and must be drained before resizing `CAMetalLayer.drawableSize`.
        needs_gpu_drain: bool,
    },
    /// Normal asynchronous render-thread presentation (`presentsWithTransaction = NO`).
    AsyncRenderThread,
}

/// Cooperative live-resize coordinator matching `FrnMetalRenderTarget` in
/// `native/FerroUI.Native/src/OSX/metal.mm`.
///
/// While AppKit is in live resize (`viewWillStartLiveResize`..`viewDidEndLiveResize`), or while a
/// main-thread resize `CATransaction` is pending, background render-thread frames yield
/// (`is_ready_for_thread(false) == false`) so only AppKit's main-thread `updateLayer` presents
/// into the resized `CAMetalLayer` with `presentsWithTransaction = YES`.
pub struct MacOSLiveResizeCoordinator {
    in_live_resize: AtomicBool,
    pending_size_changed: AtomicBool,
    pending_main_thread_transaction: AtomicBool,
    has_off_thread_render: AtomicBool,
    presents_with_transaction: AtomicBool,
    transaction_generation: AtomicU64,
}

impl MacOSLiveResizeCoordinator {
    /// Creates a new coordinator in normal asynchronous presentation mode.
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            in_live_resize: AtomicBool::new(false),
            pending_size_changed: AtomicBool::new(false),
            pending_main_thread_transaction: AtomicBool::new(false),
            has_off_thread_render: AtomicBool::new(false),
            presents_with_transaction: AtomicBool::new(false),
            transaction_generation: AtomicU64::new(0),
        })
    }

    /// Enters AppKit live resize (`viewWillStartLiveResize`), gating background render-thread
    /// frames and enabling synchronous transaction presentation.
    pub fn begin_live_resize(&self) -> u64 {
        self.in_live_resize.store(true, Ordering::Release);
        let gen = self.transaction_generation.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
        self.pending_main_thread_transaction.store(true, Ordering::Release);
        self.presents_with_transaction.store(true, Ordering::Release);
        gen
    }

    /// Exits AppKit live resize (`viewDidEndLiveResize`). Keeps background frames gated until
    /// [`complete_main_thread_transaction`](Self::complete_main_thread_transaction) runs on the
    /// main queue for the returned generation (unless superseded by a newer main-thread paint).
    pub fn end_live_resize(&self) -> u64 {
        self.pending_main_thread_transaction.store(true, Ordering::Release);
        self.in_live_resize.store(false, Ordering::Release);
        self.transaction_generation.fetch_add(1, Ordering::AcqRel).wrapping_add(1)
    }

    /// Marks that pending metrics changed on the main thread, gating background frames until the
    /// main thread applies the new drawable size.
    pub fn note_metrics_changed(&self) {
        self.pending_size_changed.store(true, Ordering::Release);
    }

    /// Returns whether `on_main_thread` is permitted to acquire and present a frame right now,
    /// mirroring `FrnMetalRenderTargetIsReadyForCurrentThread`.
    pub fn is_ready_for_thread(&self, on_main_thread: bool) -> bool {
        if on_main_thread {
            return true;
        }
        !self.in_live_resize.load(Ordering::Acquire)
            && !self.pending_size_changed.load(Ordering::Acquire)
            && !self.pending_main_thread_transaction.load(Ordering::Acquire)
    }

    /// Begins a frame on either the main thread or background render thread.
    pub fn begin_frame(&self, on_main_thread: bool) -> MacOSDawnFrameMode {
        if on_main_thread {
            let needs_gpu_drain = self.has_off_thread_render.swap(false, Ordering::AcqRel);
            self.pending_size_changed.store(false, Ordering::Release);
            let generation = self.transaction_generation.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
            self.pending_main_thread_transaction.store(true, Ordering::Release);
            self.presents_with_transaction.store(true, Ordering::Release);
            MacOSDawnFrameMode::MainThreadTransaction { generation, needs_gpu_drain }
        } else {
            self.has_off_thread_render.store(true, Ordering::Release);
            MacOSDawnFrameMode::AsyncRenderThread
        }
    }

    /// Restores asynchronous presentation (`presentsWithTransaction = NO`) when `generation` is
    /// still current and the window is not in live resize.
    pub fn complete_main_thread_transaction(&self, generation: u64) -> bool {
        if self.in_live_resize.load(Ordering::Acquire) {
            return false;
        }
        if self.transaction_generation.load(Ordering::Acquire) != generation {
            return false;
        }
        self.presents_with_transaction.store(false, Ordering::Release);
        self.pending_main_thread_transaction.store(false, Ordering::Release);
        true
    }

    /// Whether the backing `CAMetalLayer` currently presents with `CATransaction`.
    pub fn presents_with_transaction(&self) -> bool {
        self.presents_with_transaction.load(Ordering::Acquire)
    }

    /// Whether AppKit live resize is active.
    pub fn in_live_resize(&self) -> bool {
        self.in_live_resize.load(Ordering::Acquire)
    }

    /// Current monotonic transaction generation.
    pub fn transaction_generation(&self) -> u64 {
        self.transaction_generation.load(Ordering::Acquire)
    }
}

/// Native Dawn `wgpu::Surface` (`wgpu::SurfaceSourceMetalLayer`) integration hooks for macOS.
///
/// Supplied by the Dawn runtime (e.g. `ferroui-skia`'s Graphite Dawn FFI bridge or tests) so
/// `ferroui-native` stays decoupled from unprefixed Dawn C symbols.
pub trait MacOSDawnSurfaceHooks: Send + Sync {
    /// Creates a `WGPUSurface` from a `CAMetalLayer*` (`wgpu::SurfaceSourceMetalLayer`).
    fn create_surface(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
        metal_layer: *mut c_void,
    ) -> Result<*mut c_void, DawnError>;

    /// Configures `surface` with `config` and synchronizes `CAMetalLayer` properties (`layer_config`).
    fn configure_surface(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
        surface: *mut c_void,
        config: &DawnSurfaceConfiguration,
        layer_config: &MacOSDawnLayerConfig,
    ) -> Result<(), DawnError>;

    /// Acquires the next `WGPUTexture` drawable from `surface`.
    fn acquire_next_texture(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
        surface: *mut c_void,
        config: &DawnSurfaceConfiguration,
    ) -> Result<DawnTextureInfo, DawnSurfaceAcquireError>;

    /// Presents `surface`, optionally waiting for GPU scheduling when `present_with_transaction`
    /// is true (synchronous AppKit live-resize presentation).
    fn present_surface(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
        surface: *mut c_void,
        present_with_transaction: bool,
    ) -> Result<(), DawnError>;

    /// Destroys a `WGPUSurface` created by [`create_surface`](Self::create_surface).
    fn destroy_surface(&self, surface: *mut c_void);
}

type MetricsProvider = Arc<dyn Fn() -> (PixelSize, f64, bool) + Send + Sync>;

struct MacOSDawnSurfaceState {
    metal_layer: AtomicUsize,
    ns_view: AtomicUsize,
    layer_config: Mutex<MacOSDawnLayerConfig>,
    live_resize: Arc<MacOSLiveResizeCoordinator>,
    ready: AtomicBool,
    disposed: AtomicBool,
    device_lost: AtomicBool,
    native_surface: AtomicUsize,
    configured: Mutex<Option<DawnSurfaceConfiguration>>,
    reconfigures: AtomicU32,
    frames_presented: AtomicU64,
    last_frame_mode: Mutex<Option<MacOSDawnFrameMode>>,
    fallback_texture: Mutex<Option<DawnOffscreenTexture>>,
    hooks: Option<Arc<dyn MacOSDawnSurfaceHooks>>,
    metrics_provider: Option<MetricsProvider>,
}

/// macOS Dawn render surface wrapping a `CAMetalLayer` with cooperative live-resize
/// (`presentsWithTransaction`) synchronization (#2418).
pub struct MacOSDawnSurface {
    state: Arc<MacOSDawnSurfaceState>,
}

impl MacOSDawnSurface {
    /// Creates a macOS Dawn surface bound to `metal_layer` (`CAMetalLayer*`) with `layer_config`.
    pub fn new(metal_layer: *mut c_void, layer_config: MacOSDawnLayerConfig) -> Arc<Self> {
        Self::with_hooks(metal_layer, std::ptr::null_mut(), layer_config, None, None)
    }

    /// Creates a macOS Dawn surface with optional `ns_view`, native [`MacOSDawnSurfaceHooks`],
    /// and live metrics provider.
    pub fn with_hooks(
        metal_layer: *mut c_void,
        ns_view: *mut c_void,
        mut layer_config: MacOSDawnLayerConfig,
        hooks: Option<Arc<dyn MacOSDawnSurfaceHooks>>,
        metrics_provider: Option<MetricsProvider>,
    ) -> Arc<Self> {
        layer_config.scaling = sanitize_scaling(layer_config.scaling);
        let ready = !metal_layer.is_null() || !ns_view.is_null();
        Arc::new(Self {
            state: Arc::new(MacOSDawnSurfaceState {
                metal_layer: AtomicUsize::new(metal_layer as usize),
                ns_view: AtomicUsize::new(ns_view as usize),
                layer_config: Mutex::new(layer_config),
                live_resize: MacOSLiveResizeCoordinator::new(),
                ready: AtomicBool::new(ready),
                disposed: AtomicBool::new(false),
                device_lost: AtomicBool::new(false),
                native_surface: AtomicUsize::new(0),
                configured: Mutex::new(None),
                reconfigures: AtomicU32::new(0),
                frames_presented: AtomicU64::new(0),
                last_frame_mode: Mutex::new(None),
                fallback_texture: Mutex::new(None),
                hooks,
                metrics_provider,
            }),
        })
    }

    /// Backing `CAMetalLayer*` pointer.
    pub fn metal_layer(&self) -> *mut c_void {
        self.state.metal_layer.load(Ordering::Acquire) as *mut c_void
    }

    /// Associated `NSView*` pointer, if any.
    pub fn ns_view(&self) -> *mut c_void {
        self.state.ns_view.load(Ordering::Acquire) as *mut c_void
    }

    /// Current layer configuration (`pixel_format`, `color_space`, `opaque`, `size`, `scaling`).
    pub fn layer_config(&self) -> MacOSDawnLayerConfig {
        *self.state.layer_config.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Cooperative live-resize coordinator shared with AppKit window resize callbacks.
    pub fn live_resize(&self) -> &Arc<MacOSLiveResizeCoordinator> {
        &self.state.live_resize
    }

    /// Updates the backing `CAMetalLayer*` (e.g. when lazily attached on the main thread).
    pub fn set_metal_layer(&self, metal_layer: *mut c_void) {
        self.release_native_surface();
        self.state.metal_layer.store(metal_layer as usize, Ordering::Release);
        *self.state.configured.lock().unwrap_or_else(PoisonError::into_inner) = None;
        if !self.is_disposed() {
            self.state.ready.store(!metal_layer.is_null(), Ordering::Release);
        }
    }

    /// Updates pixel size and Retina scaling, marking the live-resize coordinator if either
    /// metric changed.
    pub fn update_metrics(&self, size: PixelSize, scaling: f64) {
        let sanitized = sanitize_scaling(scaling);
        let mut cfg = self.state.layer_config.lock().unwrap_or_else(PoisonError::into_inner);
        let changed = cfg.size != size || (cfg.scaling - sanitized).abs() > f64::EPSILON;
        cfg.size = size;
        cfg.scaling = sanitized;
        drop(cfg);
        if changed {
            self.state.live_resize.note_metrics_changed();
        }
    }

    /// Updates the layer color space and marks configuration stale so the next frame reconfigures.
    pub fn set_color_space(&self, color_space: MacOSDawnColorSpace) {
        let mut cfg = self.state.layer_config.lock().unwrap_or_else(PoisonError::into_inner);
        if cfg.color_space != color_space {
            cfg.color_space = color_space;
            drop(cfg);
            *self.state.configured.lock().unwrap_or_else(PoisonError::into_inner) = None;
        }
    }

    /// Enters AppKit live resize (`presentsWithTransaction = YES`).
    pub fn begin_live_resize(&self) -> u64 {
        self.state.live_resize.begin_live_resize()
    }

    /// Leaves AppKit live resize and returns the pending transaction generation.
    pub fn end_live_resize(&self) -> u64 {
        self.state.live_resize.end_live_resize()
    }

    /// Completes a main-thread transaction for `generation` (called after AppKit commits the
    /// enclosing `CATransaction`).
    pub fn complete_main_thread_transaction(&self, generation: u64) -> bool {
        self.state.live_resize.complete_main_thread_transaction(generation)
    }

    /// Whether the surface is ready to render on `on_main_thread`.
    pub fn is_ready_for_thread(&self, on_main_thread: bool) -> bool {
        if self.is_disposed() || !self.state.ready.load(Ordering::Acquire) {
            return false;
        }
        let size = self.current_size();
        if size.width <= 0 || size.height <= 0 {
            return false;
        }
        self.state.live_resize.is_ready_for_thread(on_main_thread)
    }

    /// Number of surface configurations applied.
    pub fn reconfigure_count(&self) -> u32 {
        self.state.reconfigures.load(Ordering::Acquire)
    }

    /// Number of frames successfully presented.
    pub fn frames_presented(&self) -> u64 {
        self.state.frames_presented.load(Ordering::Acquire)
    }

    /// Whether the surface has been disposed.
    pub fn is_disposed(&self) -> bool {
        self.state.disposed.load(Ordering::Acquire)
    }

    /// Current surface configuration, if configured.
    pub fn current_configuration(&self) -> Option<DawnSurfaceConfiguration> {
        *self.state.configured.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Closes the surface (idempotent alias for `IDawnPlatformSurface::dispose` used by
    /// `TopLevelImpl::dispose`).
    pub fn close(&self) {
        IDawnPlatformSurface::dispose(self);
    }

    fn current_size(&self) -> PixelSize {
        if let Some(provider) = &self.state.metrics_provider {
            let (size, scaling, ready) = provider();
            self.state.ready.store(ready && !self.is_disposed(), Ordering::Release);
            let mut cfg = self.state.layer_config.lock().unwrap_or_else(PoisonError::into_inner);
            cfg.size = size;
            cfg.scaling = sanitize_scaling(scaling);
            return size;
        }
        self.state.layer_config.lock().unwrap_or_else(PoisonError::into_inner).size
    }

    fn current_scaling(&self) -> f64 {
        if let Some(provider) = &self.state.metrics_provider {
            let (_, scaling, _) = provider();
            let sanitized = sanitize_scaling(scaling);
            self.state.layer_config.lock().unwrap_or_else(PoisonError::into_inner).scaling = sanitized;
            return sanitized;
        }
        self.state.layer_config.lock().unwrap_or_else(PoisonError::into_inner).scaling
    }

    fn resolve_hooks(&self, context: &dyn IDawnPlatformGraphicsContext) -> Option<Arc<dyn MacOSDawnSurfaceHooks>> {
        if let Some(hooks) = &self.state.hooks {
            return Some(hooks.clone());
        }
        context
            .device()
            .try_get_feature(TypeId::of::<Arc<dyn MacOSDawnSurfaceHooks>>())
            .and_then(|any| any.downcast::<Arc<dyn MacOSDawnSurfaceHooks>>().ok())
            .map(|rc| (*rc).clone())
    }

    fn ensure_native_surface(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
        hooks: &dyn MacOSDawnSurfaceHooks,
    ) -> Result<*mut c_void, DawnError> {
        let existing = self.state.native_surface.load(Ordering::Acquire);
        if existing != 0 {
            return Ok(existing as *mut c_void);
        }
        let layer = self.metal_layer();
        if layer.is_null() {
            return Err(DawnError::from_status("MacOSDawnSurface::create_surface", DawnStatus::SurfaceLost));
        }
        let created = hooks.create_surface(context, layer)?;
        if created.is_null() {
            return Err(DawnError::from_status("MacOSDawnSurface::create_surface", DawnStatus::Error));
        }
        self.state.native_surface.store(created as usize, Ordering::Release);
        Ok(created)
    }

    fn release_native_surface(&self) {
        let handle = self.state.native_surface.swap(0, Ordering::AcqRel);
        if handle != 0 {
            if let Some(hooks) = &self.state.hooks {
                hooks.destroy_surface(handle as *mut c_void);
            }
        }
    }

    fn mark_device_lost(&self) {
        self.state.device_lost.store(true, Ordering::Release);
        *self.state.configured.lock().unwrap_or_else(PoisonError::into_inner) = None;
        self.release_native_surface();
    }
}

impl IPlatformRenderSurface for MacOSDawnSurface {
    fn is_ready(&self) -> bool {
        self.is_ready_for_thread(is_main_thread())
    }

    fn try_get_surface_kind(&self, kind: TypeId) -> Option<Rc<dyn Any>> {
        if kind == TypeId::of::<dyn IDawnPlatformSurface>() {
            let view: Rc<dyn IDawnPlatformSurface> = Rc::new(MacOSDawnSurfaceView { state: self.state.clone() });
            return Some(Rc::new(view));
        }
        None
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IDawnPlatformSurface for MacOSDawnSurface {
    fn scaling(&self) -> f64 {
        self.current_scaling()
    }

    fn size(&self) -> PixelSize {
        self.current_size()
    }

    fn preferred_format(&self) -> DawnTextureFormat {
        self.layer_config().pixel_format
    }

    fn is_y_flipped(&self) -> bool {
        false
    }

    fn surface_handle(&self) -> *mut c_void {
        self.state.native_surface.load(Ordering::Acquire) as *mut c_void
    }

    fn configure(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
        config: &DawnSurfaceConfiguration,
    ) -> Result<(), DawnError> {
        if self.is_disposed() {
            return Err(DawnError::from_status("MacOSDawnSurface::configure", DawnStatus::SurfaceLost));
        }
        if config.size.width <= 0 || config.size.height <= 0 {
            return Err(DawnError::from_status("MacOSDawnSurface::configure", DawnStatus::Error));
        }
        if context.is_lost() {
            self.mark_device_lost();
            return Err(DawnError::from_status("MacOSDawnSurface::configure", DawnStatus::DeviceLost));
        }

        if self.state.device_lost.swap(false, Ordering::AcqRel) {
            self.release_native_surface();
        }

        let mut layer_config = self.layer_config();
        layer_config.size = config.size;
        layer_config.pixel_format = config.format;
        layer_config.opaque = matches!(config.alpha_mode, DawnCompositeAlphaMode::Opaque);
        *self.state.layer_config.lock().unwrap_or_else(PoisonError::into_inner) = layer_config;

        if let Some(hooks) = self.resolve_hooks(context) {
            let handle = self.ensure_native_surface(context, &*hooks)?;
            hooks.configure_surface(context, handle, config, &layer_config)?;
        }

        *self.state.configured.lock().unwrap_or_else(PoisonError::into_inner) = Some(*config);
        self.state.reconfigures.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }

    fn acquire_next_texture(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
    ) -> Result<DawnTextureInfo, DawnSurfaceAcquireError> {
        if self.is_disposed() {
            return Err(DawnSurfaceAcquireError::Lost);
        }
        if context.is_lost() {
            self.mark_device_lost();
            return Err(DawnSurfaceAcquireError::DeviceLost);
        }
        let on_main = is_main_thread();
        if !self.state.live_resize.is_ready_for_thread(on_main) {
            return Err(DawnSurfaceAcquireError::NotReady);
        }
        let size = self.current_size();
        if size.width <= 0 || size.height <= 0 {
            return Err(DawnSurfaceAcquireError::Outdated);
        }
        let config = self.current_configuration().ok_or(DawnSurfaceAcquireError::Outdated)?;
        if config.size != size {
            return Err(DawnSurfaceAcquireError::Outdated);
        }

        let frame_mode = self.state.live_resize.begin_frame(on_main);
        *self.state.last_frame_mode.lock().unwrap_or_else(PoisonError::into_inner) = Some(frame_mode);

        if let Some(hooks) = self.resolve_hooks(context) {
            let handle = self.state.native_surface.load(Ordering::Acquire) as *mut c_void;
            if handle.is_null() {
                return Err(DawnSurfaceAcquireError::Lost);
            }
            let result = hooks.acquire_next_texture(context, handle, &config);
            if matches!(result, Err(DawnSurfaceAcquireError::DeviceLost | DawnSurfaceAcquireError::Lost)) {
                self.mark_device_lost();
            }
            return result;
        }

        let offscreen = context
            .create_offscreen_texture(config.size, config.format, config.usage)
            .map_err(DawnSurfaceAcquireError::Other)?;
        let info = offscreen.texture_info();
        *self.state.fallback_texture.lock().unwrap_or_else(PoisonError::into_inner) = Some(offscreen);
        Ok(info)
    }

    fn present(&self, context: &dyn IDawnPlatformGraphicsContext) -> Result<(), DawnError> {
        if self.is_disposed() {
            return Err(DawnError::from_status("MacOSDawnSurface::present", DawnStatus::SurfaceLost));
        }
        if context.is_lost() {
            self.mark_device_lost();
            return Err(DawnError::from_status("MacOSDawnSurface::present", DawnStatus::DeviceLost));
        }
        let frame_mode = self.state.last_frame_mode.lock().unwrap_or_else(PoisonError::into_inner).take();
        let present_with_transaction = matches!(frame_mode, Some(MacOSDawnFrameMode::MainThreadTransaction { .. }));

        if let Some(hooks) = self.resolve_hooks(context) {
            let handle = self.state.native_surface.load(Ordering::Acquire) as *mut c_void;
            if handle.is_null() {
                return Err(DawnError::from_status("MacOSDawnSurface::present", DawnStatus::SurfaceLost));
            }
            if let Err(err) = hooks.present_surface(context, handle, present_with_transaction) {
                if matches!(err.status(), Some(DawnStatus::DeviceLost | DawnStatus::SurfaceLost)) {
                    self.mark_device_lost();
                }
                return Err(err);
            }
        }
        *self.state.fallback_texture.lock().unwrap_or_else(PoisonError::into_inner) = None;
        self.state.frames_presented.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }

    fn dispose(&self) {
        if self.state.disposed.swap(true, Ordering::AcqRel) {
            return;
        }
        self.state.ready.store(false, Ordering::Release);
        *self.state.configured.lock().unwrap_or_else(PoisonError::into_inner) = None;
        *self.state.fallback_texture.lock().unwrap_or_else(PoisonError::into_inner) = None;
        self.release_native_surface();
    }
}

struct MacOSDawnSurfaceView {
    state: Arc<MacOSDawnSurfaceState>,
}

impl MacOSDawnSurfaceView {
    fn as_surface(&self) -> MacOSDawnSurface {
        MacOSDawnSurface { state: self.state.clone() }
    }
}

impl IPlatformRenderSurface for MacOSDawnSurfaceView {
    fn is_ready(&self) -> bool {
        self.as_surface().is_ready()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IDawnPlatformSurface for MacOSDawnSurfaceView {
    fn scaling(&self) -> f64 {
        self.as_surface().scaling()
    }

    fn size(&self) -> PixelSize {
        self.as_surface().size()
    }

    fn preferred_format(&self) -> DawnTextureFormat {
        self.as_surface().preferred_format()
    }

    fn is_y_flipped(&self) -> bool {
        self.as_surface().is_y_flipped()
    }

    fn surface_handle(&self) -> *mut c_void {
        self.as_surface().surface_handle()
    }

    fn configure(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
        config: &DawnSurfaceConfiguration,
    ) -> Result<(), DawnError> {
        self.as_surface().configure(context, config)
    }

    fn acquire_next_texture(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
    ) -> Result<DawnTextureInfo, DawnSurfaceAcquireError> {
        self.as_surface().acquire_next_texture(context)
    }

    fn present(&self, context: &dyn IDawnPlatformGraphicsContext) -> Result<(), DawnError> {
        self.as_surface().present(context)
    }

    fn dispose(&self) {
        self.as_surface().dispose()
    }
}

/// [`IDawnSurfacePlatformSurfaceFactory`] recognizing macOS [`MacOSDawnSurface`] instances.
pub struct MacOSDawnSurfaceFactory {
    hooks: Option<Arc<dyn MacOSDawnSurfaceHooks>>,
}

impl MacOSDawnSurfaceFactory {
    /// Creates a new macOS Dawn surface factory.
    pub fn new(hooks: Option<Arc<dyn MacOSDawnSurfaceHooks>>) -> Self {
        Self { hooks }
    }
}

impl IDawnSurfacePlatformSurfaceFactory for MacOSDawnSurfaceFactory {
    fn can_render_to_surface(
        &self,
        _context: &dyn IDawnPlatformGraphicsContext,
        surface: &Arc<dyn IPlatformRenderSurface>,
    ) -> bool {
        surface.as_any().downcast_ref::<MacOSDawnSurface>().is_some()
    }

    fn create_surface(
        &self,
        _context: &dyn IDawnPlatformGraphicsContext,
        surface: &Arc<dyn IPlatformRenderSurface>,
    ) -> Rc<dyn IDawnPlatformSurface> {
        let Some(existing) = surface.as_any().downcast_ref::<MacOSDawnSurface>() else {
            panic!("MacOSDawnSurfaceFactory::create_surface called with unsupported surface");
        };
        if existing.state.hooks.is_some() || self.hooks.is_none() {
            return Rc::new(MacOSDawnSurfaceView { state: existing.state.clone() });
        }
        let cloned = MacOSDawnSurface::with_hooks(
            existing.metal_layer(),
            existing.ns_view(),
            existing.layer_config(),
            self.hooks.clone(),
            existing.state.metrics_provider.clone(),
        );
        Rc::new(MacOSDawnSurfaceView { state: cloned.state.clone() })
    }
}

/// Resolves the macOS Dawn backend preference list (Metal primary).
pub fn resolve_macos_dawn_backends(options: &DawnOptions) -> Vec<DawnBackendType> {
    options.resolved_backend_priority_for_os("macos")
}

/// Normalizes [`DawnOptions`] for macOS Metal execution (Metal backend + premultiplied alpha).
pub fn prepare_macos_dawn_options(options: Option<DawnOptions>) -> DawnOptions {
    let mut opts = options.unwrap_or_default().with_env_overrides();
    opts.preferred_backends = resolve_macos_dawn_backends(&opts);
    opts.yielding = true;
    if opts.alpha_mode == DawnCompositeAlphaMode::Auto {
        opts.alpha_mode = DawnCompositeAlphaMode::Premultiplied;
    }
    opts
}

/// macOS platform graphics backed by [`DawnPlatformGraphics`] over Metal (`CAMetalLayer`, #2418).
pub struct MacOSDawnPlatformGraphics {
    inner: Arc<DawnPlatformGraphics>,
    apple_features: MacOSDawnAppleFeatures,
    backend_priority: Vec<DawnBackendType>,
}

impl MacOSDawnPlatformGraphics {
    /// Creates macOS Dawn platform graphics wrapping `inner`.
    pub fn new(
        inner: Arc<DawnPlatformGraphics>,
        apple_features: MacOSDawnAppleFeatures,
        backend_priority: Vec<DawnBackendType>,
    ) -> Arc<Self> {
        Arc::new(Self { inner, apple_features, backend_priority })
    }

    /// Underlying [`DawnPlatformGraphics`].
    pub fn dawn_graphics(&self) -> &Arc<DawnPlatformGraphics> {
        &self.inner
    }

    /// Apple Metal Dawn feature configuration (command-buffer timestamps disabled, SSBOs enabled).
    pub fn apple_features(&self) -> MacOSDawnAppleFeatures {
        self.apple_features
    }

    /// Resolved backend priority order (`[Metal]`).
    pub fn backend_priority(&self) -> &[DawnBackendType] {
        &self.backend_priority
    }
}

impl IPlatformGraphics for MacOSDawnPlatformGraphics {
    fn uses_shared_context(&self) -> bool {
        self.inner.uses_shared_context()
    }

    fn create_context(&self) -> Rc<dyn IPlatformGraphicsContext> {
        self.inner.create_context()
    }

    fn get_shared_context(&self) -> Rc<dyn IPlatformGraphicsContext> {
        self.inner.get_shared_context()
    }

    fn as_feature_provider(&self) -> Option<&dyn IOptionalFeatureProvider> {
        self.inner.as_feature_provider()
    }
}

/// Entry point initializing [`MacOSDawnPlatformGraphics`] for `FerroNativePlatform`.
pub struct MacOSDawnSupport;

impl MacOSDawnSupport {
    /// Initializes macOS Dawn platform graphics using registered or explicit [`DawnOptions`],
    /// [`IDawnDeviceFactory`], and [`MacOSDawnSurfaceHooks`].
    pub fn try_initialize(
        options: Option<DawnOptions>,
        device_factory: Option<Arc<dyn IDawnDeviceFactory>>,
        hooks: Option<Arc<dyn MacOSDawnSurfaceHooks>>,
    ) -> Option<Arc<MacOSDawnPlatformGraphics>> {
        let locator = FerroLocator::current();
        let resolved_options = prepare_macos_dawn_options(
            options.or_else(|| locator.get_service::<DawnOptions>().map(|o| (*o).clone())),
        );
        let backend_priority = resolve_macos_dawn_backends(&resolved_options);
        let factory = device_factory
            .or_else(|| locator.get_service::<Arc<dyn IDawnDeviceFactory>>().map(|f| (*f).clone()));
        let resolved_hooks = hooks
            .or_else(|| locator.get_service::<Arc<dyn MacOSDawnSurfaceHooks>>().map(|h| (*h).clone()));

        let mut platform_options = DawnPlatformSpecificOptions::default();
        platform_options.set_surface_factory(Arc::new(MacOSDawnSurfaceFactory::new(resolved_hooks)));

        let graphics = DawnPlatformGraphics::try_create(&resolved_options, platform_options, factory)?;
        Some(MacOSDawnPlatformGraphics::new(graphics, MacOSDawnAppleFeatures::default(), backend_priority))
    }
}

fn sanitize_scaling(scaling: f64) -> f64 {
    if scaling.is_finite() && scaling > 0.0 { scaling } else { 1.0 }
}

#[cfg(target_os = "macos")]
fn is_main_thread() -> bool {
    // SAFETY: `pthread_main_np` is a thread-safe Apple libSystem call returning 1 on the main
    // thread and 0 on secondary threads.
    extern "C" {
        fn pthread_main_np() -> std::ffi::c_int;
    }
    unsafe { pthread_main_np() != 0 }
}

#[cfg(not(target_os = "macos"))]
fn is_main_thread() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_platform_core::Disposable;
    use ferroui_dawn::{DawnAdapterInfo, IDawnDevice};

    struct StubDevice {
        lost: AtomicBool,
    }

    impl IOptionalFeatureProvider for StubDevice {
        fn try_get_feature(&self, _feature_type: TypeId) -> Option<Rc<dyn Any>> {
            None
        }
    }

    impl IDawnDevice for StubDevice {
        fn instance_handle(&self) -> *mut c_void {
            0x1100 as *mut c_void
        }
        fn adapter_handle(&self) -> *mut c_void {
            0x1200 as *mut c_void
        }
        fn device_handle(&self) -> *mut c_void {
            0x1300 as *mut c_void
        }
        fn queue_handle(&self) -> *mut c_void {
            0x1400 as *mut c_void
        }
        fn backend_type(&self) -> DawnBackendType {
            DawnBackendType::Metal
        }
        fn adapter_info(&self) -> DawnAdapterInfo {
            DawnAdapterInfo {
                backend_type: DawnBackendType::Metal,
                device: "Apple M-series (Stub)".to_string(),
                ..DawnAdapterInfo::default()
            }
        }
        fn is_lost(&self) -> bool {
            self.lost.load(Ordering::Acquire)
        }
        fn lock(&self) -> Rc<dyn ferroui_platform_core::IDisposable> {
            Disposable::empty()
        }
        fn dispose(&self) {
            self.lost.store(true, Ordering::Release);
        }
    }

    struct StubFactory(Arc<StubDevice>);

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

    struct MockMacOSHooks {
        created: AtomicU32,
        configured: AtomicU32,
        tx_presents: AtomicU32,
        async_presents: AtomicU32,
        destroyed: AtomicU32,
    }

    impl MockMacOSHooks {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                created: AtomicU32::new(0),
                configured: AtomicU32::new(0),
                tx_presents: AtomicU32::new(0),
                async_presents: AtomicU32::new(0),
                destroyed: AtomicU32::new(0),
            })
        }
    }

    impl MacOSDawnSurfaceHooks for MockMacOSHooks {
        fn create_surface(
            &self,
            _context: &dyn IDawnPlatformGraphicsContext,
            metal_layer: *mut c_void,
        ) -> Result<*mut c_void, DawnError> {
            assert!(!metal_layer.is_null());
            self.created.fetch_add(1, Ordering::AcqRel);
            Ok(0xCA00 as *mut c_void)
        }

        fn configure_surface(
            &self,
            _context: &dyn IDawnPlatformGraphicsContext,
            _surface: *mut c_void,
            _config: &DawnSurfaceConfiguration,
            _layer_config: &MacOSDawnLayerConfig,
        ) -> Result<(), DawnError> {
            self.configured.fetch_add(1, Ordering::AcqRel);
            Ok(())
        }

        fn acquire_next_texture(
            &self,
            _context: &dyn IDawnPlatformGraphicsContext,
            _surface: *mut c_void,
            config: &DawnSurfaceConfiguration,
        ) -> Result<DawnTextureInfo, DawnSurfaceAcquireError> {
            Ok(DawnTextureInfo::from_texture(0xBEEF as *mut c_void, config.size, config.format, config.usage))
        }

        fn present_surface(
            &self,
            _context: &dyn IDawnPlatformGraphicsContext,
            _surface: *mut c_void,
            present_with_transaction: bool,
        ) -> Result<(), DawnError> {
            if present_with_transaction {
                self.tx_presents.fetch_add(1, Ordering::AcqRel);
            } else {
                self.async_presents.fetch_add(1, Ordering::AcqRel);
            }
            Ok(())
        }

        fn destroy_surface(&self, _surface: *mut c_void) {
            self.destroyed.fetch_add(1, Ordering::AcqRel);
        }
    }

    #[test]
    fn macos_dawn_options_select_metal_and_disable_command_buffer_timestamps() {
        let opts = prepare_macos_dawn_options(None);
        assert_eq!(resolve_macos_dawn_backends(&opts), vec![DawnBackendType::Metal]);
        assert_eq!(opts.alpha_mode, DawnCompositeAlphaMode::Premultiplied);
        let features = MacOSDawnAppleFeatures::default();
        assert!(features.disable_command_buffer_timestamps);
        assert!(features.enable_storage_buffers);
        assert!(MACOS_DAWN_DISABLED_TOGGLES.contains(&"metal_enable_command_buffer_timestamps"));
    }

    #[test]
    fn cooperative_live_resize_gates_background_threads_and_tracks_generations() {
        let coord = MacOSLiveResizeCoordinator::new();
        assert!(coord.is_ready_for_thread(true));
        assert!(coord.is_ready_for_thread(false));
        assert!(!coord.presents_with_transaction());

        // Off-thread render sets GPU drain flag for the next main-thread resize frame.
        assert_eq!(coord.begin_frame(false), MacOSDawnFrameMode::AsyncRenderThread);

        let g1 = coord.begin_live_resize();
        assert!(coord.in_live_resize());
        assert!(coord.presents_with_transaction());
        assert!(coord.is_ready_for_thread(true));
        assert!(!coord.is_ready_for_thread(false));

        // Main-thread frame during live resize demands GPU drain and bumps generation.
        let frame = coord.begin_frame(true);
        let MacOSDawnFrameMode::MainThreadTransaction { generation: g2, needs_gpu_drain } = frame else {
            panic!("expected main-thread transaction frame");
        };
        assert!(needs_gpu_drain);
        assert!(g2 > g1);
        assert!(!coord.complete_main_thread_transaction(g2), "still in live resize");

        // Ending live resize still gates background frames until the main queue finishes g3.
        let g3 = coord.end_live_resize();
        assert!(!coord.in_live_resize());
        assert!(!coord.is_ready_for_thread(false));
        assert!(!coord.complete_main_thread_transaction(g2), "stale generation must not clear");
        assert!(coord.complete_main_thread_transaction(g3));
        assert!(!coord.presents_with_transaction());
        assert!(coord.is_ready_for_thread(false));
    }

    #[test]
    fn macos_dawn_surface_configure_resize_colorspace_and_dispose() {
        let device = Arc::new(StubDevice { lost: AtomicBool::new(false) });
        let hooks = MockMacOSHooks::new();
        let platform = MacOSDawnSupport::try_initialize(
            Some(DawnOptions::default()),
            Some(Arc::new(StubFactory(device))),
            Some(hooks.clone()),
        )
        .expect("macOS Dawn graphics created");
        assert_eq!(platform.backend_priority(), &[DawnBackendType::Metal]);

        let base_ctx = platform.dawn_graphics().create_context();
        let ctx = base_ctx
            .try_get_feature(TypeId::of::<dyn IDawnPlatformGraphicsContext>())
            .and_then(|any| any.downcast_ref::<Rc<dyn IDawnPlatformGraphicsContext>>().cloned())
            .expect("dawn context");
        let layer_cfg = MacOSDawnLayerConfig {
            size: PixelSize::new(1600, 1000),
            scaling: 2.0,
            color_space: MacOSDawnColorSpace::Srgb,
            opaque: false,
            pixel_format: DawnTextureFormat::Bgra8Unorm,
        };
        let surface = MacOSDawnSurface::with_hooks(0xCAFE as *mut c_void, std::ptr::null_mut(), layer_cfg, Some(hooks.clone()), None);
        assert!(surface.is_ready_for_thread(true));
        assert_eq!(surface.scaling(), 2.0);
        assert_eq!(surface.preferred_format(), DawnTextureFormat::Bgra8Unorm);

        let config = layer_cfg.to_surface_configuration(DawnPresentMode::Fifo);
        surface.configure(&*ctx, &config).expect("configure");
        assert_eq!(hooks.created.load(Ordering::Acquire), 1);
        assert_eq!(hooks.configured.load(Ordering::Acquire), 1);

        let tex = surface.acquire_next_texture(&*ctx).expect("acquire");
        assert_eq!(tex.pixel_size, PixelSize::new(1600, 1000));
        surface.present(&*ctx).expect("present");
        assert_eq!(surface.frames_presented(), 1);

        // Resize marks metrics pending: a background thread yields `NotReady` until the main
        // thread clears its transaction, and an unconfigured size mismatch reports `Outdated`.
        surface.update_metrics(PixelSize::new(2048, 1280), 2.0);
        assert!(!surface.is_ready_for_thread(false));
        assert!(surface.is_ready_for_thread(true));
        if !is_main_thread() {
            assert_eq!(surface.acquire_next_texture(&*ctx), Err(DawnSurfaceAcquireError::NotReady));
            let MacOSDawnFrameMode::MainThreadTransaction { generation, .. } = surface.live_resize().begin_frame(true)
            else {
                panic!("expected main-thread transaction frame");
            };
            assert!(surface.complete_main_thread_transaction(generation));
            assert!(surface.is_ready_for_thread(false));
        }
        assert_eq!(surface.acquire_next_texture(&*ctx), Err(DawnSurfaceAcquireError::Outdated));

        surface.set_color_space(MacOSDawnColorSpace::DisplayP3);
        assert!(surface.current_configuration().is_none());
        let resized = surface.layer_config().to_surface_configuration(DawnPresentMode::Fifo);
        surface.configure(&*ctx, &resized).expect("reconfigure");
        assert_eq!(surface.reconfigure_count(), 2);

        surface.close();
        assert!(surface.is_disposed());
        assert_eq!(hooks.destroyed.load(Ordering::Acquire), 1);
        surface.close();
        assert_eq!(hooks.destroyed.load(Ordering::Acquire), 1);
    }
}
