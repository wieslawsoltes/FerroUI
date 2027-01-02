//! Optional Dawn (WebGPU over Metal) platform graphics and `CAMetalLayer` surface integration
//! for iOS (`FerroUI.iOS`, #2419).
//!
//! Compiled only when the opt-in `dawn` feature is enabled, preserving zero binary-size and
//! startup overhead for default iOS native Graphite Metal builds.
//!
//! Wraps `FerroView`'s `CAMetalLayer` (`BGRA8Unorm`, Retina `contentsScale`, Direct-to-Display
//! opaque scanout, cooperative `presentsWithTransaction` rotation/resize synchronization, and
//! background/foreground lifecycle pause/resume handling).

use ferroui_graphics_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_graphics_contracts::platform::{IPlatformGraphics, IPlatformGraphicsContext};
use ferroui_platform_core::IOptionalFeatureProvider;
use ferroui_geometry::PixelSize;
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
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// Lifecycle state of an iOS Dawn surface across background/foreground transitions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum IosDawnLifecycleState {
    /// Foregrounded and ready for Metal drawable acquisition and presentation.
    Active = 0,
    /// App backgrounded (`UIApplicationDidEnterBackgroundNotification`); GPU work is suspended
    /// because iOS terminates apps that submit Metal commands from the background.
    Paused = 1,
    /// Surface permanently disposed.
    Disposed = 2,
}

impl IosDawnLifecycleState {
    fn from_u8(raw: u8) -> Self {
        match raw {
            0 => Self::Active,
            1 => Self::Paused,
            _ => Self::Disposed,
        }
    }
}

/// Configuration describing `FerroView`'s `CAMetalLayer` bound to Dawn on iOS.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IosDawnLayerConfig {
    /// Backing drawable pixel format (`Bgra8Unorm` on iOS Metal).
    pub pixel_format: DawnTextureFormat,
    /// Opaque flag (`true` by default so CoreAnimation promotes the layer to Direct-to-Display).
    pub opaque: bool,
    /// Backing drawable size in physical device pixels.
    pub size: PixelSize,
    /// Retina backing scale factor (`UIScreen.scale`, e.g. 2.0 or 3.0).
    pub scaling: f64,
}

impl Default for IosDawnLayerConfig {
    fn default() -> Self {
        Self {
            pixel_format: DawnTextureFormat::Bgra8Unorm,
            opaque: true,
            size: PixelSize::new(1, 1),
            scaling: 1.0,
        }
    }
}

impl IosDawnLayerConfig {
    /// Converts this iOS layer configuration into a [`DawnSurfaceConfiguration`].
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

/// Native Dawn `wgpu::Surface` (`wgpu::SurfaceSourceMetalLayer`) hooks for iOS.
pub trait IosDawnSurfaceHooks: Send + Sync {
    /// Creates a `WGPUSurface` bound to `FerroView`'s `CAMetalLayer*`.
    fn create_surface(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
        metal_layer: *mut c_void,
    ) -> Result<*mut c_void, DawnError>;

    /// Configures `surface` with `config` and synchronizes iOS `CAMetalLayer` properties.
    fn configure_surface(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
        surface: *mut c_void,
        config: &DawnSurfaceConfiguration,
        layer_config: &IosDawnLayerConfig,
    ) -> Result<(), DawnError>;

    /// Acquires the next `WGPUTexture` drawable from `surface`.
    fn acquire_next_texture(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
        surface: *mut c_void,
        config: &DawnSurfaceConfiguration,
    ) -> Result<DawnTextureInfo, DawnSurfaceAcquireError>;

    /// Presents `surface` (with optional `presentsWithTransaction` synchronous commit).
    fn present_surface(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
        surface: *mut c_void,
        present_with_transaction: bool,
    ) -> Result<(), DawnError>;

    /// Destroys a `WGPUSurface` created by [`create_surface`](Self::create_surface).
    fn destroy_surface(&self, surface: *mut c_void);
}

#[cfg(target_os = "ios")]
struct IosNativeLayerRetention {
    layer: Arc<crate::metal::SharedLayer>,
    shared: Arc<crate::metal::SurfaceShared>,
}

struct IosDawnSurfaceState {
    metal_layer: AtomicUsize,
    layer_config: Mutex<IosDawnLayerConfig>,
    lifecycle: AtomicU8,
    presents_with_transaction: AtomicBool,
    device_lost: AtomicBool,
    native_surface: AtomicUsize,
    configured: Mutex<Option<DawnSurfaceConfiguration>>,
    reconfigures: AtomicU32,
    frames_presented: AtomicU64,
    fallback_texture: Mutex<Option<DawnOffscreenTexture>>,
    hooks: Option<Arc<dyn IosDawnSurfaceHooks>>,
    #[cfg(target_os = "ios")]
    native: Option<IosNativeLayerRetention>,
}

/// iOS Dawn render surface wrapping `FerroView`'s `CAMetalLayer` with Retina scaling,
/// `presentsWithTransaction` rotation/resize synchronization, and pause/resume lifecycle
/// protection (#2419).
pub struct IosDawnSurface {
    state: Arc<IosDawnSurfaceState>,
}

impl IosDawnSurface {
    /// Creates an iOS Dawn surface bound to `metal_layer` (`CAMetalLayer*`) with `layer_config`.
    pub fn new(metal_layer: *mut c_void, layer_config: IosDawnLayerConfig) -> Arc<Self> {
        Self::with_hooks(metal_layer, layer_config, None)
    }

    /// Creates an iOS Dawn surface with optional [`IosDawnSurfaceHooks`].
    pub fn with_hooks(
        metal_layer: *mut c_void,
        mut layer_config: IosDawnLayerConfig,
        hooks: Option<Arc<dyn IosDawnSurfaceHooks>>,
    ) -> Arc<Self> {
        layer_config.scaling = sanitize_scaling(layer_config.scaling);
        let initial_lifecycle = if metal_layer.is_null() {
            IosDawnLifecycleState::Paused
        } else {
            IosDawnLifecycleState::Active
        };
        Arc::new(Self {
            state: Arc::new(IosDawnSurfaceState {
                metal_layer: AtomicUsize::new(metal_layer as usize),
                layer_config: Mutex::new(layer_config),
                lifecycle: AtomicU8::new(initial_lifecycle as u8),
                presents_with_transaction: AtomicBool::new(false),
                device_lost: AtomicBool::new(false),
                native_surface: AtomicUsize::new(0),
                configured: Mutex::new(None),
                reconfigures: AtomicU32::new(0),
                frames_presented: AtomicU64::new(0),
                fallback_texture: Mutex::new(None),
                hooks,
                #[cfg(target_os = "ios")]
                native: None,
            }),
        })
    }

    /// Creates an iOS Dawn surface retaining `FerroView`'s `CAMetalLayer` and reading live
    /// layout metrics (`pending_layout`) from [`SurfaceShared`](crate::metal::SurfaceShared).
    #[cfg(target_os = "ios")]
    pub(crate) fn from_metal_layer(
        layer: objc2::rc::Retained<objc2_quartz_core::CAMetalLayer>,
        shared: Arc<crate::metal::SurfaceShared>,
        hooks: Option<Arc<dyn IosDawnSurfaceHooks>>,
    ) -> Arc<Self> {
        let layer_ptr = objc2::rc::Retained::as_ptr(&layer) as *mut c_void;
        let (size, scaling) = shared.pending_layout();
        let layer_config = IosDawnLayerConfig {
            pixel_format: DawnTextureFormat::Bgra8Unorm,
            opaque: true,
            size,
            scaling: sanitize_scaling(scaling),
        };
        Arc::new(Self {
            state: Arc::new(IosDawnSurfaceState {
                metal_layer: AtomicUsize::new(layer_ptr as usize),
                layer_config: Mutex::new(layer_config),
                lifecycle: AtomicU8::new(IosDawnLifecycleState::Active as u8),
                presents_with_transaction: AtomicBool::new(false),
                device_lost: AtomicBool::new(false),
                native_surface: AtomicUsize::new(0),
                configured: Mutex::new(None),
                reconfigures: AtomicU32::new(0),
                frames_presented: AtomicU64::new(0),
                fallback_texture: Mutex::new(None),
                hooks,
                native: Some(IosNativeLayerRetention {
                    layer: Arc::new(crate::metal::SharedLayer(layer)),
                    shared,
                }),
            }),
        })
    }

    /// Raw `CAMetalLayer*` pointer.
    pub fn metal_layer(&self) -> *mut c_void {
        self.state.metal_layer.load(Ordering::Acquire) as *mut c_void
    }

    /// Current iOS layer configuration.
    pub fn layer_config(&self) -> IosDawnLayerConfig {
        self.sync_native_layout();
        *self.state.layer_config.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Current lifecycle state (`Active`, `Paused`, or `Disposed`).
    pub fn lifecycle_state(&self) -> IosDawnLifecycleState {
        IosDawnLifecycleState::from_u8(self.state.lifecycle.load(Ordering::Acquire))
    }

    /// Updates pixel size and Retina scale factor (e.g. from `layoutSubviews` or orientation change).
    pub fn update_layout(&self, size: PixelSize, scaling: f64) {
        let sanitized = sanitize_scaling(scaling);
        let mut cfg = self.state.layer_config.lock().unwrap_or_else(PoisonError::into_inner);
        cfg.size = size;
        cfg.scaling = sanitized;
    }

    /// Suspends rendering when the iOS app enters the background (`UIApplicationDidEnterBackground`).
    /// Releases any pending fallback texture so backgrounded Metal work is never submitted.
    pub fn pause(&self) {
        if self.lifecycle_state() == IosDawnLifecycleState::Disposed {
            return;
        }
        self.state.lifecycle.store(IosDawnLifecycleState::Paused as u8, Ordering::Release);
        *self.state.fallback_texture.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// Resumes rendering when the iOS app returns to the foreground (`UIApplicationWillEnterForeground`).
    /// Clears cached surface configuration so the next frame reconfigures against current bounds.
    pub fn resume(&self) {
        if self.lifecycle_state() == IosDawnLifecycleState::Disposed {
            return;
        }
        if !self.metal_layer().is_null() {
            *self.state.configured.lock().unwrap_or_else(PoisonError::into_inner) = None;
            self.state.lifecycle.store(IosDawnLifecycleState::Active as u8, Ordering::Release);
        }
    }

    /// Sets whether the surface is currently presenting synchronously inside a `CATransaction`
    /// (rotation/resize synchronization matching `MetalRenderTarget`).
    pub fn set_presents_with_transaction(&self, enabled: bool) {
        self.state.presents_with_transaction.store(enabled, Ordering::Release);
    }

    /// Whether synchronous `CATransaction` presentation is active.
    pub fn presents_with_transaction(&self) -> bool {
        self.state.presents_with_transaction.load(Ordering::Acquire)
    }

    /// Checks readiness for `on_main_thread`: returns `false` when paused, disposed, zero-sized,
    /// or off the main thread during a `presentsWithTransaction` resize/rotation commit.
    pub fn is_ready_for_thread(&self, on_main_thread: bool) -> bool {
        if self.lifecycle_state() != IosDawnLifecycleState::Active || self.metal_layer().is_null() {
            return false;
        }
        let cfg = self.layer_config();
        if cfg.size.width <= 0 || cfg.size.height <= 0 {
            return false;
        }
        if !on_main_thread && self.is_in_transaction_mode() {
            return false;
        }
        true
    }

    /// Number of surface configurations applied.
    pub fn reconfigure_count(&self) -> u32 {
        self.state.reconfigures.load(Ordering::Acquire)
    }

    /// Number of frames presented.
    pub fn frames_presented(&self) -> u64 {
        self.state.frames_presented.load(Ordering::Acquire)
    }

    /// Current configuration, if configured.
    pub fn current_configuration(&self) -> Option<DawnSurfaceConfiguration> {
        *self.state.configured.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn is_in_transaction_mode(&self) -> bool {
        if self.state.presents_with_transaction.load(Ordering::Acquire) {
            return true;
        }
        #[cfg(target_os = "ios")]
        if let Some(native) = &self.state.native {
            return native.layer.0.presentsWithTransaction();
        }
        false
    }

    fn sync_native_layout(&self) {
        #[cfg(target_os = "ios")]
        if let Some(native) = &self.state.native {
            let (size, scaling) = native.shared.pending_layout();
            let mut cfg = self.state.layer_config.lock().unwrap_or_else(PoisonError::into_inner);
            cfg.size = size;
            cfg.scaling = sanitize_scaling(scaling);
        }
    }

    fn resolve_hooks(&self, context: &dyn IDawnPlatformGraphicsContext) -> Option<Arc<dyn IosDawnSurfaceHooks>> {
        if let Some(hooks) = &self.state.hooks {
            return Some(hooks.clone());
        }
        context
            .device()
            .try_get_feature(TypeId::of::<Arc<dyn IosDawnSurfaceHooks>>())
            .and_then(|any| any.downcast::<Arc<dyn IosDawnSurfaceHooks>>().ok())
            .map(|rc| (*rc).clone())
    }

    fn ensure_native_surface(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
        hooks: &dyn IosDawnSurfaceHooks,
    ) -> Result<*mut c_void, DawnError> {
        let existing = self.state.native_surface.load(Ordering::Acquire);
        if existing != 0 {
            return Ok(existing as *mut c_void);
        }
        let layer = self.metal_layer();
        if layer.is_null() {
            return Err(DawnError::from_status("IosDawnSurface::create_surface", DawnStatus::SurfaceLost));
        }
        let created = hooks.create_surface(context, layer)?;
        if created.is_null() {
            return Err(DawnError::from_status("IosDawnSurface::create_surface", DawnStatus::Error));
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

impl IPlatformRenderSurface for IosDawnSurface {
    fn is_ready(&self) -> bool {
        self.is_ready_for_thread(is_main_thread())
    }

    fn try_get_surface_kind(&self, kind: TypeId) -> Option<Rc<dyn Any>> {
        if kind == TypeId::of::<dyn IDawnPlatformSurface>() {
            let view: Rc<dyn IDawnPlatformSurface> = Rc::new(IosDawnSurfaceView { state: self.state.clone() });
            return Some(Rc::new(view));
        }
        None
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IDawnPlatformSurface for IosDawnSurface {
    fn scaling(&self) -> f64 {
        self.layer_config().scaling
    }

    fn size(&self) -> PixelSize {
        self.layer_config().size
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
        match self.lifecycle_state() {
            IosDawnLifecycleState::Disposed => {
                return Err(DawnError::from_status("IosDawnSurface::configure", DawnStatus::SurfaceLost));
            }
            IosDawnLifecycleState::Paused => {
                return Err(DawnError::from_status("IosDawnSurface::configure", DawnStatus::SurfaceLost));
            }
            IosDawnLifecycleState::Active => {}
        }
        if config.size.width <= 0 || config.size.height <= 0 {
            return Err(DawnError::from_status("IosDawnSurface::configure", DawnStatus::Error));
        }
        if context.is_lost() {
            self.mark_device_lost();
            return Err(DawnError::from_status("IosDawnSurface::configure", DawnStatus::DeviceLost));
        }

        if self.state.device_lost.swap(false, Ordering::AcqRel) {
            self.release_native_surface();
        }

        let mut layer_config = self.layer_config();
        layer_config.size = config.size;
        layer_config.pixel_format = config.format;
        layer_config.opaque = matches!(config.alpha_mode, DawnCompositeAlphaMode::Opaque);
        *self.state.layer_config.lock().unwrap_or_else(PoisonError::into_inner) = layer_config;

        #[cfg(target_os = "ios")]
        if let Some(native) = &self.state.native {
            use objc2_core_foundation::CGSize;
            use objc2_quartz_core::CATransaction;
            CATransaction::begin();
            CATransaction::setDisableActions(true);
            native.layer.0.setDrawableSize(CGSize {
                width: f64::from(config.size.width),
                height: f64::from(config.size.height),
            });
            native.layer.0.setContentsScale(layer_config.scaling);
            native.layer.0.setOpaque(layer_config.opaque && !native.shared.shows_what_is_below());
            CATransaction::commit();
        }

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
        match self.lifecycle_state() {
            IosDawnLifecycleState::Disposed => return Err(DawnSurfaceAcquireError::Lost),
            IosDawnLifecycleState::Paused => return Err(DawnSurfaceAcquireError::Outdated),
            IosDawnLifecycleState::Active => {}
        }
        if context.is_lost() {
            self.mark_device_lost();
            return Err(DawnSurfaceAcquireError::DeviceLost);
        }
        let on_main = is_main_thread();
        if !on_main && self.is_in_transaction_mode() {
            return Err(DawnSurfaceAcquireError::NotReady);
        }
        let size = self.size();
        if size.width <= 0 || size.height <= 0 {
            return Err(DawnSurfaceAcquireError::Outdated);
        }
        let config = self.current_configuration().ok_or(DawnSurfaceAcquireError::Outdated)?;
        if config.size != size {
            return Err(DawnSurfaceAcquireError::Outdated);
        }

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
        if self.lifecycle_state() != IosDawnLifecycleState::Active {
            return Err(DawnError::from_status("IosDawnSurface::present", DawnStatus::SurfaceLost));
        }
        if context.is_lost() {
            self.mark_device_lost();
            return Err(DawnError::from_status("IosDawnSurface::present", DawnStatus::DeviceLost));
        }
        let present_with_transaction = self.is_in_transaction_mode();
        if let Some(hooks) = self.resolve_hooks(context) {
            let handle = self.state.native_surface.load(Ordering::Acquire) as *mut c_void;
            if handle.is_null() {
                return Err(DawnError::from_status("IosDawnSurface::present", DawnStatus::SurfaceLost));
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
        let prev = self.state.lifecycle.swap(IosDawnLifecycleState::Disposed as u8, Ordering::AcqRel);
        if prev == IosDawnLifecycleState::Disposed as u8 {
            return;
        }
        *self.state.configured.lock().unwrap_or_else(PoisonError::into_inner) = None;
        *self.state.fallback_texture.lock().unwrap_or_else(PoisonError::into_inner) = None;
        self.release_native_surface();
    }
}

struct IosDawnSurfaceView {
    state: Arc<IosDawnSurfaceState>,
}

impl IosDawnSurfaceView {
    fn as_surface(&self) -> IosDawnSurface {
        IosDawnSurface { state: self.state.clone() }
    }
}

impl IPlatformRenderSurface for IosDawnSurfaceView {
    fn is_ready(&self) -> bool {
        self.as_surface().is_ready()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IDawnPlatformSurface for IosDawnSurfaceView {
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

/// [`IDawnSurfacePlatformSurfaceFactory`] recognizing iOS [`IosDawnSurface`] instances.
pub struct IosDawnSurfaceFactory {
    hooks: Option<Arc<dyn IosDawnSurfaceHooks>>,
}

impl IosDawnSurfaceFactory {
    /// Creates a new iOS Dawn surface factory.
    pub fn new(hooks: Option<Arc<dyn IosDawnSurfaceHooks>>) -> Self {
        Self { hooks }
    }
}

impl IDawnSurfacePlatformSurfaceFactory for IosDawnSurfaceFactory {
    fn can_render_to_surface(
        &self,
        _context: &dyn IDawnPlatformGraphicsContext,
        surface: &Arc<dyn IPlatformRenderSurface>,
    ) -> bool {
        surface.as_any().downcast_ref::<IosDawnSurface>().is_some()
    }

    fn create_surface(
        &self,
        _context: &dyn IDawnPlatformGraphicsContext,
        surface: &Arc<dyn IPlatformRenderSurface>,
    ) -> Rc<dyn IDawnPlatformSurface> {
        let Some(existing) = surface.as_any().downcast_ref::<IosDawnSurface>() else {
            panic!("IosDawnSurfaceFactory::create_surface called with unsupported surface");
        };
        if existing.state.hooks.is_some() || self.hooks.is_none() {
            return Rc::new(IosDawnSurfaceView { state: existing.state.clone() });
        }
        let cloned = IosDawnSurface::with_hooks(existing.metal_layer(), existing.layer_config(), self.hooks.clone());
        Rc::new(IosDawnSurfaceView { state: cloned.state.clone() })
    }
}

/// Resolves the iOS Dawn backend preference list (Metal primary).
pub fn resolve_ios_dawn_backends(options: &DawnOptions) -> Vec<DawnBackendType> {
    options.resolved_backend_priority_for_os("ios")
}

/// Normalizes [`DawnOptions`] for iOS Metal execution (Metal backend + opaque scanout default).
pub fn prepare_ios_dawn_options(options: Option<DawnOptions>) -> DawnOptions {
    let mut opts = options.unwrap_or_default().with_env_overrides();
    opts.preferred_backends = resolve_ios_dawn_backends(&opts);
    opts.yielding = true;
    if opts.alpha_mode == DawnCompositeAlphaMode::Auto {
        opts.alpha_mode = DawnCompositeAlphaMode::Opaque;
    }
    opts
}

/// iOS platform graphics backed by [`DawnPlatformGraphics`] over Metal (`CAMetalLayer`, #2419).
pub struct IosDawnPlatformGraphics {
    inner: Arc<DawnPlatformGraphics>,
    backend_priority: Vec<DawnBackendType>,
}

impl IosDawnPlatformGraphics {
    /// Creates iOS Dawn platform graphics wrapping `inner`.
    pub fn new(inner: Arc<DawnPlatformGraphics>, backend_priority: Vec<DawnBackendType>) -> Arc<Self> {
        Arc::new(Self { inner, backend_priority })
    }

    /// Underlying [`DawnPlatformGraphics`].
    pub fn dawn_graphics(&self) -> &Arc<DawnPlatformGraphics> {
        &self.inner
    }

    /// Resolved backend priority order (`[Metal]`).
    pub fn backend_priority(&self) -> &[DawnBackendType] {
        &self.backend_priority
    }
}

impl IPlatformGraphics for IosDawnPlatformGraphics {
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

/// Entry point initializing [`IosDawnPlatformGraphics`] for iOS `Platform`.
pub struct IosDawnSupport;

impl IosDawnSupport {
    /// Initializes iOS Dawn platform graphics using registered or explicit [`DawnOptions`],
    /// [`IDawnDeviceFactory`], and [`IosDawnSurfaceHooks`].
    pub fn try_initialize(
        options: Option<DawnOptions>,
        device_factory: Option<Arc<dyn IDawnDeviceFactory>>,
        hooks: Option<Arc<dyn IosDawnSurfaceHooks>>,
    ) -> Option<Arc<IosDawnPlatformGraphics>> {
        let locator = FerroLocator::current();
        let resolved_options = prepare_ios_dawn_options(
            options.or_else(|| locator.get_service::<DawnOptions>().map(|o| (*o).clone())),
        );
        let backend_priority = resolve_ios_dawn_backends(&resolved_options);
        let factory = device_factory
            .or_else(|| locator.get_service::<Arc<dyn IDawnDeviceFactory>>().map(|f| (*f).clone()));
        let resolved_hooks = hooks
            .or_else(|| locator.get_service::<Arc<dyn IosDawnSurfaceHooks>>().map(|h| (*h).clone()));

        let mut platform_options = DawnPlatformSpecificOptions::default();
        platform_options.set_surface_factory(Arc::new(IosDawnSurfaceFactory::new(resolved_hooks)));

        let graphics = DawnPlatformGraphics::try_create(&resolved_options, platform_options, factory)?;
        Some(IosDawnPlatformGraphics::new(graphics, backend_priority))
    }
}

fn sanitize_scaling(scaling: f64) -> f64 {
    if scaling.is_finite() && scaling > 0.0 { scaling } else { 1.0 }
}

#[cfg(target_os = "ios")]
fn is_main_thread() -> bool {
    objc2_foundation::NSThread::isMainThread_class()
}

#[cfg(not(target_os = "ios"))]
fn is_main_thread() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_platform_core::Disposable;
    use ferroui_dawn::{DawnAdapterInfo, IDawnDevice};

    struct StubIosDevice {
        lost: AtomicBool,
    }

    impl IOptionalFeatureProvider for StubIosDevice {
        fn try_get_feature(&self, _feature_type: TypeId) -> Option<Rc<dyn Any>> {
            None
        }
    }

    impl IDawnDevice for StubIosDevice {
        fn instance_handle(&self) -> *mut c_void {
            0x2100 as *mut c_void
        }
        fn adapter_handle(&self) -> *mut c_void {
            0x2200 as *mut c_void
        }
        fn device_handle(&self) -> *mut c_void {
            0x2300 as *mut c_void
        }
        fn queue_handle(&self) -> *mut c_void {
            0x2400 as *mut c_void
        }
        fn backend_type(&self) -> DawnBackendType {
            DawnBackendType::Metal
        }
        fn adapter_info(&self) -> DawnAdapterInfo {
            DawnAdapterInfo {
                backend_type: DawnBackendType::Metal,
                device: "Apple A-series (Stub)".to_string(),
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

    struct StubFactory(Arc<StubIosDevice>);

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

    struct MockIosHooks {
        created: AtomicU32,
        configured: AtomicU32,
        tx_presents: AtomicU32,
        destroyed: AtomicU32,
    }

    impl MockIosHooks {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                created: AtomicU32::new(0),
                configured: AtomicU32::new(0),
                tx_presents: AtomicU32::new(0),
                destroyed: AtomicU32::new(0),
            })
        }
    }

    impl IosDawnSurfaceHooks for MockIosHooks {
        fn create_surface(
            &self,
            _context: &dyn IDawnPlatformGraphicsContext,
            metal_layer: *mut c_void,
        ) -> Result<*mut c_void, DawnError> {
            assert!(!metal_layer.is_null());
            self.created.fetch_add(1, Ordering::AcqRel);
            Ok(0x1050 as *mut c_void)
        }

        fn configure_surface(
            &self,
            _context: &dyn IDawnPlatformGraphicsContext,
            _surface: *mut c_void,
            _config: &DawnSurfaceConfiguration,
            _layer_config: &IosDawnLayerConfig,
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
            Ok(DawnTextureInfo::from_texture(0xFACE as *mut c_void, config.size, config.format, config.usage))
        }

        fn present_surface(
            &self,
            _context: &dyn IDawnPlatformGraphicsContext,
            _surface: *mut c_void,
            present_with_transaction: bool,
        ) -> Result<(), DawnError> {
            if present_with_transaction {
                self.tx_presents.fetch_add(1, Ordering::AcqRel);
            }
            Ok(())
        }

        fn destroy_surface(&self, _surface: *mut c_void) {
            self.destroyed.fetch_add(1, Ordering::AcqRel);
        }
    }

    #[test]
    fn ios_dawn_options_select_metal_and_opaque_scanout() {
        let opts = prepare_ios_dawn_options(None);
        assert_eq!(resolve_ios_dawn_backends(&opts), vec![DawnBackendType::Metal]);
        assert_eq!(opts.alpha_mode, DawnCompositeAlphaMode::Opaque);
    }

    #[test]
    fn ios_dawn_surface_retina_scaling_transaction_guard_and_pause_resume_lifecycle() {
        let device = Arc::new(StubIosDevice { lost: AtomicBool::new(false) });
        let hooks = MockIosHooks::new();
        let platform = IosDawnSupport::try_initialize(
            Some(DawnOptions::default()),
            Some(Arc::new(StubFactory(device))),
            Some(hooks.clone()),
        )
        .expect("iOS Dawn graphics created");
        assert_eq!(platform.backend_priority(), &[DawnBackendType::Metal]);

        let base_ctx = platform.dawn_graphics().create_context();
        let ctx = base_ctx
            .try_get_feature(TypeId::of::<dyn IDawnPlatformGraphicsContext>())
            .and_then(|any| any.downcast_ref::<Rc<dyn IDawnPlatformGraphicsContext>>().cloned())
            .expect("dawn context");
        let cfg = IosDawnLayerConfig {
            pixel_format: DawnTextureFormat::Bgra8Unorm,
            opaque: true,
            size: PixelSize::new(1179, 2556),
            scaling: 3.0,
        };
        let surface = IosDawnSurface::with_hooks(0xC0DE as *mut c_void, cfg, Some(hooks.clone()));
        assert_eq!(surface.lifecycle_state(), IosDawnLifecycleState::Active);
        assert_eq!(surface.scaling(), 3.0);
        assert_eq!(surface.preferred_format(), DawnTextureFormat::Bgra8Unorm);

        surface.configure(&*ctx, &cfg.to_surface_configuration(DawnPresentMode::Fifo)).expect("configure");
        assert_eq!(hooks.created.load(Ordering::Acquire), 1);

        // Rotation / synchronous transaction guard blocks background thread only.
        surface.set_presents_with_transaction(true);
        assert!(surface.is_ready_for_thread(true));
        assert!(!surface.is_ready_for_thread(false));

        let tex = surface.acquire_next_texture(&*ctx).expect("acquire");
        assert_eq!(tex.pixel_size, PixelSize::new(1179, 2556));
        surface.present(&*ctx).expect("present");
        assert_eq!(hooks.tx_presents.load(Ordering::Acquire), 1);
        assert_eq!(surface.frames_presented(), 1);
        surface.set_presents_with_transaction(false);

        // Background pause blocks acquire/present cleanly.
        surface.pause();
        assert_eq!(surface.lifecycle_state(), IosDawnLifecycleState::Paused);
        assert!(!surface.is_ready_for_thread(true));
        assert_eq!(surface.acquire_next_texture(&*ctx), Err(DawnSurfaceAcquireError::Outdated));
        assert!(surface.present(&*ctx).is_err());

        // Foreground resume clears configuration so rotation/layout reconfigures cleanly.
        surface.resume();
        assert_eq!(surface.lifecycle_state(), IosDawnLifecycleState::Active);
        assert!(surface.current_configuration().is_none());
        surface.update_layout(PixelSize::new(2556, 1179), 3.0);
        let rotated = surface.layer_config().to_surface_configuration(DawnPresentMode::Fifo);
        surface.configure(&*ctx, &rotated).expect("reconfigure after rotation");
        assert_eq!(surface.reconfigure_count(), 2);

        surface.dispose();
        assert_eq!(surface.lifecycle_state(), IosDawnLifecycleState::Disposed);
        assert_eq!(hooks.destroyed.load(Ordering::Acquire), 1);
        surface.dispose();
        assert_eq!(hooks.destroyed.load(Ordering::Acquire), 1);
    }
}
