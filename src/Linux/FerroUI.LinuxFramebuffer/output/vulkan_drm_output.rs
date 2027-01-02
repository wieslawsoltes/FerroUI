//! Optional Vulkan DRM/KMS output backend (`VK_KHR_display` direct-to-display swapchain and
//! Vulkan-to-DRM/KMS DMA-BUF scanout, #2408).
//!
//! Compiled only when the optional `vulkan` feature of `ferroui-linuxframebuffer` is enabled,
//! so default `fbdev` and EGL/GBM builds carry zero Vulkan dependency or runtime overhead.
//!
//! Surface configuration, format mapping, and `VK_KHR_display` creation helpers compile on
//! every Unix host (with unit tests); live DRM/KMS and Vulkan device bring-up compiles on
//! Linux (`#[cfg(target_os = "linux")]`).

use super::output_backend_selection::{
    DisplaySurfaceGeometry, VulkanDrmPresentationMode, DRM_FORMAT_ABGR8888, DRM_FORMAT_ARGB8888, DRM_FORMAT_XBGR8888,
    DRM_FORMAT_XRGB8888,
};
use crate::DrmOutputOptions;
use ferroui_geometry::SurfaceOrientation;
#[cfg(any(target_os = "linux", test))]
use ferroui_geometry::PixelSize;
use ferroui_vulkan::ash::vk;
use ferroui_vulkan::VulkanOptions;

/// The Vulkan instance extension for direct-to-display surfaces on DRM/KMS.
pub const VK_KHR_DISPLAY_EXTENSION_NAME: &str = "VK_KHR_display";

/// `VK_STRUCTURE_TYPE_DISPLAY_SURFACE_CREATE_INFO_KHR`.
pub const VK_STRUCTURE_TYPE_DISPLAY_SURFACE_CREATE_INFO_KHR: u32 = 1000002001;

/// The shared library name opened dynamically for the system Vulkan loader on Linux.
pub const VULKAN_LIBRARY: &str = "libvulkan.so.1";

/// Optional Vulkan device extensions used for zero-copy DMA-BUF export to DRM/KMS.
pub const VULKAN_DRM_DMABUF_EXPORT_EXTENSIONS: [&str; 6] = [
    "VK_KHR_external_memory",
    "VK_KHR_external_memory_fd",
    "VK_EXT_external_memory_dma_buf",
    "VK_EXT_image_drm_format_modifier",
    "VK_KHR_dedicated_allocation",
    "VK_KHR_get_memory_requirements2",
];

/// Configuration options for [`VulkanDrmOutput`](crate::output::VulkanDrmOutput).
#[derive(Clone)]
pub struct VulkanDrmOutputOptions {
    /// Shared DRM connector, video mode, scaling, and orientation options.
    pub drm_options: DrmOutputOptions,
    /// Presentation path preference (`Auto`, `DisplayKhr`, or `DrmKmsDmaBuf`).
    pub presentation_mode: VulkanDrmPresentationMode,
    /// Optional custom [`VulkanOptions`] (instance/device extensions, discrete GPU preference,
    /// debug validation layers, or custom shared device).
    pub vulkan_options: Option<VulkanOptions>,
    /// Optional explicit display index when multiple `VK_KHR_display` displays are present.
    pub display_index: Option<usize>,
}

impl Default for VulkanDrmOutputOptions {
    fn default() -> Self {
        Self {
            drm_options: DrmOutputOptions::default(),
            presentation_mode: VulkanDrmPresentationMode::Auto,
            vulkan_options: None,
            display_index: None,
        }
    }
}

/// Pure configuration snapshot describing a `VK_KHR_display` surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VulkanDisplaySurfaceConfig {
    pub geometry: DisplaySurfaceGeometry,
    pub plane_index: u32,
    pub plane_stack_index: u32,
    pub transform: vk::SurfaceTransformFlagsKHR,
    pub alpha_mode: vk::DisplayPlaneAlphaFlagsKHR,
}

impl VulkanDisplaySurfaceConfig {
    /// Builds a `VkDisplaySurfaceCreateInfoKHR` for `display_mode` from this configuration.
    pub fn build_create_info(&self, display_mode: vk::DisplayModeKHR) -> vk::DisplaySurfaceCreateInfoKHR<'static> {
        vk::DisplaySurfaceCreateInfoKHR::default()
            .display_mode(display_mode)
            .plane_index(self.plane_index)
            .plane_stack_index(self.plane_stack_index)
            .transform(self.transform)
            .global_alpha(1.0)
            .alpha_mode(self.alpha_mode)
            .image_extent(vk::Extent2D {
                width: self.geometry.physical_resolution.width.max(1) as u32,
                height: self.geometry.physical_resolution.height.max(1) as u32,
            })
    }
}

/// Returns the required Vulkan instance extensions for `VK_KHR_display` presentation.
pub fn required_display_khr_instance_extensions() -> Vec<String> {
    vec![VK_KHR_DISPLAY_EXTENSION_NAME.to_string()]
}

/// Selects the preferred `VkDisplayPlaneAlphaFlagsKHR` supported by a display plane.
///
/// Fullscreen DRM/KMS scanout prefers `OPAQUE` so display controllers scan out directly without
/// plane blending overhead, falling back to `GLOBAL`, `PER_PIXEL`, or `PER_PIXEL_PREMULTIPLIED`.
pub fn select_display_alpha_mode(supported: vk::DisplayPlaneAlphaFlagsKHR) -> Option<vk::DisplayPlaneAlphaFlagsKHR> {
    for candidate in [
        vk::DisplayPlaneAlphaFlagsKHR::OPAQUE,
        vk::DisplayPlaneAlphaFlagsKHR::GLOBAL,
        vk::DisplayPlaneAlphaFlagsKHR::PER_PIXEL,
        vk::DisplayPlaneAlphaFlagsKHR::PER_PIXEL_PREMULTIPLIED,
    ] {
        if supported.contains(candidate) {
            return Some(candidate);
        }
    }
    None
}

/// Selects the `VkSurfaceTransformFlagsKHR` for a display plane: uses `IDENTITY` when supported
/// (matching `DrmOutput`, where the FerroUI compositor rotates the scene into the physical
/// framebuffer), falling back to the requested orientation transform if `IDENTITY` is unavailable.
pub fn select_display_surface_transform(
    supported: vk::SurfaceTransformFlagsKHR,
    orientation: SurfaceOrientation,
) -> vk::SurfaceTransformFlagsKHR {
    if supported.contains(vk::SurfaceTransformFlagsKHR::IDENTITY) {
        return vk::SurfaceTransformFlagsKHR::IDENTITY;
    }
    let desired = match orientation {
        SurfaceOrientation::Rotation0 => vk::SurfaceTransformFlagsKHR::IDENTITY,
        SurfaceOrientation::Rotation90 => vk::SurfaceTransformFlagsKHR::ROTATE_90,
        SurfaceOrientation::Rotation180 => vk::SurfaceTransformFlagsKHR::ROTATE_180,
        SurfaceOrientation::Rotation270 => vk::SurfaceTransformFlagsKHR::ROTATE_270,
    };
    if supported.contains(desired) {
        desired
    } else {
        vk::SurfaceTransformFlagsKHR::IDENTITY
    }
}

/// Maps a DRM fourcc scanout pixel format to its corresponding Vulkan UNORM format and
/// `is_rgba` channel ordering flag.
pub fn drm_fourcc_to_vk_format(fourcc: u32) -> Option<(vk::Format, bool)> {
    match fourcc {
        DRM_FORMAT_XRGB8888 | DRM_FORMAT_ARGB8888 => Some((vk::Format::B8G8R8A8_UNORM, false)),
        DRM_FORMAT_XBGR8888 | DRM_FORMAT_ABGR8888 => Some((vk::Format::R8G8B8A8_UNORM, true)),
        _ => None,
    }
}

/// Prepares [`VulkanOptions`] for the DRM/KMS DMA-BUF scanout path (no `VK_KHR_surface` or
/// `VK_KHR_swapchain` required; requests external DMA-BUF memory export extensions).
pub fn prepare_drm_dmabuf_vulkan_options(base: Option<VulkanOptions>) -> VulkanOptions {
    let mut options = base.unwrap_or_default();
    options.vulkan_instance_creation_options.require_surface_extension = false;
    options.vulkan_device_creation_options.require_swapchain_extension = false;
    let device_exts = &mut options.vulkan_device_creation_options.device_extensions;
    for ext in VULKAN_DRM_DMABUF_EXPORT_EXTENSIONS {
        if !device_exts.iter().any(|existing| existing == ext) {
            device_exts.push(ext.to_string());
        }
    }
    options
}

#[cfg(target_os = "linux")]
pub use imp::VulkanDrmOutput;

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use crate::output::drm::lib_drm::{drmModeModeInfo, DrmEventContext, LibDrm};
    use crate::output::drm_atomic::{DrmAtomicController, DrmDpmsMode};
    use crate::output::drm_bindings::DrmCard;
    use crate::output::drm_cursor::DrmHardwareCursorController;
    use crate::output::drm_output::{get_crtc, select_connector, select_mode};
    use crate::output::drm_scanout::{drm_gem_close, DRM_IOCTL_GEM_CLOSE};
    use crate::output::output_backend_selection::{
        select_display_mode, select_display_plane, select_scanout_modifier_flags, DisplayModeCandidate,
        DisplayPlaneCandidate, DmaBufScanoutRing, DEFAULT_SCANOUT_SLOTS, DRM_FORMAT_MOD_INVALID, DRM_FORMAT_MOD_LINEAR,
    };
    use crate::output::{DrmPlatformHandle, IOutputBackend};
    use crate::HardwareCursorPolicy;
    use ferroui_geometry::SurfaceOrientation;
    use ferroui_graphics_contracts::platform::surfaces::{IPlatformRenderSurface, IPlatformRenderSurfaceRenderTarget};
    use ferroui_graphics_contracts::platform::{
        IPlatformGraphics, ISurfaceOrientation, PlatformRenderTargetState,
    };
    use ferroui_platform_core::IDisposable;
    use ferroui_windowing_contracts::platform::IPlatformHandle;
    use ferroui_vulkan::ash::{self, vk};
    use ferroui_vulkan::unmanaged_interop::VulkanInstanceApi;
    use ferroui_vulkan::{
        IVulkanInstance, IVulkanKhrSurfacePlatformSurface, IVulkanKhrSurfacePlatformSurfaceFactory,
        IVulkanPlatformGraphicsContext, IVulkanRenderSession, IVulkanRenderTarget,
        IVulkanRenderTargetPlatformSurface, VkGetInstanceProcAddressDelegate, VulkanError, VulkanExceptionExtensions,
        VulkanImageInfo, VulkanPlatformGraphics, VulkanPlatformSpecificOptions, VulkanResultExtensions,
    };
    use std::any::{Any, TypeId};
    use std::cell::{Cell, RefCell};
    use std::ffi::{c_int, c_uint, c_void, CStr, CString};
    use std::io;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::ptr;
    use std::rc::{Rc, Weak};
    use std::sync::{Arc, Mutex, OnceLock, PoisonError};

    static LINUXFB_VULKAN_ENTRY: OnceLock<Result<Arc<ash::Entry>, String>> = OnceLock::new();

    fn vk_get_instance_proc_addr() -> Result<VkGetInstanceProcAddressDelegate, io::Error> {
        let entry = LINUXFB_VULKAN_ENTRY
            .get_or_init(|| {
                // SAFETY: opening the system Vulkan loader library has no preconditions.
                unsafe { ash::Entry::load_from(VULKAN_LIBRARY) }
                    .map(Arc::new)
                    .map_err(|error| format!("Unable to load {VULKAN_LIBRARY}: {error}"))
            })
            .clone()
            .map_err(|msg| io::Error::new(io::ErrorKind::NotFound, msg))?;

        Ok(Arc::new(move |instance: isize, name: &str| {
            let Ok(name) = CString::new(name) else { return 0 };
            // SAFETY: `name` is NUL-terminated and `instance` is null or an instance of this loader.
            let address = unsafe {
                (entry.static_fn().get_instance_proc_addr)(vk::Handle::from_raw(instance as u64), name.as_ptr())
            };
            address.map_or(0, |address| address as usize as isize)
        }))
    }

    /// Optional DRM PRIME and modifier framebuffer symbols resolved from `libdrm.so.2`.
    struct DrmPrimeFns {
        prime_fd_to_handle: unsafe extern "C" fn(c_int, c_int, *mut u32) -> c_int,
        add_fb2_with_modifiers: Option<
            unsafe extern "C" fn(
                c_int,
                u32,
                u32,
                u32,
                *const u32,
                *const u32,
                *const u32,
                *const u64,
                *mut u32,
                u32,
            ) -> c_int,
        >,
    }

    impl DrmPrimeFns {
        fn get() -> io::Result<&'static Self> {
            static FNS: OnceLock<Result<DrmPrimeFns, String>> = OnceLock::new();
            FNS.get_or_init(|| {
                // SAFETY: `libdrm.so.2` stays loaded for the lifetime of the process; symbols match
                // xf86drm.h / xf86drmMode.h declarations.
                unsafe {
                    let lib = libc::dlopen(c"libdrm.so.2".as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
                    if lib.is_null() {
                        return Err("Unable to open libdrm.so.2".to_string());
                    }
                    let prime = libc::dlsym(lib, c"drmPrimeFDToHandle".as_ptr());
                    if prime.is_null() {
                        return Err("libdrm.so.2 does not export drmPrimeFDToHandle".to_string());
                    }
                    let add_fb2_mod = libc::dlsym(lib, c"drmModeAddFB2WithModifiers".as_ptr());
                    Ok(DrmPrimeFns {
                        prime_fd_to_handle: std::mem::transmute(prime),
                        add_fb2_with_modifiers: (!add_fb2_mod.is_null())
                            .then(|| std::mem::transmute(add_fb2_mod)),
                    })
                }
            })
            .as_ref()
            .map_err(|msg| io::Error::new(io::ErrorKind::NotFound, msg.clone()))
        }
    }

    /// Page-flip completion callback matching `DrmOutput::flip_cb`.
    unsafe extern "C" fn drm_vulkan_flip_cb(
        _fd: c_int,
        _sequence: c_uint,
        _tv_sec: c_uint,
        _tv_usec: c_uint,
        user_data: *mut c_void,
    ) {
        // SAFETY: `user_data` points to the process-lifetime `Cell<bool>` flip flag of this target.
        unsafe { (*user_data.cast::<Cell<bool>>()).set(false) };
    }

    // -------------------------------------------------------------------------
    // Path 1: VK_KHR_display direct-to-display swapchain
    // -------------------------------------------------------------------------

    struct DisplayKhrState {
        vulkan_graphics: Arc<VulkanPlatformGraphics>,
        config: Mutex<VulkanDisplaySurfaceConfig>,
        display_mode_raw: u64,
    }

    impl DisplayKhrState {
        fn new(options: &VulkanDrmOutputOptions) -> io::Result<Arc<Self>> {
            let loader = vk_get_instance_proc_addr()?;
            let requested_video_mode = options.drm_options.video_mode;
            let requested_display_index = options.display_index;
            let scaling = options.drm_options.scaling;
            let orientation = options.drm_options.orientation;

            let discovered: Arc<Mutex<Option<(VulkanDisplaySurfaceConfig, u64)>>> = Arc::new(Mutex::new(None));
            let probe_surfaces: Arc<Mutex<Vec<(Arc<dyn IVulkanInstance>, vk::SurfaceKHR)>>> =
                Arc::new(Mutex::new(Vec::new()));

            let discovered_cb = discovered.clone();
            let probes_cb = probe_surfaces.clone();

            let mut platform_options = VulkanPlatformSpecificOptions {
                required_instance_extensions: required_display_khr_instance_extensions(),
                get_proc_address_delegate: Some(loader),
                device_check_surface_factory: Some(Arc::new(move |instance: &Arc<dyn IVulkanInstance>| {
                    let (config, mode_raw, surface_raw) = discover_and_create_display_surface(
                        instance,
                        requested_display_index,
                        requested_video_mode,
                        scaling,
                        orientation,
                    )?;
                    *discovered_cb.lock().unwrap_or_else(PoisonError::into_inner) = Some((config, mode_raw));
                    probes_cb
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push((instance.clone(), vk::Handle::from_raw(surface_raw)));
                    Ok(surface_raw)
                })),
                ..Default::default()
            };

            let dummy_factory: Arc<dyn IVulkanKhrSurfacePlatformSurfaceFactory> =
                Arc::new(DisplayKhrSurfaceFactory);
            platform_options.set_khr_surface_factory(dummy_factory);

            let vulkan_options = options.vulkan_options.clone().unwrap_or_default();
            let vulkan_graphics = VulkanPlatformGraphics::try_create(&vulkan_options, platform_options);

            // Destroy probe surfaces now that device selection finished.
            let probes = std::mem::take(&mut *probe_surfaces.lock().unwrap_or_else(PoisonError::into_inner));
            for (instance, surface) in probes {
                if surface != vk::SurfaceKHR::null() && instance.handle() != 0 {
                    let api = VulkanInstanceApi::new(instance.clone());
                    api.destroy_surface_khr(vk::Handle::from_raw(instance.handle() as u64), surface);
                }
            }

            let Some(vulkan_graphics) = vulkan_graphics else {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "No Vulkan physical device exposes a usable VK_KHR_display output",
                ));
            };
            let Some((config, display_mode_raw)) =
                discovered.lock().unwrap_or_else(PoisonError::into_inner).take()
            else {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    "VK_KHR_display probe produced no display mode",
                ));
            };

            Ok(Arc::new(Self { vulkan_graphics, config: Mutex::new(config), display_mode_raw }))
        }

        fn config(&self) -> VulkanDisplaySurfaceConfig {
            *self.config.lock().unwrap_or_else(PoisonError::into_inner)
        }

        fn set_scaling(&self, value: f64) {
            let mut config = self.config.lock().unwrap_or_else(PoisonError::into_inner);
            config.geometry = DisplaySurfaceGeometry::compute(
                config.geometry.physical_resolution,
                value,
                config.geometry.orientation,
            );
        }

        fn set_orientation(&self, value: SurfaceOrientation) {
            let mut config = self.config.lock().unwrap_or_else(PoisonError::into_inner);
            config.geometry = DisplaySurfaceGeometry::compute(
                config.geometry.physical_resolution,
                config.geometry.scaling,
                value,
            );
        }
    }

    fn load_display_fn(instance: &Arc<dyn IVulkanInstance>) -> ash::khr::display::InstanceFn {
        let handle = instance.handle();
        ash::khr::display::InstanceFn::load(|name: &CStr| match name.to_str() {
            Ok(name) => instance.get_instance_proc_address(handle, name) as *const c_void,
            Err(_) => ptr::null(),
        })
    }

    fn discover_and_create_display_surface(
        instance: &Arc<dyn IVulkanInstance>,
        requested_display_index: Option<usize>,
        requested_video_mode: Option<PixelSize>,
        scaling: f64,
        orientation: SurfaceOrientation,
    ) -> Result<(VulkanDisplaySurfaceConfig, u64, u64), VulkanError> {
        let api = VulkanInstanceApi::new(instance.clone());
        let vk_instance: vk::Instance = vk::Handle::from_raw(instance.handle() as u64);
        let devices = api.enumerate_physical_devices(vk_instance).throw_on_error("vkEnumeratePhysicalDevices")?;
        let display_fn = load_display_fn(instance);

        for physical_device in devices {
            let mut display_count = 0u32;
            // SAFETY: querying count with null output pointer per Vulkan spec.
            let res = unsafe {
                (display_fn.get_physical_device_display_properties_khr)(
                    physical_device,
                    &mut display_count,
                    ptr::null_mut(),
                )
            };
            if res != vk::Result::SUCCESS || display_count == 0 {
                continue;
            }
            let mut displays = vec![vk::DisplayPropertiesKHR::default(); display_count as usize];
            // SAFETY: `displays` has capacity `display_count`.
            let res = unsafe {
                (display_fn.get_physical_device_display_properties_khr)(
                    physical_device,
                    &mut display_count,
                    displays.as_mut_ptr(),
                )
            };
            if res != vk::Result::SUCCESS {
                continue;
            }
            displays.truncate(display_count as usize);

            let display_indices: Vec<usize> = match requested_display_index {
                Some(idx) if idx < displays.len() => vec![idx],
                Some(_) => continue,
                None => (0..displays.len()).collect(),
            };

            let mut plane_count = 0u32;
            // SAFETY: querying display plane count.
            let res = unsafe {
                (display_fn.get_physical_device_display_plane_properties_khr)(
                    physical_device,
                    &mut plane_count,
                    ptr::null_mut(),
                )
            };
            if res != vk::Result::SUCCESS || plane_count == 0 {
                continue;
            }
            let mut planes = vec![vk::DisplayPlanePropertiesKHR::default(); plane_count as usize];
            // SAFETY: `planes` has length `plane_count`.
            let res = unsafe {
                (display_fn.get_physical_device_display_plane_properties_khr)(
                    physical_device,
                    &mut plane_count,
                    planes.as_mut_ptr(),
                )
            };
            if res != vk::Result::SUCCESS {
                continue;
            }
            planes.truncate(plane_count as usize);

            for display_idx in display_indices {
                let display_props = displays[display_idx];
                let mut mode_count = 0u32;
                // SAFETY: querying display mode count.
                let res = unsafe {
                    (display_fn.get_display_mode_properties_khr)(
                        physical_device,
                        display_props.display,
                        &mut mode_count,
                        ptr::null_mut(),
                    )
                };
                if res != vk::Result::SUCCESS || mode_count == 0 {
                    continue;
                }
                let mut mode_props = vec![vk::DisplayModePropertiesKHR::default(); mode_count as usize];
                // SAFETY: `mode_props` has length `mode_count`.
                let res = unsafe {
                    (display_fn.get_display_mode_properties_khr)(
                        physical_device,
                        display_props.display,
                        &mut mode_count,
                        mode_props.as_mut_ptr(),
                    )
                };
                if res != vk::Result::SUCCESS {
                    continue;
                }
                mode_props.truncate(mode_count as usize);

                let candidates: Vec<DisplayModeCandidate> = mode_props
                    .iter()
                    .enumerate()
                    .map(|(i, prop)| DisplayModeCandidate {
                        width: prop.parameters.visible_region.width,
                        height: prop.parameters.visible_region.height,
                        refresh_rate_mhz: prop.parameters.refresh_rate,
                        // VK_KHR_display lists preferred/native modes first.
                        is_preferred: i == 0,
                    })
                    .collect();
                let Some(chosen_mode_idx) = select_display_mode(&candidates, requested_video_mode) else {
                    continue;
                };
                let chosen_mode = mode_props[chosen_mode_idx];

                let mut plane_candidates = Vec::with_capacity(planes.len());
                for (plane_index, plane) in planes.iter().enumerate() {
                    let mut supported_count = 0u32;
                    // SAFETY: querying supported displays for plane.
                    let res = unsafe {
                        (display_fn.get_display_plane_supported_displays_khr)(
                            physical_device,
                            plane_index as u32,
                            &mut supported_count,
                            ptr::null_mut(),
                        )
                    };
                    if res != vk::Result::SUCCESS || supported_count == 0 {
                        continue;
                    }
                    let mut supported_displays = vec![vk::DisplayKHR::null(); supported_count as usize];
                    // SAFETY: `supported_displays` has length `supported_count`.
                    let res = unsafe {
                        (display_fn.get_display_plane_supported_displays_khr)(
                            physical_device,
                            plane_index as u32,
                            &mut supported_count,
                            supported_displays.as_mut_ptr(),
                        )
                    };
                    if res != vk::Result::SUCCESS {
                        continue;
                    }
                    supported_displays.truncate(supported_count as usize);
                    let supports_target = supported_displays.contains(&display_props.display);
                    let bound_to_target = plane.current_display == display_props.display;
                    let bound_to_other = plane.current_display != vk::DisplayKHR::null() && !bound_to_target;
                    plane_candidates.push(DisplayPlaneCandidate {
                        plane_index: plane_index as u32,
                        current_stack_index: plane.current_stack_index,
                        supports_target_display: supports_target,
                        bound_to_target_display: bound_to_target,
                        bound_to_other_display: bound_to_other,
                    });
                }

                let Some((plane_index, plane_stack_index)) = select_display_plane(&plane_candidates) else {
                    continue;
                };

                let mut plane_caps = vk::DisplayPlaneCapabilitiesKHR::default();
                // SAFETY: querying capabilities of the selected mode + plane.
                let res = unsafe {
                    (display_fn.get_display_plane_capabilities_khr)(
                        physical_device,
                        chosen_mode.display_mode,
                        plane_index,
                        &mut plane_caps,
                    )
                };
                if res != vk::Result::SUCCESS {
                    continue;
                }

                let alpha_mode = select_display_alpha_mode(plane_caps.supported_alpha)
                    .unwrap_or(vk::DisplayPlaneAlphaFlagsKHR::OPAQUE);
                let transform = select_display_surface_transform(display_props.supported_transforms, orientation);
                let resolution = PixelSize::new(
                    chosen_mode.parameters.visible_region.width as i32,
                    chosen_mode.parameters.visible_region.height as i32,
                );
                let geometry = DisplaySurfaceGeometry::compute(resolution, scaling, orientation);
                let config = VulkanDisplaySurfaceConfig {
                    geometry,
                    plane_index,
                    plane_stack_index,
                    transform,
                    alpha_mode,
                };
                let create_info = config.build_create_info(chosen_mode.display_mode);
                let mut surface = vk::SurfaceKHR::null();
                // SAFETY: `vk_instance` has `VK_KHR_display` enabled and `create_info` is complete.
                let res = unsafe {
                    (display_fn.create_display_plane_surface_khr)(
                        vk_instance,
                        &create_info,
                        ptr::null(),
                        &mut surface,
                    )
                };
                VulkanError::throw_on_error("vkCreateDisplayPlaneSurfaceKHR", res.as_raw())?;
                return Ok((config, vk::Handle::as_raw(chosen_mode.display_mode), vk::Handle::as_raw(surface)));
            }
        }

        Err(VulkanError::new("No physical device exposed a compatible VK_KHR_display plane and mode"))
    }

    struct DisplayKhrSurfaceFactory;

    impl IVulkanKhrSurfacePlatformSurfaceFactory for DisplayKhrSurfaceFactory {
        fn can_render_to_surface(
            &self,
            _context: &dyn IVulkanPlatformGraphicsContext,
            _surface: &Arc<dyn IPlatformRenderSurface>,
        ) -> bool {
            false
        }

        fn create_surface(
            &self,
            _context: &dyn IVulkanPlatformGraphicsContext,
            _surface: &Arc<dyn IPlatformRenderSurface>,
        ) -> Rc<dyn IVulkanKhrSurfacePlatformSurface> {
            panic!("VulkanDrmOutput provides IVulkanKhrSurfacePlatformSurface directly")
        }
    }

    struct DisplayKhrSurfaceView {
        state: Arc<DisplayKhrState>,
    }

    impl IPlatformRenderSurface for DisplayKhrSurfaceView {
        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    impl IVulkanKhrSurfacePlatformSurface for DisplayKhrSurfaceView {
        fn scaling(&self) -> f64 {
            self.state.config().geometry.scaling
        }

        fn size(&self) -> PixelSize {
            self.state.config().geometry.physical_resolution
        }

        fn create_surface(&self, context: &dyn IVulkanPlatformGraphicsContext) -> u64 {
            let instance = context.instance();
            let display_fn = load_display_fn(&instance);
            let config = self.state.config();
            let mode = vk::Handle::from_raw(self.state.display_mode_raw);
            let create_info = config.build_create_info(mode);
            let mut surface = vk::SurfaceKHR::null();
            // SAFETY: `instance` has `VK_KHR_display` enabled and `create_info` is complete.
            let result = unsafe {
                (display_fn.create_display_plane_surface_khr)(
                    context.instance_handle(),
                    &create_info,
                    ptr::null(),
                    &mut surface,
                )
            };
            if let Err(error) = VulkanError::throw_on_error("vkCreateDisplayPlaneSurfaceKHR", result.as_raw()) {
                panic!("{error}");
            }
            vk::Handle::as_raw(surface)
        }

        fn dispose(&self) {}
    }

    // -------------------------------------------------------------------------
    // Path 2: Vulkan-to-DRM/KMS DMA-BUF scanout (drmModeAddFB2WithModifiers + drmModePageFlip)
    // -------------------------------------------------------------------------

    struct DrmKmsDmaBufState {
        hardware_cursor: Option<Arc<DrmHardwareCursorController>>,
        atomic: Arc<DrmAtomicController>,
        card: DrmCard,
        lib: &'static LibDrm,
        prime: &'static DrmPrimeFns,
        mode: drmModeModeInfo,
        crtc_id: u32,
        vulkan_graphics: Arc<VulkanPlatformGraphics>,
        options: Mutex<DrmOutputOptions>,
    }

    impl DrmKmsDmaBufState {
        fn new(
            card_path: Option<&str>,
            connectors_force_probe: bool,
            options: &VulkanDrmOutputOptions,
        ) -> io::Result<Arc<Self>> {
            let lib = LibDrm::get()?;
            let prime = DrmPrimeFns::get()?;
            let card = DrmCard::new(card_path)?;
            let resources = card.get_resources(connectors_force_probe)?;

            let Some(connector) = select_connector(resources.connectors(), Some(&options.drm_options)) else {
                return Err(io::Error::new(io::ErrorKind::NotFound, "Unable to find connected DRM connector"));
            };
            let Some(mode) = select_mode(connector, Some(&options.drm_options)) else {
                return Err(io::Error::new(io::ErrorKind::NotFound, "Unable to find a usable DRM mode"));
            };
            let crtc_id = get_crtc(&resources, connector)?;
            let crtc_index = resources.crtc_index(crtc_id).unwrap_or(0);
            let atomic = Arc::new(DrmAtomicController::new_linux(
                card.fd(),
                crtc_id,
                crtc_index,
                connector.id(),
                mode.mode,
                &options.drm_options,
            )?);
            let hardware_cursor = if options.drm_options.enable_hardware_cursor
                && options.drm_options.cursor_policy != HardwareCursorPolicy::Disabled
            {
                DrmHardwareCursorController::new_linux(
                    card.fd(),
                    crtc_id,
                    atomic.clone(),
                    mode.resolution(),
                    &options.drm_options,
                )
                .ok()
            } else {
                None
            };

            let loader = vk_get_instance_proc_addr()?;
            let platform_options = VulkanPlatformSpecificOptions {
                get_proc_address_delegate: Some(loader),
                ..Default::default()
            };
            let vulkan_options = prepare_drm_dmabuf_vulkan_options(options.vulkan_options.clone());
            let Some(vulkan_graphics) = VulkanPlatformGraphics::try_create(&vulkan_options, platform_options) else {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "Unable to create Vulkan device for DRM/KMS DMA-BUF scanout",
                ));
            };

            Ok(Arc::new(Self {
                hardware_cursor,
                atomic,
                card,
                lib,
                prime,
                mode: mode.mode,
                crtc_id,
                vulkan_graphics,
                options: Mutex::new(options.drm_options.clone()),
            }))
        }

        fn geometry(&self) -> DisplaySurfaceGeometry {
            let opts = self.options.lock().unwrap_or_else(PoisonError::into_inner);
            DisplaySurfaceGeometry::compute(self.mode.resolution(), opts.scaling, opts.orientation)
        }

        fn set_scaling(&self, value: f64) {
            self.options.lock().unwrap_or_else(PoisonError::into_inner).scaling = value;
            if let Some(cursor) = &self.hardware_cursor {
                cursor.set_scaling(value);
            }
        }

        fn set_orientation(&self, value: SurfaceOrientation) {
            self.options.lock().unwrap_or_else(PoisonError::into_inner).orientation = value;
            if let Some(cursor) = &self.hardware_cursor {
                cursor.set_orientation(value);
            }
        }
    }

    struct DmaBufScanoutSlot {
        image: vk::Image,
        memory: vk::DeviceMemory,
        memory_size: u64,
        view: vk::ImageView,
        render_fence: vk::Fence,
        usage: vk::ImageUsageFlags,
        format: vk::Format,
        size: PixelSize,
        dma_buf_fd: OwnedFd,
        gem_handle: u32,
        fb_id: u32,
    }

    struct DrmKmsDmaBufSurfaceView {
        state: Arc<DrmKmsDmaBufState>,
    }

    impl IPlatformRenderSurface for DrmKmsDmaBufSurfaceView {
        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    impl IVulkanRenderTargetPlatformSurface for DrmKmsDmaBufSurfaceView {
        fn create_render_target(&self, context: &Rc<dyn IVulkanPlatformGraphicsContext>) -> Rc<dyn IVulkanRenderTarget> {
            let instance = context.instance();
            let device = context.device();
            let enabled = device.enabled_extensions();
            if !enabled.iter().any(|ext| ext == "VK_KHR_external_memory_fd")
                || !enabled.iter().any(|ext| ext == "VK_EXT_external_memory_dma_buf")
            {
                panic!("Vulkan device lacks VK_KHR_external_memory_fd / VK_EXT_external_memory_dma_buf for DRM scanout");
            }
            let get_fd_addr = instance.get_device_proc_address(device.handle(), "vkGetMemoryFdKHR");
            if get_fd_addr == 0 {
                panic!("Vulkan device does not expose vkGetMemoryFdKHR");
            }
            // SAFETY: resolved function pointer for `vkGetMemoryFdKHR` from this device.
            let get_memory_fd_khr: vk::PFN_vkGetMemoryFdKHR =
                unsafe { std::mem::transmute::<isize, vk::PFN_vkGetMemoryFdKHR>(get_fd_addr) };
            let get_layout_addr = instance.get_device_proc_address(device.handle(), "vkGetImageSubresourceLayout");
            // SAFETY: resolved core Vulkan 1.0 function pointer for `vkGetImageSubresourceLayout`.
            let get_image_subresource_layout: vk::PFN_vkGetImageSubresourceLayout =
                unsafe { std::mem::transmute::<isize, vk::PFN_vkGetImageSubresourceLayout>(get_layout_addr) };

            Rc::new_cyclic(|this| DrmKmsDmaBufRenderTarget {
                this: this.clone(),
                state: self.state.clone(),
                context: context.clone(),
                get_memory_fd_khr,
                get_image_subresource_layout,
                slots: RefCell::new(Vec::new()),
                ring: RefCell::new(DmaBufScanoutRing::new(DEFAULT_SCANOUT_SLOTS)),
                extra_usage: Cell::new(vk::ImageUsageFlags::empty()),
                crtc_initialized: Cell::new(false),
                flip_pending: Box::leak(Box::new(Cell::new(false))),
                disposed: Cell::new(false),
            })
        }
    }

    struct DrmKmsDmaBufRenderTarget {
        this: Weak<DrmKmsDmaBufRenderTarget>,
        state: Arc<DrmKmsDmaBufState>,
        context: Rc<dyn IVulkanPlatformGraphicsContext>,
        get_memory_fd_khr: vk::PFN_vkGetMemoryFdKHR,
        get_image_subresource_layout: vk::PFN_vkGetImageSubresourceLayout,
        slots: RefCell<Vec<DmaBufScanoutSlot>>,
        ring: RefCell<DmaBufScanoutRing>,
        extra_usage: Cell<vk::ImageUsageFlags>,
        crtc_initialized: Cell<bool>,
        /// Process-lifetime flag passed to `drmModePageFlip` / `drmHandleEvent` (matches `DrmOutput`).
        flip_pending: &'static Cell<bool>,
        disposed: Cell<bool>,
    }

    impl DrmKmsDmaBufRenderTarget {
        fn ensure_slots(&self) -> Result<(), VulkanError> {
            let wanted = self.extra_usage.get();
            let needs_alloc = {
                let slots = self.slots.borrow();
                slots.is_empty() || slots.iter().any(|slot| !slot.usage.contains(wanted))
            };
            if !needs_alloc {
                return Ok(());
            }

            // Allowed wait (first-time/usage-flag recreation only, never a steady frame):
            // wait for any pending flip and GPU work before tearing down previous scanout slots.
            self.wait_for_pending_flip();
            if !self.slots.borrow().is_empty() {
                let _ = self.context.device_api().device_wait_idle(self.context.device_handle());
                self.destroy_slots();
            }

            let resolution = self.state.mode.resolution();
            let (vk_format, _) = drm_fourcc_to_vk_format(DRM_FORMAT_XRGB8888)
                .ok_or_else(|| VulkanError::new("Unsupported DRM scanout format"))?;
            let usage = vk::ImageUsageFlags::COLOR_ATTACHMENT
                | vk::ImageUsageFlags::TRANSFER_SRC
                | vk::ImageUsageFlags::TRANSFER_DST
                | vk::ImageUsageFlags::SAMPLED
                | wanted;

            let mut allocated = Vec::with_capacity(DEFAULT_SCANOUT_SLOTS);
            for _ in 0..DEFAULT_SCANOUT_SLOTS {
                allocated.push(self.allocate_scanout_slot(resolution, vk_format, usage)?);
            }
            *self.slots.borrow_mut() = allocated;
            *self.ring.borrow_mut() = DmaBufScanoutRing::new(DEFAULT_SCANOUT_SLOTS);
            self.crtc_initialized.set(false);
            Ok(())
        }

        fn allocate_scanout_slot(
            &self,
            size: PixelSize,
            format: vk::Format,
            usage: vk::ImageUsageFlags,
        ) -> Result<DmaBufScanoutSlot, VulkanError> {
            let api = self.context.device_api();
            let device = self.context.device_handle();
            let handle_type = vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT;

            let mut external = vk::ExternalMemoryImageCreateInfo::default().handle_types(handle_type);
            let image_info = vk::ImageCreateInfo::default()
                .image_type(vk::ImageType::TYPE_2D)
                .format(format)
                .extent(vk::Extent3D { width: size.width.max(1) as u32, height: size.height.max(1) as u32, depth: 1 })
                .mip_levels(1)
                .array_layers(1)
                .samples(vk::SampleCountFlags::TYPE_1)
                .tiling(vk::ImageTiling::LINEAR)
                .usage(usage)
                .sharing_mode(vk::SharingMode::EXCLUSIVE)
                .initial_layout(vk::ImageLayout::UNDEFINED)
                .push_next(&mut external);
            let image = api.create_image(device, &image_info).throw_on_error("vkCreateImage")?;

            let reqs = api.get_image_memory_requirements(device, image);
            let mem_props = self
                .context
                .instance_api()
                .get_physical_device_memory_properties(self.context.physical_device_handle());
            let mem_type = (0..mem_props.memory_type_count)
                .find(|&idx| {
                    (reqs.memory_type_bits & (1 << idx)) != 0
                        && mem_props.memory_types[idx as usize]
                            .property_flags
                            .contains(vk::MemoryPropertyFlags::DEVICE_LOCAL)
                })
                .or_else(|| (0..mem_props.memory_type_count).find(|&idx| (reqs.memory_type_bits & (1 << idx)) != 0))
                .ok_or_else(|| {
                    api.destroy_image(device, image);
                    VulkanError::new("No suitable Vulkan memory type for DRM DMA-BUF scanout image")
                })?;

            let mut export = vk::ExportMemoryAllocateInfo::default().handle_types(handle_type);
            let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(image);
            let alloc_info = vk::MemoryAllocateInfo::default()
                .allocation_size(reqs.size)
                .memory_type_index(mem_type)
                .push_next(&mut export)
                .push_next(&mut dedicated);
            let memory = match api.allocate_memory(device, &alloc_info).throw_on_error("vkAllocateMemory") {
                Ok(mem) => mem,
                Err(error) => {
                    api.destroy_image(device, image);
                    return Err(error);
                }
            };
            if let Err(error) = api.bind_image_memory(device, image, memory, 0).throw_on_error("vkBindImageMemory") {
                api.destroy_image(device, image);
                api.free_memory(device, memory);
                return Err(error);
            }

            let view_info = vk::ImageViewCreateInfo::default()
                .image(image)
                .view_type(vk::ImageViewType::TYPE_2D)
                .format(format)
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    level_count: 1,
                    layer_count: 1,
                    ..Default::default()
                });
            let view = match api.create_image_view(device, &view_info).throw_on_error("vkCreateImageView") {
                Ok(view) => view,
                Err(error) => {
                    api.destroy_image(device, image);
                    api.free_memory(device, memory);
                    return Err(error);
                }
            };

            let get_fd = vk::MemoryGetFdInfoKHR::default().memory(memory).handle_type(handle_type);
            let mut raw_fd: c_int = -1;
            // SAFETY: `memory` was allocated with `DMA_BUF_EXT` export info on `device`.
            let fd_res = unsafe { (self.get_memory_fd_khr)(device, &get_fd, &mut raw_fd) };
            if let Err(error) = VulkanError::throw_on_error("vkGetMemoryFdKHR", fd_res.as_raw()) {
                api.destroy_image_view(device, view);
                api.destroy_image(device, image);
                api.free_memory(device, memory);
                return Err(error);
            }
            // SAFETY: `vkGetMemoryFdKHR` succeeded and transferred ownership of `raw_fd` to us.
            let dma_buf_fd = unsafe { OwnedFd::from_raw_fd(raw_fd) };

            let subresource = vk::ImageSubresource {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                mip_level: 0,
                array_layer: 0,
            };
            let mut layout = vk::SubresourceLayout::default();
            // SAFETY: `image` was created with `LINEAR` tiling on `device`.
            unsafe { (self.get_image_subresource_layout)(device, image, &subresource, &mut layout) };
            let stride = layout.row_pitch as u32;
            let offset = layout.offset as u32;

            let mut gem_handle = 0u32;
            // SAFETY: importing our live DMA-BUF fd into the open DRM card.
            let prime_ret = unsafe {
                (self.state.prime.prime_fd_to_handle)(self.state.card.fd(), dma_buf_fd.as_raw_fd(), &mut gem_handle)
            };
            if prime_ret != 0 {
                api.destroy_image_view(device, view);
                api.destroy_image(device, image);
                api.free_memory(device, memory);
                return Err(VulkanError::new(format!("drmPrimeFDToHandle failed ({prime_ret})")));
            }

            let handles = [gem_handle, 0, 0, 0];
            let pitches = [stride, 0, 0, 0];
            let offsets = [offset, 0, 0, 0];
            let modifiers = [DRM_FORMAT_MOD_LINEAR, 0, 0, 0];
            let (_, mod_flags) = select_scanout_modifier_flags(DRM_FORMAT_MOD_LINEAR);
            let mut fb_id = 0u32;

            let fb_ret = if let Some(add_fb2_mod) = self.state.prime.add_fb2_with_modifiers {
                // SAFETY: all plane arrays have 4 elements and `card.fd()` is an open DRM device.
                unsafe {
                    add_fb2_mod(
                        self.state.card.fd(),
                        size.width as u32,
                        size.height as u32,
                        DRM_FORMAT_XRGB8888,
                        handles.as_ptr(),
                        pitches.as_ptr(),
                        offsets.as_ptr(),
                        modifiers.as_ptr(),
                        &mut fb_id,
                        mod_flags,
                    )
                }
            } else {
                -1
            };

            let fb_ret = if fb_ret != 0 {
                // Fallback without explicit modifiers for older kernels/libdrm.
                let (_, no_mod_flags) = select_scanout_modifier_flags(DRM_FORMAT_MOD_INVALID);
                // SAFETY: all plane arrays have 4 elements and `card.fd()` is open.
                unsafe {
                    self.state.lib.drm_mode_add_fb2(
                        self.state.card.fd(),
                        size.width as u32,
                        size.height as u32,
                        DRM_FORMAT_XRGB8888,
                        &handles,
                        &pitches,
                        &offsets,
                        &mut fb_id,
                        no_mod_flags,
                    )
                }
            } else {
                0
            };

            if fb_ret != 0 {
                let mut close_req = drm_gem_close { handle: gem_handle, pad: 0 };
                // SAFETY: closing the GEM handle we imported above on error.
                unsafe { libc::ioctl(self.state.card.fd(), DRM_IOCTL_GEM_CLOSE as _, &mut close_req) };
                api.destroy_image_view(device, view);
                api.destroy_image(device, image);
                api.free_memory(device, memory);
                return Err(VulkanError::new(format!("drmModeAddFB2WithModifiers / drmModeAddFB2 failed ({fb_ret})")));
            }

            let render_fence = match api
                .create_fence(device, &vk::FenceCreateInfo::default())
                .throw_on_error("vkCreateFence")
            {
                Ok(fence) => fence,
                Err(error) => {
                    // SAFETY: removing the DRM framebuffer and closing its GEM handle on error.
                    unsafe {
                        self.state.lib.drm_mode_rm_fb(self.state.card.fd(), fb_id);
                        let mut close_req = drm_gem_close { handle: gem_handle, pad: 0 };
                        libc::ioctl(self.state.card.fd(), DRM_IOCTL_GEM_CLOSE as _, &mut close_req);
                    }
                    api.destroy_image_view(device, view);
                    api.destroy_image(device, image);
                    api.free_memory(device, memory);
                    return Err(error);
                }
            };

            Ok(DmaBufScanoutSlot {
                image,
                memory,
                memory_size: reqs.size,
                view,
                render_fence,
                usage,
                format,
                size,
                dma_buf_fd,
                gem_handle,
                fb_id,
            })
        }

        fn wait_for_pending_flip(&self) {
            if !self.flip_pending.get() {
                return;
            }
            let fd = self.state.card.fd();
            let mut ctx =
                DrmEventContext { version: 4, page_flip_handler: Some(drm_vulkan_flip_cb), ..Default::default() };
            while self.flip_pending.get() {
                let mut pfd = libc::pollfd { events: libc::POLLIN, fd, revents: 0 };
                // SAFETY: polling our open DRM card descriptor and dispatching its flip event.
                unsafe {
                    let rv = libc::poll(&mut pfd, 1, -1);
                    if rv > 0 {
                        self.state.lib.drm_handle_event(fd, &mut ctx);
                    } else if rv < 0 && io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
                        self.flip_pending.set(false);
                    }
                }
            }
            self.ring.borrow_mut().complete_pending_flip();
        }

        fn present_slot(&self, slot_index: usize) {
            let (fb_id, render_fence) = {
                let slots = self.slots.borrow();
                let Some(slot) = slots.get(slot_index) else { return };
                (slot.fb_id, slot.render_fence)
            };

            // Ensure Vulkan rendering submitted to `main_queue` for this DMA-BUF image has
            // finished before handing the framebuffer to DRM/KMS scanout (guards drivers that do
            // not attach implicit dma-buf write fences to Vulkan external memory submissions).
            let api = self.context.device_api();
            let device = self.context.device_handle();
            let _ = api.reset_fences(device, &[render_fence]);
            if api.queue_submit(self.context.main_queue_handle(), &[], &[], &[], &[], render_fence)
                == vk::Result::SUCCESS
            {
                let _ = api.wait_for_fences(device, &[render_fence], true, u64::MAX);
            }

            if !self.crtc_initialized.get() {
                let cursor_state = self
                    .state
                    .hardware_cursor
                    .as_ref()
                    .and_then(|c| c.current_atomic_state());
                if self.state.atomic.commit_modeset(fb_id, cursor_state.as_ref()).is_ok() {
                    self.crtc_initialized.set(true);
                    self.ring.borrow_mut().mark_initial_on_screen(slot_index);
                } else {
                    self.ring.borrow_mut().release_rendering_slot(slot_index);
                }
                return;
            }

            // Wait only for a previously queued flip before queueing the new one; steady-state
            // rendering into the 3rd slot proceeds concurrently with the display vblank.
            self.wait_for_pending_flip();

            self.flip_pending.set(true);
            let pending_cursor = self
                .state
                .hardware_cursor
                .as_ref()
                .and_then(|c| c.take_pending_atomic_state());
            let user_data = (self.flip_pending as *const Cell<bool>).cast_mut() as usize;
            if self
                .state
                .atomic
                .commit_page_flip(fb_id, &[], pending_cursor.as_ref(), user_data, None)
                .is_ok()
            {
                self.ring.borrow_mut().mark_flip_queued(slot_index);
            } else {
                self.flip_pending.set(false);
                if let (Some(cursor), Some(state)) = (&self.state.hardware_cursor, pending_cursor) {
                    cursor.restore_pending_atomic_state(state);
                }
                self.ring.borrow_mut().release_rendering_slot(slot_index);
            }
        }

        fn destroy_slots(&self) {
            let api = self.context.device_api();
            let device = self.context.device_handle();
            let fd = self.state.card.fd();
            for slot in std::mem::take(&mut *self.slots.borrow_mut()) {
                // SAFETY: removing the DRM framebuffer and closing its GEM handle once.
                unsafe {
                    self.state.lib.drm_mode_rm_fb(fd, slot.fb_id);
                    let mut close_req = drm_gem_close { handle: slot.gem_handle, pad: 0 };
                    libc::ioctl(fd, DRM_IOCTL_GEM_CLOSE as _, &mut close_req);
                }
                drop(slot.dma_buf_fd);
                api.destroy_fence(device, slot.render_fence);
                api.destroy_image_view(device, slot.view);
                api.destroy_image(device, slot.image);
                api.free_memory(device, slot.memory);
            }
        }
    }

    impl IPlatformRenderSurfaceRenderTarget for DrmKmsDmaBufRenderTarget {
        fn state(&self) -> PlatformRenderTargetState {
            if self.disposed.get() {
                PlatformRenderTargetState::DISPOSED
            } else {
                PlatformRenderTargetState::READY
            }
        }
    }

    impl IVulkanRenderTarget for DrmKmsDmaBufRenderTarget {
        fn begin_draw(&self) -> Rc<dyn IVulkanRenderSession> {
            let lock = self.context.ensure_current();
            if let Err(error) = self.ensure_slots() {
                lock.dispose();
                panic!("{error}");
            }

            let slot_index = loop {
                if let Some(index) = self.ring.borrow_mut().try_acquire_free() {
                    break index;
                }
                self.wait_for_pending_flip();
            };

            let image_info = {
                let slots = self.slots.borrow();
                let slot = &slots[slot_index];
                VulkanImageInfo {
                    handle: vk::Handle::as_raw(slot.image),
                    pixel_size: slot.size,
                    format: slot.format.as_raw() as u32,
                    memory_handle: vk::Handle::as_raw(slot.memory),
                    memory_size: slot.memory_size,
                    view_handle: vk::Handle::as_raw(slot.view),
                    usage_flags: slot.usage.as_raw(),
                    layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL.as_raw() as u32,
                    tiling: vk::ImageTiling::LINEAR.as_raw() as u32,
                    level_count: 1,
                    sample_count: 1,
                    is_protected: false,
                }
            };
            let scaling = self.state.geometry().scaling;
            let size = image_info.pixel_size;

            let target = self.this.upgrade().expect("DrmKmsDmaBufRenderTarget is alive during begin_draw");
            Rc::new(DrmKmsDmaBufRenderSession {
                target,
                slot_index,
                size,
                scaling,
                image_info,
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
            // Allowed wait (dispose): ensure all GPU rendering and pending KMS flips complete
            // before destroying DMA-BUF scanout framebuffers and Vulkan memory.
            self.wait_for_pending_flip();
            let _ = self.context.device_api().device_wait_idle(self.context.device_handle());
            self.destroy_slots();
        }
    }

    struct DrmKmsDmaBufRenderSession {
        target: Rc<DrmKmsDmaBufRenderTarget>,
        slot_index: usize,
        size: PixelSize,
        scaling: f64,
        image_info: VulkanImageInfo,
        lock: RefCell<Option<Rc<dyn IDisposable>>>,
        disposed: Cell<bool>,
    }

    impl IVulkanRenderSession for DrmKmsDmaBufRenderSession {
        fn scaling(&self) -> f64 {
            self.scaling
        }

        fn size(&self) -> PixelSize {
            self.size
        }

        fn is_y_flipped(&self) -> bool {
            true
        }

        fn image_info(&self) -> VulkanImageInfo {
            self.image_info
        }

        fn is_rgba(&self) -> bool {
            false
        }

        fn dispose(&self) {
            if self.disposed.replace(true) {
                return;
            }
            self.target.present_slot(self.slot_index);
            if let Some(lock) = self.lock.borrow_mut().take() {
                lock.dispose();
            }
        }
    }

    // -------------------------------------------------------------------------
    // Unified VulkanDrmOutput
    // -------------------------------------------------------------------------

    enum VulkanDrmInner {
        DisplayKhr(Arc<DisplayKhrState>),
        DrmKmsDmaBuf(Arc<DrmKmsDmaBufState>),
    }

    /// Optional Vulkan DRM/KMS output backend supporting both `VK_KHR_display` direct-to-display
    /// swapchains and Vulkan-to-DRM/KMS DMA-BUF scanout.
    pub struct VulkanDrmOutput {
        inner: VulkanDrmInner,
    }

    impl VulkanDrmOutput {
        /// Creates a Vulkan DRM/KMS output according to `options.presentation_mode`:
        /// - [`VulkanDrmPresentationMode::Auto`]: tries `VK_KHR_display` first, falling back to
        ///   DRM/KMS DMA-BUF scanout.
        /// - [`VulkanDrmPresentationMode::DisplayKhr`]: uses `VK_KHR_display` only.
        /// - [`VulkanDrmPresentationMode::DrmKmsDmaBuf`]: uses DRM/KMS DMA-BUF scanout only.
        pub fn new(
            card: Option<&str>,
            connectors_force_probe: bool,
            options: Option<VulkanDrmOutputOptions>,
        ) -> io::Result<Arc<Self>> {
            let options = options.unwrap_or_default();
            let inner = match options.presentation_mode {
                VulkanDrmPresentationMode::DisplayKhr => VulkanDrmInner::DisplayKhr(DisplayKhrState::new(&options)?),
                VulkanDrmPresentationMode::DrmKmsDmaBuf => {
                    VulkanDrmInner::DrmKmsDmaBuf(DrmKmsDmaBufState::new(card, connectors_force_probe, &options)?)
                }
                VulkanDrmPresentationMode::Auto => match DisplayKhrState::new(&options) {
                    Ok(state) => VulkanDrmInner::DisplayKhr(state),
                    Err(display_err) => match DrmKmsDmaBufState::new(card, connectors_force_probe, &options) {
                        Ok(state) => VulkanDrmInner::DrmKmsDmaBuf(state),
                        Err(dmabuf_err) => {
                            return Err(io::Error::other(format!(
                                "Vulkan DRM output initialization failed (DisplayKhr: {display_err}; DrmKmsDmaBuf: {dmabuf_err})"
                            )));
                        }
                    },
                },
            };
            Ok(Arc::new(Self { inner }))
        }

        /// Concrete presentation mode active on this output (`DisplayKhr` or `DrmKmsDmaBuf`).
        pub fn presentation_mode(&self) -> VulkanDrmPresentationMode {
            match &self.inner {
                VulkanDrmInner::DisplayKhr(_) => VulkanDrmPresentationMode::DisplayKhr,
                VulkanDrmInner::DrmKmsDmaBuf(_) => VulkanDrmPresentationMode::DrmKmsDmaBuf,
            }
        }

        /// Updates the logical display orientation.
        pub fn set_orientation(&self, value: SurfaceOrientation) {
            match &self.inner {
                VulkanDrmInner::DisplayKhr(state) => state.set_orientation(value),
                VulkanDrmInner::DrmKmsDmaBuf(state) => state.set_orientation(value),
            }
        }

        /// Sets the connector/CRTC DPMS state when running on the DRM/KMS DMA-BUF path.
        pub fn set_dpms_mode(&self, mode: DrmDpmsMode) -> io::Result<()> {
            match &self.inner {
                VulkanDrmInner::DisplayKhr(_) => Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "DPMS control is only exposed on the DRM/KMS DMA-BUF presentation path",
                )),
                VulkanDrmInner::DrmKmsDmaBuf(state) => state.atomic.set_dpms_mode(mode),
            }
        }

        /// Toggles Variable Refresh Rate (`VRR_ENABLED`) when running on the DRM/KMS DMA-BUF path.
        pub fn set_vrr_enabled(&self, enabled: bool) -> io::Result<bool> {
            match &self.inner {
                VulkanDrmInner::DisplayKhr(_) => Ok(false),
                VulkanDrmInner::DrmKmsDmaBuf(state) => state.atomic.set_vrr_enabled(enabled),
            }
        }

        fn geometry(&self) -> DisplaySurfaceGeometry {
            match &self.inner {
                VulkanDrmInner::DisplayKhr(state) => state.config().geometry,
                VulkanDrmInner::DrmKmsDmaBuf(state) => state.geometry(),
            }
        }
    }

    impl IPlatformRenderSurface for VulkanDrmOutput {
        fn try_get_surface_kind(&self, kind: TypeId) -> Option<Rc<dyn Any>> {
            match &self.inner {
                VulkanDrmInner::DisplayKhr(state) if kind == TypeId::of::<dyn IVulkanKhrSurfacePlatformSurface>() => {
                    let view: Rc<dyn IVulkanKhrSurfacePlatformSurface> =
                        Rc::new(DisplayKhrSurfaceView { state: state.clone() });
                    Some(Rc::new(view))
                }
                VulkanDrmInner::DrmKmsDmaBuf(state)
                    if kind == TypeId::of::<dyn IVulkanRenderTargetPlatformSurface>() =>
                {
                    let view: Rc<dyn IVulkanRenderTargetPlatformSurface> =
                        Rc::new(DrmKmsDmaBufSurfaceView { state: state.clone() });
                    Some(Rc::new(view))
                }
                _ => None,
            }
        }

        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    impl IOutputBackend for VulkanDrmOutput {
        fn pixel_size(&self) -> PixelSize {
            self.geometry().scene_pixel_size
        }

        fn scaling(&self) -> f64 {
            self.geometry().scaling
        }

        fn set_scaling(&self, value: f64) {
            match &self.inner {
                VulkanDrmInner::DisplayKhr(state) => state.set_scaling(value),
                VulkanDrmInner::DrmKmsDmaBuf(state) => state.set_scaling(value),
            }
        }

        fn as_render_surface(self: Arc<Self>) -> Arc<dyn IPlatformRenderSurface> {
            self
        }

        fn as_platform_graphics(&self) -> Option<Arc<dyn IPlatformGraphics>> {
            match &self.inner {
                VulkanDrmInner::DisplayKhr(state) => Some(state.vulkan_graphics.clone()),
                VulkanDrmInner::DrmKmsDmaBuf(state) => Some(state.vulkan_graphics.clone()),
            }
        }

        fn as_surface_orientation(&self) -> Option<&dyn ISurfaceOrientation> {
            Some(self)
        }

        fn platform_handle(&self) -> Option<Rc<dyn IPlatformHandle>> {
            match &self.inner {
                VulkanDrmInner::DisplayKhr(_) => None,
                VulkanDrmInner::DrmKmsDmaBuf(state) => {
                    Some(Rc::new(DrmPlatformHandle::new(state.card.fd(), state.crtc_id)))
                }
            }
        }

        fn atomic_controller(&self) -> Option<Arc<DrmAtomicController>> {
            match &self.inner {
                VulkanDrmInner::DisplayKhr(_) => None,
                VulkanDrmInner::DrmKmsDmaBuf(state) => Some(state.atomic.clone()),
            }
        }

        fn hardware_cursor(&self) -> Option<Arc<DrmHardwareCursorController>> {
            match &self.inner {
                VulkanDrmInner::DisplayKhr(_) => None,
                VulkanDrmInner::DrmKmsDmaBuf(state) => state.hardware_cursor.clone(),
            }
        }
    }

    impl ISurfaceOrientation for VulkanDrmOutput {
        fn orientation(&self) -> SurfaceOrientation {
            self.geometry().orientation
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_surface_create_info_matches_vulkan_spec_fields() {
        let geometry = DisplaySurfaceGeometry::compute(PixelSize::new(1920, 1080), 1.5, SurfaceOrientation::Rotation0);
        let config = VulkanDisplaySurfaceConfig {
            geometry,
            plane_index: 2,
            plane_stack_index: 1,
            transform: vk::SurfaceTransformFlagsKHR::IDENTITY,
            alpha_mode: vk::DisplayPlaneAlphaFlagsKHR::OPAQUE,
        };
        let mode: vk::DisplayModeKHR = vk::Handle::from_raw(0x1234);
        let info = config.build_create_info(mode);

        assert_eq!(info.s_type.as_raw() as u32, VK_STRUCTURE_TYPE_DISPLAY_SURFACE_CREATE_INFO_KHR);
        assert!(info.p_next.is_null());
        assert_eq!(vk::Handle::as_raw(info.display_mode), 0x1234);
        assert_eq!(info.plane_index, 2);
        assert_eq!(info.plane_stack_index, 1);
        assert_eq!(info.transform, vk::SurfaceTransformFlagsKHR::IDENTITY);
        assert_eq!(info.global_alpha, 1.0);
        assert_eq!(info.alpha_mode, vk::DisplayPlaneAlphaFlagsKHR::OPAQUE);
        assert_eq!(info.image_extent, vk::Extent2D { width: 1920, height: 1080 });
    }

    #[test]
    fn display_alpha_mode_and_surface_transform_selection() {
        assert_eq!(
            select_display_alpha_mode(
                vk::DisplayPlaneAlphaFlagsKHR::OPAQUE | vk::DisplayPlaneAlphaFlagsKHR::PER_PIXEL
            ),
            Some(vk::DisplayPlaneAlphaFlagsKHR::OPAQUE)
        );
        assert_eq!(
            select_display_alpha_mode(vk::DisplayPlaneAlphaFlagsKHR::GLOBAL),
            Some(vk::DisplayPlaneAlphaFlagsKHR::GLOBAL)
        );
        assert_eq!(
            select_display_alpha_mode(vk::DisplayPlaneAlphaFlagsKHR::PER_PIXEL_PREMULTIPLIED),
            Some(vk::DisplayPlaneAlphaFlagsKHR::PER_PIXEL_PREMULTIPLIED)
        );
        assert_eq!(select_display_alpha_mode(vk::DisplayPlaneAlphaFlagsKHR::empty()), None);

        // Prefers IDENTITY so compositor handles rotation uniformly across backends.
        assert_eq!(
            select_display_surface_transform(
                vk::SurfaceTransformFlagsKHR::IDENTITY | vk::SurfaceTransformFlagsKHR::ROTATE_90,
                SurfaceOrientation::Rotation90,
            ),
            vk::SurfaceTransformFlagsKHR::IDENTITY
        );
        // Falls back to requested rotation when IDENTITY is unsupported.
        assert_eq!(
            select_display_surface_transform(vk::SurfaceTransformFlagsKHR::ROTATE_270, SurfaceOrientation::Rotation270),
            vk::SurfaceTransformFlagsKHR::ROTATE_270
        );
    }

    #[test]
    fn drm_fourcc_mapping_and_dmabuf_vulkan_options_preparation() {
        assert_eq!(drm_fourcc_to_vk_format(DRM_FORMAT_XRGB8888), Some((vk::Format::B8G8R8A8_UNORM, false)));
        assert_eq!(drm_fourcc_to_vk_format(DRM_FORMAT_ARGB8888), Some((vk::Format::B8G8R8A8_UNORM, false)));
        assert_eq!(drm_fourcc_to_vk_format(DRM_FORMAT_XBGR8888), Some((vk::Format::R8G8B8A8_UNORM, true)));
        assert_eq!(drm_fourcc_to_vk_format(DRM_FORMAT_ABGR8888), Some((vk::Format::R8G8B8A8_UNORM, true)));
        assert_eq!(drm_fourcc_to_vk_format(0), None);

        assert_eq!(required_display_khr_instance_extensions(), vec![VK_KHR_DISPLAY_EXTENSION_NAME.to_string()]);
        assert_eq!(VULKAN_LIBRARY, "libvulkan.so.1");

        let mut base = VulkanOptions::default();
        base.vulkan_device_creation_options.device_extensions.push("VK_KHR_external_memory_fd".to_string());
        let opts = prepare_drm_dmabuf_vulkan_options(Some(base));
        assert!(!opts.vulkan_instance_creation_options.require_surface_extension);
        assert!(!opts.vulkan_device_creation_options.require_swapchain_extension);
        for ext in VULKAN_DRM_DMABUF_EXPORT_EXTENSIONS {
            assert_eq!(
                opts.vulkan_device_creation_options
                    .device_extensions
                    .iter()
                    .filter(|entry| entry.as_str() == ext)
                    .count(),
                1
            );
        }
    }

    #[test]
    fn vulkan_drm_output_options_defaults() {
        let opts = VulkanDrmOutputOptions::default();
        assert_eq!(opts.presentation_mode, VulkanDrmPresentationMode::Auto);
        assert_eq!(opts.drm_options, DrmOutputOptions::default());
        assert!(opts.vulkan_options.is_none());
        assert_eq!(opts.display_index, None);
    }
}
