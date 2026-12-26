//! Windows Dawn surface bindings (`HWND`, `DirectComposition`, `WinUIComposition`, and
//! `SwapChainPanel` interop) and [`Win32DawnSurfaceFactory`] (#2417).

use crate::platform_constants::{PlatformConstants, Version};
use crate::win32_platform_options::Win32CompositionMode;
use ferroui_graphics_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_geometry::PixelSize;
use ferroui_dawn::{
    DawnError, DawnOffscreenTexture, DawnStatus, DawnSurfaceAcquireError, DawnSurfaceConfiguration, DawnTextureFormat,
    DawnTextureInfo, IDawnPlatformGraphicsContext, IDawnPlatformSurface, IDawnSurfacePlatformSurfaceFactory,
};
use std::any::{Any, TypeId};
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// Native Windows surface binding supplied to Dawn (`wgpu::Surface` source descriptor).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Win32DawnCompositionBinding {
    /// Standard Win32 `HWND` surface (`wgpu::SurfaceSourceWindowsHWND`), used for
    /// [`Win32CompositionMode::RedirectionSurface`] and
    /// [`Win32CompositionMode::LowLatencyDxgiSwapChain`].
    Hwnd { hinstance: usize, hwnd: usize },
    /// DirectComposition visual binding (`IDCompositionVisual*` via composition swapchain),
    /// providing tear-free per-pixel transparency.
    DirectCompositionVisual { visual_ptr: usize, hwnd: usize },
    /// Windows.UI.Composition interop binding (`ICompositorInterop` / composition visual),
    /// preserving Mica and Acrylic backdrop effects on Windows 10/11.
    WinUiComposition { compositor_interop_ptr: usize, visual_ptr: usize, hwnd: usize },
    /// WinUI 3 `ISwapChainPanelNative*` surface (`wgpu::SurfaceSourceSwapChainPanel`), used by
    /// `ferroui-winui` for XAML Island embedding.
    SwapChainPanel { panel_native_ptr: usize },
}

impl Win32DawnCompositionBinding {
    /// Returns the `Win32CompositionMode` corresponding to this binding.
    pub const fn composition_mode(self) -> Win32CompositionMode {
        match self {
            Self::Hwnd { .. } => Win32CompositionMode::RedirectionSurface,
            Self::DirectCompositionVisual { .. } => Win32CompositionMode::DirectComposition,
            Self::WinUiComposition { .. } => Win32CompositionMode::WinUIComposition,
            Self::SwapChainPanel { .. } => Win32CompositionMode::WinUIComposition,
        }
    }

    /// Whether the underlying native pointer/handle is non-null.
    pub const fn is_valid(self) -> bool {
        match self {
            Self::Hwnd { hwnd, .. } => hwnd != 0,
            Self::DirectCompositionVisual { visual_ptr, .. } => visual_ptr != 0,
            Self::WinUiComposition { compositor_interop_ptr, visual_ptr, .. } => {
                compositor_interop_ptr != 0 || visual_ptr != 0
            }
            Self::SwapChainPanel { panel_native_ptr } => panel_native_ptr != 0,
        }
    }
}

/// Whether `mode` requires `WS_EX_NOREDIRECTIONBITMAP` (no legacy GDI redirection bitmap) for
/// tear-free DXGI / DirectComposition / WinUI composition presentation.
pub const fn requires_no_redirection_bitmap(mode: Win32CompositionMode) -> bool {
    matches!(
        mode,
        Win32CompositionMode::WinUIComposition
            | Win32CompositionMode::DirectComposition
            | Win32CompositionMode::LowLatencyDxgiSwapChain
    )
}

/// Minimum Windows build supporting `Windows.UI.Composition` desktop interop (Windows 10 1803).
pub const MIN_WINUI_COMPOSITION_VERSION: Version = Version::with_build(10, 0, 17134);

/// Selects the highest-priority [`Win32CompositionMode`] compatible with the host Windows version
/// and composition capabilities.
pub fn select_win32_dawn_composition_mode(
    modes: &[Win32CompositionMode],
    windows_version: Option<Version>,
    supports_winui_composition: bool,
    supports_direct_composition: bool,
) -> Option<Win32CompositionMode> {
    let version = windows_version.unwrap_or(PlatformConstants::WINDOWS10);
    for &mode in modes {
        match mode {
            Win32CompositionMode::WinUIComposition => {
                if supports_winui_composition && version >= MIN_WINUI_COMPOSITION_VERSION {
                    return Some(mode);
                }
            }
            Win32CompositionMode::DirectComposition => {
                if supports_direct_composition && version >= PlatformConstants::WINDOWS8 {
                    return Some(mode);
                }
            }
            Win32CompositionMode::LowLatencyDxgiSwapChain => {
                if version >= PlatformConstants::WINDOWS8 {
                    return Some(mode);
                }
            }
            Win32CompositionMode::RedirectionSurface => return Some(mode),
        }
    }
    None
}

/// Optional native Dawn surface hooks allowing the Dawn runtime / Skia Graphite Dawn adapter to
/// bind, configure, acquire, present, and destroy a native `WGPUSurface` for Windows targets.
///
/// Registered through `IDawnDevice::try_get_feature(TypeId::of::<dyn Win32DawnSurfaceHooks>())`
/// or passed directly to [`Win32DawnSurface::with_hooks`].
pub trait Win32DawnSurfaceHooks: Send + Sync {
    /// Creates a native `WGPUSurface` from a Windows binding (`HWND`, `IDCompositionVisual`,
    /// `ICompositorInterop`, or `ISwapChainPanelNative`).
    fn create_surface(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
        binding: Win32DawnCompositionBinding,
    ) -> Result<*mut c_void, DawnError>;

    /// Configures or reconfigures the native `WGPUSurface`.
    fn configure_surface(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
        surface: *mut c_void,
        config: &DawnSurfaceConfiguration,
    ) -> Result<(), DawnError>;

    /// Acquires the next presentable texture from the native `WGPUSurface`.
    fn acquire_next_texture(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
        surface: *mut c_void,
        config: &DawnSurfaceConfiguration,
    ) -> Result<DawnTextureInfo, DawnSurfaceAcquireError>;

    /// Presents the currently acquired texture on the native `WGPUSurface`.
    fn present_surface(
        &self,
        context: &dyn IDawnPlatformGraphicsContext,
        surface: *mut c_void,
    ) -> Result<(), DawnError>;

    /// Releases the native `WGPUSurface` handle.
    fn destroy_surface(&self, surface: *mut c_void);
}

fn sanitize_scaling(scaling: f64) -> f64 {
    if scaling.is_finite() && scaling > 0.0 {
        scaling
    } else {
        1.0
    }
}

/// Live window metrics source used when [`Win32DawnSurface`] wraps a native Win32 window handle.
type MetricsProvider = Arc<dyn Fn() -> (PixelSize, f64, bool) + Send + Sync>;

struct Win32DawnSurfaceState {
    binding: Mutex<Win32DawnCompositionBinding>,
    composition_mode: Win32CompositionMode,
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
    hooks: Option<Arc<dyn Win32DawnSurfaceHooks>>,
    metrics_provider: Option<MetricsProvider>,
}

/// Windows Dawn render surface supporting `HWND`, `DirectComposition`, `WinUIComposition`, and
/// WinUI `SwapChainPanel` bindings with live resize, DPI scaling, device-loss recovery, and
/// idempotent disposal (#2417).
pub struct Win32DawnSurface {
    state: Arc<Win32DawnSurfaceState>,
}

impl Win32DawnSurface {
    /// Creates a new Windows Dawn surface for `binding` with explicit pixel `size`, DPI `scaling`,
    /// and `composition_mode`.
    pub fn new(
        binding: Win32DawnCompositionBinding,
        composition_mode: Win32CompositionMode,
        size: PixelSize,
        scaling: f64,
    ) -> Arc<Self> {
        Self::with_hooks(binding, composition_mode, size, scaling, None, None)
    }

    /// Creates a Windows Dawn surface with optional native [`Win32DawnSurfaceHooks`] and live
    /// metrics callback.
    pub fn with_hooks(
        binding: Win32DawnCompositionBinding,
        composition_mode: Win32CompositionMode,
        size: PixelSize,
        scaling: f64,
        hooks: Option<Arc<dyn Win32DawnSurfaceHooks>>,
        metrics_provider: Option<MetricsProvider>,
    ) -> Arc<Self> {
        Arc::new(Self {
            state: Arc::new(Win32DawnSurfaceState {
                binding: Mutex::new(binding),
                composition_mode,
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

    /// Current native composition binding.
    pub fn binding(&self) -> Win32DawnCompositionBinding {
        *self.state.binding.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Updates the native binding (for example after recreating a DirectComposition visual or
    /// recovering from device removal) and forces surface reconfiguration on the next frame.
    pub fn update_binding(&self, binding: Win32DawnCompositionBinding) {
        self.release_native_surface();
        *self.state.binding.lock().unwrap_or_else(PoisonError::into_inner) = binding;
        *self.state.configured.lock().unwrap_or_else(PoisonError::into_inner) = None;
        self.state.device_lost.store(false, Ordering::Release);
        if !self.is_disposed() {
            self.state.ready.store(binding.is_valid(), Ordering::Release);
        }
    }

    /// Active Win32 composition mode for this surface.
    pub fn composition_mode(&self) -> Win32CompositionMode {
        self.state.composition_mode
    }

    /// Updates pixel dimensions and DPI scaling for subsequent frames.
    pub fn resize(&self, size: PixelSize, scaling: f64) {
        *self.state.size.lock().unwrap_or_else(PoisonError::into_inner) = size;
        self.state.scaling_bits.store(sanitize_scaling(scaling).to_bits(), Ordering::Release);
    }

    /// Marks whether the surface is currently ready to accept frames.
    pub fn set_ready(&self, ready: bool) {
        if !self.is_disposed() {
            self.state.ready.store(ready, Ordering::Release);
        }
    }

    /// Records a DXGI / Dawn device-loss event (`DXGI_ERROR_DEVICE_REMOVED` / TDR), tearing down
    /// the stale native surface so the next configure on a healthy context recreates it cleanly.
    pub fn mark_device_lost(&self) {
        self.state.device_lost.store(true, Ordering::Release);
        self.release_native_surface();
        *self.state.configured.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// Whether device loss was observed and has not yet been recovered by reconfiguration.
    pub fn is_device_lost(&self) -> bool {
        self.state.device_lost.load(Ordering::Acquire)
    }

    /// Number of times this surface has been configured or reconfigured.
    pub fn reconfigure_count(&self) -> u32 {
        self.state.reconfigures.load(Ordering::Acquire)
    }

    /// Number of frames presented on this surface.
    pub fn frames_presented(&self) -> u64 {
        self.state.frames_presented.load(Ordering::Acquire)
    }

    /// Last successfully applied [`DawnSurfaceConfiguration`], if any.
    pub fn current_configuration(&self) -> Option<DawnSurfaceConfiguration> {
        *self.state.configured.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether [`dispose`](IDawnPlatformSurface::dispose) has been called.
    pub fn is_disposed(&self) -> bool {
        self.state.disposed.load(Ordering::Acquire)
    }

    fn current_metrics(&self) -> (PixelSize, f64, bool) {
        if let Some(provider) = &self.state.metrics_provider {
            let (size, scaling, ready) = provider();
            return (size, sanitize_scaling(scaling), ready);
        }
        let size = *self.state.size.lock().unwrap_or_else(PoisonError::into_inner);
        let scaling = f64::from_bits(self.state.scaling_bits.load(Ordering::Acquire));
        let ready = self.state.ready.load(Ordering::Acquire);
        (size, scaling, ready)
    }

    fn resolve_hooks(&self, context: &dyn IDawnPlatformGraphicsContext) -> Option<Arc<dyn Win32DawnSurfaceHooks>> {
        if let Some(hooks) = &self.state.hooks {
            return Some(hooks.clone());
        }
        let device = context.device();
        device
            .try_get_feature(TypeId::of::<Arc<dyn Win32DawnSurfaceHooks>>())
            .and_then(|any| any.downcast_ref::<Arc<dyn Win32DawnSurfaceHooks>>().cloned())
    }

    fn release_native_surface(&self) {
        let handle = self.state.native_surface.swap(0, Ordering::AcqRel);
        if handle != 0 {
            if let Some(hooks) = &self.state.hooks {
                hooks.destroy_surface(handle as *mut c_void);
            }
        }
    }

    fn view(&self) -> Rc<dyn IDawnPlatformSurface> {
        Rc::new(Win32DawnSurfaceView { state: self.state.clone() })
    }
}

const _: fn() = || {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Win32DawnSurface>();
    assert_send_sync::<Win32DawnSurfaceFactory>();
};

impl IPlatformRenderSurface for Win32DawnSurface {
    fn is_ready(&self) -> bool {
        if self.is_disposed() {
            return false;
        }
        let (size, _, ready) = self.current_metrics();
        ready && size.width > 0 && size.height > 0 && self.binding().is_valid()
    }

    fn try_get_surface_kind(&self, kind: TypeId) -> Option<Rc<dyn Any>> {
        if kind == TypeId::of::<dyn IDawnPlatformSurface>() {
            let view = self.view();
            return Some(Rc::new(view));
        }
        None
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IDawnPlatformSurface for Win32DawnSurface {
    fn scaling(&self) -> f64 {
        self.current_metrics().1
    }

    fn size(&self) -> PixelSize {
        self.current_metrics().0
    }

    fn preferred_format(&self) -> DawnTextureFormat {
        // DXGI flip-model swapchains on Windows natively use BGRA8Unorm.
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
            return Err(DawnError::from_status("Win32DawnSurface::configure", DawnStatus::SurfaceLost));
        }
        if context.is_lost() {
            self.mark_device_lost();
            return Err(DawnError::from_status("Win32DawnSurface::configure", DawnStatus::DeviceLost));
        }
        if config.size.width <= 0 || config.size.height <= 0 {
            return Err(DawnError::new(format!("Cannot configure Win32 Dawn surface with empty size {}", config.size)));
        }
        let binding = self.binding();
        if !binding.is_valid() {
            return Err(DawnError::from_status("Win32DawnSurface::configure", DawnStatus::SurfaceLost));
        }

        if let Some(hooks) = self.resolve_hooks(context) {
            let mut handle = self.state.native_surface.load(Ordering::Acquire) as *mut c_void;
            if handle.is_null() {
                handle = hooks.create_surface(context, binding)?;
                self.state.native_surface.store(handle as usize, Ordering::Release);
            }
            if let Err(err) = hooks.configure_surface(context, handle, config) {
                if matches!(err.status(), Some(DawnStatus::DeviceLost | DawnStatus::SurfaceLost)) {
                    self.mark_device_lost();
                }
                return Err(err);
            }
        }

        self.state.device_lost.store(false, Ordering::Release);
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
        let config = self
            .current_configuration()
            .ok_or(DawnSurfaceAcquireError::Outdated)?;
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

        // Without native Dawn surface hooks, allocate an offscreen texture on the context device
        // when supported, keeping it alive until `present()` or `dispose()`.
        let offscreen = context
            .create_offscreen_texture(config.size, config.format, config.usage)
            .map_err(DawnSurfaceAcquireError::Other)?;
        let info = offscreen.texture_info();
        *self.state.fallback_texture.lock().unwrap_or_else(PoisonError::into_inner) = Some(offscreen);
        Ok(info)
    }

    fn present(&self, context: &dyn IDawnPlatformGraphicsContext) -> Result<(), DawnError> {
        if self.is_disposed() {
            return Err(DawnError::from_status("Win32DawnSurface::present", DawnStatus::SurfaceLost));
        }
        if context.is_lost() {
            self.mark_device_lost();
            return Err(DawnError::from_status("Win32DawnSurface::present", DawnStatus::DeviceLost));
        }
        if let Some(hooks) = self.resolve_hooks(context) {
            let handle = self.state.native_surface.load(Ordering::Acquire) as *mut c_void;
            if handle.is_null() {
                return Err(DawnError::from_status("Win32DawnSurface::present", DawnStatus::SurfaceLost));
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

/// Render-thread [`IDawnPlatformSurface`] view sharing state with [`Win32DawnSurface`].
struct Win32DawnSurfaceView {
    state: Arc<Win32DawnSurfaceState>,
}

impl Win32DawnSurfaceView {
    fn as_surface(&self) -> Win32DawnSurface {
        Win32DawnSurface { state: self.state.clone() }
    }
}

impl IPlatformRenderSurface for Win32DawnSurfaceView {
    fn is_ready(&self) -> bool {
        self.as_surface().is_ready()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IDawnPlatformSurface for Win32DawnSurfaceView {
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
        self.as_surface().dispose();
    }
}

/// [`IDawnSurfacePlatformSurfaceFactory`] recognizing [`Win32DawnSurface`] and Win32 `HWND`
/// window handles (`WindowImplPlatformHandle`, `"HWND"`).
pub struct Win32DawnSurfaceFactory {
    composition_mode: Win32CompositionMode,
    hooks: Option<Arc<dyn Win32DawnSurfaceHooks>>,
}

impl Win32DawnSurfaceFactory {
    /// Creates a new factory using `composition_mode` and optional native [`Win32DawnSurfaceHooks`].
    pub fn new(composition_mode: Win32CompositionMode, hooks: Option<Arc<dyn Win32DawnSurfaceHooks>>) -> Self {
        Self { composition_mode, hooks }
    }

    /// Configured composition mode for created surfaces.
    pub fn composition_mode(&self) -> Win32CompositionMode {
        self.composition_mode
    }
}

#[cfg(windows)]
fn hwnd_handle(surface: &dyn IPlatformRenderSurface) -> Option<&crate::window_impl::WindowImplPlatformHandle> {
    use ferroui_platform_core::IPlatformHandle;

    surface
        .as_any()
        .downcast_ref::<crate::window_impl::WindowImplPlatformHandle>()
        .filter(|handle| handle.handle_descriptor() == Some(PlatformConstants::WINDOW_HANDLE_TYPE))
}

impl IDawnSurfacePlatformSurfaceFactory for Win32DawnSurfaceFactory {
    fn can_render_to_surface(
        &self,
        _context: &dyn IDawnPlatformGraphicsContext,
        surface: &Arc<dyn IPlatformRenderSurface>,
    ) -> bool {
        if surface.as_any().is::<Win32DawnSurface>() {
            return true;
        }
        #[cfg(windows)]
        if hwnd_handle(&**surface).is_some() {
            return true;
        }
        false
    }

    fn create_surface(
        &self,
        _context: &dyn IDawnPlatformGraphicsContext,
        surface: &Arc<dyn IPlatformRenderSurface>,
    ) -> Rc<dyn IDawnPlatformSurface> {
        if let Some(dawn_surface) = surface.as_any().downcast_ref::<Win32DawnSurface>() {
            return dawn_surface.view();
        }
        #[cfg(windows)]
        if let Some(handle) = hwnd_handle(&**surface) {
            use crate::interop::unmanaged_methods::get_module_handle;
            use ferroui_graphics_contracts::platform::INativePlatformHandleSurface;
use ferroui_platform_core::IPlatformHandle;

            let hwnd = IPlatformHandle::handle(handle) as usize;
            let hinstance = get_module_handle(None) as usize;
            let initial_size = INativePlatformHandleSurface::size(handle);
            let initial_scaling = INativePlatformHandleSurface::scaling(handle);
            let shared_surface = surface.clone();
            let provider: MetricsProvider = Arc::new(move || {
                if let Some(h) = hwnd_handle(&*shared_surface) {
                    (INativePlatformHandleSurface::size(h), INativePlatformHandleSurface::scaling(h), shared_surface.is_ready())
                } else {
                    (PixelSize::default(), 1.0, false)
                }
            });
            let binding = match self.composition_mode {
                Win32CompositionMode::DirectComposition => {
                    Win32DawnCompositionBinding::DirectCompositionVisual { visual_ptr: 0, hwnd }
                }
                Win32CompositionMode::WinUIComposition => {
                    Win32DawnCompositionBinding::WinUiComposition { compositor_interop_ptr: 0, visual_ptr: 0, hwnd }
                }
                Win32CompositionMode::LowLatencyDxgiSwapChain | Win32CompositionMode::RedirectionSurface => {
                    Win32DawnCompositionBinding::Hwnd { hinstance, hwnd }
                }
            };
            // Keep Hwnd binding valid when composition visual pointers have not been injected yet.
            let binding = if binding.is_valid() {
                binding
            } else {
                Win32DawnCompositionBinding::Hwnd { hinstance, hwnd }
            };
            let wrapped = Win32DawnSurface::with_hooks(
                binding,
                self.composition_mode,
                initial_size,
                initial_scaling,
                self.hooks.clone(),
                Some(provider),
            );
            return wrapped.view();
        }
        panic!("Win32DawnSurfaceFactory cannot wrap the supplied surface");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_graphics_contracts::platform::IPlatformGraphics;
    use ferroui_dawn::{
        DawnBackendType, DawnCompositeAlphaMode, DawnOptions, DawnPlatformGraphics, DawnPlatformSpecificOptions,
        DawnPresentMode, DawnTextureUsage, IDawnDevice, IDawnDeviceFactory,
    };
    use ferroui_platform_core::IOptionalFeatureProvider;
    use ferroui_platform_core::{Disposable, IDisposable};
    use std::sync::atomic::AtomicBool;

    struct StubDevice {
        lost: AtomicBool,
    }

    impl IOptionalFeatureProvider for StubDevice {
        fn try_get_feature(&self, _feature_type: TypeId) -> Option<Rc<dyn Any>> {
            None
        }
    }

    impl IDawnDevice for StubDevice {
        fn instance_handle(&self) -> *mut c_void { 0x1000 as *mut c_void }
        fn adapter_handle(&self) -> *mut c_void { 0x2000 as *mut c_void }
        fn device_handle(&self) -> *mut c_void { 0x3000 as *mut c_void }
        fn queue_handle(&self) -> *mut c_void { 0x4000 as *mut c_void }
        fn backend_type(&self) -> DawnBackendType { DawnBackendType::D3D12 }
        fn is_lost(&self) -> bool { self.lost.load(Ordering::Acquire) }
        fn lock(&self) -> Rc<dyn IDisposable> { Disposable::empty() }
        fn dispose(&self) { self.lost.store(true, Ordering::Release); }
    }

    struct StubFactory(Arc<StubDevice>);
    impl IDawnDeviceFactory for StubFactory {
        fn uses_shared_device(&self) -> bool { true }
        fn get_shared_device(&self, _: &DawnPlatformSpecificOptions) -> Arc<dyn IDawnDevice> { self.0.clone() }
        fn create_device(&self, _: &DawnPlatformSpecificOptions) -> Result<Arc<dyn IDawnDevice>, DawnError> {
            Ok(self.0.clone())
        }
    }

    struct MockHooks {
        created: AtomicU32,
        configured: AtomicU32,
        presented: AtomicU32,
        destroyed: AtomicU32,
        fail_next_acquire_lost: AtomicBool,
    }

    impl MockHooks {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                created: AtomicU32::new(0),
                configured: AtomicU32::new(0),
                presented: AtomicU32::new(0),
                destroyed: AtomicU32::new(0),
                fail_next_acquire_lost: AtomicBool::new(false),
            })
        }
    }

    impl Win32DawnSurfaceHooks for MockHooks {
        fn create_surface(
            &self,
            _context: &dyn IDawnPlatformGraphicsContext,
            _binding: Win32DawnCompositionBinding,
        ) -> Result<*mut c_void, DawnError> {
            let id = self.created.fetch_add(1, Ordering::AcqRel) + 1;
            Ok((0xAA00_0000usize + id as usize) as *mut c_void)
        }

        fn configure_surface(
            &self,
            _context: &dyn IDawnPlatformGraphicsContext,
            _surface: *mut c_void,
            _config: &DawnSurfaceConfiguration,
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
            if self.fail_next_acquire_lost.swap(false, Ordering::AcqRel) {
                return Err(DawnSurfaceAcquireError::DeviceLost);
            }
            Ok(DawnTextureInfo::from_texture(
                0xBB00_0001 as *mut c_void,
                config.size,
                config.format,
                config.usage,
            ))
        }

        fn present_surface(
            &self,
            _context: &dyn IDawnPlatformGraphicsContext,
            _surface: *mut c_void,
        ) -> Result<(), DawnError> {
            self.presented.fetch_add(1, Ordering::AcqRel);
            Ok(())
        }

        fn destroy_surface(&self, _surface: *mut c_void) {
            self.destroyed.fetch_add(1, Ordering::AcqRel);
        }
    }

    #[test]
    fn composition_mode_selection_respects_os_version_and_redirection_bitmap_flag() {
        let default_modes = [
            Win32CompositionMode::WinUIComposition,
            Win32CompositionMode::DirectComposition,
            Win32CompositionMode::RedirectionSurface,
        ];
        assert_eq!(
            select_win32_dawn_composition_mode(&default_modes, Some(Version::with_build(10, 0, 22621)), true, true),
            Some(Win32CompositionMode::WinUIComposition)
        );
        assert_eq!(
            select_win32_dawn_composition_mode(&default_modes, Some(Version::with_build(10, 0, 17133)), true, true),
            Some(Win32CompositionMode::DirectComposition)
        );
        assert_eq!(
            select_win32_dawn_composition_mode(&default_modes, Some(PlatformConstants::WINDOWS8), false, true),
            Some(Win32CompositionMode::DirectComposition)
        );
        assert_eq!(
            select_win32_dawn_composition_mode(&default_modes, Some(PlatformConstants::WINDOWS7), true, true),
            Some(Win32CompositionMode::RedirectionSurface)
        );

        assert!(requires_no_redirection_bitmap(Win32CompositionMode::WinUIComposition));
        assert!(requires_no_redirection_bitmap(Win32CompositionMode::DirectComposition));
        assert!(requires_no_redirection_bitmap(Win32CompositionMode::LowLatencyDxgiSwapChain));
        assert!(!requires_no_redirection_bitmap(Win32CompositionMode::RedirectionSurface));
    }

    #[test]
    fn surface_lifecycle_resize_device_loss_recovery_and_disposal() {
        let device = Arc::new(StubDevice { lost: AtomicBool::new(false) });
        let hooks = MockHooks::new();
        let graphics = DawnPlatformGraphics::try_create(
            &DawnOptions::default(),
            DawnPlatformSpecificOptions::default(),
            Some(Arc::new(StubFactory(device.clone()))),
        )
        .expect("graphics created");
        let ctx_obj = graphics.get_shared_context();
        let ctx = ctx_obj
            .try_get_feature(TypeId::of::<dyn IDawnPlatformGraphicsContext>())
            .unwrap()
            .downcast_ref::<Rc<dyn IDawnPlatformGraphicsContext>>()
            .unwrap()
            .clone();

        let surface = Win32DawnSurface::with_hooks(
            Win32DawnCompositionBinding::DirectCompositionVisual { visual_ptr: 0x1234, hwnd: 0x5678 },
            Win32CompositionMode::DirectComposition,
            PixelSize::new(1280, 720),
            1.5,
            Some(hooks.clone()),
            None,
        );
        assert!(surface.is_ready());
        assert_eq!(surface.preferred_format(), DawnTextureFormat::Bgra8Unorm);
        assert_eq!(surface.scaling(), 1.5);

        let cfg = DawnSurfaceConfiguration {
            size: PixelSize::new(1280, 720),
            format: DawnTextureFormat::Bgra8Unorm,
            usage: DawnTextureUsage::GRAPHITE_DEFAULT,
            present_mode: DawnPresentMode::Fifo,
            alpha_mode: DawnCompositeAlphaMode::Premultiplied,
        };
        surface.configure(&*ctx, &cfg).expect("initial configure");
        assert_eq!(surface.reconfigure_count(), 1);
        assert!(!surface.surface_handle().is_null());

        let tex = surface.acquire_next_texture(&*ctx).expect("acquire frame 1");
        assert_eq!(tex.pixel_size, PixelSize::new(1280, 720));
        surface.present(&*ctx).expect("present frame 1");
        assert_eq!(surface.frames_presented(), 1);

        // Resize triggers Outdated until reconfigured.
        surface.resize(PixelSize::new(1920, 1080), 2.0);
        assert_eq!(surface.scaling(), 2.0);
        assert_eq!(surface.acquire_next_texture(&*ctx), Err(DawnSurfaceAcquireError::Outdated));
        let cfg2 = DawnSurfaceConfiguration { size: PixelSize::new(1920, 1080), ..cfg };
        surface.configure(&*ctx, &cfg2).expect("reconfigure after resize");
        assert_eq!(surface.reconfigure_count(), 2);

        // Device loss tears down stale native surface and recovers cleanly on reconfigure.
        hooks.fail_next_acquire_lost.store(true, Ordering::Release);
        assert_eq!(surface.acquire_next_texture(&*ctx), Err(DawnSurfaceAcquireError::DeviceLost));
        assert!(surface.is_device_lost());
        assert!(surface.surface_handle().is_null());
        assert_eq!(hooks.destroyed.load(Ordering::Acquire), 1);

        surface.configure(&*ctx, &cfg2).expect("recover after device loss");
        assert!(!surface.is_device_lost());
        assert_eq!(hooks.created.load(Ordering::Acquire), 2);

        surface.dispose();
        assert!(surface.is_disposed());
        assert!(!surface.is_ready());
        assert_eq!(hooks.destroyed.load(Ordering::Acquire), 2);
        // Double dispose is idempotent.
        surface.dispose();
        assert_eq!(hooks.destroyed.load(Ordering::Acquire), 2);
    }
}
