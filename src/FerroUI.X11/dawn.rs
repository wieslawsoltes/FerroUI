//! Optional Dawn (WebGPU over Vulkan / OpenGLES / DesktopGL) platform graphics and X11 window
//! surface integration (`FerroUI.X11`, #2420).
//!
//! Compiled only when the opt-in `dawn` feature is enabled, keeping default GLX/EGL/software
//! builds free of any Dawn dependency or startup overhead.
//!
//! Supports Xlib (`Display*` + `XID`, `wgpu::SurfaceSourceXlibWindow`) and XCB
//! (`xcb_connection_t*` + `u32`, `wgpu::SurfaceSourceXCBWindow`) bindings with Linux Dawn backend
//! fallback priority (`Vulkan -> OpenGLES -> OpenGL`).

use crate::x11_info::X11Info;
use crate::x11_window::SurfacePlatformHandle;
use crate::xlib::{XDisplay, XID};
use ferroui_graphics_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_graphics_contracts::platform::{IPlatformGraphics, IPlatformGraphicsContext};
use ferroui_platform_core::platform::IOptionalFeatureProvider;
use ferroui_geometry::PixelSize;
use ferroui_platform_core::{FerroLocator, LocatorExtensions};
use ferroui_platform_core::platform::IPlatformHandle;
use ferroui_windowing_contracts::platform::INativePlatformHandleSurface;
use ferroui_dawn::{
    DawnBackendType, DawnCompositeAlphaMode, DawnError, DawnOffscreenTexture, DawnOptions, DawnPlatformGraphics,
    DawnPlatformSpecificOptions, DawnStatus, DawnSurfaceAcquireError, DawnSurfaceConfiguration, DawnTextureFormat,
    DawnTextureInfo, IDawnDeviceFactory, IDawnPlatformGraphicsContext, IDawnPlatformSurface,
    IDawnSurfacePlatformSurfaceFactory,
};
use std::any::{Any, TypeId};
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// Native X11 window binding passed to Dawn (`wgpu::SurfaceSourceXlibWindow` or
/// `wgpu::SurfaceSourceXCBWindow`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum X11DawnWindowBinding {
    /// Xlib connection (`Display*`) and window (`Window` / `XID`).
    Xlib { display: usize, window: u64 },
    /// XCB connection (`xcb_connection_t*`) and window (`xcb_window_t`).
    Xcb { connection: usize, window: u32 },
}

impl X11DawnWindowBinding {
    /// Creates an Xlib window binding from `display` and `window`.
    pub fn from_xlib(display: XDisplay, window: XID) -> Self {
        Self::Xlib { display: display.as_ptr() as usize, window: window as u64 }
    }

    /// Whether the binding carries non-null connection and non-zero window identifiers.
    pub const fn is_valid(&self) -> bool {
        match *self {
            Self::Xlib { display, window } => display != 0 && window != 0,
            Self::Xcb { connection, window } => connection != 0 && window != 0,
        }
    }
}

/// Native Dawn `wgpu::Surface` integration hooks for X11 (`SurfaceSourceXlibWindow` /
/// `SurfaceSourceXCBWindow`).
pub trait X11DawnSurfaceHooks: Send + Sync {
    /// Creates a `WGPUSurface` for `binding`.
    fn create_surface(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
        binding: X11DawnWindowBinding,
    ) -> Result<*mut c_void, DawnError>;

    /// Configures `surface` with `config`.
    fn configure_surface(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
        surface: *mut c_void,
        config: &DawnSurfaceConfiguration,
    ) -> Result<(), DawnError>;

    /// Acquires the next `WGPUTexture` drawable from `surface`.
    fn acquire_next_texture(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
        surface: *mut c_void,
        config: &DawnSurfaceConfiguration,
    ) -> Result<DawnTextureInfo, DawnSurfaceAcquireError>;

    /// Presents `surface`.
    fn present_surface(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
        surface: *mut c_void,
    ) -> Result<(), DawnError>;

    /// Destroys a `WGPUSurface` created by [`create_surface`](Self::create_surface).
    fn destroy_surface(&self, surface: *mut c_void);
}

type MetricsProvider = Arc<dyn Fn() -> (PixelSize, f64, bool) + Send + Sync>;

struct X11DawnSurfaceState {
    binding: Mutex<X11DawnWindowBinding>,
    size: Mutex<PixelSize>,
    scaling_bits: AtomicU64,
    ready: AtomicBool,
    disposed: AtomicBool,
    device_lost: AtomicBool,
    native_surface: AtomicUsize,
    configured: Mutex<Option<DawnSurfaceConfiguration>>,
    reconfigures: AtomicU32,
    frames_presented: AtomicU64,
    fallback_texture: Mutex<Option<DawnOffscreenTexture>>,
    hooks: Option<Arc<dyn X11DawnSurfaceHooks>>,
    metrics_provider: Option<MetricsProvider>,
}

/// X11 Dawn render surface over an Xlib/XCB window (`Display*` + `XID`, #2420).
pub struct X11DawnSurface {
    state: Arc<X11DawnSurfaceState>,
}

impl X11DawnSurface {
    /// Creates an X11 Dawn surface for `binding` with explicit pixel `size` and DPI `scaling`.
    pub fn new(binding: X11DawnWindowBinding, size: PixelSize, scaling: f64) -> Arc<Self> {
        Self::with_hooks(binding, size, scaling, None, None)
    }

    /// Creates an X11 Dawn surface with optional [`X11DawnSurfaceHooks`] and live metrics provider.
    pub fn with_hooks(
        binding: X11DawnWindowBinding,
        size: PixelSize,
        scaling: f64,
        hooks: Option<Arc<dyn X11DawnSurfaceHooks>>,
        metrics_provider: Option<MetricsProvider>,
    ) -> Arc<Self> {
        Arc::new(Self {
            state: Arc::new(X11DawnSurfaceState {
                binding: Mutex::new(binding),
                size: Mutex::new(size),
                scaling_bits: AtomicU64::new(sanitize_scaling(scaling).to_bits()),
                ready: AtomicBool::new(binding.is_valid()),
                disposed: AtomicBool::new(false),
                device_lost: AtomicBool::new(false),
                native_surface: AtomicUsize::new(0),
                configured: Mutex::new(None),
                reconfigures: AtomicU32::new(0),
                frames_presented: AtomicU64::new(0),
                fallback_texture: Mutex::new(None),
                hooks,
                metrics_provider,
            }),
        })
    }

    /// Current native X11 binding (`Xlib` or `Xcb`).
    pub fn binding(&self) -> X11DawnWindowBinding {
        *self.state.binding.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Updates pixel size and DPI scaling (e.g. after `ConfigureNotify`).
    pub fn resize(&self, size: PixelSize, scaling: f64) {
        *self.state.size.lock().unwrap_or_else(PoisonError::into_inner) = size;
        self.state.scaling_bits.store(sanitize_scaling(scaling).to_bits(), Ordering::Release);
    }

    /// Rebinds the surface to a new X11 window handle, releasing any stale native `WGPUSurface`.
    pub fn rebind(&self, binding: X11DawnWindowBinding) {
        self.release_native_surface();
        *self.state.binding.lock().unwrap_or_else(PoisonError::into_inner) = binding;
        *self.state.configured.lock().unwrap_or_else(PoisonError::into_inner) = None;
        if !self.is_disposed() {
            self.state.ready.store(binding.is_valid(), Ordering::Release);
        }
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

    /// Current configuration, if configured.
    pub fn current_configuration(&self) -> Option<DawnSurfaceConfiguration> {
        *self.state.configured.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn current_metrics(&self) -> (PixelSize, f64, bool) {
        if let Some(provider) = &self.state.metrics_provider {
            let (size, scaling, ready) = provider();
            let sanitized = sanitize_scaling(scaling);
            *self.state.size.lock().unwrap_or_else(PoisonError::into_inner) = size;
            self.state.scaling_bits.store(sanitized.to_bits(), Ordering::Release);
            let is_ready = ready && !self.is_disposed() && self.binding().is_valid();
            self.state.ready.store(is_ready, Ordering::Release);
            return (size, sanitized, is_ready);
        }
        let size = *self.state.size.lock().unwrap_or_else(PoisonError::into_inner);
        let scaling = f64::from_bits(self.state.scaling_bits.load(Ordering::Acquire));
        let ready = !self.is_disposed() && self.state.ready.load(Ordering::Acquire) && self.binding().is_valid();
        (size, scaling, ready)
    }

    fn resolve_hooks(&self, context: &dyn IDawnPlatformGraphicsContext) -> Option<Arc<dyn X11DawnSurfaceHooks>> {
        if let Some(hooks) = &self.state.hooks {
            return Some(hooks.clone());
        }
        context
            .device()
            .try_get_feature(TypeId::of::<Arc<dyn X11DawnSurfaceHooks>>())
            .and_then(|any| any.downcast::<Arc<dyn X11DawnSurfaceHooks>>().ok())
            .map(|rc| (*rc).clone())
    }

    fn ensure_native_surface(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
        hooks: &dyn X11DawnSurfaceHooks,
    ) -> Result<*mut c_void, DawnError> {
        let existing = self.state.native_surface.load(Ordering::Acquire);
        if existing != 0 {
            return Ok(existing as *mut c_void);
        }
        let binding = self.binding();
        if !binding.is_valid() {
            return Err(DawnError::from_status("X11DawnSurface::create_surface", DawnStatus::SurfaceLost));
        }
        let created = hooks.create_surface(context, binding)?;
        if created.is_null() {
            return Err(DawnError::from_status("X11DawnSurface::create_surface", DawnStatus::Error));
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

impl IPlatformRenderSurface for X11DawnSurface {
    fn is_ready(&self) -> bool {
        let (size, _, ready) = self.current_metrics();
        ready && size.width > 0 && size.height > 0
    }

    fn try_get_surface_kind(&self, kind: TypeId) -> Option<Rc<dyn Any>> {
        if kind == TypeId::of::<dyn IDawnPlatformSurface>() {
            let view: Rc<dyn IDawnPlatformSurface> = Rc::new(X11DawnSurfaceView { state: self.state.clone() });
            return Some(Rc::new(view));
        }
        None
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IDawnPlatformSurface for X11DawnSurface {
    fn scaling(&self) -> f64 {
        self.current_metrics().1
    }

    fn size(&self) -> PixelSize {
        self.current_metrics().0
    }

    fn preferred_format(&self) -> DawnTextureFormat {
        DawnTextureFormat::Bgra8Unorm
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
            return Err(DawnError::from_status("X11DawnSurface::configure", DawnStatus::SurfaceLost));
        }
        if config.size.width <= 0 || config.size.height <= 0 {
            return Err(DawnError::from_status("X11DawnSurface::configure", DawnStatus::Error));
        }
        if context.is_lost() {
            self.mark_device_lost();
            return Err(DawnError::from_status("X11DawnSurface::configure", DawnStatus::DeviceLost));
        }
        if self.state.device_lost.swap(false, Ordering::AcqRel) {
            self.release_native_surface();
        }
        *self.state.size.lock().unwrap_or_else(PoisonError::into_inner) = config.size;
        if let Some(hooks) = self.resolve_hooks(context) {
            let handle = self.ensure_native_surface(context, &*hooks)?;
            hooks.configure_surface(context, handle, config)?;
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
        let (size, _, ready) = self.current_metrics();
        if !ready || size.width <= 0 || size.height <= 0 {
            return Err(DawnSurfaceAcquireError::NotReady);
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
        if self.is_disposed() {
            return Err(DawnError::from_status("X11DawnSurface::present", DawnStatus::SurfaceLost));
        }
        if context.is_lost() {
            self.mark_device_lost();
            return Err(DawnError::from_status("X11DawnSurface::present", DawnStatus::DeviceLost));
        }
        if let Some(hooks) = self.resolve_hooks(context) {
            let handle = self.state.native_surface.load(Ordering::Acquire) as *mut c_void;
            if handle.is_null() {
                return Err(DawnError::from_status("X11DawnSurface::present", DawnStatus::SurfaceLost));
            }
            if let Err(err) = hooks.present_surface(context, handle) {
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

struct X11DawnSurfaceView {
    state: Arc<X11DawnSurfaceState>,
}

impl X11DawnSurfaceView {
    fn as_surface(&self) -> X11DawnSurface {
        X11DawnSurface { state: self.state.clone() }
    }
}

impl IPlatformRenderSurface for X11DawnSurfaceView {
    fn is_ready(&self) -> bool {
        self.as_surface().is_ready()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IDawnPlatformSurface for X11DawnSurfaceView {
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

fn xid_surface(surface: &dyn IPlatformRenderSurface) -> Option<&SurfacePlatformHandle> {
    surface.as_any().downcast_ref::<SurfacePlatformHandle>().filter(|handle| handle.handle_descriptor() == Some("XID"))
}

/// [`IDawnSurfacePlatformSurfaceFactory`] adapting X11 `SurfacePlatformHandle` (`"XID"`) and
/// [`X11DawnSurface`] handles to Dawn `wgpu::Surface` (`wgpu::SurfaceSourceXlibWindow`).
pub struct X11DawnSurfaceFactory {
    display: usize,
    hooks: Option<Arc<dyn X11DawnSurfaceHooks>>,
}

impl X11DawnSurfaceFactory {
    /// Creates an X11 Dawn surface factory bound to `display` (`Display*`).
    pub fn new(display: XDisplay, hooks: Option<Arc<dyn X11DawnSurfaceHooks>>) -> Self {
        Self { display: display.as_ptr() as usize, hooks }
    }

    /// Creates an X11 Dawn surface factory from a raw `Display*` pointer address (for tests / interop).
    pub fn from_raw_display(display: usize, hooks: Option<Arc<dyn X11DawnSurfaceHooks>>) -> Self {
        Self { display, hooks }
    }
}

impl IDawnSurfacePlatformSurfaceFactory for X11DawnSurfaceFactory {
    fn can_render_to_surface(
        &self,
        _context: &dyn IDawnPlatformGraphicsContext,
        surface: &Arc<dyn IPlatformRenderSurface>,
    ) -> bool {
        surface.as_any().downcast_ref::<X11DawnSurface>().is_some() || xid_surface(&**surface).is_some()
    }

    fn create_surface(
        &self,
        _context: &dyn IDawnPlatformGraphicsContext,
        surface: &Arc<dyn IPlatformRenderSurface>,
    ) -> Rc<dyn IDawnPlatformSurface> {
        if let Some(existing) = surface.as_any().downcast_ref::<X11DawnSurface>() {
            if existing.state.hooks.is_some() || self.hooks.is_none() {
                return Rc::new(X11DawnSurfaceView { state: existing.state.clone() });
            }
            let wrapped = X11DawnSurface::with_hooks(
                existing.binding(),
                existing.size(),
                existing.scaling(),
                self.hooks.clone(),
                existing.state.metrics_provider.clone(),
            );
            return Rc::new(X11DawnSurfaceView { state: wrapped.state.clone() });
        }

        let Some(handle) = xid_surface(&**surface) else {
            panic!("X11DawnSurfaceFactory::create_surface called with unsupported surface");
        };
        let window = IPlatformHandle::handle(handle) as u64;
        let size = INativePlatformHandleSurface::size(handle);
        let scaling = INativePlatformHandleSurface::scaling(handle);
        let surface_arc = surface.clone();
        let metrics_provider: MetricsProvider = Arc::new(move || {
            let Some(h) = xid_surface(&*surface_arc) else {
                return (PixelSize::default(), 1.0, false);
            };
            (INativePlatformHandleSurface::size(h), INativePlatformHandleSurface::scaling(h), surface_arc.is_ready())
        });
        let created = X11DawnSurface::with_hooks(
            X11DawnWindowBinding::Xlib { display: self.display, window },
            size,
            scaling,
            self.hooks.clone(),
            Some(metrics_provider),
        );
        Rc::new(X11DawnSurfaceView { state: created.state.clone() })
    }
}

/// Resolves Linux Dawn backend fallback priority (`Vulkan -> OpenGLES -> OpenGL`).
pub fn resolve_linux_dawn_backends(options: &DawnOptions) -> Vec<DawnBackendType> {
    options.resolved_backend_priority_for_os("linux")
}

/// Normalizes [`DawnOptions`] for Linux X11 (`Vulkan -> OpenGLES -> OpenGL`).
pub fn prepare_x11_dawn_options(options: Option<DawnOptions>) -> DawnOptions {
    let mut opts = options.unwrap_or_default().with_env_overrides();
    opts.preferred_backends = resolve_linux_dawn_backends(&opts);
    opts.yielding = true;
    if opts.alpha_mode == DawnCompositeAlphaMode::Auto {
        opts.alpha_mode = DawnCompositeAlphaMode::Premultiplied;
    }
    opts
}

/// X11 platform graphics backed by [`DawnPlatformGraphics`] (`Vulkan -> OpenGLES -> OpenGL`, #2420).
pub struct X11DawnPlatformGraphics {
    inner: Arc<DawnPlatformGraphics>,
    backend_priority: Vec<DawnBackendType>,
}

impl X11DawnPlatformGraphics {
    /// Wraps `inner` with its resolved Linux backend fallback list.
    pub fn new(inner: Arc<DawnPlatformGraphics>, backend_priority: Vec<DawnBackendType>) -> Arc<Self> {
        Arc::new(Self { inner, backend_priority })
    }

    /// Underlying [`DawnPlatformGraphics`].
    pub fn dawn_graphics(&self) -> &Arc<DawnPlatformGraphics> {
        &self.inner
    }

    /// Resolved Linux backend fallback priority (`Vulkan -> OpenGLES -> OpenGL`).
    pub fn backend_priority(&self) -> &[DawnBackendType] {
        &self.backend_priority
    }
}

impl IPlatformGraphics for X11DawnPlatformGraphics {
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

/// Entry point initializing [`X11DawnPlatformGraphics`] for `FerroX11Platform`.
pub struct X11DawnSupport;

impl X11DawnSupport {
    /// Initializes X11 Dawn platform graphics bound to `info.deferred_display()`.
    pub fn try_initialize(
        info: &X11Info,
        options: Option<DawnOptions>,
        device_factory: Option<Arc<dyn IDawnDeviceFactory>>,
        hooks: Option<Arc<dyn X11DawnSurfaceHooks>>,
    ) -> Option<Arc<X11DawnPlatformGraphics>> {
        Self::try_initialize_for_display(info.deferred_display().as_ptr() as usize, options, device_factory, hooks)
    }

    /// Initializes X11 Dawn platform graphics for a raw `Display*` pointer address.
    pub fn try_initialize_for_display(
        display: usize,
        options: Option<DawnOptions>,
        device_factory: Option<Arc<dyn IDawnDeviceFactory>>,
        hooks: Option<Arc<dyn X11DawnSurfaceHooks>>,
    ) -> Option<Arc<X11DawnPlatformGraphics>> {
        let locator = FerroLocator::current();
        let resolved_options = prepare_x11_dawn_options(
            options.or_else(|| locator.get_service::<DawnOptions>().map(|o| (*o).clone())),
        );
        let backend_priority = resolve_linux_dawn_backends(&resolved_options);
        let factory = device_factory
            .or_else(|| locator.get_service::<Arc<dyn IDawnDeviceFactory>>().map(|f| (*f).clone()));
        let resolved_hooks = hooks
            .or_else(|| locator.get_service::<Arc<dyn X11DawnSurfaceHooks>>().map(|h| (*h).clone()));

        let mut platform_options = DawnPlatformSpecificOptions::default();
        platform_options.set_surface_factory(Arc::new(X11DawnSurfaceFactory::from_raw_display(
            display,
            resolved_hooks,
        )));

        let graphics = DawnPlatformGraphics::try_create(&resolved_options, platform_options, factory)?;
        Some(X11DawnPlatformGraphics::new(graphics, backend_priority))
    }
}

fn sanitize_scaling(scaling: f64) -> f64 {
    if scaling.is_finite() && scaling > 0.0 { scaling } else { 1.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_platform_core::Disposable;
    use ferroui_dawn::{DawnAdapterInfo, DawnPresentMode, IDawnDevice};

    struct StubLinuxDevice {
        backend: DawnBackendType,
        lost: AtomicBool,
    }

    impl IOptionalFeatureProvider for StubLinuxDevice {
        fn try_get_feature(&self, _feature_type: TypeId) -> Option<Rc<dyn Any>> {
            None
        }
    }

    impl IDawnDevice for StubLinuxDevice {
        fn instance_handle(&self) -> *mut c_void {
            0x3100 as *mut c_void
        }
        fn adapter_handle(&self) -> *mut c_void {
            0x3200 as *mut c_void
        }
        fn device_handle(&self) -> *mut c_void {
            0x3300 as *mut c_void
        }
        fn queue_handle(&self) -> *mut c_void {
            0x3400 as *mut c_void
        }
        fn backend_type(&self) -> DawnBackendType {
            self.backend
        }
        fn adapter_info(&self) -> DawnAdapterInfo {
            DawnAdapterInfo { backend_type: self.backend, device: "Mesa lavapipe (Stub)".to_string(), ..Default::default() }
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

    struct StubFactory(Arc<StubLinuxDevice>);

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

    struct MockX11Hooks {
        bindings: Mutex<Vec<X11DawnWindowBinding>>,
        destroyed: AtomicU32,
    }

    impl MockX11Hooks {
        fn new() -> Arc<Self> {
            Arc::new(Self { bindings: Mutex::new(Vec::new()), destroyed: AtomicU32::new(0) })
        }
    }

    impl X11DawnSurfaceHooks for MockX11Hooks {
        fn create_surface(
            &self,
            _context: &dyn IDawnPlatformGraphicsContext,
            binding: X11DawnWindowBinding,
        ) -> Result<*mut c_void, DawnError> {
            self.bindings.lock().unwrap().push(binding);
            Ok(0xA110 as *mut c_void)
        }
        fn configure_surface(
            &self,
            _context: &dyn IDawnPlatformGraphicsContext,
            _surface: *mut c_void,
            _config: &DawnSurfaceConfiguration,
        ) -> Result<(), DawnError> {
            Ok(())
        }
        fn acquire_next_texture(
            &self,
            _context: &dyn IDawnPlatformGraphicsContext,
            _surface: *mut c_void,
            config: &DawnSurfaceConfiguration,
        ) -> Result<DawnTextureInfo, DawnSurfaceAcquireError> {
            Ok(DawnTextureInfo::from_texture(0x1111 as *mut c_void, config.size, config.format, config.usage))
        }
        fn present_surface(
            &self,
            _context: &dyn IDawnPlatformGraphicsContext,
            _surface: *mut c_void,
        ) -> Result<(), DawnError> {
            Ok(())
        }
        fn destroy_surface(&self, _surface: *mut c_void) {
            self.destroyed.fetch_add(1, Ordering::AcqRel);
        }
    }

    #[test]
    fn x11_dawn_backend_priority_is_vulkan_opengles_opengl() {
        let opts = prepare_x11_dawn_options(None);
        assert_eq!(
            resolve_linux_dawn_backends(&opts),
            vec![DawnBackendType::Vulkan, DawnBackendType::OpenGLES, DawnBackendType::OpenGL]
        );
        assert_eq!(opts.alpha_mode, DawnCompositeAlphaMode::Premultiplied);
    }

    #[test]
    fn x11_dawn_surface_supports_xlib_and_xcb_bindings_resize_and_disposal() {
        let device = Arc::new(StubLinuxDevice { backend: DawnBackendType::Vulkan, lost: AtomicBool::new(false) });
        let hooks = MockX11Hooks::new();
        let platform = X11DawnSupport::try_initialize_for_display(
            0xDEAD,
            Some(DawnOptions::default()),
            Some(Arc::new(StubFactory(device))),
            Some(hooks.clone()),
        )
        .expect("X11 Dawn graphics created");
        assert_eq!(
            platform.backend_priority(),
            &[DawnBackendType::Vulkan, DawnBackendType::OpenGLES, DawnBackendType::OpenGL]
        );

        let base_ctx = platform.dawn_graphics().create_context();
        let ctx = base_ctx
            .try_get_feature(TypeId::of::<dyn IDawnPlatformGraphicsContext>())
            .and_then(|any| any.downcast_ref::<Rc<dyn IDawnPlatformGraphicsContext>>().cloned())
            .expect("dawn context");

        let xlib_binding = X11DawnWindowBinding::Xlib { display: 0xDEAD, window: 0x42 };
        let surface = X11DawnSurface::with_hooks(xlib_binding, PixelSize::new(1280, 720), 1.5, Some(hooks.clone()), None);
        assert!(surface.is_ready());
        assert_eq!(surface.scaling(), 1.5);

        let mut config = DawnSurfaceConfiguration::new(PixelSize::new(1280, 720), DawnTextureFormat::Bgra8Unorm);
        config.present_mode = DawnPresentMode::Fifo;
        surface.configure(&*ctx, &config).expect("configure");
        assert_eq!(surface.acquire_next_texture(&*ctx).expect("acquire").pixel_size, PixelSize::new(1280, 720));
        surface.present(&*ctx).expect("present");
        assert_eq!(surface.frames_presented(), 1);

        // Rebind to XCB window releases old native surface cleanly.
        let xcb_binding = X11DawnWindowBinding::Xcb { connection: 0xCAFE, window: 99 };
        surface.rebind(xcb_binding);
        assert_eq!(hooks.destroyed.load(Ordering::Acquire), 1);
        surface.resize(PixelSize::new(1920, 1080), 2.0);
        let resized = DawnSurfaceConfiguration::new(PixelSize::new(1920, 1080), DawnTextureFormat::Bgra8Unorm);
        surface.configure(&*ctx, &resized).expect("reconfigure");
        assert_eq!(hooks.bindings.lock().unwrap().as_slice(), &[xlib_binding, xcb_binding]);

        surface.dispose();
        assert!(surface.is_disposed());
        assert_eq!(hooks.destroyed.load(Ordering::Acquire), 2);
    }
}
