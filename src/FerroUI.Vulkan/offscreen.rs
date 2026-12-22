//! Offscreen Vulkan graphics and `VK_EXT_headless_surface` platform surfaces (#2412).
//!
//! Mirrors `ferroui_metal::offscreen` for Vulkan: provides [`OffscreenVulkanGraphics`]
//! (implementing [`IPlatformGraphics`]) and [`OffscreenVulkanSurface`] (implementing
//! [`IPlatformRenderSurface`] and [`IVulkanKhrSurfacePlatformSurface`]) so renderer tests,
//! headless GPU rendering, and cross-platform frame benchmarks can drive both Skia Graphite
//! and Ganesh Vulkan without a windowing server.
//!
//! The system Vulkan loader is opened dynamically at run time through [`ash::Entry::load`]
//! and kept alive process-wide via a [`OnceLock`] so concurrent or repeated test bring-up
//! never races `dlopen`/`dlclose` of the loader.

use crate::unmanaged_interop::vulkan_global_api::fixed_name;
use crate::unmanaged_interop::{VulkanGlobalApi, VulkanInstanceApi};
use crate::{
    IVulkanInstance, IVulkanKhrSurfacePlatformSurface, IVulkanKhrSurfacePlatformSurfaceFactory,
    IVulkanPlatformGraphicsContext, VkGetInstanceProcAddressDelegate, VulkanError, VulkanInstanceCreationOptions,
    VulkanOptions, VulkanPlatformGraphics, VulkanPlatformSpecificOptions,
};
use ash::vk;
use ferroui_base::platform::surfaces::IPlatformRenderSurface;
use ferroui_base::platform::{IPlatformGraphics, IPlatformGraphicsContext};
use ferroui_base::PixelSize;
use std::any::{Any, TypeId};
use std::ffi::{c_void, CStr, CString};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// The Vulkan instance extension enabling swapchain presentation without a window system.
pub const VK_EXT_HEADLESS_SURFACE_EXTENSION_NAME: &str = "VK_EXT_headless_surface";

/// Default application name given to offscreen Vulkan instances.
const DEFAULT_APPLICATION_NAME: &str = "FerroUI Offscreen";

/// Process-wide handle to the dynamically loaded system Vulkan loader.
///
/// Keeping one handle open avoids unloading `libvulkan` while driver background threads
/// (such as software ICD JIT workers) or live instances are still active.
static VULKAN_ENTRY: OnceLock<Result<Arc<ash::Entry>, String>> = OnceLock::new();

/// Opens the system Vulkan loader dynamically via [`ash::Entry::load`] and returns a
/// [`VkGetInstanceProcAddressDelegate`] backed by it.
pub fn load_system_vulkan_proc_addr() -> Result<VkGetInstanceProcAddressDelegate, String> {
    let entry = VULKAN_ENTRY
        .get_or_init(|| {
            // SAFETY: loading the system Vulkan loader library has no preconditions.
            unsafe { ash::Entry::load() }
                .map(Arc::new)
                .map_err(|error| format!("no Vulkan loader: {error}"))
        })
        .clone()?;
    Ok(Arc::new(move |instance: isize, name: &str| {
        let Ok(name) = CString::new(name) else { return 0 };
        // SAFETY: `name` is NUL-terminated and `instance` is either null or a valid
        // instance created through this loader, which `entry` keeps loaded.
        let address = unsafe {
            (entry.static_fn().get_instance_proc_addr)(vk::Handle::from_raw(instance as u64), name.as_ptr())
        };
        address.map_or(0, |address| address as usize as isize)
    }))
}

/// Checks whether the Vulkan loader reports [`VK_EXT_HEADLESS_SURFACE_EXTENSION_NAME`]
/// among its supported instance extensions.
pub fn supports_headless_surface(loader: &VkGetInstanceProcAddressDelegate) -> Result<bool, String> {
    let global = VulkanGlobalApi::try_new(loader.clone()).map_err(|error| error.to_string())?;
    let extensions = global
        .vk_enumerate_instance_extension_properties()
        .map_err(|result| format!("vkEnumerateInstanceExtensionProperties failed: {result:?}"))?;
    Ok(extensions
        .iter()
        .any(|properties| fixed_name(&properties.extension_name) == VK_EXT_HEADLESS_SURFACE_EXTENSION_NAME))
}

/// Creates a `VkSurfaceKHR` backed by `VK_EXT_headless_surface` on `instance`.
///
/// The instance must have been created with [`VK_EXT_HEADLESS_SURFACE_EXTENSION_NAME`] enabled.
pub fn create_headless_surface(instance: &Arc<dyn IVulkanInstance>) -> Result<u64, VulkanError> {
    let handle = instance.handle();
    let fp = ash::ext::headless_surface::InstanceFn::load(|name: &CStr| match name.to_str() {
        Ok(name) => instance.get_instance_proc_address(handle, name) as *const c_void,
        Err(_) => std::ptr::null(),
    });
    let info = vk::HeadlessSurfaceCreateInfoEXT::default();
    let mut surface = vk::SurfaceKHR::null();
    // SAFETY: `instance` has `VK_EXT_headless_surface` enabled, `info` is valid for the call,
    // and the output is written into the local `surface`.
    let result = unsafe {
        (fp.create_headless_surface_ext)(
            vk::Handle::from_raw(handle as u64),
            &info,
            std::ptr::null(),
            &mut surface,
        )
    };
    VulkanError::throw_on_error("vkCreateHeadlessSurfaceEXT", result.as_raw())?;
    Ok(vk::Handle::as_raw(surface))
}

/// Sanitizes a requested scaling factor, falling back to `1.0` for non-positive or non-finite values.
pub(crate) fn normalize_scaling(scaling: f64) -> f64 {
    if scaling.is_finite() && scaling > 0.0 {
        scaling
    } else {
        1.0
    }
}

/// Configuration for [`OffscreenVulkanGraphics::try_create`].
#[derive(Clone)]
pub struct OffscreenVulkanOptions {
    /// Underlying Vulkan instance and device creation options.
    pub vulkan_options: VulkanOptions,
    /// When `true` (the default), requires `VK_EXT_headless_surface` + `VK_KHR_surface` +
    /// `VK_KHR_swapchain` so swapchain-backed [`OffscreenVulkanSurface`] targets can present.
    /// Set to `false` for pure offscreen-image contexts on drivers without headless surfaces.
    pub require_headless_surface: bool,
}

impl Default for OffscreenVulkanOptions {
    fn default() -> Self {
        let mut vulkan_options = VulkanOptions::default();
        vulkan_options.vulkan_instance_creation_options = VulkanInstanceCreationOptions {
            application_name: Some(DEFAULT_APPLICATION_NAME.to_string()),
            ..Default::default()
        };
        Self { vulkan_options, require_headless_surface: true }
    }
}

impl OffscreenVulkanOptions {
    /// Sets whether a discrete GPU should be preferred during physical device selection.
    pub fn with_prefer_discrete_gpu(mut self, prefer: bool) -> Self {
        self.vulkan_options.vulkan_device_creation_options.prefer_discrete_gpu = prefer;
        self
    }

    /// Enables or disables Vulkan validation / debug utils logging on the instance.
    pub fn with_debug(mut self, use_debug: bool) -> Self {
        self.vulkan_options.vulkan_instance_creation_options.use_debug = use_debug;
        self
    }

    /// Sets the Vulkan application name reported in `VkApplicationInfo`.
    pub fn with_application_name(mut self, name: impl Into<String>) -> Self {
        self.vulkan_options.vulkan_instance_creation_options.application_name = Some(name.into());
        self
    }

    /// Configures whether `VK_EXT_headless_surface` and swapchain extensions are required.
    pub fn with_require_headless_surface(mut self, require: bool) -> Self {
        self.require_headless_surface = require;
        self.vulkan_options.vulkan_instance_creation_options.require_surface_extension = require;
        self.vulkan_options.vulkan_device_creation_options.require_swapchain_extension = require;
        self
    }
}

/// Reusable offscreen Vulkan platform graphics backed by [`VulkanPlatformGraphics`] and
/// `VK_EXT_headless_surface`.
///
/// Implements [`IPlatformGraphics`] so a `Compositor` or renderer backend can consume it
/// identically to a windowing platform's Vulkan graphics, while [`OffscreenVulkanSurface`]
/// supplies resizable, scaled headless swapchain targets.
pub struct OffscreenVulkanGraphics {
    inner: Arc<VulkanPlatformGraphics>,
    /// Probe `VkSurfaceKHR` handles created during device selection, released on disposal.
    probe_surfaces: Arc<Mutex<Vec<(Arc<dyn IVulkanInstance>, vk::SurfaceKHR)>>>,
    disposed: AtomicBool,
}

impl OffscreenVulkanGraphics {
    /// Creates offscreen Vulkan graphics with default options, or `None` when the machine
    /// has no Vulkan loader, no `VK_EXT_headless_surface`, or no compatible device.
    pub fn try_new() -> Option<Arc<Self>> {
        Self::try_new_with_reason().ok()
    }

    /// Like [`try_new`](Self::try_new), returning a diagnostic reason on failure.
    pub fn try_new_with_reason() -> Result<Arc<Self>, String> {
        Self::try_create(OffscreenVulkanOptions::default())
    }

    /// Creates offscreen Vulkan graphics using explicit [`OffscreenVulkanOptions`].
    pub fn try_create(mut options: OffscreenVulkanOptions) -> Result<Arc<Self>, String> {
        if options.vulkan_options.custom_shared_device.is_some() {
            let mut platform_options = VulkanPlatformSpecificOptions::default();
            platform_options.set_khr_surface_factory(Arc::new(OffscreenVulkanSurfaceFactory));
            let inner = VulkanPlatformGraphics::try_create(&options.vulkan_options, platform_options)
                .ok_or_else(|| "Unable to create VulkanPlatformGraphics from custom shared device".to_string())?;
            return Ok(Self::from_platform_graphics(inner));
        }

        let loader = match options.vulkan_options.vulkan_instance_creation_options.custom_get_proc_address_delegate.clone()
        {
            Some(custom) => custom,
            None => load_system_vulkan_proc_addr()?,
        };

        let probe_surfaces: Arc<Mutex<Vec<(Arc<dyn IVulkanInstance>, vk::SurfaceKHR)>>> =
            Arc::new(Mutex::new(Vec::new()));
        let mut platform_options = VulkanPlatformSpecificOptions {
            get_proc_address_delegate: Some(loader.clone()),
            ..Default::default()
        };

        if options.require_headless_surface {
            if !supports_headless_surface(&loader)? {
                return Err(format!("Vulkan driver does not advertise {VK_EXT_HEADLESS_SURFACE_EXTENSION_NAME}"));
            }
            options.vulkan_options.vulkan_instance_creation_options.require_surface_extension = true;
            options.vulkan_options.vulkan_device_creation_options.require_swapchain_extension = true;
            platform_options
                .required_instance_extensions
                .push(VK_EXT_HEADLESS_SURFACE_EXTENSION_NAME.to_string());
            let tracked = probe_surfaces.clone();
            platform_options.device_check_surface_factory = Some(Arc::new(move |instance: &Arc<dyn IVulkanInstance>| {
                let raw = create_headless_surface(instance)?;
                tracked
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push((instance.clone(), vk::Handle::from_raw(raw)));
                Ok(raw)
            }));
        }

        platform_options.set_khr_surface_factory(Arc::new(OffscreenVulkanSurfaceFactory));

        let Some(inner) = VulkanPlatformGraphics::try_create(&options.vulkan_options, platform_options) else {
            Self::destroy_probe_surfaces(&probe_surfaces);
            return Err(if options.require_headless_surface {
                "No Vulkan device supports presenting to VK_EXT_headless_surface".to_string()
            } else {
                "No compatible Vulkan device found".to_string()
            });
        };

        Ok(Arc::new(Self { inner, probe_surfaces, disposed: AtomicBool::new(false) }))
    }

    /// Wraps an already-constructed [`VulkanPlatformGraphics`] instance.
    pub fn from_platform_graphics(inner: Arc<VulkanPlatformGraphics>) -> Arc<Self> {
        Arc::new(Self {
            inner,
            probe_surfaces: Arc::new(Mutex::new(Vec::new())),
            disposed: AtomicBool::new(false),
        })
    }

    /// Creates a configurable [`OffscreenVulkanSurface`] with the given pixel size and scaling.
    pub fn create_surface(&self, size: PixelSize, scaling: f64) -> Arc<OffscreenVulkanSurface> {
        OffscreenVulkanSurface::new(size, scaling)
    }

    /// Returns the underlying [`VulkanPlatformGraphics`].
    pub fn platform_graphics(&self) -> &Arc<VulkanPlatformGraphics> {
        &self.inner
    }

    /// Whether [`dispose`](Self::dispose) has been called.
    pub fn is_disposed(&self) -> bool {
        self.disposed.load(Ordering::Acquire)
    }

    /// Releases probe surfaces and marks the graphics object disposed. Idempotent.
    pub fn dispose(&self) {
        if self.disposed.swap(true, Ordering::AcqRel) {
            return;
        }
        Self::destroy_probe_surfaces(&self.probe_surfaces);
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
}

impl Drop for OffscreenVulkanGraphics {
    fn drop(&mut self) {
        self.dispose();
    }
}

impl IPlatformGraphics for OffscreenVulkanGraphics {
    fn uses_shared_context(&self) -> bool {
        self.inner.uses_shared_context()
    }

    fn create_context(&self) -> Rc<dyn IPlatformGraphicsContext> {
        assert!(!self.is_disposed(), "OffscreenVulkanGraphics has been disposed");
        self.inner.create_context()
    }

    fn get_shared_context(&self) -> Rc<dyn IPlatformGraphicsContext> {
        assert!(!self.is_disposed(), "OffscreenVulkanGraphics has been disposed");
        self.inner.get_shared_context()
    }
}

/// Shared thread-safe state between an [`OffscreenVulkanSurface`] handle and any render-thread
/// [`OffscreenVulkanSurfaceView`] created from it.
struct OffscreenSurfaceState {
    metrics: Mutex<(PixelSize, f64)>,
    ready: AtomicBool,
    disposed: AtomicBool,
    frames: AtomicU32,
    surface_creations: AtomicU32,
}

/// An offscreen platform render surface backed by `VK_EXT_headless_surface`.
///
/// Safe to share between the UI/test thread and the render thread: [`resize`](Self::resize),
/// [`set_size`](Self::set_size), [`set_scaling`](Self::set_scaling), and [`dispose`](Self::dispose)
/// synchronize cleanly through locks and atomics, and `VulkanKhrRenderTarget` automatically
/// recreates the swapchain and render image on the next frame when the size changes.
pub struct OffscreenVulkanSurface {
    state: Arc<OffscreenSurfaceState>,
}

impl OffscreenVulkanSurface {
    /// Creates a new offscreen Vulkan surface with the given pixel size and DPI scaling factor.
    ///
    /// Non-positive or non-finite scaling values fall back to `1.0`.
    pub fn new(size: PixelSize, scaling: f64) -> Arc<Self> {
        Arc::new(Self {
            state: Arc::new(OffscreenSurfaceState {
                metrics: Mutex::new((size, normalize_scaling(scaling))),
                ready: AtomicBool::new(true),
                disposed: AtomicBool::new(false),
                frames: AtomicU32::new(0),
                surface_creations: AtomicU32::new(0),
            }),
        })
    }

    /// Updates both pixel size and scaling for subsequent frames.
    pub fn resize(&self, size: PixelSize, scaling: f64) {
        let mut guard = self.state.metrics.lock().unwrap_or_else(PoisonError::into_inner);
        *guard = (size, normalize_scaling(scaling));
    }

    /// Updates the pixel size for subsequent frames while keeping the current scaling.
    pub fn set_size(&self, size: PixelSize) {
        let mut guard = self.state.metrics.lock().unwrap_or_else(PoisonError::into_inner);
        guard.0 = size;
    }

    /// Updates the scaling factor for subsequent frames while keeping the current pixel size.
    pub fn set_scaling(&self, scaling: f64) {
        let mut guard = self.state.metrics.lock().unwrap_or_else(PoisonError::into_inner);
        guard.1 = normalize_scaling(scaling);
    }

    /// Current pixel size of the surface.
    pub fn size(&self) -> PixelSize {
        self.state.metrics.lock().unwrap_or_else(PoisonError::into_inner).0
    }

    /// Current scaling factor of the surface.
    pub fn scaling(&self) -> f64 {
        self.state.metrics.lock().unwrap_or_else(PoisonError::into_inner).1
    }

    /// Sets whether the surface reports itself as ready for rendering (ignored once disposed).
    pub fn set_ready(&self, ready: bool) {
        if !self.is_disposed() {
            self.state.ready.store(ready, Ordering::Release);
        }
    }

    /// Number of frames presented to this surface.
    pub fn frames(&self) -> u32 {
        self.state.frames.load(Ordering::Acquire)
    }

    /// Number of `VkSurfaceKHR` handles created for this surface.
    pub fn surface_creations(&self) -> u32 {
        self.state.surface_creations.load(Ordering::Acquire)
    }

    /// Whether [`dispose`](Self::dispose) has been called.
    pub fn is_disposed(&self) -> bool {
        self.state.disposed.load(Ordering::Acquire)
    }

    /// Marks the surface disposed and not ready. Idempotent.
    pub fn dispose(&self) {
        self.state.disposed.store(true, Ordering::Release);
        self.state.ready.store(false, Ordering::Release);
    }

    fn view(&self) -> Rc<dyn IVulkanKhrSurfacePlatformSurface> {
        Rc::new(OffscreenVulkanSurfaceView { state: self.state.clone() })
    }
}

// Compile-time thread-safety verification: both graphics and surface must be shareable across threads.
const _: fn() = || {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<OffscreenVulkanGraphics>();
    assert_send_sync::<OffscreenVulkanSurface>();
    assert_send_sync::<OffscreenVulkanSurfaceFactory>();
};

impl IPlatformRenderSurface for OffscreenVulkanSurface {
    fn is_ready(&self) -> bool {
        !self.state.disposed.load(Ordering::Acquire) && self.state.ready.load(Ordering::Acquire)
    }

    fn try_get_surface_kind(&self, kind: TypeId) -> Option<Rc<dyn Any>> {
        if kind == TypeId::of::<dyn IVulkanKhrSurfacePlatformSurface>() {
            let view = self.view();
            return Some(Rc::new(view));
        }
        None
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// Render-thread view of an [`OffscreenVulkanSurface`].
struct OffscreenVulkanSurfaceView {
    state: Arc<OffscreenSurfaceState>,
}

impl IPlatformRenderSurface for OffscreenVulkanSurfaceView {
    fn is_ready(&self) -> bool {
        !self.state.disposed.load(Ordering::Acquire) && self.state.ready.load(Ordering::Acquire)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IVulkanKhrSurfacePlatformSurface for OffscreenVulkanSurfaceView {
    fn scaling(&self) -> f64 {
        self.state.metrics.lock().unwrap_or_else(PoisonError::into_inner).1
    }

    fn size(&self) -> PixelSize {
        self.state.metrics.lock().unwrap_or_else(PoisonError::into_inner).0
    }

    fn create_surface(&self, context: &dyn IVulkanPlatformGraphicsContext) -> u64 {
        assert!(!self.state.disposed.load(Ordering::Acquire), "OffscreenVulkanSurface has been disposed");
        let handle = match create_headless_surface(&context.instance()) {
            Ok(handle) => handle,
            Err(error) => panic!("{error}"),
        };
        self.state.surface_creations.fetch_add(1, Ordering::AcqRel);
        handle
    }

    fn dispose(&self) {}

    fn on_after_present(&self) {
        self.state.frames.fetch_add(1, Ordering::AcqRel);
    }
}

/// [`IVulkanKhrSurfacePlatformSurfaceFactory`] recognizing [`OffscreenVulkanSurface`] handles.
#[derive(Default)]
pub struct OffscreenVulkanSurfaceFactory;

impl IVulkanKhrSurfacePlatformSurfaceFactory for OffscreenVulkanSurfaceFactory {
    fn can_render_to_surface(
        &self,
        _context: &dyn IVulkanPlatformGraphicsContext,
        surface: &Arc<dyn IPlatformRenderSurface>,
    ) -> bool {
        surface.as_any().is::<OffscreenVulkanSurface>()
    }

    fn create_surface(
        &self,
        _context: &dyn IVulkanPlatformGraphicsContext,
        surface: &Arc<dyn IPlatformRenderSurface>,
    ) -> Rc<dyn IVulkanKhrSurfacePlatformSurface> {
        let offscreen = surface
            .as_any()
            .downcast_ref::<OffscreenVulkanSurface>()
            .expect("OffscreenVulkanSurfaceFactory creates surfaces for OffscreenVulkanSurface only");
        offscreen.view()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{try_get_vulkan_khr_surface, IVulkanDevice};
    use ferroui_base::platform::IOptionalFeatureProvider;
    use ferroui_base::reactive::{Disposable, IDisposable};

    struct DummyInstance;

    impl IVulkanInstance for DummyInstance {
        fn handle(&self) -> isize {
            0x1000
        }

        fn get_instance_proc_address(&self, _instance: isize, _name: &str) -> isize {
            0
        }

        fn get_device_proc_address(&self, _device: isize, _name: &str) -> isize {
            0
        }

        fn enabled_extensions(&self) -> Vec<String> {
            Vec::new()
        }
    }

    struct DummyDevice;

    impl IOptionalFeatureProvider for DummyDevice {
        fn try_get_feature(&self, _feature_type: TypeId) -> Option<Rc<dyn Any>> {
            None
        }
    }

    impl IVulkanDevice for DummyDevice {
        fn handle(&self) -> isize {
            0x2000
        }

        fn physical_device_handle(&self) -> isize {
            0x3000
        }

        fn main_queue_handle(&self) -> isize {
            0x4000
        }

        fn graphics_queue_family_index(&self) -> u32 {
            0
        }

        fn instance(&self) -> Arc<dyn IVulkanInstance> {
            Arc::new(DummyInstance)
        }

        fn is_lost(&self) -> bool {
            false
        }

        fn lock(&self) -> Rc<dyn IDisposable> {
            Disposable::empty()
        }

        fn enabled_extensions(&self) -> Vec<String> {
            Vec::new()
        }

        fn dispose(&self) {}
    }

    struct OtherSurface;

    impl IPlatformRenderSurface for OtherSurface {
        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    #[test]
    fn offscreen_options_defaults_and_builders_configure_extensions() {
        let defaults = OffscreenVulkanOptions::default();
        assert!(defaults.require_headless_surface);
        assert_eq!(
            defaults.vulkan_options.vulkan_instance_creation_options.application_name.as_deref(),
            Some(DEFAULT_APPLICATION_NAME)
        );
        assert!(!defaults.vulkan_options.vulkan_device_creation_options.prefer_discrete_gpu);
        assert!(!defaults.vulkan_options.vulkan_instance_creation_options.use_debug);

        let configured = OffscreenVulkanOptions::default()
            .with_prefer_discrete_gpu(true)
            .with_debug(true)
            .with_application_name("Bench")
            .with_require_headless_surface(false);
        assert!(!configured.require_headless_surface);
        assert!(!configured.vulkan_options.vulkan_instance_creation_options.require_surface_extension);
        assert!(!configured.vulkan_options.vulkan_device_creation_options.require_swapchain_extension);
        assert!(configured.vulkan_options.vulkan_device_creation_options.prefer_discrete_gpu);
        assert!(configured.vulkan_options.vulkan_instance_creation_options.use_debug);
        assert_eq!(configured.vulkan_options.vulkan_instance_creation_options.application_name.as_deref(), Some("Bench"));
    }

    #[test]
    fn offscreen_surface_supports_size_scaling_resize_readiness_and_disposal() {
        let surface = OffscreenVulkanSurface::new(PixelSize::new(640, 480), 2.0);
        assert_eq!(surface.size(), PixelSize::new(640, 480));
        assert_eq!(surface.scaling(), 2.0);
        assert!(surface.is_ready());
        assert!(!surface.is_disposed());
        assert_eq!(surface.frames(), 0);
        assert_eq!(surface.surface_creations(), 0);

        let khr = try_get_vulkan_khr_surface(&*surface).expect("exposes IVulkanKhrSurfacePlatformSurface");
        assert_eq!(khr.size(), PixelSize::new(640, 480));
        assert_eq!(khr.scaling(), 2.0);
        assert!(khr.is_ready());

        surface.resize(PixelSize::new(1280, 720), 1.5);
        assert_eq!(surface.size(), PixelSize::new(1280, 720));
        assert_eq!(surface.scaling(), 1.5);
        assert_eq!(khr.size(), PixelSize::new(1280, 720));
        assert_eq!(khr.scaling(), 1.5);

        surface.set_size(PixelSize::new(800, 600));
        assert_eq!(khr.size(), PixelSize::new(800, 600));
        assert_eq!(khr.scaling(), 1.5);

        surface.set_scaling(1.25);
        assert_eq!(khr.scaling(), 1.25);

        khr.on_after_present();
        assert_eq!(surface.frames(), 1);

        surface.set_ready(false);
        assert!(!surface.is_ready());
        assert!(!khr.is_ready());
        surface.set_ready(true);
        assert!(surface.is_ready());

        surface.dispose();
        assert!(surface.is_disposed());
        assert!(!surface.is_ready());
        assert!(!khr.is_ready());
        // set_ready after dispose must stay false; double dispose is idempotent.
        surface.set_ready(true);
        assert!(!surface.is_ready());
        surface.dispose();
        assert!(surface.is_disposed());
    }

    #[test]
    fn offscreen_surface_normalizes_invalid_scaling() {
        assert_eq!(normalize_scaling(0.0), 1.0);
        assert_eq!(normalize_scaling(-2.0), 1.0);
        assert_eq!(normalize_scaling(f64::NAN), 1.0);
        assert_eq!(normalize_scaling(f64::INFINITY), 1.0);
        assert_eq!(normalize_scaling(1.75), 1.75);

        let surface = OffscreenVulkanSurface::new(PixelSize::new(100, 100), -1.0);
        assert_eq!(surface.scaling(), 1.0);
        surface.set_scaling(f64::NAN);
        assert_eq!(surface.scaling(), 1.0);
        surface.resize(PixelSize::new(200, 150), 0.0);
        assert_eq!(surface.size(), PixelSize::new(200, 150));
        assert_eq!(surface.scaling(), 1.0);
    }

    #[test]
    fn offscreen_surface_updates_are_visible_across_threads() {
        let surface = OffscreenVulkanSurface::new(PixelSize::new(320, 200), 1.0);
        let shared = surface.clone();
        std::thread::spawn(move || {
            shared.resize(PixelSize::new(1024, 768), 2.0);
        })
        .join()
        .unwrap();
        assert_eq!(surface.size(), PixelSize::new(1024, 768));
        assert_eq!(surface.scaling(), 2.0);
    }

    #[test]
    fn offscreen_graphics_custom_device_factory_and_disposal() {
        let options = OffscreenVulkanOptions {
            vulkan_options: VulkanOptions { custom_shared_device: Some(Arc::new(DummyDevice)), ..Default::default() },
            require_headless_surface: false,
        };
        let graphics = OffscreenVulkanGraphics::try_create(options).expect("custom shared device succeeds");
        assert!(graphics.uses_shared_context());
        assert!(!graphics.is_disposed());

        let context = graphics.get_shared_context();
        let features: &dyn IOptionalFeatureProvider = &*context;
        let vulkan = features.try_get::<dyn IVulkanPlatformGraphicsContext>().expect("Vulkan context");
        let factory = features
            .try_get_shared::<dyn IVulkanKhrSurfacePlatformSurfaceFactory>()
            .expect("OffscreenVulkanSurfaceFactory registered");

        let offscreen: Arc<dyn IPlatformRenderSurface> = graphics.create_surface(PixelSize::new(256, 128), 2.0);
        let other: Arc<dyn IPlatformRenderSurface> = Arc::new(OtherSurface);
        assert!(factory.can_render_to_surface(&*vulkan, &offscreen));
        assert!(!factory.can_render_to_surface(&*vulkan, &other));

        let view = factory.create_surface(&*vulkan, &offscreen);
        assert_eq!(view.size(), PixelSize::new(256, 128));
        assert_eq!(view.scaling(), 2.0);

        context.dispose();
        graphics.dispose();
        assert!(graphics.is_disposed());
        // Idempotent dispose.
        graphics.dispose();

        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = graphics.get_shared_context();
        }));
        assert!(panicked.is_err());
    }

    #[test]
    fn offscreen_vulkan_live_swapchain_resize_and_dispose() {
        let graphics = match OffscreenVulkanGraphics::try_new_with_reason() {
            Ok(graphics) => graphics,
            Err(reason) => {
                if std::env::var("FERROUI_VULKAN_TEST_REQUIRE").is_ok_and(|value| value == "1") {
                    panic!("offscreen Vulkan harness unavailable: {reason} (FERROUI_VULKAN_TEST_REQUIRE=1)");
                }
                eprintln!("offscreen_vulkan_live_swapchain_resize_and_dispose: passed over: {reason}");
                return;
            }
        };

        let context = graphics.create_context();
        let features: &dyn IOptionalFeatureProvider = &*context;
        let vulkan = features.try_get::<dyn IVulkanPlatformGraphicsContext>().expect("Vulkan context");

        let surface = graphics.create_surface(PixelSize::new(160, 96), 2.0);
        let surfaces: Vec<Arc<dyn IPlatformRenderSurface>> = vec![surface.clone()];
        let target = vulkan.create_render_target(&surfaces);
        target.request_image_usage(vk::ImageUsageFlags::INPUT_ATTACHMENT.as_raw());
        assert!(target.state().is_ready);
        assert_eq!(surface.surface_creations(), 1);

        for frame in 1..=3u32 {
            let session = target.begin_draw();
            assert_eq!(session.size(), PixelSize::new(160, 96));
            assert_eq!(session.scaling(), 2.0);
            assert!(vk::ImageUsageFlags::from_raw(session.image_info().usage_flags)
                .contains(vk::ImageUsageFlags::INPUT_ATTACHMENT));
            session.dispose();
            assert_eq!(surface.frames(), frame);
        }

        // Resize + rescale mid-flight: swapchain and image follow on the next frame.
        surface.resize(PixelSize::new(320, 180), 1.5);
        let session = target.begin_draw();
        assert_eq!(session.size(), PixelSize::new(320, 180));
        assert_eq!(session.scaling(), 1.5);
        session.dispose();
        assert_eq!(surface.frames(), 4);

        surface.dispose();
        assert!(!target.state().is_ready);
        target.dispose();
        context.dispose();
        vulkan.device().dispose();
        graphics.dispose();
    }
}
