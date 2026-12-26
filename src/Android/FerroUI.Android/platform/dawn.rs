//! Optional Dawn (WebGPU over Vulkan / OpenGLES) platform graphics and `ANativeWindow` surface
//! integration for Android (`FerroUI.Android`, #2421).
//!
//! Compiled only when the opt-in `dawn` feature is enabled, keeping default EGL/software Android
//! builds free of any Dawn dependency or APK size overhead.
//!
//! Enforces strict `ANativeWindow` reference lifetime safety (`ANativeWindow_acquire` before
//! creating `wgpu::Surface` via `wgpu::SurfaceSourceAndroidNativeWindow`, and
//! `ANativeWindow_release` strictly AFTER `wgpu::Surface` is destroyed) across Android activity
//! pause/resume (`surfaceDestroyed` / `surfaceCreated`), rotation, and `onTrimMemory`.

use ferroui_geometry::PixelSize;
use ferroui_graphics_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_platform_core::{FerroLocator, IOptionalFeatureProvider, LocatorExtensions};
use ferroui_rendering_contracts::platform::{IPlatformGraphics, IPlatformGraphicsContext};
use ferroui_dawn::{
    DawnBackendType, DawnCompositeAlphaMode, DawnError, DawnOffscreenTexture, DawnOptions, DawnPlatformGraphics,
    DawnPlatformSpecificOptions, DawnStatus, DawnSurfaceAcquireError, DawnSurfaceConfiguration, DawnTextureFormat,
    DawnTextureInfo, IDawnDeviceFactory, IDawnPlatformGraphicsContext, IDawnPlatformSurface,
    IDawnSurfacePlatformSurfaceFactory,
};
use std::any::{Any, TypeId};
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// Lifecycle state of an Android Dawn `ANativeWindow` surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum AndroidDawnLifecycleState {
    /// Activity initialized but `surfaceCreated` has not supplied an `ANativeWindow` yet.
    WaitingForSurface = 0,
    /// `ANativeWindow` is acquired and ready for Dawn surface configuration and rendering.
    Active = 1,
    /// `surfaceDestroyed` fired (activity paused/backgrounded); `WGPUSurface` has been destroyed
    /// and `ANativeWindow` released cleanly until the next `surfaceCreated`.
    SurfaceDestroyed = 2,
    /// Surface permanently disposed.
    Disposed = 3,
}

impl AndroidDawnLifecycleState {
    fn from_u8(raw: u8) -> Self {
        match raw {
            0 => Self::WaitingForSurface,
            1 => Self::Active,
            2 => Self::SurfaceDestroyed,
            _ => Self::Disposed,
        }
    }
}

/// RAII handle guarding an acquired `ANativeWindow*` reference (`ANativeWindow_acquire` on
/// creation, `ANativeWindow_release` on `Drop`).
///
/// Holding this guard on [`AndroidDawnSurface`] guarantees that `ANativeWindow_release` can never
/// run until AFTER `WGPUSurface` has been destroyed.
pub trait AndroidNativeWindowGuard: Send + Sync {
    /// Non-null `ANativeWindow*` pointer valid for the lifetime of this guard.
    fn raw_window(&self) -> *mut c_void;
}

/// Android NDK `ANativeWindow` RAII guard backed by `crate::interop::ndk::NativeWindow`.
#[cfg(target_os = "android")]
pub struct NdkNativeWindowGuard {
    window: crate::interop::ndk::NativeWindow,
}

#[cfg(target_os = "android")]
impl NdkNativeWindowGuard {
    /// Wraps an already-acquired [`NativeWindow`](crate::interop::ndk::NativeWindow) reference.
    pub(crate) fn new(window: crate::interop::ndk::NativeWindow) -> Self {
        Self { window }
    }
}

#[cfg(target_os = "android")]
impl AndroidNativeWindowGuard for NdkNativeWindowGuard {
    fn raw_window(&self) -> *mut c_void {
        self.window.handle() as *mut c_void
    }
}

/// Native Dawn `wgpu::Surface` (`wgpu::SurfaceSourceAndroidNativeWindow`) hooks for Android.
pub trait AndroidDawnSurfaceHooks: Send + Sync {
    /// Creates a `WGPUSurface` bound to `native_window` (`ANativeWindow*`).
    fn create_surface(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
        native_window: *mut c_void,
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
    /// Must finish BEFORE the retained [`AndroidNativeWindowGuard`] is dropped (`ANativeWindow_release`).
    fn destroy_surface(&self, surface: *mut c_void);
}

type WindowResolver = Arc<dyn Fn() -> Option<(Box<dyn AndroidNativeWindowGuard>, PixelSize, f64)> + Send + Sync>;

struct AndroidDawnSurfaceState {
    window_guard: Mutex<Option<Box<dyn AndroidNativeWindowGuard>>>,
    size: Mutex<PixelSize>,
    scaling_bits: AtomicU64,
    lifecycle: AtomicU8,
    device_lost: AtomicBool,
    native_surface: AtomicUsize,
    configured: Mutex<Option<DawnSurfaceConfiguration>>,
    reconfigures: AtomicU32,
    frames_presented: AtomicU64,
    surface_generations: AtomicU64,
    fallback_texture: Mutex<Option<DawnOffscreenTexture>>,
    hooks: Option<Arc<dyn AndroidDawnSurfaceHooks>>,
    window_resolver: Option<WindowResolver>,
}

/// Android Dawn render surface over `ANativeWindow` (`wgpu::SurfaceSourceAndroidNativeWindow`)
/// with lifecycle-safe `ANativeWindow_acquire`/`release` ordering across `surfaceDestroyed` /
/// `surfaceCreated`, rotation, and `onTrimMemory` (#2421).
pub struct AndroidDawnSurface {
    state: Arc<AndroidDawnSurfaceState>,
}

impl AndroidDawnSurface {
    /// Creates an Android Dawn surface initially waiting for `surfaceCreated`, or immediately
    /// active when `initial_window` is `Some`.
    pub fn new(
        initial_window: Option<Box<dyn AndroidNativeWindowGuard>>,
        size: PixelSize,
        scaling: f64,
    ) -> Arc<Self> {
        Self::with_hooks(initial_window, size, scaling, None, None)
    }

    /// Creates an Android Dawn surface with optional [`AndroidDawnSurfaceHooks`] and live window
    /// resolver (used by [`AndroidDawnSurfaceFactory`] over `SurfaceViewHandle`).
    pub fn with_hooks(
        initial_window: Option<Box<dyn AndroidNativeWindowGuard>>,
        size: PixelSize,
        scaling: f64,
        hooks: Option<Arc<dyn AndroidDawnSurfaceHooks>>,
        window_resolver: Option<WindowResolver>,
    ) -> Arc<Self> {
        let initial_state = if initial_window.as_ref().is_some_and(|w| !w.raw_window().is_null()) {
            AndroidDawnLifecycleState::Active
        } else {
            AndroidDawnLifecycleState::WaitingForSurface
        };
        let initial_gen = if initial_state == AndroidDawnLifecycleState::Active { 1 } else { 0 };
        Arc::new(Self {
            state: Arc::new(AndroidDawnSurfaceState {
                window_guard: Mutex::new(initial_window),
                size: Mutex::new(size),
                scaling_bits: AtomicU64::new(sanitize_scaling(scaling).to_bits()),
                lifecycle: AtomicU8::new(initial_state as u8),
                device_lost: AtomicBool::new(false),
                native_surface: AtomicUsize::new(0),
                configured: Mutex::new(None),
                reconfigures: AtomicU32::new(0),
                frames_presented: AtomicU64::new(0),
                surface_generations: AtomicU64::new(initial_gen),
                fallback_texture: Mutex::new(None),
                hooks,
                window_resolver,
            }),
        })
    }

    /// Current lifecycle state (`WaitingForSurface`, `Active`, `SurfaceDestroyed`, `Disposed`).
    pub fn lifecycle_state(&self) -> AndroidDawnLifecycleState {
        AndroidDawnLifecycleState::from_u8(self.state.lifecycle.load(Ordering::Acquire))
    }

    /// Monotonic generation incremented each time `on_surface_created` attaches a new window.
    pub fn surface_generation(&self) -> u64 {
        self.state.surface_generations.load(Ordering::Acquire)
    }

    /// Attaches a newly acquired `ANativeWindow` (`surfaceCreated` callback).
    ///
    /// If a previous `WGPUSurface` / `ANativeWindow` was still attached, destroys the old
    /// `WGPUSurface` FIRST and drops the old `ANativeWindow` guard SECOND before storing the new
    /// window.
    pub fn on_surface_created(
        &self,
        window: Box<dyn AndroidNativeWindowGuard>,
        size: PixelSize,
        scaling: f64,
    ) {
        if self.lifecycle_state() == AndroidDawnLifecycleState::Disposed {
            return;
        }
        // Tear down any previous WGPUSurface strictly BEFORE releasing the old ANativeWindow.
        self.teardown_surface_then_release_window();
        let valid = !window.raw_window().is_null();
        *self.state.size.lock().unwrap_or_else(PoisonError::into_inner) = size;
        self.state.scaling_bits.store(sanitize_scaling(scaling).to_bits(), Ordering::Release);
        *self.state.window_guard.lock().unwrap_or_else(PoisonError::into_inner) = valid.then_some(window);
        self.state.surface_generations.fetch_add(1, Ordering::AcqRel);
        self.state.lifecycle.store(
            if valid {
                AndroidDawnLifecycleState::Active
            } else {
                AndroidDawnLifecycleState::WaitingForSurface
            } as u8,
            Ordering::Release,
        );
    }

    /// Handles `surfaceDestroyed` (activity paused / backgrounded / window detached).
    ///
    /// Guarantees `WGPUSurface` is destroyed strictly BEFORE `ANativeWindow_release` runs so
    /// SurfaceFlinger never sees a dangling BufferQueue producer.
    pub fn on_surface_destroyed(&self) {
        if self.lifecycle_state() == AndroidDawnLifecycleState::Disposed {
            return;
        }
        self.state.lifecycle.store(AndroidDawnLifecycleState::SurfaceDestroyed as u8, Ordering::Release);
        self.teardown_surface_then_release_window();
    }

    /// Handles orientation changes / `surfaceChanged` resize events.
    pub fn on_resized(&self, size: PixelSize, scaling: f64) {
        *self.state.size.lock().unwrap_or_else(PoisonError::into_inner) = size;
        self.state.scaling_bits.store(sanitize_scaling(scaling).to_bits(), Ordering::Release);
    }

    /// Handles `ComponentCallbacks2::onTrimMemory` by dropping transient fallback textures.
    pub fn on_trim_memory(&self) {
        *self.state.fallback_texture.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// Number of surface configurations applied.
    pub fn reconfigure_count(&self) -> u32 {
        self.state.reconfigures.load(Ordering::Acquire)
    }

    /// Number of frames presented.
    pub fn frames_presented(&self) -> u64 {
        self.state.frames_presented.load(Ordering::Acquire)
    }

    /// Current surface configuration, if configured.
    pub fn current_configuration(&self) -> Option<DawnSurfaceConfiguration> {
        *self.state.configured.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Destroys the native `WGPUSurface` first, then releases the retained `ANativeWindow` guard.
    fn teardown_surface_then_release_window(&self) {
        *self.state.configured.lock().unwrap_or_else(PoisonError::into_inner) = None;
        *self.state.fallback_texture.lock().unwrap_or_else(PoisonError::into_inner) = None;
        // Step 1: destroy WGPUSurface while ANativeWindow refcount is still > 0.
        self.release_native_surface();
        // Step 2: drop AndroidNativeWindowGuard -> calls ANativeWindow_release.
        let old_guard = self.state.window_guard.lock().unwrap_or_else(PoisonError::into_inner).take();
        drop(old_guard);
    }

    fn sync_resolved_window(&self) {
        let Some(resolver) = &self.state.window_resolver else {
            return;
        };
        if self.lifecycle_state() == AndroidDawnLifecycleState::Disposed {
            return;
        }
        match resolver() {
            Some((guard, size, scaling)) => {
                let new_ptr = guard.raw_window();
                let current_ptr = self
                    .state
                    .window_guard
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .as_ref()
                    .map_or(std::ptr::null_mut(), |g| g.raw_window());
                if current_ptr != new_ptr {
                    self.on_surface_created(guard, size, scaling);
                } else {
                    self.on_resized(size, scaling);
                }
            }
            None => {
                if self.lifecycle_state() == AndroidDawnLifecycleState::Active {
                    self.on_surface_destroyed();
                }
            }
        }
    }

    fn current_raw_window(&self) -> *mut c_void {
        self.state
            .window_guard
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map_or(std::ptr::null_mut(), |g| g.raw_window())
    }

    fn resolve_hooks(&self, context: &dyn IDawnPlatformGraphicsContext) -> Option<Arc<dyn AndroidDawnSurfaceHooks>> {
        if let Some(hooks) = &self.state.hooks {
            return Some(hooks.clone());
        }
        context
            .device()
            .try_get_feature(TypeId::of::<Arc<dyn AndroidDawnSurfaceHooks>>())
            .and_then(|any| any.downcast::<Arc<dyn AndroidDawnSurfaceHooks>>().ok())
            .map(|rc| (*rc).clone())
    }

    fn ensure_native_surface(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
        hooks: &dyn AndroidDawnSurfaceHooks,
    ) -> Result<*mut c_void, DawnError> {
        let existing = self.state.native_surface.load(Ordering::Acquire);
        if existing != 0 {
            return Ok(existing as *mut c_void);
        }
        // Hold the window_guard mutex only long enough to verify non-null pointer; the guard
        // itself remains pinned inside `self.state.window_guard` until strictly after
        // `destroy_surface`.
        let window_ptr = self.current_raw_window();
        if window_ptr.is_null() {
            return Err(DawnError::from_status("AndroidDawnSurface::create_surface", DawnStatus::SurfaceLost));
        }
        let created = hooks.create_surface(context, window_ptr)?;
        if created.is_null() {
            return Err(DawnError::from_status("AndroidDawnSurface::create_surface", DawnStatus::Error));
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

impl Drop for AndroidDawnSurface {
    fn drop(&mut self) {
        // Ensure teardown order even if dropped without explicit `dispose()` when last Arc drops.
        if Arc::strong_count(&self.state) == 1 {
            IDawnPlatformSurface::dispose(self);
        }
    }
}

impl IPlatformRenderSurface for AndroidDawnSurface {
    fn is_ready(&self) -> bool {
        self.sync_resolved_window();
        if self.lifecycle_state() != AndroidDawnLifecycleState::Active {
            return false;
        }
        if self.current_raw_window().is_null() {
            return false;
        }
        let size = *self.state.size.lock().unwrap_or_else(PoisonError::into_inner);
        size.width > 0 && size.height > 0
    }

    fn try_get_surface_kind(&self, kind: TypeId) -> Option<Rc<dyn Any>> {
        if kind == TypeId::of::<dyn IDawnPlatformSurface>() {
            let view: Rc<dyn IDawnPlatformSurface> = Rc::new(AndroidDawnSurfaceView { state: self.state.clone() });
            return Some(Rc::new(view));
        }
        None
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IDawnPlatformSurface for AndroidDawnSurface {
    fn scaling(&self) -> f64 {
        self.sync_resolved_window();
        f64::from_bits(self.state.scaling_bits.load(Ordering::Acquire))
    }

    fn size(&self) -> PixelSize {
        self.sync_resolved_window();
        *self.state.size.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn preferred_format(&self) -> DawnTextureFormat {
        DawnTextureFormat::Rgba8Unorm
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
        self.sync_resolved_window();
        if self.lifecycle_state() != AndroidDawnLifecycleState::Active {
            return Err(DawnError::from_status("AndroidDawnSurface::configure", DawnStatus::SurfaceLost));
        }
        if config.size.width <= 0 || config.size.height <= 0 {
            return Err(DawnError::from_status("AndroidDawnSurface::configure", DawnStatus::Error));
        }
        if context.is_lost() {
            self.mark_device_lost();
            return Err(DawnError::from_status("AndroidDawnSurface::configure", DawnStatus::DeviceLost));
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
        self.sync_resolved_window();
        match self.lifecycle_state() {
            AndroidDawnLifecycleState::Disposed | AndroidDawnLifecycleState::SurfaceDestroyed => {
                return Err(DawnSurfaceAcquireError::Lost);
            }
            AndroidDawnLifecycleState::WaitingForSurface => return Err(DawnSurfaceAcquireError::NotReady),
            AndroidDawnLifecycleState::Active => {}
        }
        if context.is_lost() {
            self.mark_device_lost();
            return Err(DawnSurfaceAcquireError::DeviceLost);
        }
        let size = *self.state.size.lock().unwrap_or_else(PoisonError::into_inner);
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
        if self.lifecycle_state() != AndroidDawnLifecycleState::Active {
            return Err(DawnError::from_status("AndroidDawnSurface::present", DawnStatus::SurfaceLost));
        }
        if context.is_lost() {
            self.mark_device_lost();
            return Err(DawnError::from_status("AndroidDawnSurface::present", DawnStatus::DeviceLost));
        }
        if let Some(hooks) = self.resolve_hooks(context) {
            let handle = self.state.native_surface.load(Ordering::Acquire) as *mut c_void;
            if handle.is_null() {
                return Err(DawnError::from_status("AndroidDawnSurface::present", DawnStatus::SurfaceLost));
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
        let prev = self.state.lifecycle.swap(AndroidDawnLifecycleState::Disposed as u8, Ordering::AcqRel);
        if prev == AndroidDawnLifecycleState::Disposed as u8 {
            return;
        }
        self.teardown_surface_then_release_window();
    }
}

struct AndroidDawnSurfaceView {
    state: Arc<AndroidDawnSurfaceState>,
}

impl AndroidDawnSurfaceView {
    fn as_surface(&self) -> AndroidDawnSurface {
        AndroidDawnSurface { state: self.state.clone() }
    }
}

impl IPlatformRenderSurface for AndroidDawnSurfaceView {
    fn is_ready(&self) -> bool {
        self.as_surface().is_ready()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IDawnPlatformSurface for AndroidDawnSurfaceView {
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

/// [`IDawnSurfacePlatformSurfaceFactory`] adapting Android `SurfaceViewHandle` (`"SurfaceView"`)
/// and [`AndroidDawnSurface`] handles to Dawn `wgpu::SurfaceSourceAndroidNativeWindow`.
pub struct AndroidDawnSurfaceFactory {
    hooks: Option<Arc<dyn AndroidDawnSurfaceHooks>>,
}

impl AndroidDawnSurfaceFactory {
    /// Creates an Android Dawn surface factory.
    pub fn new(hooks: Option<Arc<dyn AndroidDawnSurfaceHooks>>) -> Self {
        Self { hooks }
    }
}

#[cfg(target_os = "android")]
fn surface_view_handle(surface: &dyn IPlatformRenderSurface) -> Option<&crate::platform::skia_platform::SurfaceViewHandle> {
    surface.as_any().downcast_ref::<crate::platform::skia_platform::SurfaceViewHandle>()
}

impl IDawnSurfacePlatformSurfaceFactory for AndroidDawnSurfaceFactory {
    fn can_render_to_surface(
        &self,
        _context: &dyn IDawnPlatformGraphicsContext,
        surface: &Arc<dyn IPlatformRenderSurface>,
    ) -> bool {
        if surface.as_any().downcast_ref::<AndroidDawnSurface>().is_some() {
            return true;
        }
        #[cfg(target_os = "android")]
        if surface_view_handle(&**surface).is_some() {
            return true;
        }
        false
    }

    fn create_surface(
        &self,
        _context: &dyn IDawnPlatformGraphicsContext,
        surface: &Arc<dyn IPlatformRenderSurface>,
    ) -> Rc<dyn IDawnPlatformSurface> {
        if let Some(existing) = surface.as_any().downcast_ref::<AndroidDawnSurface>() {
            return Rc::new(AndroidDawnSurfaceView { state: existing.state.clone() });
        }

        #[cfg(target_os = "android")]
        if let Some(handle) = surface_view_handle(&**surface) {
            use ferroui_graphics_contracts::platform::INativePlatformHandleSurface;
            let initial_window = handle
                .native_window()
                .map(|w| Box::new(NdkNativeWindowGuard::new(w)) as Box<dyn AndroidNativeWindowGuard>);
            let size = INativePlatformHandleSurface::size(handle);
            let scaling = INativePlatformHandleSurface::scaling(handle);
            let surface_arc = surface.clone();
            let resolver: WindowResolver = Arc::new(move || {
                let h = surface_view_handle(&*surface_arc)?;
                let w = h.native_window()?;
                Some((
                    Box::new(NdkNativeWindowGuard::new(w)) as Box<dyn AndroidNativeWindowGuard>,
                    INativePlatformHandleSurface::size(h),
                    INativePlatformHandleSurface::scaling(h),
                ))
            });
            let created = AndroidDawnSurface::with_hooks(
                initial_window,
                size,
                scaling,
                self.hooks.clone(),
                Some(resolver),
            );
            return Rc::new(AndroidDawnSurfaceView { state: created.state.clone() });
        }

        panic!("AndroidDawnSurfaceFactory::create_surface called with unsupported surface");
    }
}

/// Resolves Android Dawn backend fallback priority (`Vulkan -> OpenGLES`).
pub fn resolve_android_dawn_backends(options: &DawnOptions) -> Vec<DawnBackendType> {
    options.resolved_backend_priority_for_os("android")
}

/// Normalizes [`DawnOptions`] for Android (`Vulkan -> OpenGLES`, opaque scanout default).
pub fn prepare_android_dawn_options(options: Option<DawnOptions>) -> DawnOptions {
    let mut opts = options.unwrap_or_default().with_env_overrides();
    opts.preferred_backends = resolve_android_dawn_backends(&opts);
    opts.yielding = true;
    if opts.alpha_mode == DawnCompositeAlphaMode::Auto {
        opts.alpha_mode = DawnCompositeAlphaMode::Opaque;
    }
    opts
}

/// Android platform graphics backed by [`DawnPlatformGraphics`] (`Vulkan -> OpenGLES`, #2421).
pub struct AndroidDawnPlatformGraphics {
    inner: Arc<DawnPlatformGraphics>,
    backend_priority: Vec<DawnBackendType>,
}

impl AndroidDawnPlatformGraphics {
    /// Creates Android Dawn platform graphics wrapping `inner`.
    pub fn new(inner: Arc<DawnPlatformGraphics>, backend_priority: Vec<DawnBackendType>) -> Arc<Self> {
        Arc::new(Self { inner, backend_priority })
    }

    /// Underlying [`DawnPlatformGraphics`].
    pub fn dawn_graphics(&self) -> &Arc<DawnPlatformGraphics> {
        &self.inner
    }

    /// Resolved Android backend fallback priority (`Vulkan -> OpenGLES`).
    pub fn backend_priority(&self) -> &[DawnBackendType] {
        &self.backend_priority
    }
}

impl IPlatformGraphics for AndroidDawnPlatformGraphics {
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

/// Entry point initializing [`AndroidDawnPlatformGraphics`] for `AndroidPlatform`.
pub struct AndroidDawnSupport;

impl AndroidDawnSupport {
    /// Initializes Android Dawn platform graphics using registered or explicit [`DawnOptions`],
    /// [`IDawnDeviceFactory`], and [`AndroidDawnSurfaceHooks`].
    pub fn try_initialize(
        options: Option<DawnOptions>,
        device_factory: Option<Arc<dyn IDawnDeviceFactory>>,
        hooks: Option<Arc<dyn AndroidDawnSurfaceHooks>>,
    ) -> Option<Arc<AndroidDawnPlatformGraphics>> {
        let locator = FerroLocator::current();
        let resolved_options = prepare_android_dawn_options(
            options.or_else(|| locator.get_service::<DawnOptions>().map(|o| (*o).clone())),
        );
        let backend_priority = resolve_android_dawn_backends(&resolved_options);
        let factory = device_factory
            .or_else(|| locator.get_service::<Arc<dyn IDawnDeviceFactory>>().map(|f| (*f).clone()));
        let resolved_hooks = hooks
            .or_else(|| locator.get_service::<Arc<dyn AndroidDawnSurfaceHooks>>().map(|h| (*h).clone()));

        let mut platform_options = DawnPlatformSpecificOptions::default();
        platform_options.set_surface_factory(Arc::new(AndroidDawnSurfaceFactory::new(resolved_hooks)));

        let graphics = DawnPlatformGraphics::try_create(&resolved_options, platform_options, factory)?;
        Some(AndroidDawnPlatformGraphics::new(graphics, backend_priority))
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

    struct StubAndroidDevice {
        lost: AtomicBool,
    }

    impl IOptionalFeatureProvider for StubAndroidDevice {
        fn try_get_feature(&self, _feature_type: TypeId) -> Option<Rc<dyn Any>> {
            None
        }
    }

    impl IDawnDevice for StubAndroidDevice {
        fn instance_handle(&self) -> *mut c_void {
            0x8100 as *mut c_void
        }
        fn adapter_handle(&self) -> *mut c_void {
            0x8200 as *mut c_void
        }
        fn device_handle(&self) -> *mut c_void {
            0x8300 as *mut c_void
        }
        fn queue_handle(&self) -> *mut c_void {
            0x8400 as *mut c_void
        }
        fn backend_type(&self) -> DawnBackendType {
            DawnBackendType::Vulkan
        }
        fn adapter_info(&self) -> DawnAdapterInfo {
            DawnAdapterInfo {
                backend_type: DawnBackendType::Vulkan,
                device: "Adreno (Stub)".to_string(),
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

    struct StubFactory(Arc<StubAndroidDevice>);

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

    type EventLog = Arc<Mutex<Vec<String>>>;

    struct TrackedWindowGuard {
        id: usize,
        log: EventLog,
    }

    impl TrackedWindowGuard {
        fn acquire(id: usize, log: EventLog) -> Box<dyn AndroidNativeWindowGuard> {
            log.lock().unwrap().push(format!("acquire({id:#x})"));
            Box::new(Self { id, log })
        }
    }

    impl AndroidNativeWindowGuard for TrackedWindowGuard {
        fn raw_window(&self) -> *mut c_void {
            self.id as *mut c_void
        }
    }

    impl Drop for TrackedWindowGuard {
        fn drop(&mut self) {
            self.log.lock().unwrap().push(format!("release({:#x})", self.id));
        }
    }

    struct TrackedAndroidHooks {
        log: EventLog,
        next_surface: AtomicUsize,
    }

    impl TrackedAndroidHooks {
        fn new(log: EventLog) -> Arc<Self> {
            Arc::new(Self { log, next_surface: AtomicUsize::new(0xA001) })
        }
    }

    impl AndroidDawnSurfaceHooks for TrackedAndroidHooks {
        fn create_surface(
            &self,
            _context: &dyn IDawnPlatformGraphicsContext,
            native_window: *mut c_void,
        ) -> Result<*mut c_void, DawnError> {
            let surf = self.next_surface.fetch_add(1, Ordering::AcqRel);
            self.log
                .lock()
                .unwrap()
                .push(format!("create_surface({:#x} -> {surf:#x})", native_window as usize));
            Ok(surf as *mut c_void)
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
            Ok(DawnTextureInfo::from_texture(0x9999 as *mut c_void, config.size, config.format, config.usage))
        }

        fn present_surface(
            &self,
            _context: &dyn IDawnPlatformGraphicsContext,
            _surface: *mut c_void,
        ) -> Result<(), DawnError> {
            Ok(())
        }

        fn destroy_surface(&self, surface: *mut c_void) {
            self.log.lock().unwrap().push(format!("destroy_surface({:#x})", surface as usize));
        }
    }

    #[test]
    fn android_dawn_backend_priority_is_vulkan_then_opengles() {
        let opts = prepare_android_dawn_options(None);
        assert_eq!(resolve_android_dawn_backends(&opts), vec![DawnBackendType::Vulkan, DawnBackendType::OpenGLES]);
        assert_eq!(opts.alpha_mode, DawnCompositeAlphaMode::Opaque);
    }

    #[test]
    fn android_dawn_enforces_acquire_before_create_and_destroy_before_release_across_pause_resume() {
        let log: EventLog = Arc::new(Mutex::new(Vec::new()));
        let device = Arc::new(StubAndroidDevice { lost: AtomicBool::new(false) });
        let hooks = TrackedAndroidHooks::new(log.clone());
        let platform = AndroidDawnSupport::try_initialize(
            Some(DawnOptions::default()),
            Some(Arc::new(StubFactory(device))),
            Some(hooks.clone()),
        )
        .expect("Android Dawn graphics created");
        assert_eq!(platform.backend_priority(), &[DawnBackendType::Vulkan, DawnBackendType::OpenGLES]);

        let base_ctx = platform.dawn_graphics().create_context();
        let ctx = base_ctx
            .try_get_feature(TypeId::of::<dyn IDawnPlatformGraphicsContext>())
            .and_then(|any| any.downcast_ref::<Rc<dyn IDawnPlatformGraphicsContext>>().cloned())
            .expect("dawn context");

        // Starts waiting for surfaceCreated.
        let surface = AndroidDawnSurface::with_hooks(None, PixelSize::new(1, 1), 2.625, Some(hooks.clone()), None);
        assert_eq!(surface.lifecycle_state(), AndroidDawnLifecycleState::WaitingForSurface);
        assert!(!surface.is_ready());
        assert_eq!(surface.acquire_next_texture(&*ctx), Err(DawnSurfaceAcquireError::NotReady));

        // surfaceCreated #1 (portrait) -> acquire -> create_surface -> render.
        surface.on_surface_created(TrackedWindowGuard::acquire(0x1001, log.clone()), PixelSize::new(1080, 2400), 2.625);
        assert_eq!(surface.lifecycle_state(), AndroidDawnLifecycleState::Active);
        assert_eq!(surface.surface_generation(), 1);
        assert_eq!(surface.preferred_format(), DawnTextureFormat::Rgba8Unorm);

        let mut cfg1 = DawnSurfaceConfiguration::new(PixelSize::new(1080, 2400), DawnTextureFormat::Rgba8Unorm);
        cfg1.present_mode = DawnPresentMode::Fifo;
        surface.configure(&*ctx, &cfg1).expect("configure 1");
        assert_eq!(surface.acquire_next_texture(&*ctx).expect("acquire 1").pixel_size, PixelSize::new(1080, 2400));
        surface.present(&*ctx).expect("present 1");
        assert_eq!(surface.frames_presented(), 1);

        // Activity pause -> surfaceDestroyed: MUST destroy_surface BEFORE release(0x1001).
        surface.on_surface_destroyed();
        assert_eq!(surface.lifecycle_state(), AndroidDawnLifecycleState::SurfaceDestroyed);
        assert!(!surface.is_ready());
        assert_eq!(surface.acquire_next_texture(&*ctx), Err(DawnSurfaceAcquireError::Lost));

        // Activity resume + landscape rotation -> surfaceCreated #2.
        surface.on_surface_created(TrackedWindowGuard::acquire(0x2002, log.clone()), PixelSize::new(2400, 1080), 2.625);
        assert_eq!(surface.surface_generation(), 2);
        let cfg2 = DawnSurfaceConfiguration::new(PixelSize::new(2400, 1080), DawnTextureFormat::Rgba8Unorm);
        surface.configure(&*ctx, &cfg2).expect("configure 2");
        surface.on_trim_memory();
        assert_eq!(surface.acquire_next_texture(&*ctx).expect("acquire 2").pixel_size, PixelSize::new(2400, 1080));
        surface.present(&*ctx).expect("present 2");

        // Final disposal MUST destroy_surface #2 BEFORE release(0x2002).
        surface.dispose();
        assert_eq!(surface.lifecycle_state(), AndroidDawnLifecycleState::Disposed);
        surface.dispose();

        assert_eq!(
            *log.lock().unwrap(),
            vec![
                "acquire(0x1001)",
                "create_surface(0x1001 -> 0xa001)",
                "destroy_surface(0xa001)",
                "release(0x1001)",
                "acquire(0x2002)",
                "create_surface(0x2002 -> 0xa002)",
                "destroy_surface(0xa002)",
                "release(0x2002)",
            ]
        );
    }
}
