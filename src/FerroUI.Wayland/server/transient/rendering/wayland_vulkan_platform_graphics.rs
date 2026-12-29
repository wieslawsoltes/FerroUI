//! Vulkan rendering backend for Wayland (`VK_KHR_wayland_surface`, #2407).
//!
//! The `VK_KHR_wayland_surface` interop wrapper, surface metrics/sizing logic, and
//! Vulkan option preparation live unconditionally so they compile and run unit tests
//! on every host. The live [`WaylandVulkanPlatformGraphics`] backend talking to
//! `wl_display` / `wl_surface` compiles on Linux only (`#[cfg(target_os = "linux")]`).

use ferroui_geometry::{PixelSize, Size};
use ferroui_graphics_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_graphics_contracts::platform::{
    CompositionTransparencyLevel, INativePlatformHandleSurface, RenderTargetSceneInfo,
};
use ferroui_platform_core::platform::raw_window_handle::{
    RawDisplayHandle, RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle,
};
use ferroui_platform_core::platform::IPlatformHandle;
use ferroui_vulkan::ash::{self, vk};
use ferroui_vulkan::{IVulkanInstance, VulkanOptions};
use std::any::{Any, TypeId};
use std::ffi::{c_void, CStr};
use std::ptr::{self, NonNull};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// The Vulkan instance extension for Wayland surfaces.
pub const VK_KHR_WAYLAND_SURFACE_EXTENSION_NAME: &str = "VK_KHR_wayland_surface";

/// `VK_STRUCTURE_TYPE_WAYLAND_SURFACE_CREATE_INFO_KHR`.
pub const VK_STRUCTURE_TYPE_WAYLAND_SURFACE_CREATE_INFO_KHR: u32 = 1000006000;

/// The shared library name opened dynamically for the system Vulkan loader on Linux.
pub const VULKAN_LIBRARY: &str = "libvulkan.so.1";

/// Optional Vulkan device extensions requested when DMA-BUF interoperability is asked for
/// alongside a compositor advertising `zwp_linux_dmabuf_v1`.
pub const VULKAN_DMABUF_DEVICE_EXTENSIONS: [&str; 5] = [
    "VK_KHR_external_memory_fd",
    "VK_EXT_external_memory_dma_buf",
    "VK_EXT_image_drm_format_modifier",
    "VK_EXT_queue_family_foreign",
    "VK_KHR_image_format_list",
];

/// `VkWaylandSurfaceCreateInfoKHR`: structure whose `sType` is populated by `Default`.
pub type VkWaylandSurfaceCreateInfoKHR<'a> = vk::WaylandSurfaceCreateInfoKHR<'a>;

/// Entry points of `VK_KHR_wayland_surface` resolved through a Vulkan instance.
pub struct WaylandVulkanInterface {
    fp: ash::khr::wayland_surface::InstanceFn,
}

impl WaylandVulkanInterface {
    /// Resolves `VK_KHR_wayland_surface` entry points from `instance`.
    pub fn new(instance: &dyn IVulkanInstance) -> Self {
        let handle = instance.handle();
        let fp = ash::khr::wayland_surface::InstanceFn::load(|name: &CStr| match name.to_str() {
            Ok(name) => instance.get_instance_proc_address(handle, name) as *const c_void,
            Err(_) => ptr::null(),
        });
        Self { fp }
    }

    /// Calls `vkCreateWaylandSurfaceKHR`, returning the raw `VkResult` and `VkSurfaceKHR`.
    ///
    /// Both `display` and `surface` in `create_info` must be valid live Wayland objects
    /// belonging to the connection, and `instance` must match the instance this table was
    /// resolved from.
    pub fn vk_create_wayland_surface_khr(
        &self,
        instance: isize,
        create_info: &VkWaylandSurfaceCreateInfoKHR<'_>,
    ) -> (i32, u64) {
        let mut surface = vk::SurfaceKHR::null();
        // SAFETY: `create_info` outlives the call and references a live `wl_display` and
        // `wl_surface`; the output handle is written into the local `surface`.
        let result = unsafe {
            (self.fp.create_wayland_surface_khr)(
                vk::Handle::from_raw(instance as u64),
                create_info,
                ptr::null(),
                &mut surface,
            )
        };
        (result.as_raw(), vk::Handle::as_raw(surface))
    }
}

/// Returns the Vulkan instance extensions required by the Wayland Vulkan backend.
pub fn required_wayland_instance_extensions() -> Vec<String> {
    vec![VK_KHR_WAYLAND_SURFACE_EXTENSION_NAME.to_string()]
}

/// Prepares [`VulkanOptions`] for Wayland, appending optional DMA-BUF interop device
/// extensions when `use_dmabuf_swapchain == Some(true)` and the compositor advertises
/// `zwp_linux_dmabuf_v1`.
///
/// `VulkanDevice::create` enables requested `device_extensions` only when supported by the
/// selected physical device, so requesting these never prevents device creation on drivers
/// without explicit modifier/DMA-BUF extensions.
pub fn prepare_wayland_vulkan_options(
    base: Option<VulkanOptions>,
    use_dmabuf_swapchain: Option<bool>,
    has_linux_dmabuf: bool,
) -> VulkanOptions {
    let mut options = base.unwrap_or_default();
    if use_dmabuf_swapchain == Some(true) && has_linux_dmabuf {
        let extensions = &mut options.vulkan_device_creation_options.device_extensions;
        for ext in VULKAN_DMABUF_DEVICE_EXTENSIONS {
            if !extensions.iter().any(|existing| existing == ext) {
                extensions.push(ext.to_string());
            }
        }
    }
    options
}

/// Transport path selected by Google VROOOM / Wayland Vulkan WSI (#2486).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WaylandWsiTransportMode {
    /// Zero-copy `zwp_linux_dmabuf_v1` (v4) swapchain presentation with `DMA_BUF_IOCTL_SYNC`.
    DmaBufV1,
    /// Shared-memory `wl_shm` fallback (`VROOOM_WSI_SHM=1` or compositor without `zwp_linux_dmabuf_v1`).
    WlShmFallback,
}

/// Resolves the Wayland WSI transport mode given compositor `zwp_linux_dmabuf_v1` availability
/// and the `VROOOM_WSI_SHM=1` override.
pub const fn select_wayland_wsi_transport(has_linux_dmabuf: bool, force_wsi_shm: bool) -> WaylandWsiTransportMode {
    if !force_wsi_shm && has_linux_dmabuf {
        WaylandWsiTransportMode::DmaBufV1
    } else {
        WaylandWsiTransportMode::WlShmFallback
    }
}

/// Lifecycle state machine for a Wayland `VkSurfaceKHR` bound on the dedicated Wayland worker thread (#2486).
///
/// Enforces the Khronos `VK_KHR_wayland_surface` specification invariant across compositor
/// disconnects and reconnects (`Server/Persistent` vs `Server/Transient`):
/// - A Vulkan swapchain and `VkSurfaceKHR` MUST be disposed (`dispose_vulkan`) strictly BEFORE
///   `wl_surface.destroy` (`destroy_wl_surface`) is permitted.
/// - Surfaces bound to connection generation `g` are rejected for presentation on any new
///   connection generation `g' != g` after compositor restart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WaylandVulkanSurfaceLifecycle {
    /// No active `wl_surface` or `VkSurfaceKHR` bound.
    Detached,
    /// Active `wl_surface` + `VkSurfaceKHR` owned by the Wayland worker thread for `connection_gen`.
    Bound { connection_gen: u64 },
    /// `VkSurfaceKHR` and swapchain have been disposed; `wl_surface.destroy` is now safe.
    VulkanDisposed { connection_gen: u64 },
}

impl WaylandVulkanSurfaceLifecycle {
    /// Binds a fresh `wl_surface` + `VkSurfaceKHR` for connection generation `connection_gen`.
    pub const fn bind(self, connection_gen: u64) -> Option<Self> {
        match self {
            Self::Detached => Some(Self::Bound { connection_gen }),
            Self::Bound { .. } | Self::VulkanDisposed { .. } => None,
        }
    }

    /// Whether presenting on `active_connection_gen` is allowed for this surface.
    pub const fn can_present_on(self, active_connection_gen: u64) -> bool {
        matches!(self, Self::Bound { connection_gen } if connection_gen == active_connection_gen)
    }

    /// Disposes Vulkan swapchain and `VkSurfaceKHR` handles before destroying `wl_surface`.
    pub const fn dispose_vulkan(self) -> Option<Self> {
        match self {
            Self::Bound { connection_gen } => Some(Self::VulkanDisposed { connection_gen }),
            Self::Detached | Self::VulkanDisposed { .. } => None,
        }
    }

    /// Destroys the underlying `wl_surface` ONLY after Vulkan handles have been disposed.
    pub const fn destroy_wl_surface(self) -> Option<Self> {
        match self {
            Self::VulkanDisposed { .. } => Some(Self::Detached),
            Self::Detached | Self::Bound { .. } => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct SurfaceMetricsState {
    logical_size: Size,
    scaling: f64,
    transparency_level: CompositionTransparencyLevel,
}

impl Default for SurfaceMetricsState {
    fn default() -> Self {
        Self {
            logical_size: Size::default(),
            scaling: 1.0,
            transparency_level: CompositionTransparencyLevel::Transparent,
        }
    }
}

/// Thread-safe window/popup surface geometry and native Wayland handle snapshot shared between
/// the UI thread (`WindowBaseImpl`) and the Wayland worker's surfaces and render targets.
///
/// Because `IVulkanRenderTarget::begin_draw` queries `size()` and `scaling()` from the
/// platform surface rather than receiving `RenderTargetSceneInfo`, this state keeps the
/// swapchain extent, fractional HiDPI scaling, and `on_before_new_buffer_attached` viewport
/// destination synchronized across resizes and scale changes.
pub struct WaylandVulkanSurfaceMetrics {
    state: Mutex<SurfaceMetricsState>,
    display_ptr: AtomicUsize,
    surface_ptr: AtomicUsize,
}

impl WaylandVulkanSurfaceMetrics {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(SurfaceMetricsState::default()),
            display_ptr: AtomicUsize::new(0),
            surface_ptr: AtomicUsize::new(0),
        }
    }

    pub fn set_native_handles(&self, display_ptr: usize, surface_ptr: usize) {
        self.display_ptr.store(display_ptr, Ordering::Release);
        self.surface_ptr.store(surface_ptr, Ordering::Release);
    }

    pub fn display_ptr(&self) -> usize {
        self.display_ptr.load(Ordering::Acquire)
    }

    pub fn surface_ptr(&self) -> usize {
        self.surface_ptr.load(Ordering::Acquire)
    }

    pub fn set_logical_size(&self, logical_size: Size) {
        self.state.lock().unwrap_or_else(PoisonError::into_inner).logical_size = logical_size;
    }

    pub fn set_scaling(&self, scaling: f64) {
        if scaling.is_finite() && scaling > 0.0 {
            self.state.lock().unwrap_or_else(PoisonError::into_inner).scaling = scaling;
        }
    }

    pub fn set_transparency_level(&self, level: CompositionTransparencyLevel) {
        self.state.lock().unwrap_or_else(PoisonError::into_inner).transparency_level = level;
    }

    pub fn logical_size(&self) -> Size {
        self.state.lock().unwrap_or_else(PoisonError::into_inner).logical_size
    }

    pub fn scaling(&self) -> f64 {
        self.state.lock().unwrap_or_else(PoisonError::into_inner).scaling
    }

    /// Physical pixel size matching `ServerCompositionTarget::pixel_size()`.
    pub fn pixel_size(&self) -> PixelSize {
        let state = *self.state.lock().unwrap_or_else(PoisonError::into_inner);
        compute_vulkan_surface_pixel_size(state.logical_size, state.scaling)
    }

    /// Snapshot as [`RenderTargetSceneInfo`] for `WSurface::on_before_new_buffer_attached`.
    pub fn scene_info(&self) -> RenderTargetSceneInfo {
        let state = *self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let pixel_size = compute_vulkan_surface_pixel_size(state.logical_size, state.scaling);
        RenderTargetSceneInfo {
            size: pixel_size,
            scaling: state.scaling,
            logical_size: state.logical_size,
            transparency_level: state.transparency_level,
            platform_specific_scene_info: None,
        }
    }
}

impl Default for WaylandVulkanSurfaceMetrics {
    fn default() -> Self {
        Self::new()
    }
}

/// Platform handle and native render-surface adapter exposing the live `wl_display` and
/// `wl_surface` pointers through [`IPlatformHandle`] (`raw-window-handle` 0.6) and
/// [`INativePlatformHandleSurface`].
#[derive(Clone)]
pub struct WaylandPlatformHandle {
    metrics: Arc<WaylandVulkanSurfaceMetrics>,
}

impl WaylandPlatformHandle {
    pub fn new(metrics: Arc<WaylandVulkanSurfaceMetrics>) -> Self {
        Self { metrics }
    }
}

impl IPlatformHandle for WaylandPlatformHandle {
    fn handle(&self) -> isize {
        self.metrics.surface_ptr() as isize
    }

    fn handle_descriptor(&self) -> Option<&str> {
        Some("wl_surface")
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn equals(&self, other: &dyn IPlatformHandle) -> bool {
        self.handle() == other.handle() && self.handle_descriptor() == other.handle_descriptor()
    }

    fn raw_window_handle(&self) -> Option<RawWindowHandle> {
        let surface = NonNull::new(self.metrics.surface_ptr() as *mut c_void)?;
        Some(RawWindowHandle::Wayland(WaylandWindowHandle::new(surface)))
    }

    fn raw_display_handle(&self) -> Option<RawDisplayHandle> {
        let display = NonNull::new(self.metrics.display_ptr() as *mut c_void)?;
        Some(RawDisplayHandle::Wayland(WaylandDisplayHandle::new(display)))
    }
}

impl IPlatformRenderSurface for WaylandPlatformHandle {
    fn is_ready(&self) -> bool {
        self.metrics.display_ptr() != 0 && self.metrics.surface_ptr() != 0
    }

    fn try_get_surface_kind(&self, kind: TypeId) -> Option<Rc<dyn Any>> {
        (kind == TypeId::of::<dyn INativePlatformHandleSurface>()).then(|| {
            let handle: Rc<dyn INativePlatformHandleSurface> = Rc::new(self.clone());
            Rc::new(handle) as Rc<dyn Any>
        })
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl INativePlatformHandleSurface for WaylandPlatformHandle {
    fn size(&self) -> PixelSize {
        self.metrics.pixel_size()
    }

    fn scaling(&self) -> f64 {
        self.metrics.scaling()
    }
}

/// Computes the Vulkan swapchain pixel extent for a Wayland surface's logical size and scale.
///
/// Mirrors `ServerCompositionTarget::pixel_size()` (`PixelSize::from_size_ceiling`) and
/// returns `0x0` when either logical dimension is non-positive so the render target reports
/// `NOT_READY_TRY_LATER` until initial sizing completes.
pub fn compute_vulkan_surface_pixel_size(logical_size: Size, scaling: f64) -> PixelSize {
    if !logical_size.width.is_finite()
        || !logical_size.height.is_finite()
        || logical_size.width <= 0.0
        || logical_size.height <= 0.0
    {
        return PixelSize::default();
    }
    let scale = if scaling.is_finite() && scaling > 0.0 { scaling } else { 1.0 };
    PixelSize::from_size_ceiling(logical_size, scale)
}

#[cfg(target_os = "linux")]
pub use imp::WaylandVulkanPlatformGraphics;

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use crate::server::interop::wayland_connection::WaylandConnection;
    use crate::server::persistent::w_surface::WlSurfaceData;
    use crate::server::transient::rendering::wayland_vulkan_surface::WaylandVulkanSurfaceFactory;
    use crate::server::transient::wayland_globals::WaylandGlobals;
    use crate::server::wayland_platform_graphics::{IWaylandGraphics, WaylandPlatformGraphics};
    use ferroui_graphics_contracts::platform::{IPlatformGraphics, IPlatformGraphicsContext};
    use ferroui_platform_core::logging::{LogEventLevel, Logger};
    use ferroui_vulkan::unmanaged_interop::VulkanInstanceApi;
    use ferroui_vulkan::{
        VkGetInstanceProcAddressDelegate, VulkanError, VulkanPlatformGraphics, VulkanPlatformSpecificOptions,
    };
    use std::any::Any;
    use std::cell::RefCell;
    use std::ffi::CString;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, OnceLock};
    use wayland_client::protocol::wl_surface::WlSurface;
    use wayland_client::Proxy;

    /// Process-wide handle to `libvulkan.so.1` so reconnect cycles never unload the Vulkan loader.
    static WAYLAND_VULKAN_ENTRY: OnceLock<Result<Arc<ash::Entry>, String>> = OnceLock::new();

    /// Wayland Vulkan platform graphics bound to a single Wayland connection on the worker thread.
    ///
    /// Owns a hidden probe `wl_surface` used for `vkGetPhysicalDeviceSurfaceSupportKHR` during
    /// device selection and tears down probe `VkSurfaceKHR` handles before destroying the probe
    /// `wl_surface` on display disconnect/reconnect.
    pub struct WaylandVulkanPlatformGraphics {
        vulkan: Arc<VulkanPlatformGraphics>,
        display_ptr: *mut c_void,
        probe_alive: Arc<AtomicBool>,
        probe_wl_surface: RefCell<Option<WlSurface>>,
        probe_surfaces: Arc<Mutex<Vec<(Arc<dyn IVulkanInstance>, vk::SurfaceKHR)>>>,
        disposed: AtomicBool,
    }

    impl WaylandVulkanPlatformGraphics {
        /// Opens `libvulkan.so.1` dynamically and returns its `vkGetInstanceProcAddr` delegate.
        pub(crate) fn vk_get_instance_proc_addr() -> Result<VkGetInstanceProcAddressDelegate, String> {
            let entry = WAYLAND_VULKAN_ENTRY
                .get_or_init(|| {
                    // SAFETY: loading the system Vulkan loader library has no preconditions.
                    unsafe { ash::Entry::load_from(VULKAN_LIBRARY) }
                        .map(Arc::new)
                        .map_err(|error| error.to_string())
                })
                .clone()?;
            Ok(Arc::new(move |instance: isize, name: &str| {
                let Ok(name) = CString::new(name) else { return 0 };
                // SAFETY: `name` is NUL-terminated and `instance` is null or an instance of this loader.
                let address = unsafe {
                    (entry.static_fn().get_instance_proc_addr)(vk::Handle::from_raw(instance as u64), name.as_ptr())
                };
                address.map_or(0, |address| address as usize as isize)
            }))
        }

        /// Whether the currently bound worker graphics backend is Vulkan.
        pub fn is_current(graphics: &WaylandPlatformGraphics) -> bool {
            graphics.current_graphics().is_some_and(|graphics| graphics.as_any().is::<Self>())
        }

        /// Returns the `wl_display*` of the currently bound Vulkan backend, if active.
        pub(crate) fn current_display_ptr(graphics: &WaylandPlatformGraphics) -> Option<*mut c_void> {
            graphics
                .current_graphics()
                .and_then(|current| current.as_any().downcast_ref::<Self>().map(Self::display_ptr))
        }

        /// Raw `wl_display*` pointer for the connection this graphics backend belongs to.
        pub fn display_ptr(&self) -> *mut c_void {
            self.display_ptr
        }

        /// Underlying shared [`VulkanPlatformGraphics`].
        pub fn vulkan_graphics(&self) -> &Arc<VulkanPlatformGraphics> {
            &self.vulkan
        }

        /// Creates a `VkSurfaceKHR` for `(display, wl_surface)` using `VK_KHR_wayland_surface`.
        pub(crate) fn create_wayland_surface(
            display: *mut c_void,
            wl_surface: *mut c_void,
            instance: &dyn IVulkanInstance,
        ) -> Result<u64, VulkanError> {
            if display.is_null() || wl_surface.is_null() {
                return Err(VulkanError::new("Wayland display or wl_surface pointer is null"));
            }
            let interface = WaylandVulkanInterface::new(instance);
            let create_info = VkWaylandSurfaceCreateInfoKHR::default().display(display).surface(wl_surface);
            let (result, surface) = interface.vk_create_wayland_surface_khr(instance.handle(), &create_info);
            VulkanError::throw_on_error("vkCreateWaylandSurfaceKHR", result)?;
            Ok(surface)
        }

        /// Initializes Wayland Vulkan platform graphics for `connection`, returning `None`
        /// (with diagnostics logged to the `"Vulkan"` area) if the loader, extension, or
        /// compatible device is unavailable.
        pub fn try_create(
            connection: &WaylandConnection,
            globals: Option<&WaylandGlobals>,
            options: Option<VulkanOptions>,
            use_dmabuf_swapchain: Option<bool>,
        ) -> Option<Rc<Self>> {
            let get_proc_address = match Self::vk_get_instance_proc_addr() {
                Ok(loader) => loader,
                Err(error) => {
                    if let Some(logger) = Logger::try_get(LogEventLevel::Error, "Vulkan") {
                        logger.log_with_values(None, "Unable to initialize Wayland Vulkan rendering: {0}", &[&error]);
                    }
                    return None;
                }
            };

            let display_ptr = connection.display_ptr();
            if display_ptr.is_null() {
                return None;
            }

            let Some(globals) = globals else {
                return None;
            };

            // Hidden unmapped wl_surface used to probe vkGetPhysicalDeviceSurfaceSupportKHR.
            let probe_wl_surface = globals.wl_compositor.create_surface(globals.queue_handle(), WlSurfaceData::Cursor);
            let probe_surface_ptr = probe_wl_surface.id().as_ptr().cast::<c_void>();
            let _ = connection.flush();

            let probe_alive = Arc::new(AtomicBool::new(true));
            let probe_surfaces: Arc<Mutex<Vec<(Arc<dyn IVulkanInstance>, vk::SurfaceKHR)>>> =
                Arc::new(Mutex::new(Vec::new()));

            let display_addr = display_ptr as usize;
            let probe_surface_addr = probe_surface_ptr as usize;
            let check_alive = probe_alive.clone();
            let tracked_probes = probe_surfaces.clone();

            let mut platform_options = VulkanPlatformSpecificOptions {
                required_instance_extensions: required_wayland_instance_extensions(),
                get_proc_address_delegate: Some(get_proc_address),
                device_check_surface_factory: Some(Arc::new(move |instance: &Arc<dyn IVulkanInstance>| {
                    if !check_alive.load(Ordering::Acquire) {
                        return Err(VulkanError::new("Wayland connection was reset during Vulkan device probe"));
                    }
                    let raw = Self::create_wayland_surface(
                        display_addr as *mut c_void,
                        probe_surface_addr as *mut c_void,
                        &**instance,
                    )?;
                    tracked_probes
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push((instance.clone(), vk::Handle::from_raw(raw)));
                    Ok(raw)
                })),
                ..Default::default()
            };
            platform_options.set_khr_surface_factory(Arc::new(WaylandVulkanSurfaceFactory::new(display_ptr)));

            let has_linux_dmabuf = globals.linux_dmabuf.is_some();
            if use_dmabuf_swapchain == Some(true) && !has_linux_dmabuf {
                if let Some(logger) = Logger::try_get(LogEventLevel::Warning, "Vulkan") {
                    logger.log(
                        None,
                        "Wayland dmabuf swapchain was requested, but the compositor has no zwp_linux_dmabuf_v1 \
                         (version 4 or later): continuing with standard VK_KHR_wayland_surface presentation",
                    );
                }
            }
            let vulkan_options = prepare_wayland_vulkan_options(options, use_dmabuf_swapchain, has_linux_dmabuf);

            let Some(vulkan) = VulkanPlatformGraphics::try_create(&vulkan_options, platform_options) else {
                probe_alive.store(false, Ordering::Release);
                Self::destroy_probe_surfaces(&probe_surfaces);
                probe_wl_surface.destroy();
                return None;
            };

            Some(Rc::new(Self {
                vulkan,
                display_ptr,
                probe_alive,
                probe_wl_surface: RefCell::new(Some(probe_wl_surface)),
                probe_surfaces,
                disposed: AtomicBool::new(false),
            }))
        }

        fn destroy_probe_surfaces(probe_surfaces: &Mutex<Vec<(Arc<dyn IVulkanInstance>, vk::SurfaceKHR)>>) {
            let surfaces = std::mem::take(&mut *probe_surfaces.lock().unwrap_or_else(PoisonError::into_inner));
            for (instance, surface) in surfaces {
                if surface != vk::SurfaceKHR::null() && instance.handle() != 0 {
                    let api = VulkanInstanceApi::new(instance.clone());
                    api.destroy_surface_khr(vk::Handle::from_raw(instance.handle() as u64), surface);
                }
            }
        }

        fn dispose_probe_resources(&self) {
            if self.disposed.swap(true, Ordering::AcqRel) {
                return;
            }
            self.probe_alive.store(false, Ordering::Release);
            // Destroy Vulkan surfaces BEFORE destroying the underlying wl_surface per VK_KHR_wayland_surface spec.
            Self::destroy_probe_surfaces(&self.probe_surfaces);
            if let Some(wl_surface) = self.probe_wl_surface.borrow_mut().take() {
                wl_surface.destroy();
            }
        }
    }

    impl Drop for WaylandVulkanPlatformGraphics {
        fn drop(&mut self) {
            self.dispose_probe_resources();
        }
    }

    impl IWaylandGraphics for WaylandVulkanPlatformGraphics {
        fn create_context(&self) -> Rc<dyn IPlatformGraphicsContext> {
            if self.vulkan.uses_shared_context() {
                self.vulkan.get_shared_context()
            } else {
                self.vulkan.create_context()
            }
        }

        fn dispose(&self) {
            self.dispose_probe_resources();
        }

        fn as_any(&self) -> &dyn Any {
            self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wayland_surface_create_info_has_expected_structure_type() {
        let info = VkWaylandSurfaceCreateInfoKHR::default();
        assert_eq!(info.s_type.as_raw() as u32, VK_STRUCTURE_TYPE_WAYLAND_SURFACE_CREATE_INFO_KHR);
        assert!(info.p_next.is_null());
        assert!(info.display.is_null());
        assert!(info.surface.is_null());
    }

    #[test]
    fn required_instance_extensions_include_vk_khr_wayland_surface() {
        assert_eq!(required_wayland_instance_extensions(), vec![VK_KHR_WAYLAND_SURFACE_EXTENSION_NAME.to_string()]);
        assert_eq!(VULKAN_LIBRARY, "libvulkan.so.1");
    }

    #[test]
    fn prepare_vulkan_options_adds_dmabuf_extensions_only_when_requested_and_supported() {
        let default_opts = prepare_wayland_vulkan_options(None, None, true);
        assert!(default_opts.vulkan_device_creation_options.device_extensions.is_empty());

        let no_compositor_dmabuf = prepare_wayland_vulkan_options(None, Some(true), false);
        assert!(no_compositor_dmabuf.vulkan_device_creation_options.device_extensions.is_empty());

        let mut base = VulkanOptions::default();
        base.vulkan_device_creation_options.device_extensions.push("VK_EXT_external_memory_dma_buf".to_string());
        let with_dmabuf = prepare_wayland_vulkan_options(Some(base), Some(true), true);
        let exts = &with_dmabuf.vulkan_device_creation_options.device_extensions;
        assert_eq!(exts.len(), VULKAN_DMABUF_DEVICE_EXTENSIONS.len());
        for ext in VULKAN_DMABUF_DEVICE_EXTENSIONS {
            assert_eq!(exts.iter().filter(|entry| entry.as_str() == ext).count(), 1);
        }
    }

    #[test]
    fn surface_metrics_compute_pixel_size_fractional_scaling_and_scene_info() {
        let metrics = WaylandVulkanSurfaceMetrics::new();
        assert_eq!(metrics.pixel_size(), PixelSize::new(0, 0));
        assert_eq!(metrics.scaling(), 1.0);

        // Fractional HiDPI scaling (1.25x and 1.5x).
        metrics.set_logical_size(Size::new(800.0, 600.0));
        metrics.set_scaling(1.25);
        assert_eq!(metrics.pixel_size(), PixelSize::new(1000, 750));

        // Odd fractional size rounds up via ceiling (matches ServerCompositionTarget::pixel_size).
        metrics.set_logical_size(Size::new(333.0, 201.0));
        metrics.set_scaling(1.5);
        assert_eq!(metrics.pixel_size(), PixelSize::new(500, 302));

        let scene = metrics.scene_info();
        assert_eq!(scene.size, PixelSize::new(500, 302));
        assert_eq!(scene.logical_size, Size::new(333.0, 201.0));
        assert_eq!(scene.scaling, 1.5);
        assert_eq!(scene.transparency_level, CompositionTransparencyLevel::Transparent);

        // Invalid scaling is ignored; zero/negative logical size yields 0x0.
        metrics.set_scaling(0.0);
        metrics.set_scaling(-1.0);
        metrics.set_scaling(f64::NAN);
        assert_eq!(metrics.scaling(), 1.5);

        assert_eq!(compute_vulkan_surface_pixel_size(Size::new(0.0, 100.0), 2.0), PixelSize::new(0, 0));
        assert_eq!(compute_vulkan_surface_pixel_size(Size::new(-10.0, 100.0), 2.0), PixelSize::new(0, 0));
        assert_eq!(compute_vulkan_surface_pixel_size(Size::new(100.0, 50.0), -2.0), PixelSize::new(100, 50));
    }

    #[test]
    fn surface_metrics_are_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<WaylandVulkanSurfaceMetrics>();
    }

    #[test]
    fn wayland_vulkan_surface_lifecycle_enforces_vulkan_disposal_before_wl_surface_destroy() {
        let state = WaylandVulkanSurfaceLifecycle::Detached;
        assert!(!state.can_present_on(1));
        assert_eq!(state.destroy_wl_surface(), None);
        assert_eq!(state.dispose_vulkan(), None);

        let bound = state.bind(1).expect("Detached -> Bound(1)");
        assert!(bound.can_present_on(1));
        assert!(!bound.can_present_on(2), "stale connection generation must be rejected");
        assert_eq!(bound.destroy_wl_surface(), None, "wl_surface.destroy must fail before VkSurfaceKHR disposal");

        let disposed = bound.dispose_vulkan().expect("Bound(1) -> VulkanDisposed(1)");
        assert!(!disposed.can_present_on(1));
        assert_eq!(disposed.bind(2), None);

        let detached = disposed.destroy_wl_surface().expect("VulkanDisposed -> Detached");
        assert_eq!(detached, WaylandVulkanSurfaceLifecycle::Detached);
        assert!(detached.bind(2).expect("rebind on reconnect gen 2").can_present_on(2));
    }

    #[test]
    fn wayland_wsi_transport_selects_dmabuf_or_wl_shm_fallback() {
        assert_eq!(select_wayland_wsi_transport(true, false), WaylandWsiTransportMode::DmaBufV1);
        assert_eq!(select_wayland_wsi_transport(true, true), WaylandWsiTransportMode::WlShmFallback);
        assert_eq!(select_wayland_wsi_transport(false, false), WaylandWsiTransportMode::WlShmFallback);
        assert_eq!(select_wayland_wsi_transport(false, true), WaylandWsiTransportMode::WlShmFallback);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn live_wayland_vulkan_wsi_creates_surface_on_compositor() {
        if std::env::var("FERROUI_WAYLAND_VULKAN_LIVE").ok().as_deref() != Some("1") {
            return;
        }
        use crate::server::persistent::w_surface::WlSurfaceData;
        use crate::server::wayland_platform_graphics::IWaylandGraphics;
        use crate::server::wayland_worker::WaylandWorker;
        use crate::wayland_platform_options::{WaylandPlatformOptions, WaylandRenderingMode};
        use ferroui_vulkan::unmanaged_interop::VulkanInstanceApi;
        use ferroui_vulkan::IVulkanPlatformGraphicsContext;
        use std::any::TypeId;
        use std::sync::mpsc::channel;
        use std::time::Duration;
        use wayland_client::Proxy;

        let mut platform_opts = WaylandPlatformOptions::new();
        platform_opts.rendering_mode = vec![WaylandRenderingMode::Vulkan];
        platform_opts.gl_profiles = Vec::new();
        let options = platform_opts.for_worker();
        let connection = WaylandWorker::probe(&options).expect("connect to live Wayland compositor");
        let worker = WaylandWorker::new().expect("create WaylandWorker");
        let (tx, rx) = channel();
        worker.start(options, connection, None, tx).expect("start WaylandWorker");
        let init_err = rx.recv_timeout(Duration::from_secs(15)).expect("WaylandWorker init timeout");
        assert!(init_err.is_none(), "WaylandWorker init failed: {init_err:?}");

        let (is_vulkan, has_dmabuf, surface_ok, device_name) = worker
            .invoke_oob(|thread| {
                let is_vulkan = WaylandVulkanPlatformGraphics::is_current(thread.state.worker.platform_graphics());
                let has_dmabuf = thread.state.globals.as_ref().is_some_and(|g| g.linux_dmabuf.is_some());
                let (surface_ok, device_name) = if let Some(current) = thread.state.worker.platform_graphics().current_graphics() {
                    if let Some(vk_gfx) = current.as_any().downcast_ref::<WaylandVulkanPlatformGraphics>() {
                        let globals = thread.state.globals.as_ref().expect("globals present");
                        let test_wl_surface = globals.wl_compositor.create_surface(globals.queue_handle(), WlSurfaceData::Cursor);
                        let test_ptr = test_wl_surface.id().as_ptr().cast::<c_void>();
                        let ctx = vk_gfx.create_context();
                        let vk_ctx_any = ctx
                            .try_get_feature(TypeId::of::<dyn IVulkanPlatformGraphicsContext>())
                            .expect("IVulkanPlatformGraphicsContext feature");
                        let vk_ctx = vk_ctx_any
                            .downcast_ref::<std::rc::Rc<dyn IVulkanPlatformGraphicsContext>>()
                            .expect("Rc<dyn IVulkanPlatformGraphicsContext>");
                        let instance = vk_ctx.device().instance();
                        let raw_surface = WaylandVulkanPlatformGraphics::create_wayland_surface(
                            vk_gfx.display_ptr(),
                            test_ptr,
                            &*instance,
                        )
                        .expect("vkCreateWaylandSurfaceKHR must succeed on live Wayland compositor");
                        assert_ne!(raw_surface, 0, "VkSurfaceKHR handle must be non-null");
                        let telemetry = vk_ctx.device().adapter_telemetry();
                        // Dispose VkSurfaceKHR strictly BEFORE wl_surface.destroy per spec.
                        let api = VulkanInstanceApi::new(instance.clone());
                        api.destroy_surface_khr(
                            vk::Handle::from_raw(instance.handle() as u64),
                            vk::Handle::from_raw(raw_surface),
                        );
                        test_wl_surface.destroy();
                        (true, format!("{telemetry:?}"))
                    } else {
                        (false, String::new())
                    }
                } else {
                    (false, String::new())
                };
                (is_vulkan, has_dmabuf, surface_ok, device_name)
            })
            .recv_timeout(Duration::from_secs(15))
            .expect("invoke_oob timeout");

        let force_shm = std::env::var("VROOOM_WSI_SHM").ok().as_deref() == Some("1");
        let transport = select_wayland_wsi_transport(has_dmabuf, force_shm);
        eprintln!(
            "live Wayland Vulkan WSI OK: is_vulkan={is_vulkan} has_dmabuf={has_dmabuf} transport={transport:?} device={device_name}"
        );
        assert!(is_vulkan, "WaylandVulkanPlatformGraphics must be active");
        assert!(surface_ok, "vkCreateWaylandSurfaceKHR must create and destroy a valid VkSurfaceKHR");
    }
}
