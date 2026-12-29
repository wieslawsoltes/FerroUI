use super::vulkan_native_interop::{AndroidVulkanInterface, VkAndroidSurfaceCreateInfoKHR};
use crate::platform::skia_platform::SurfaceViewHandle;
use ferroui_platform_core::logging::{LogEventLevel, Logger};
use ferroui_graphics_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_geometry::PixelSize;
use ferroui_graphics_contracts::platform::INativePlatformHandleSurface;
use ferroui_vulkan::ash::{self, vk};
use ferroui_vulkan::{
    IVulkanInstance, IVulkanKhrSurfacePlatformSurface, IVulkanKhrSurfacePlatformSurfaceFactory,
    IVulkanPlatformGraphicsContext, VkGetInstanceProcAddressDelegate, VulkanError, VulkanOptions,
    VulkanPlatformGraphics, VulkanPlatformSpecificOptions,
};
use std::any::Any;
use std::ffi::CString;
use std::rc::Rc;
use std::sync::Arc;

/// The name the Vulkan loader of the system is opened by.
const VULKAN_LIBRARY: &str = "libvulkan.so";

/// The Vulkan rendering mode of the platform: the platform graphics of
/// Vulkan over the loader of the system, presenting to the native window of
/// the surface view through `VK_KHR_android_surface`.
pub(crate) struct VulkanSupport;

impl VulkanSupport {
    /// `vkGetInstanceProcAddr` of the loader of the system, which is opened
    /// here and stays open for as long as the lookup lives.
    fn vk_get_instance_proc_addr() -> Result<VkGetInstanceProcAddressDelegate, String> {
        // SAFETY: the library is the Vulkan loader, whose initialisation has
        // no preconditions.
        let entry = unsafe { ash::Entry::load_from(VULKAN_LIBRARY) }.map_err(|error| error.to_string())?;
        let entry = Arc::new(entry);
        Ok(Arc::new(move |instance: isize, name: &str| {
            let Ok(name) = CString::new(name) else { return 0 };
            // SAFETY: the name is a zero-terminated string, and the instance
            // is null or an instance of this loader.
            let address = unsafe {
                (entry.static_fn().get_instance_proc_addr)(vk::Handle::from_raw(instance as u64), name.as_ptr())
            };
            address.map_or(0, |address| address as usize as isize)
        }))
    }

    /// The platform graphics of Vulkan, or `None` when the system has no
    /// Vulkan loader, no instance with the surface extensions or no suitable
    /// device (each logged in the area `Vulkan`).
    pub fn try_initialize(options: Option<VulkanOptions>) -> Option<Arc<VulkanPlatformGraphics>> {
        // The reference finds the loader when its first entry point is
        // called, inside the creation of the instance, and logs the
        // exception there.
        let get_proc_address = match Self::vk_get_instance_proc_addr() {
            Ok(get_proc_address) => get_proc_address,
            Err(e) => {
                if let Some(logger) = Logger::try_get(LogEventLevel::Error, "Vulkan") {
                    logger.log_with_values(None, "Unable to initialize Vulkan rendering: {0}", &[&e]);
                }
                return None;
            }
        };

        let mut platform_options = VulkanPlatformSpecificOptions {
            required_instance_extensions: vec!["VK_KHR_android_surface".to_string()],
            get_proc_address_delegate: Some(get_proc_address),
            ..Default::default()
        };
        platform_options.set_khr_surface_factory(Arc::new(VulkanSurfaceFactory));

        VulkanPlatformGraphics::try_create(&options.unwrap_or_default(), platform_options)
    }

    fn create_android_surface(handle: isize, instance: &dyn IVulkanInstance) -> Result<u64, VulkanError> {
        if handle == 0 {
            panic!("Surface handle can't be 0x0 (Parameter 'handle')");
        }
        let vulkan_android = AndroidVulkanInterface::new(instance);
        let create_info = VkAndroidSurfaceCreateInfoKHR::default().window(handle as *mut vk::ANativeWindow);

        let (result, surface) = vulkan_android.vk_create_android_surface_khr(instance.handle(), &create_info);
        VulkanError::throw_on_error("vkCreateAndroidSurfaceKHR", result)?;
        Ok(surface)
    }
}

/// Turns the render surface of a top-level (the handle of the native window
/// of its surface view) into a surface Vulkan presents to.
pub(crate) struct VulkanSurfaceFactory;

/// The surface of a top-level as the native handle surface it is.
fn handle_surface(surface: &dyn IPlatformRenderSurface) -> Option<&SurfaceViewHandle> {
    surface.as_any().downcast_ref::<SurfaceViewHandle>()
}

impl IVulkanKhrSurfacePlatformSurfaceFactory for VulkanSurfaceFactory {
    fn can_render_to_surface(
        &self,
        _context: &dyn IVulkanPlatformGraphicsContext,
        surface: &Arc<dyn IPlatformRenderSurface>,
    ) -> bool {
        handle_surface(&**surface).is_some()
    }

    fn create_surface(
        &self,
        _context: &dyn IVulkanPlatformGraphicsContext,
        handle: &Arc<dyn IPlatformRenderSurface>,
    ) -> Rc<dyn IVulkanKhrSurfacePlatformSurface> {
        Rc::new(AndroidVulkanSurface::new(handle.clone()))
    }
}

struct AndroidVulkanSurface {
    handle: Arc<dyn IPlatformRenderSurface>,
}

impl AndroidVulkanSurface {
    fn new(handle: Arc<dyn IPlatformRenderSurface>) -> Self {
        Self { handle }
    }

    fn handle(&self) -> &SurfaceViewHandle {
        handle_surface(&*self.handle).expect("the factory creates the surface for a handle surface only")
    }
}

impl IPlatformRenderSurface for AndroidVulkanSurface {
    fn is_ready(&self) -> bool {
        self.handle.is_ready()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IVulkanKhrSurfacePlatformSurface for AndroidVulkanSurface {
    fn scaling(&self) -> f64 {
        INativePlatformHandleSurface::scaling(self.handle())
    }

    fn size(&self) -> PixelSize {
        INativePlatformHandleSurface::size(self.handle())
    }

    fn create_surface(&self, context: &dyn IVulkanPlatformGraphicsContext) -> u64 {
        // A reference to the native window is held for the time of the call
        // (the surface of Vulkan takes one of its own), so the UI thread may
        // release the surface view's reference meanwhile.
        let window = self.handle().native_window();
        let handle = window.as_ref().map_or(0, |window| window.handle());
        match VulkanSupport::create_android_surface(handle, &*context.instance()) {
            Ok(surface) => surface,
            Err(error) => panic!("{error}"),
        }
    }

    fn dispose(&self) {
        // No-op
    }
}

/// Shared-library filenames of Google VROOOM that must NEVER be bundled inside a retail
/// Android APK (`lib/<abi>/` or `jniLibs/<abi>/`): Android 12+ `untrusted_app` SELinux
/// policies reject `mmap`/`mprotect(PROT_EXEC)` (`execmem`) for anonymous JIT pages (#2487).
/// VROOOM on Android is supported exclusively as an AOSP `/vendor/lib64/hw/vulkan.vrooom.so`
/// SP-HAL on `userdebug` / Cuttlefish test images.
pub const FORBIDDEN_RETAIL_APK_VULKAN_LIBRARIES: [&str; 2] = ["vulkan.vrooom.so", "libvulkan_vrooom.so"];

/// Android 15+ 16 KB ELF page alignment requirement (`TARGET_BOOTS_16K`).
pub const ANDROID_SPHAL_PAGE_SIZE_16K: u64 = 16 * 1024;

/// Rejects any retail APK native-library entry that attempts to package Google VROOOM inside
/// an `untrusted_app` APK (#2487).
pub fn reject_retail_apk_vrooom_library(entry_path: &str) -> Result<(), String> {
    let filename = entry_path.rsplit(['/', '\\']).next().unwrap_or(entry_path);
    let lower = filename.to_ascii_lowercase();
    if FORBIDDEN_RETAIL_APK_VULKAN_LIBRARIES.iter().any(|forbidden| lower == *forbidden) {
        return Err(format!(
            "Refusing to package '{entry_path}' inside a retail Android APK: Android 12+ untrusted_app \
             SELinux policies deny execmem (PROT_EXEC) on anonymous JIT pages. Install Google VROOOM \
             only as an AOSP userdebug/Cuttlefish SP-HAL at /vendor/lib64/hw/vulkan.vrooom.so (#2487)."
        ));
    }
    Ok(())
}

/// Returns `true` iff `offset` satisfies Android 16 KB ELF segment/page alignment.
pub const fn is_android_sphal_16k_aligned(offset: u64) -> bool {
    offset % ANDROID_SPHAL_PAGE_SIZE_16K == 0
}

#[cfg(test)]
mod tests {
    // Not from the reference, which has no tests for this file.
    use super::*;

    #[test]
    fn the_loader_is_opened_by_the_name_of_the_reference() {
        assert_eq!(VULKAN_LIBRARY, "libvulkan.so");
    }

    #[test]
    fn retail_apk_guardrail_rejects_bundled_vrooom_and_allows_app_libraries() {
        assert!(reject_retail_apk_vrooom_library("lib/arm64-v8a/libferroui_app.so").is_ok());
        assert!(reject_retail_apk_vrooom_library("jniLibs/x86_64/libskia.so").is_ok());
        assert!(reject_retail_apk_vrooom_library("lib/arm64-v8a/vulkan.vrooom.so").is_err());
        assert!(reject_retail_apk_vrooom_library("jniLibs/x86_64/libvulkan_vrooom.so").is_err());
    }

    #[test]
    fn android_sphal_16k_alignment_check() {
        assert!(is_android_sphal_16k_aligned(0));
        assert!(is_android_sphal_16k_aligned(16384));
        assert!(is_android_sphal_16k_aligned(65536));
        assert!(!is_android_sphal_16k_aligned(4096));
    }
}
