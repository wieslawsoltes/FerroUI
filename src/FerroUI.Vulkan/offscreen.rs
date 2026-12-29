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

use crate::interop::{VulkanCommandBufferPool, VulkanImage, VulkanMemoryHelper};
use crate::unmanaged_interop::vulkan_global_api::fixed_name;
use crate::unmanaged_interop::{VulkanGlobalApi, VulkanInstanceApi};
use crate::{
    IVulkanInstance, IVulkanKhrSurfacePlatformSurface, IVulkanKhrSurfacePlatformSurfaceFactory,
    IVulkanPlatformGraphicsContext, IVulkanRenderSession, IVulkanRenderTarget, IVulkanRenderTargetPlatformSurface,
    VkGetInstanceProcAddressDelegate, VulkanError, VulkanExceptionExtensions, VulkanHelpers, VulkanImageInfo,
    VulkanInstanceCreationOptions, VulkanKhrRenderTarget, VulkanOptions, VulkanPlatformGraphics,
    VulkanPlatformSpecificOptions, VulkanResultExtensions,
};
use ash::vk;
use ferroui_rendering_contracts::platform::surfaces::{IPlatformRenderSurface, IPlatformRenderSurfaceRenderTarget};
use ferroui_rendering_contracts::platform::{IPlatformGraphics, IPlatformGraphicsContext, PlatformRenderTargetState};
use ferroui_rendering_contracts::reactive::IDisposable;
use ferroui_rendering_contracts::PixelSize;
use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::ffi::{c_void, CStr, CString};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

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

/// What an [`OffscreenVulkanSurface`] does when a frame is presented.
///
/// Mirrors `ferroui_metal::offscreen::OffscreenFramePresentation` so frame gates and visual
/// tests drive Metal and Vulkan offscreen surfaces identically.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OffscreenFramePresentation {
    /// Presents to the `VK_EXT_headless_surface` swapchain without waiting for the GPU to finish,
    /// matching on-screen window presentation.
    #[default]
    Committed,
    /// Presents and waits on a queue fence until the device has drawn the frame: frame timings
    /// include the GPU work, and the wait is accumulated in [`OffscreenVulkanSurface::waited`].
    Drawn,
    /// Waits until the device has drawn the frame and copies the rendered pixels into host memory
    /// ([`OffscreenVulkanSurface::last_frame`]).
    Kept,
}

/// Converts packed 32-bit BGRA pixels in place to RGBA (preserving alpha).
pub fn swizzle_bgra_to_rgba(pixels: &mut [u8]) {
    for px in pixels.chunks_exact_mut(4) {
        px.swap(0, 2);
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
    ///
    /// Prefers `VK_EXT_headless_surface` swapchains when advertised by the Vulkan driver and
    /// falls back automatically to direct offscreen device-local `VkImage` rendering on drivers
    /// that do not advertise `VK_EXT_headless_surface` (such as Mesa Dozen on WSL2 or headless
    /// desktop ICDs).
    pub fn try_new_with_reason() -> Result<Arc<Self>, String> {
        match Self::try_create(OffscreenVulkanOptions::default()) {
            Ok(graphics) => Ok(graphics),
            Err(headless_err) => Self::try_create(
                OffscreenVulkanOptions::default().with_require_headless_surface(false),
            )
            .map_err(|fallback_err| {
                format!("{headless_err}; offscreen image fallback failed: {fallback_err}")
            }),
        }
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

    /// Creates a configurable [`OffscreenVulkanSurface`] with the given pixel size and scaling
    /// using [`OffscreenFramePresentation::Committed`].
    pub fn create_surface(&self, size: PixelSize, scaling: f64) -> Arc<OffscreenVulkanSurface> {
        OffscreenVulkanSurface::new(size, scaling)
    }

    /// Creates a configurable [`OffscreenVulkanSurface`] with an explicit
    /// [`OffscreenFramePresentation`] mode and optional external renderer wait callback.
    pub fn create_surface_with_presentation(
        &self,
        size: PixelSize,
        scaling: f64,
        presentation: OffscreenFramePresentation,
        renderer_wait: Option<Arc<dyn Fn() + Send + Sync>>,
    ) -> Arc<OffscreenVulkanSurface> {
        OffscreenVulkanSurface::with_presentation(size, scaling, presentation, renderer_wait)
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
/// views/targets created from it.
struct OffscreenSurfaceState {
    metrics: Mutex<(PixelSize, f64)>,
    ready: AtomicBool,
    disposed: AtomicBool,
    frames: AtomicU32,
    surface_creations: AtomicU32,
    presentation: OffscreenFramePresentation,
    renderer_wait: Option<Arc<dyn Fn() + Send + Sync>>,
    waited_nanos: AtomicU64,
    /// Last presented frame as premultiplied RGBA8888 (4 bytes per pixel, no row padding),
    /// populated when `presentation == OffscreenFramePresentation::Kept`.
    last_frame: Mutex<Option<(PixelSize, Vec<u8>)>>,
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
    /// Creates a new offscreen Vulkan surface with the given pixel size and DPI scaling factor
    /// using [`OffscreenFramePresentation::Committed`].
    ///
    /// Non-positive or non-finite scaling values fall back to `1.0`.
    pub fn new(size: PixelSize, scaling: f64) -> Arc<Self> {
        Self::with_presentation(size, scaling, OffscreenFramePresentation::Committed, None)
    }

    /// Creates a new offscreen Vulkan surface with an explicit [`OffscreenFramePresentation`]
    /// mode and optional renderer-side queue wait callback (for backends that submit on a separate
    /// queue, mirroring `OffscreenMetalSurface::new`).
    pub fn with_presentation(
        size: PixelSize,
        scaling: f64,
        presentation: OffscreenFramePresentation,
        renderer_wait: Option<Arc<dyn Fn() + Send + Sync>>,
    ) -> Arc<Self> {
        Arc::new(Self {
            state: Arc::new(OffscreenSurfaceState {
                metrics: Mutex::new((size, normalize_scaling(scaling))),
                ready: AtomicBool::new(true),
                disposed: AtomicBool::new(false),
                frames: AtomicU32::new(0),
                surface_creations: AtomicU32::new(0),
                presentation,
                renderer_wait,
                waited_nanos: AtomicU64::new(0),
                last_frame: Mutex::new(None),
            }),
        })
    }

    /// Presentation mode configured for this surface.
    pub fn presentation(&self) -> OffscreenFramePresentation {
        self.state.presentation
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

    /// Cumulative duration waited for the Vulkan device to complete presented frames
    /// ([`OffscreenFramePresentation::Drawn`] and [`OffscreenFramePresentation::Kept`]).
    pub fn waited(&self) -> Duration {
        Duration::from_nanos(self.state.waited_nanos.load(Ordering::Acquire))
    }

    /// Size and premultiplied RGBA8888 pixels (4 bytes per pixel, tightly packed) of the last
    /// presented frame; `None` before the first frame or when presentation is not
    /// [`OffscreenFramePresentation::Kept`].
    pub fn last_frame(&self) -> Option<(PixelSize, Vec<u8>)> {
        self.state.last_frame.lock().unwrap_or_else(PoisonError::into_inner).clone()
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
        if kind == TypeId::of::<dyn IVulkanRenderTargetPlatformSurface>() {
            let view: Rc<dyn IVulkanRenderTargetPlatformSurface> =
                Rc::new(OffscreenVulkanSurfaceView { state: self.state.clone() });
            return Some(Rc::new(view));
        }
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

impl IVulkanRenderTargetPlatformSurface for OffscreenVulkanSurfaceView {
    fn create_render_target(&self, context: &Rc<dyn IVulkanPlatformGraphicsContext>) -> Rc<dyn IVulkanRenderTarget> {
        let has_headless = context
            .instance()
            .enabled_extensions()
            .iter()
            .any(|ext| ext == VK_EXT_HEADLESS_SURFACE_EXTENSION_NAME);
        let inner: Rc<dyn IVulkanRenderTarget> = if has_headless {
            let khr_view: Rc<dyn IVulkanKhrSurfacePlatformSurface> =
                Rc::new(OffscreenVulkanSurfaceView { state: self.state.clone() });
            match VulkanKhrRenderTarget::new(khr_view, context.clone()) {
                Ok(target) => Rc::new(target),
                Err(error) => panic!("{error}"),
            }
        } else {
            match OffscreenVulkanImageTarget::new(self.state.clone(), context.clone()) {
                Ok(target) => Rc::new(target),
                Err(error) => panic!("{error}"),
            }
        };
        if self.state.presentation == OffscreenFramePresentation::Committed {
            return inner;
        }
        Rc::new_cyclic(|this| OffscreenVulkanRenderTarget {
            this: this.clone(),
            state: self.state.clone(),
            context: context.clone(),
            inner,
            wait_fence: Cell::new(vk::Fence::null()),
            readback: RefCell::new(None),
        })
    }
}

/// Direct offscreen `VkImage`-backed [`IVulkanRenderTarget`] used when the active Vulkan driver
/// does not advertise `VK_EXT_headless_surface` (for example Mesa Dozen on WSL2 or headless GPU
/// ICDs). Reuses [`VulkanImage`] in `COLOR_ATTACHMENT_OPTIMAL` layout so Graphite and Ganesh
/// render identically to swapchain-backed offscreen targets without per-frame waits in
/// [`OffscreenFramePresentation::Committed`].
struct OffscreenVulkanImageTarget {
    state: Arc<OffscreenSurfaceState>,
    context: Rc<dyn IVulkanPlatformGraphicsContext>,
    pool: RefCell<Option<Rc<VulkanCommandBufferPool>>>,
    image: RefCell<Option<Rc<VulkanImage>>>,
    extra_usage: Cell<vk::ImageUsageFlags>,
    disposed: Cell<bool>,
}

impl OffscreenVulkanImageTarget {
    fn new(
        state: Arc<OffscreenSurfaceState>,
        context: Rc<dyn IVulkanPlatformGraphicsContext>,
    ) -> Result<Self, VulkanError> {
        let lock = context.ensure_current();
        let pool = VulkanCommandBufferPool::new(context.clone(), false);
        lock.dispose();
        let pool = pool?;
        Ok(Self {
            state,
            context,
            pool: RefCell::new(Some(pool)),
            image: RefCell::new(None),
            extra_usage: Cell::new(vk::ImageUsageFlags::empty()),
            disposed: Cell::new(false),
        })
    }

    fn destroy_image(&self, wait_idle: bool) {
        let Some(image) = self.image.borrow_mut().take() else {
            return;
        };
        // Allowed wait (resize and dispose, never a steady frame): ensure the GPU finished
        // reading/writing the old offscreen image before destroying it.
        if wait_idle {
            let _ = self.context.device_api().device_wait_idle(self.context.device_handle());
        }
        image.dispose();
    }
}

impl IPlatformRenderSurfaceRenderTarget for OffscreenVulkanImageTarget {
    fn state(&self) -> PlatformRenderTargetState {
        if self.disposed.get() || self.state.disposed.load(Ordering::Acquire) {
            return PlatformRenderTargetState::DISPOSED;
        }
        let size = self.state.metrics.lock().unwrap_or_else(PoisonError::into_inner).0;
        if !self.state.ready.load(Ordering::Acquire) || size.width <= 0 || size.height <= 0 {
            return PlatformRenderTargetState::NOT_READY_TRY_LATER;
        }
        PlatformRenderTargetState::READY
    }
}

impl IVulkanRenderTarget for OffscreenVulkanImageTarget {
    fn begin_draw(&self) -> Rc<dyn IVulkanRenderSession> {
        assert!(!self.disposed.get(), "OffscreenVulkanImageTarget has been disposed");
        let lock = self.context.ensure_current();
        let pool = self
            .pool
            .borrow()
            .clone()
            .expect("OffscreenVulkanImageTarget command buffer pool missing");
        pool.free_finished_command_buffers();
        let (size, scaling) = *self.state.metrics.lock().unwrap_or_else(PoisonError::into_inner);
        let wanted = self.extra_usage.get();
        let needs_recreate = self.image.borrow().as_ref().is_none_or(|existing| {
            existing.size() != size || !existing.usage_flags().contains(wanted)
        });
        if needs_recreate {
            let had_existing = self.image.borrow().is_some();
            self.destroy_image(had_existing);
            let created = VulkanImage::with_usage(
                self.context.clone(),
                pool,
                vk::Format::R8G8B8A8_UNORM,
                size,
                1,
                wanted,
            )
            .unwrap_or_else(|error| panic!("Failed to allocate offscreen Vulkan image: {error}"));
            *self.image.borrow_mut() = Some(Rc::new(created));
        }
        let image = self.image.borrow().clone().expect("offscreen image allocated above");
        Rc::new(OffscreenVulkanImageSession {
            state: self.state.clone(),
            image,
            size,
            scaling,
            lock: RefCell::new(Some(lock)),
            disposed: Cell::new(false),
        })
    }

    fn request_image_usage(&self, usage: u32) {
        self.extra_usage.set(self.extra_usage.get() | vk::ImageUsageFlags::from_raw(usage));
    }

    fn dispose(&self) {
        if self.disposed.replace(true) {
            return;
        }
        let lock = self.context.ensure_current();
        // Allowed wait (dispose): ensure no GPU frame still references the offscreen image or pool.
        let _ = self.context.device_api().device_wait_idle(self.context.device_handle());
        self.destroy_image(false);
        if let Some(pool) = self.pool.borrow_mut().take() {
            pool.dispose();
        }
        lock.dispose();
    }
}

struct OffscreenVulkanImageSession {
    state: Arc<OffscreenSurfaceState>,
    image: Rc<VulkanImage>,
    size: PixelSize,
    scaling: f64,
    lock: RefCell<Option<Rc<dyn IDisposable>>>,
    disposed: Cell<bool>,
}

impl IVulkanRenderSession for OffscreenVulkanImageSession {
    fn scaling(&self) -> f64 {
        self.scaling
    }

    fn size(&self) -> PixelSize {
        self.size
    }

    fn is_y_flipped(&self) -> bool {
        false
    }

    fn image_info(&self) -> VulkanImageInfo {
        self.image.image_info()
    }

    fn is_rgba(&self) -> bool {
        true
    }

    fn dispose(&self) {
        if self.disposed.replace(true) {
            return;
        }
        self.state.frames.fetch_add(1, Ordering::AcqRel);
        if let Some(lock) = self.lock.borrow_mut().take() {
            lock.dispose();
        }
    }
}

impl Drop for OffscreenVulkanImageSession {
    fn drop(&mut self) {
        if let Some(lock) = self.lock.borrow_mut().take() {
            lock.dispose();
        }
    }
}

struct ReadbackResources {
    command_pool: vk::CommandPool,
    command_buffer: vk::CommandBuffer,
    staging_buffer: vk::Buffer,
    staging_memory: vk::DeviceMemory,
    capacity_bytes: u64,
}

/// Wrapper around [`VulkanKhrRenderTarget`] that adds optional post-present GPU completion waits
/// ([`OffscreenFramePresentation::Drawn`]) and RGBA pixel readback
/// ([`OffscreenFramePresentation::Kept`]) for benchmark gates and deterministic visual tests.
struct OffscreenVulkanRenderTarget {
    this: Weak<OffscreenVulkanRenderTarget>,
    state: Arc<OffscreenSurfaceState>,
    context: Rc<dyn IVulkanPlatformGraphicsContext>,
    inner: Rc<dyn IVulkanRenderTarget>,
    wait_fence: Cell<vk::Fence>,
    readback: RefCell<Option<ReadbackResources>>,
}

impl OffscreenVulkanRenderTarget {
    fn ensure_wait_fence(&self) -> Result<vk::Fence, VulkanError> {
        let existing = self.wait_fence.get();
        if existing != vk::Fence::null() {
            return Ok(existing);
        }
        let fence = self
            .context
            .device_api()
            .create_fence(self.context.device_handle(), &vk::FenceCreateInfo::default())
            .throw_on_error("vkCreateFence")?;
        self.wait_fence.set(fence);
        Ok(fence)
    }

    fn wait_for_device(&self) {
        let start = Instant::now();
        if let Some(renderer_wait) = &self.state.renderer_wait {
            renderer_wait();
        }
        let lock = self.context.ensure_current();
        if let Ok(fence) = self.ensure_wait_fence() {
            let api = self.context.device_api();
            let device = self.context.device_handle();
            let _ = api.reset_fences(device, &[fence]);
            if api.queue_submit(self.context.main_queue_handle(), &[], &[], &[], &[], fence) == vk::Result::SUCCESS {
                let _ = api.wait_for_fences(device, &[fence], true, u64::MAX);
            }
        }
        lock.dispose();
        self.state.waited_nanos.fetch_add(start.elapsed().as_nanos() as u64, Ordering::AcqRel);
    }

    fn ensure_readback_resources(&self, byte_len: u64) -> Result<(), VulkanError> {
        let needs_buffer = self.readback.borrow().as_ref().is_none_or(|res| res.capacity_bytes < byte_len);
        if !needs_buffer {
            return Ok(());
        }
        let api = self.context.device_api();
        let device = self.context.device_handle();

        // Reuse command pool/buffer if already allocated; recreate only the staging buffer on growth.
        let existing = self.readback.borrow_mut().take();
        let (command_pool, command_buffer) = if let Some(prev) = existing {
            if prev.staging_buffer != vk::Buffer::null() {
                api.destroy_buffer(device, prev.staging_buffer);
            }
            if prev.staging_memory != vk::DeviceMemory::null() {
                api.free_memory(device, prev.staging_memory);
            }
            (prev.command_pool, prev.command_buffer)
        } else {
            let pool_info = vk::CommandPoolCreateInfo::default()
                .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER)
                .queue_family_index(self.context.graphics_queue_family_index());
            let pool = api.create_command_pool(device, &pool_info).throw_on_error("vkCreateCommandPool")?;
            let alloc_info = vk::CommandBufferAllocateInfo::default()
                .command_pool(pool)
                .level(vk::CommandBufferLevel::PRIMARY)
                .command_buffer_count(1);
            let buffers = match api.allocate_command_buffers(device, &alloc_info).throw_on_error("vkAllocateCommandBuffers") {
                Ok(buffers) => buffers,
                Err(error) => {
                    api.destroy_command_pool(device, pool);
                    return Err(error);
                }
            };
            (pool, buffers[0])
        };

        let buffer_info = vk::BufferCreateInfo::default()
            .size(byte_len.max(4))
            .usage(vk::BufferUsageFlags::TRANSFER_DST)
            .sharing_mode(vk::SharingMode::EXCLUSIVE);
        let staging_buffer = match api.create_buffer(device, &buffer_info).throw_on_error("vkCreateBuffer") {
            Ok(buffer) => buffer,
            Err(error) => {
                api.destroy_command_pool(device, command_pool);
                return Err(error);
            }
        };
        let reqs = api.get_buffer_memory_requirements(device, staging_buffer);
        let mem_flags = vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;
        let mem_type = VulkanMemoryHelper::find_suitable_memory_type_index(&*self.context, reqs.memory_type_bits, mem_flags);
        let mem_type = if mem_type >= 0 {
            mem_type as u32
        } else {
            let fallback = VulkanMemoryHelper::find_suitable_memory_type_index(
                &*self.context,
                reqs.memory_type_bits,
                vk::MemoryPropertyFlags::HOST_VISIBLE,
            );
            if fallback < 0 {
                api.destroy_buffer(device, staging_buffer);
                api.destroy_command_pool(device, command_pool);
                return Err(VulkanError::new("No host-visible Vulkan memory type for offscreen readback"));
            }
            fallback as u32
        };
        let alloc = vk::MemoryAllocateInfo::default().allocation_size(reqs.size).memory_type_index(mem_type);
        let staging_memory = match api.allocate_memory(device, &alloc).throw_on_error("vkAllocateMemory") {
            Ok(mem) => mem,
            Err(error) => {
                api.destroy_buffer(device, staging_buffer);
                api.destroy_command_pool(device, command_pool);
                return Err(error);
            }
        };
        if let Err(error) = api.bind_buffer_memory(device, staging_buffer, staging_memory, 0).throw_on_error("vkBindBufferMemory") {
            api.destroy_buffer(device, staging_buffer);
            api.free_memory(device, staging_memory);
            api.destroy_command_pool(device, command_pool);
            return Err(error);
        }

        *self.readback.borrow_mut() = Some(ReadbackResources {
            command_pool,
            command_buffer,
            staging_buffer,
            staging_memory,
            capacity_bytes: byte_len.max(4),
        });
        Ok(())
    }

    fn read_back_image(&self, image_handle: u64, size: PixelSize, is_rgba: bool) {
        if image_handle == 0 || size.width <= 0 || size.height <= 0 {
            return;
        }
        let byte_len = (size.width as usize) * (size.height as usize) * 4;
        let lock = self.context.ensure_current();
        let result = (|| -> Result<Vec<u8>, VulkanError> {
            let fence = self.ensure_wait_fence()?;
            self.ensure_readback_resources(byte_len as u64)?;
            let readback_ref = self.readback.borrow();
            let res = readback_ref.as_ref().expect("readback resources allocated above");
            let api = self.context.device_api();
            let device = self.context.device_handle();
            let image: vk::Image = vk::Handle::from_raw(image_handle);

            let begin = vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
            api.begin_command_buffer(res.command_buffer, &begin).throw_on_error("vkBeginCommandBuffer")?;

            let subresource_range = vk::ImageSubresourceRange {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                level_count: 1,
                layer_count: 1,
                ..Default::default()
            };
            let to_src = vk::ImageMemoryBarrier::default()
                .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE | vk::AccessFlags::TRANSFER_READ)
                .dst_access_mask(vk::AccessFlags::TRANSFER_READ)
                .old_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
                .new_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
                .src_queue_family_index(VulkanHelpers::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(VulkanHelpers::QUEUE_FAMILY_IGNORED)
                .image(image)
                .subresource_range(subresource_range);
            api.cmd_pipeline_barrier(
                res.command_buffer,
                vk::PipelineStageFlags::ALL_COMMANDS,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[to_src],
            );

            let region = vk::BufferImageCopy {
                buffer_offset: 0,
                buffer_row_length: 0,
                buffer_image_height: 0,
                image_subresource: vk::ImageSubresourceLayers {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    mip_level: 0,
                    base_array_layer: 0,
                    layer_count: 1,
                },
                image_offset: vk::Offset3D::default(),
                image_extent: vk::Extent3D { width: size.width as u32, height: size.height as u32, depth: 1 },
            };
            api.cmd_copy_image_to_buffer(
                res.command_buffer,
                image,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                res.staging_buffer,
                &[region],
            );

            let to_color = vk::ImageMemoryBarrier::default()
                .src_access_mask(vk::AccessFlags::TRANSFER_READ)
                .dst_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
                .old_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
                .new_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
                .src_queue_family_index(VulkanHelpers::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(VulkanHelpers::QUEUE_FAMILY_IGNORED)
                .image(image)
                .subresource_range(subresource_range);
            api.cmd_pipeline_barrier(
                res.command_buffer,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::ALL_COMMANDS,
                vk::DependencyFlags::empty(),
                &[to_color],
            );

            api.end_command_buffer(res.command_buffer).throw_on_error("vkEndCommandBuffer")?;
            api.reset_fences(device, &[fence]).throw_on_error("vkResetFences")?;
            api.queue_submit(self.context.main_queue_handle(), &[], &[], &[res.command_buffer], &[], fence)
                .throw_on_error("vkQueueSubmit")?;
            api.wait_for_fences(device, &[fence], true, u64::MAX).throw_on_error("vkWaitForFences")?;

            let ptr = api
                .map_memory(device, res.staging_memory, 0, byte_len as u64, 0)
                .throw_on_error("vkMapMemory")?;
            let mut pixels = vec![0u8; byte_len];
            // SAFETY: `staging_memory` is mapped for `byte_len` bytes after fence completion.
            unsafe { std::ptr::copy_nonoverlapping(ptr.cast::<u8>(), pixels.as_mut_ptr(), byte_len) };
            api.unmap_memory(device, res.staging_memory);
            if !is_rgba {
                swizzle_bgra_to_rgba(&mut pixels);
            }
            Ok(pixels)
        })();
        lock.dispose();

        if let Ok(pixels) = result {
            *self.state.last_frame.lock().unwrap_or_else(PoisonError::into_inner) = Some((size, pixels));
        }
    }

    fn destroy_sync_and_readback(&self) {
        let api = self.context.device_api();
        let device = self.context.device_handle();
        if let Some(res) = self.readback.borrow_mut().take() {
            if res.staging_buffer != vk::Buffer::null() {
                api.destroy_buffer(device, res.staging_buffer);
            }
            if res.staging_memory != vk::DeviceMemory::null() {
                api.free_memory(device, res.staging_memory);
            }
            if res.command_pool != vk::CommandPool::null() {
                api.destroy_command_pool(device, res.command_pool);
            }
        }
        let fence = self.wait_fence.replace(vk::Fence::null());
        if fence != vk::Fence::null() {
            api.destroy_fence(device, fence);
        }
    }
}

impl IPlatformRenderSurfaceRenderTarget for OffscreenVulkanRenderTarget {
    fn state(&self) -> PlatformRenderTargetState {
        self.inner.state()
    }
}

impl IVulkanRenderTarget for OffscreenVulkanRenderTarget {
    fn begin_draw(&self) -> Rc<dyn IVulkanRenderSession> {
        let inner_session = self.inner.begin_draw();
        let target = self.this.upgrade().expect("OffscreenVulkanRenderTarget is alive during begin_draw");
        Rc::new(OffscreenVulkanSession { target, inner: inner_session, disposed: Cell::new(false) })
    }

    fn request_image_usage(&self, usage: u32) {
        self.inner.request_image_usage(usage);
    }

    fn dispose(&self) {
        self.inner.dispose();
        let lock = self.context.ensure_current();
        self.destroy_sync_and_readback();
        lock.dispose();
    }
}

struct OffscreenVulkanSession {
    target: Rc<OffscreenVulkanRenderTarget>,
    inner: Rc<dyn IVulkanRenderSession>,
    disposed: Cell<bool>,
}

impl IVulkanRenderSession for OffscreenVulkanSession {
    fn scaling(&self) -> f64 {
        self.inner.scaling()
    }

    fn size(&self) -> PixelSize {
        self.inner.size()
    }

    fn is_y_flipped(&self) -> bool {
        self.inner.is_y_flipped()
    }

    fn image_info(&self) -> VulkanImageInfo {
        self.inner.image_info()
    }

    fn is_rgba(&self) -> bool {
        self.inner.is_rgba()
    }

    fn dispose(&self) {
        if self.disposed.replace(true) {
            return;
        }
        let presentation = self.target.state.presentation;
        let readback_info = if presentation == OffscreenFramePresentation::Kept {
            let info = self.inner.image_info();
            Some((info.handle, info.pixel_size, self.inner.is_rgba()))
        } else {
            None
        };
        self.inner.dispose();
        if presentation != OffscreenFramePresentation::Committed {
            self.target.wait_for_device();
            if let Some((image_handle, size, is_rgba)) = readback_info {
                self.target.read_back_image(image_handle, size, is_rgba);
            }
        }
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
    use ferroui_rendering_contracts::platform::IOptionalFeatureProvider;
    use ferroui_rendering_contracts::reactive::{Disposable, IDisposable};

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
        let _guard = crate::live_tests::lock_live_tests();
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
        if vulkan
            .instance()
            .enabled_extensions()
            .iter()
            .any(|ext| ext == VK_EXT_HEADLESS_SURFACE_EXTENSION_NAME)
        {
            assert_eq!(surface.surface_creations(), 1);
        }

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

    #[test]
    fn presentation_modes_waited_last_frame_and_bgra_swizzle() {
        let committed = OffscreenVulkanSurface::new(PixelSize::new(64, 32), 2.0);
        assert_eq!(committed.presentation(), OffscreenFramePresentation::Committed);
        assert_eq!(committed.waited(), Duration::ZERO);
        assert!(committed.last_frame().is_none());

        let drawn = OffscreenVulkanSurface::with_presentation(
            PixelSize::new(128, 64),
            1.5,
            OffscreenFramePresentation::Drawn,
            None,
        );
        assert_eq!(drawn.presentation(), OffscreenFramePresentation::Drawn);
        assert_eq!(drawn.size(), PixelSize::new(128, 64));
        assert_eq!(drawn.scaling(), 1.5);
        assert_eq!(drawn.waited(), Duration::ZERO);
        assert!(drawn.last_frame().is_none());

        let kept = OffscreenVulkanSurface::with_presentation(
            PixelSize::new(32, 32),
            1.0,
            OffscreenFramePresentation::Kept,
            None,
        );
        assert_eq!(kept.presentation(), OffscreenFramePresentation::Kept);
        assert!(crate::try_get_vulkan_render_target_surface(&*kept).is_some());
        assert!(crate::try_get_vulkan_khr_surface(&*kept).is_some());

        let mut pixels = vec![10u8, 20, 30, 255, 1, 2, 3, 128];
        swizzle_bgra_to_rgba(&mut pixels);
        assert_eq!(pixels, vec![30, 20, 10, 255, 3, 2, 1, 128]);
    }
}
