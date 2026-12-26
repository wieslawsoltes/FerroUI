//! Optional Dawn (WebGPU over Vulkan / OpenGLES / DesktopGL) platform graphics and Wayland
//! `wl_surface` integration (`FerroUI.Wayland`, #2420).
//!
//! Compiled only when the opt-in `dawn` feature is enabled, keeping default EGL/SHM Wayland
//! builds free of any Dawn dependency or startup overhead.
//!
//! Modularized cleanly in its own file so rebasing alongside `WaylandRenderingMode::Vulkan`
//! (#2407) requires zero structural changes.

use crate::server::wayland_platform_graphics::{IWaylandGraphics, WaylandPlatformGraphics};
use ferroui_graphics_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_graphics_contracts::platform::{IPlatformGraphics, IPlatformGraphicsContext};
use ferroui_platform_core::platform::IOptionalFeatureProvider;
use ferroui_geometry::PixelSize;
use ferroui_platform_core::{FerroLocator, LocatorExtensions};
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

/// Native Wayland display + surface handle pair for `wgpu::SurfaceSourceWaylandSurface`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WaylandDawnSurfaceBinding {
    /// Raw `wl_display*` pointer.
    pub wl_display: usize,
    /// Raw `wl_surface*` pointer.
    pub wl_surface: usize,
}

impl WaylandDawnSurfaceBinding {
    /// Whether both `wl_display` and `wl_surface` are non-null.
    pub const fn is_valid(&self) -> bool {
        self.wl_display != 0 && self.wl_surface != 0
    }
}

/// Native Dawn `wgpu::Surface` (`wgpu::SurfaceSourceWaylandSurface`) integration hooks for Wayland.
pub trait WaylandDawnSurfaceHooks: Send + Sync {
    /// Creates a `WGPUSurface` from `binding` (`wl_display*` + `wl_surface*`).
    fn create_surface(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
        binding: WaylandDawnSurfaceBinding,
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

    /// Presents `surface` (implicitly committing the buffer to the compositor).
    fn present_surface(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
        surface: *mut c_void,
    ) -> Result<(), DawnError>;

    /// Destroys a `WGPUSurface` created by [`create_surface`](Self::create_surface).
    fn destroy_surface(&self, surface: *mut c_void);
}

/// Resolves Linux Wayland Dawn backend priority (`Vulkan -> OpenGLES -> OpenGL`).
pub fn resolve_wayland_dawn_backends(options: &DawnOptions) -> Vec<DawnBackendType> {
    options.resolved_backend_priority_for_os("linux")
}

/// Normalizes [`DawnOptions`] for Wayland (Linux backend fallback + premultiplied alpha for
/// transparent Wayland surfaces).
pub fn prepare_wayland_dawn_options(options: Option<DawnOptions>) -> DawnOptions {
    let mut opts = options.unwrap_or_default().with_env_overrides();
    opts.preferred_backends = resolve_wayland_dawn_backends(&opts);
    opts.yielding = true;
    if opts.alpha_mode == DawnCompositeAlphaMode::Auto {
        opts.alpha_mode = DawnCompositeAlphaMode::Premultiplied;
    }
    opts
}

/// Wayland Dawn backend bound to [`WaylandPlatformGraphics`] (`IWaylandGraphics`, #2420).
///
/// Participates in compositor reconnects via `WaylandPlatformGraphics::initialize` / `reset` and
/// `IPlatformGraphicsReadyStateFeature`.
pub struct WaylandDawnPlatformGraphics {
    inner: Arc<DawnPlatformGraphics>,
    wl_display: usize,
    backend_priority: Vec<DawnBackendType>,
    disposed: AtomicBool,
}

impl WaylandDawnPlatformGraphics {
    /// Creates a Wayland Dawn graphics backend bound to `wl_display`.
    pub fn new(
        inner: Arc<DawnPlatformGraphics>,
        wl_display: usize,
        backend_priority: Vec<DawnBackendType>,
    ) -> Rc<Self> {
        Rc::new(Self { inner, wl_display, backend_priority, disposed: AtomicBool::new(false) })
    }

    /// Attempts to initialize Wayland Dawn graphics for raw `wl_display*`.
    pub fn try_create(
        wl_display: usize,
        options: Option<DawnOptions>,
        device_factory: Option<Arc<dyn IDawnDeviceFactory>>,
        hooks: Option<Arc<dyn WaylandDawnSurfaceHooks>>,
    ) -> Option<Rc<Self>> {
        let locator = FerroLocator::current();
        let resolved_options = prepare_wayland_dawn_options(
            options.or_else(|| locator.get_service::<DawnOptions>().map(|o| (*o).clone())),
        );
        let backend_priority = resolve_wayland_dawn_backends(&resolved_options);
        let factory = device_factory
            .or_else(|| locator.get_service::<Arc<dyn IDawnDeviceFactory>>().map(|f| (*f).clone()));
        let resolved_hooks = hooks
            .or_else(|| locator.get_service::<Arc<dyn WaylandDawnSurfaceHooks>>().map(|h| (*h).clone()));

        let mut platform_options = DawnPlatformSpecificOptions::default();
        platform_options.set_surface_factory(Arc::new(WaylandDawnSurfaceFactory::new(wl_display, resolved_hooks)));

        let graphics = DawnPlatformGraphics::try_create(&resolved_options, platform_options, factory)?;
        Some(Self::new(graphics, wl_display, backend_priority))
    }

    /// Attempts to initialize Wayland Dawn graphics for an active Linux `WaylandConnection`.
    #[cfg(target_os = "linux")]
    pub fn try_create_for_connection(
        connection: &crate::server::interop::wayland_connection::WaylandConnection,
        options: Option<DawnOptions>,
    ) -> Option<Rc<Self>> {
        Self::try_create(connection.display_ptr() as usize, options, None, None)
    }

    /// Whether `graphics` currently has a [`WaylandDawnPlatformGraphics`] backend bound on the
    /// worker thread.
    pub fn is_current(graphics: &WaylandPlatformGraphics) -> bool {
        graphics
            .current_graphics()
            .is_some_and(|current| current.as_any().is::<WaylandDawnPlatformGraphics>())
    }

    /// Underlying [`DawnPlatformGraphics`].
    pub fn dawn_graphics(&self) -> &Arc<DawnPlatformGraphics> {
        &self.inner
    }

    /// Bound `wl_display*` pointer address.
    pub fn wl_display(&self) -> usize {
        self.wl_display
    }

    /// Resolved Linux backend fallback priority (`Vulkan -> OpenGLES -> OpenGL`).
    pub fn backend_priority(&self) -> &[DawnBackendType] {
        &self.backend_priority
    }

    /// Whether this backend has been disposed (e.g. on compositor disconnect).
    pub fn is_disposed(&self) -> bool {
        self.disposed.load(Ordering::Acquire)
    }
}

impl IPlatformGraphics for WaylandDawnPlatformGraphics {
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

impl IWaylandGraphics for WaylandDawnPlatformGraphics {
    fn create_context(&self) -> Rc<dyn IPlatformGraphicsContext> {
        self.inner.create_context()
    }

    fn dispose(&self) {
        self.disposed.store(true, Ordering::Release);
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

struct WaylandDawnSurfaceState {
    binding: Mutex<WaylandDawnSurfaceBinding>,
    size: Mutex<PixelSize>,
    scaling_bits: AtomicU64,
    ready: AtomicBool,
    disposed: AtomicBool,
    device_lost: AtomicBool,
    native_surface: AtomicUsize,
    configured: Mutex<Option<DawnSurfaceConfiguration>>,
    reconfigures: AtomicU32,
    frames_presented: AtomicU64,
    staged_configures: AtomicU32,
    connection_generation: AtomicU64,
    fallback_texture: Mutex<Option<DawnOffscreenTexture>>,
    hooks: Option<Arc<dyn WaylandDawnSurfaceHooks>>,
    graphics_holder: Option<Arc<WaylandPlatformGraphics>>,
    #[cfg(target_os = "linux")]
    worker_surface_id: Option<crate::server::persistent::w_surface::WSurfaceId>,
}

/// Wayland Dawn render surface over `wl_display` + `wl_surface` (`wgpu::SurfaceSourceWaylandSurface`),
/// supporting fractional HiDPI scaling (`wp_fractional_scale_v1`), `ack_configure` staging,
/// transparency, and compositor reconnect resets (#2420).
pub struct WaylandDawnSurface {
    state: Arc<WaylandDawnSurfaceState>,
}

impl WaylandDawnSurface {
    /// Creates a Wayland Dawn surface bound directly to `binding` (`wl_display` + `wl_surface`).
    pub fn new(binding: WaylandDawnSurfaceBinding, size: PixelSize, scaling: f64) -> Arc<Self> {
        Self::with_hooks(binding, size, scaling, None, None)
    }

    /// Creates a Wayland Dawn surface with optional [`WaylandDawnSurfaceHooks`] and
    /// [`WaylandPlatformGraphics`] holder (for reconnect generation tracking).
    pub fn with_hooks(
        binding: WaylandDawnSurfaceBinding,
        size: PixelSize,
        scaling: f64,
        hooks: Option<Arc<dyn WaylandDawnSurfaceHooks>>,
        graphics_holder: Option<Arc<WaylandPlatformGraphics>>,
    ) -> Arc<Self> {
        let gen = graphics_holder.as_ref().map_or(0, |g| g.generation());
        Arc::new(Self {
            state: Arc::new(WaylandDawnSurfaceState {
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
                staged_configures: AtomicU32::new(0),
                connection_generation: AtomicU64::new(gen),
                fallback_texture: Mutex::new(None),
                hooks,
                graphics_holder,
                #[cfg(target_os = "linux")]
                worker_surface_id: None,
            }),
        })
    }

    /// Creates a worker-bound Wayland Dawn surface handle for `surface` (`WSurfaceId`) that
    /// announces [`IDawnPlatformSurface`] only while [`WaylandDawnPlatformGraphics`] is active.
    #[cfg(target_os = "linux")]
    pub fn for_worker_surface(
        surface: crate::server::persistent::w_surface::WSurfaceId,
        graphics: Arc<WaylandPlatformGraphics>,
    ) -> Arc<Self> {
        let hooks = FerroLocator::current()
            .get_service::<Arc<dyn WaylandDawnSurfaceHooks>>()
            .map(|h| (*h).clone());
        let gen = graphics.generation();
        Arc::new(Self {
            state: Arc::new(WaylandDawnSurfaceState {
                binding: Mutex::new(WaylandDawnSurfaceBinding { wl_display: 0, wl_surface: 0 }),
                size: Mutex::new(PixelSize::new(1, 1)),
                scaling_bits: AtomicU64::new(1.0_f64.to_bits()),
                ready: AtomicBool::new(false),
                disposed: AtomicBool::new(false),
                device_lost: AtomicBool::new(false),
                native_surface: AtomicUsize::new(0),
                configured: Mutex::new(None),
                reconfigures: AtomicU32::new(0),
                frames_presented: AtomicU64::new(0),
                staged_configures: AtomicU32::new(0),
                connection_generation: AtomicU64::new(gen),
                fallback_texture: Mutex::new(None),
                hooks,
                graphics_holder: Some(graphics),
                worker_surface_id: Some(surface),
            }),
        })
    }

    /// Current native Wayland binding (`wl_display` + `wl_surface`).
    pub fn binding(&self) -> WaylandDawnSurfaceBinding {
        *self.state.binding.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Stages a compositor configure with updated physical `size` and fractional `scaling`
    /// (`wp_fractional_scale_v1`), incrementing the staged configure counter.
    pub fn stage_configure(&self, size: PixelSize, fractional_scaling: f64) {
        *self.state.size.lock().unwrap_or_else(PoisonError::into_inner) = size;
        self.state.scaling_bits.store(sanitize_scaling(fractional_scaling).to_bits(), Ordering::Release);
        self.state.staged_configures.fetch_add(1, Ordering::AcqRel);
    }

    /// Number of compositor configures staged for commit.
    pub fn staged_configure_count(&self) -> u32 {
        self.state.staged_configures.load(Ordering::Acquire)
    }

    /// Resets cached native Dawn surface state after a Wayland compositor reconnect with a new
    /// `binding` and connection `generation`.
    pub fn reset_for_reconnect(&self, binding: WaylandDawnSurfaceBinding, generation: u64) {
        self.release_native_surface();
        *self.state.binding.lock().unwrap_or_else(PoisonError::into_inner) = binding;
        *self.state.configured.lock().unwrap_or_else(PoisonError::into_inner) = None;
        *self.state.fallback_texture.lock().unwrap_or_else(PoisonError::into_inner) = None;
        self.state.connection_generation.store(generation, Ordering::Release);
        if !self.is_disposed() {
            self.state.ready.store(binding.is_valid(), Ordering::Release);
        }
    }

    /// Connection generation tracked by this surface.
    pub fn connection_generation(&self) -> u64 {
        self.state.connection_generation.load(Ordering::Acquire)
    }

    /// Number of configurations applied.
    pub fn reconfigure_count(&self) -> u32 {
        self.state.reconfigures.load(Ordering::Acquire)
    }

    /// Number of frames presented.
    pub fn frames_presented(&self) -> u64 {
        self.state.frames_presented.load(Ordering::Acquire)
    }

    /// Whether the surface is disposed.
    pub fn is_disposed(&self) -> bool {
        self.state.disposed.load(Ordering::Acquire)
    }

    /// Current surface configuration, if any.
    pub fn current_configuration(&self) -> Option<DawnSurfaceConfiguration> {
        *self.state.configured.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn sync_reconnect_generation(&self) {
        if let Some(holder) = &self.state.graphics_holder {
            let gen = holder.generation();
            let prev = self.state.connection_generation.load(Ordering::Acquire);
            if gen != prev {
                self.release_native_surface();
                *self.state.configured.lock().unwrap_or_else(PoisonError::into_inner) = None;
                self.state.connection_generation.store(gen, Ordering::Release);
            }
        }
    }

    #[cfg(target_os = "linux")]
    fn refresh_worker_binding(&self) -> bool {
        use super::i_wayland_framebuffer_surface::WaylandRenderSurfaceTarget;
        use super::wayland_framebuffer::target_state;
        use crate::server::wayland_worker::with_worker_thread;
        use wayland_client::Proxy;

        let Some(surface_id) = self.state.worker_surface_id else {
            return self.state.ready.load(Ordering::Acquire) && self.binding().is_valid();
        };
        self.sync_reconnect_generation();
        if let Some(holder) = &self.state.graphics_holder {
            if !holder.is_ready() {
                return false;
            }
        }
        let target = WaylandRenderSurfaceTarget::Surface(surface_id);
        let ready = target_state(target).is_ready;
        if ready {
            let resolved = with_worker_thread(|worker| {
                let display_ptr = worker
                    .state
                    .worker
                    .platform_graphics()
                    .current_graphics()
                    .and_then(|g| g.as_any().downcast_ref::<WaylandDawnPlatformGraphics>().map(|d| d.wl_display()))
                    .unwrap_or(0);
                let surface_ptr = worker
                    .state
                    .framebuffer_surface(target)
                    .and_then(|(_, surface)| surface.wl_surface())
                    .map_or(0, |wl_surface| wl_surface.id().as_ptr() as usize);
                (display_ptr, surface_ptr)
            });
            if let Some((wl_display, wl_surface)) = resolved {
                let new_binding = WaylandDawnSurfaceBinding { wl_display, wl_surface };
                let mut current = self.state.binding.lock().unwrap_or_else(PoisonError::into_inner);
                if *current != new_binding {
                    *current = new_binding;
                    drop(current);
                    self.release_native_surface();
                }
            }
        }
        let is_ready = ready && self.binding().is_valid();
        self.state.ready.store(is_ready, Ordering::Release);
        is_ready
    }

    fn is_binding_ready(&self) -> bool {
        if self.is_disposed() {
            return false;
        }
        self.sync_reconnect_generation();
        if let Some(holder) = &self.state.graphics_holder {
            if !holder.is_ready() {
                return false;
            }
        }
        #[cfg(target_os = "linux")]
        if self.state.worker_surface_id.is_some() {
            return self.refresh_worker_binding();
        }
        self.state.ready.load(Ordering::Acquire) && self.binding().is_valid()
    }

    fn resolve_hooks(&self, context: &dyn IDawnPlatformGraphicsContext) -> Option<Arc<dyn WaylandDawnSurfaceHooks>> {
        if let Some(hooks) = &self.state.hooks {
            return Some(hooks.clone());
        }
        context
            .device()
            .try_get_feature(TypeId::of::<Arc<dyn WaylandDawnSurfaceHooks>>())
            .and_then(|any| any.downcast::<Arc<dyn WaylandDawnSurfaceHooks>>().ok())
            .map(|rc| (*rc).clone())
    }

    fn ensure_native_surface(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
        hooks: &dyn WaylandDawnSurfaceHooks,
    ) -> Result<*mut c_void, DawnError> {
        let existing = self.state.native_surface.load(Ordering::Acquire);
        if existing != 0 {
            return Ok(existing as *mut c_void);
        }
        let binding = self.binding();
        if !binding.is_valid() {
            return Err(DawnError::from_status("WaylandDawnSurface::create_surface", DawnStatus::SurfaceLost));
        }
        let created = hooks.create_surface(context, binding)?;
        if created.is_null() {
            return Err(DawnError::from_status("WaylandDawnSurface::create_surface", DawnStatus::Error));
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

impl IPlatformRenderSurface for WaylandDawnSurface {
    fn is_ready(&self) -> bool {
        if !self.is_binding_ready() {
            return false;
        }
        let size = *self.state.size.lock().unwrap_or_else(PoisonError::into_inner);
        size.width > 0 && size.height > 0
    }

    fn try_get_surface_kind(&self, kind: TypeId) -> Option<Rc<dyn Any>> {
        if kind != TypeId::of::<dyn IDawnPlatformSurface>() {
            return None;
        }
        if let Some(holder) = &self.state.graphics_holder {
            if !WaylandDawnPlatformGraphics::is_current(holder) {
                return None;
            }
        }
        let view: Rc<dyn IDawnPlatformSurface> = Rc::new(WaylandDawnSurfaceView { state: self.state.clone() });
        Some(Rc::new(view))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IDawnPlatformSurface for WaylandDawnSurface {
    fn scaling(&self) -> f64 {
        f64::from_bits(self.state.scaling_bits.load(Ordering::Acquire))
    }

    fn size(&self) -> PixelSize {
        *self.state.size.lock().unwrap_or_else(PoisonError::into_inner)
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
            return Err(DawnError::from_status("WaylandDawnSurface::configure", DawnStatus::SurfaceLost));
        }
        if config.size.width <= 0 || config.size.height <= 0 {
            return Err(DawnError::from_status("WaylandDawnSurface::configure", DawnStatus::Error));
        }
        if context.is_lost() {
            self.mark_device_lost();
            return Err(DawnError::from_status("WaylandDawnSurface::configure", DawnStatus::DeviceLost));
        }
        if !self.is_binding_ready() {
            return Err(DawnError::from_status("WaylandDawnSurface::configure", DawnStatus::SurfaceLost));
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
        if !self.is_binding_ready() {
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
        if self.is_disposed() {
            return Err(DawnError::from_status("WaylandDawnSurface::present", DawnStatus::SurfaceLost));
        }
        if context.is_lost() {
            self.mark_device_lost();
            return Err(DawnError::from_status("WaylandDawnSurface::present", DawnStatus::DeviceLost));
        }

        // Stage Wayland ack_configure / viewport fractional scale / frame callback right before
        // Dawn commits the surface buffer to the compositor.
        #[cfg(target_os = "linux")]
        if let Some(surface_id) = self.state.worker_surface_id {
            use super::i_wayland_framebuffer_surface::WaylandRenderSurfaceTarget;
            use crate::server::wayland_worker::with_worker_thread;
            use ferroui_graphics_contracts::platform::RenderTargetSceneInfo;
            use ferroui_graphics_contracts::platform::CompositionTransparencyLevel;
            let transparency = match self.current_configuration().map(|c| c.alpha_mode) {
                Some(DawnCompositeAlphaMode::Opaque) => CompositionTransparencyLevel::None,
                _ => CompositionTransparencyLevel::Transparent,
            };
            let scene_info = RenderTargetSceneInfo::new(self.size(), self.scaling(), transparency);
            with_worker_thread(|worker| {
                worker
                    .state
                    .on_before_new_buffer_attached(WaylandRenderSurfaceTarget::Surface(surface_id), &scene_info);
            });
        }

        if let Some(hooks) = self.resolve_hooks(context) {
            let handle = self.state.native_surface.load(Ordering::Acquire) as *mut c_void;
            if handle.is_null() {
                return Err(DawnError::from_status("WaylandDawnSurface::present", DawnStatus::SurfaceLost));
            }
            if let Err(err) = hooks.present_surface(context, handle) {
                #[cfg(target_os = "linux")]
                if let Some(surface_id) = self.state.worker_surface_id {
                    use super::i_wayland_framebuffer_surface::WaylandRenderSurfaceTarget;
                    use crate::server::wayland_worker::with_worker_thread;
                    with_worker_thread(|worker| {
                        worker.state.on_buffer_attach_aborted(WaylandRenderSurfaceTarget::Surface(surface_id));
                    });
                }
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

struct WaylandDawnSurfaceView {
    state: Arc<WaylandDawnSurfaceState>,
}

impl WaylandDawnSurfaceView {
    fn as_surface(&self) -> WaylandDawnSurface {
        WaylandDawnSurface { state: self.state.clone() }
    }
}

impl IPlatformRenderSurface for WaylandDawnSurfaceView {
    fn is_ready(&self) -> bool {
        self.as_surface().is_ready()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IDawnPlatformSurface for WaylandDawnSurfaceView {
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

/// [`IDawnSurfacePlatformSurfaceFactory`] adapting Wayland [`WaylandDawnSurface`] handles to Dawn
/// `wgpu::SurfaceSourceWaylandSurface`.
pub struct WaylandDawnSurfaceFactory {
    wl_display: usize,
    hooks: Option<Arc<dyn WaylandDawnSurfaceHooks>>,
}

impl WaylandDawnSurfaceFactory {
    /// Creates a Wayland Dawn surface factory for `wl_display`.
    pub fn new(wl_display: usize, hooks: Option<Arc<dyn WaylandDawnSurfaceHooks>>) -> Self {
        Self { wl_display, hooks }
    }

    /// Raw `wl_display*` bound to this factory.
    pub fn wl_display(&self) -> usize {
        self.wl_display
    }
}

impl IDawnSurfacePlatformSurfaceFactory for WaylandDawnSurfaceFactory {
    fn can_render_to_surface(
        &self,
        _context: &dyn IDawnPlatformGraphicsContext,
        surface: &Arc<dyn IPlatformRenderSurface>,
    ) -> bool {
        surface.as_any().downcast_ref::<WaylandDawnSurface>().is_some()
    }

    fn create_surface(
        &self,
        _context: &dyn IDawnPlatformGraphicsContext,
        surface: &Arc<dyn IPlatformRenderSurface>,
    ) -> Rc<dyn IDawnPlatformSurface> {
        let Some(existing) = surface.as_any().downcast_ref::<WaylandDawnSurface>() else {
            panic!("WaylandDawnSurfaceFactory::create_surface called with unsupported surface");
        };
        if existing.state.hooks.is_some() || self.hooks.is_none() {
            return Rc::new(WaylandDawnSurfaceView { state: existing.state.clone() });
        }
        let mut binding = existing.binding();
        if binding.wl_display == 0 {
            binding.wl_display = self.wl_display;
        }
        let wrapped = WaylandDawnSurface::with_hooks(
            binding,
            existing.size(),
            existing.scaling(),
            self.hooks.clone(),
            existing.state.graphics_holder.clone(),
        );
        Rc::new(WaylandDawnSurfaceView { state: wrapped.state.clone() })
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

    struct StubWaylandDevice {
        lost: AtomicBool,
    }

    impl IOptionalFeatureProvider for StubWaylandDevice {
        fn try_get_feature(&self, _feature_type: TypeId) -> Option<Rc<dyn Any>> {
            None
        }
    }

    impl IDawnDevice for StubWaylandDevice {
        fn instance_handle(&self) -> *mut c_void {
            0x4100 as *mut c_void
        }
        fn adapter_handle(&self) -> *mut c_void {
            0x4200 as *mut c_void
        }
        fn device_handle(&self) -> *mut c_void {
            0x4300 as *mut c_void
        }
        fn queue_handle(&self) -> *mut c_void {
            0x4400 as *mut c_void
        }
        fn backend_type(&self) -> DawnBackendType {
            DawnBackendType::Vulkan
        }
        fn adapter_info(&self) -> DawnAdapterInfo {
            DawnAdapterInfo {
                backend_type: DawnBackendType::Vulkan,
                device: "Wayland Vulkan (Stub)".to_string(),
                ..Default::default()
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

    struct StubFactory(Arc<StubWaylandDevice>);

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

    struct MockWaylandHooks {
        created: AtomicU32,
        destroyed: AtomicU32,
    }

    impl MockWaylandHooks {
        fn new() -> Arc<Self> {
            Arc::new(Self { created: AtomicU32::new(0), destroyed: AtomicU32::new(0) })
        }
    }

    impl WaylandDawnSurfaceHooks for MockWaylandHooks {
        fn create_surface(
            &self,
            _context: &dyn IDawnPlatformGraphicsContext,
            binding: WaylandDawnSurfaceBinding,
        ) -> Result<*mut c_void, DawnError> {
            assert!(binding.is_valid());
            self.created.fetch_add(1, Ordering::AcqRel);
            Ok(0x5000 as *mut c_void)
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
            Ok(DawnTextureInfo::from_texture(0x5555 as *mut c_void, config.size, config.format, config.usage))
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
    fn wayland_dawn_fractional_scaling_and_compositor_reconnect_reset() {
        let opts = prepare_wayland_dawn_options(None);
        assert_eq!(
            resolve_wayland_dawn_backends(&opts),
            vec![DawnBackendType::Vulkan, DawnBackendType::OpenGLES, DawnBackendType::OpenGL]
        );
        assert_eq!(opts.alpha_mode, DawnCompositeAlphaMode::Premultiplied);

        let device = Arc::new(StubWaylandDevice { lost: AtomicBool::new(false) });
        let hooks = MockWaylandHooks::new();
        let backend = WaylandDawnPlatformGraphics::try_create(
            0xD150,
            Some(DawnOptions::default()),
            Some(Arc::new(StubFactory(device))),
            Some(hooks.clone()),
        )
        .expect("Wayland Dawn graphics created");
        assert_eq!(backend.wl_display(), 0xD150);

        let holder = WaylandPlatformGraphics::new();
        holder.initialize(Some(backend.clone()));
        assert!(holder.is_ready());
        assert!(WaylandDawnPlatformGraphics::is_current(&holder));

        let base_ctx = holder.create_context();
        let ctx = base_ctx
            .try_get_feature(TypeId::of::<dyn IDawnPlatformGraphicsContext>())
            .and_then(|any| any.downcast_ref::<Rc<dyn IDawnPlatformGraphicsContext>>().cloned())
            .expect("dawn context");

        let binding = WaylandDawnSurfaceBinding { wl_display: 0xD150, wl_surface: 0x5001 };
        let surface = WaylandDawnSurface::with_hooks(
            binding,
            PixelSize::new(1500, 1000),
            1.25,
            Some(hooks.clone()),
            Some(holder.clone()),
        );
        assert!(surface.is_ready());
        assert!((surface.scaling() - 1.25).abs() < 1e-6);

        let mut cfg = DawnSurfaceConfiguration::new(PixelSize::new(1500, 1000), DawnTextureFormat::Bgra8Unorm);
        cfg.present_mode = DawnPresentMode::Fifo;
        cfg.alpha_mode = DawnCompositeAlphaMode::Premultiplied;
        surface.configure(&*ctx, &cfg).expect("configure");
        assert_eq!(hooks.created.load(Ordering::Acquire), 1);
        assert_eq!(surface.acquire_next_texture(&*ctx).expect("acquire").pixel_size, PixelSize::new(1500, 1000));
        surface.present(&*ctx).expect("present");
        assert_eq!(surface.frames_presented(), 1);

        // Fractional scale update via stage_configure triggers outdated acquire until reconfigured.
        surface.stage_configure(PixelSize::new(1750, 1167), 1.75);
        assert_eq!(surface.staged_configure_count(), 1);
        assert!((surface.scaling() - 1.75).abs() < 1e-6);
        assert_eq!(surface.acquire_next_texture(&*ctx), Err(DawnSurfaceAcquireError::Outdated));

        // Compositor disconnect resets holder -> surface reports not ready.
        holder.reset();
        assert!(!surface.is_ready());
        assert!(backend.is_disposed());

        // Reconnect with new display/surface binding tears down old WGPUSurface cleanly.
        let new_binding = WaylandDawnSurfaceBinding { wl_display: 0xD250, wl_surface: 0x5002 };
        surface.reset_for_reconnect(new_binding, holder.generation() + 1);
        assert_eq!(hooks.destroyed.load(Ordering::Acquire), 1);
        assert_eq!(surface.binding(), new_binding);

        surface.dispose();
        assert!(surface.is_disposed());
    }
}
