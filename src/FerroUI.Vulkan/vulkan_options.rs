use crate::{IVulkanDevice, IVulkanInstance, IVulkanKhrSurfacePlatformSurfaceFactory, VulkanError};
use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

/// The address of an instance-level entry point of Vulkan by its name
/// (`vkGetInstanceProcAddr`): the instance, zero for the entry points that
/// need none, and the name; zero when there is no such entry point.
pub type VkGetInstanceProcAddressDelegate = Arc<dyn Fn(isize, &str) -> isize + Send + Sync>;

/// Creates a `VkSurfaceKHR` on an instance, for asking the physical devices
/// whether they can present. Zero stands for no surface: the devices are
/// not asked then. A failure is the failure of the creation of the device.
pub type VulkanDeviceCheckSurfaceFactory =
    Arc<dyn Fn(&Arc<dyn IVulkanInstance>) -> Result<u64, VulkanError> + Send + Sync>;

/// A version number of three parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version {
    pub major: i32,
    pub minor: i32,
    pub build: i32,
}

impl Version {
    pub const fn new(major: i32, minor: i32, build: i32) -> Self {
        Self { major, minor, build }
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.build)
    }
}

/// Policy controlling how `ferroui-vulkan` ranks and admits software Vulkan CPU ICDs
/// (such as Google VROOOM and Mesa Lavapipe) alongside hardware GPUs (#2483).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum VulkanSoftwareDriverPolicy {
    /// Prefer hardware GPUs (`DISCRETE_GPU`, `INTEGRATED_GPU`, `VIRTUAL_GPU`, `OTHER`) strictly
    /// above `CPU` software ICDs so `VK_ADD_DRIVER_FILES` never shadows a working hardware GPU.
    /// Fall back to software `CPU` adapters only when no hardware GPU is available.
    #[default]
    Auto,
    /// Prefer Google VROOOM (`VK_PHYSICAL_DEVICE_TYPE_CPU`, Driver ID 39 / device name match)
    /// over other software ICDs and hardware adapters.
    PreferVrooom,
    /// Prefer Mesa Lavapipe (`llvmpipe` / `lavapipe`, Driver ID 13) over other software ICDs
    /// and hardware adapters.
    PreferLavapipe,
    /// Reject all `VK_PHYSICAL_DEVICE_TYPE_CPU` adapters even if no hardware GPU is present.
    DisallowSoftware,
}

impl VulkanSoftwareDriverPolicy {
    /// Parses a policy token (`auto`, `vrooom`, `lavapipe` / `llvmpipe`, `disallow` / `none` / `hardware`).
    pub fn parse_token(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "auto" => Some(Self::Auto),
            "vrooom" | "google-vrooom" | "google_vrooom" => Some(Self::PreferVrooom),
            "lavapipe" | "llvmpipe" | "mesa" | "mesa-lavapipe" => Some(Self::PreferLavapipe),
            "disallow" | "none" | "hardware" | "hardware-only" | "hw" => Some(Self::DisallowSoftware),
            _ => None,
        }
    }

    /// Reads an optional `FERROUI_VULKAN_SOFTWARE_DRIVER` environment override.
    pub fn from_env() -> Option<Self> {
        let raw = std::env::var("FERROUI_VULKAN_SOFTWARE_DRIVER").ok()?;
        Self::parse_token(&raw)
    }
}

/// Identified software Vulkan CPU driver class for explicit ranking and qualification telemetry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum VulkanSoftwareDriverKind {
    /// Hardware or non-CPU physical device.
    #[default]
    None,
    /// Google VROOOM 64-bit Rust + Cranelift software Vulkan 1.4 ICD (`conformanceVersion = 0.0.0.0`).
    GoogleVrooom,
    /// Mesa Lavapipe / llvmpipe software Vulkan ICD (`VK_DRIVER_ID_MESA_LLVMPIPE = 13`).
    MesaLavapipe,
    /// Google SwiftShader software Vulkan ICD.
    SwiftShader,
    /// Any other `VK_PHYSICAL_DEVICE_TYPE_CPU` software implementation.
    OtherCpu,
}

/// Driver and qualification metadata observed for a selected Vulkan physical device.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct VulkanAdapterTelemetry {
    pub device_name: String,
    pub device_type: ash::vk::PhysicalDeviceType,
    pub driver_id: u32,
    pub api_version: u32,
    pub conformance_version: (u8, u8, u8, u8),
    pub software_driver: VulkanSoftwareDriverKind,
}

impl VulkanAdapterTelemetry {
    /// Returns `true` only for non-CPU physical devices; software ICDs are never hardware-qualified.
    pub const fn is_hardware_qualified(&self) -> bool {
        is_hardware_qualified(self.device_type)
    }

    /// Formats an explicit software telemetry tag (for example `[Software: Google VROOOM CPU 0.0.0.0]`),
    /// or `None` for hardware devices.
    pub fn software_telemetry_tag(&self) -> Option<String> {
        format_software_driver_telemetry(self.software_driver, self.conformance_version)
    }
}

/// Khronos `VK_DRIVER_ID_MESA_LLVMPIPE` (13).
pub const VK_DRIVER_ID_MESA_LLVMPIPE: u32 = 13;
/// Khronos `VK_DRIVER_ID_GOOGLE_SWIFTSHADER` (10).
pub const VK_DRIVER_ID_GOOGLE_SWIFTSHADER: u32 = 10;
/// Tentative Google VROOOM Vulkan Driver ID (pending Khronos merge).
pub const VK_DRIVER_ID_GOOGLE_VROOOM: u32 = 39;

/// Classifies a Vulkan physical device as a hardware device or specific software CPU ICD.
pub fn identify_software_driver(
    device_type: ash::vk::PhysicalDeviceType,
    device_name: &str,
    driver_id: u32,
) -> VulkanSoftwareDriverKind {
    if device_type != ash::vk::PhysicalDeviceType::CPU {
        return VulkanSoftwareDriverKind::None;
    }
    let lower = device_name.to_ascii_lowercase();
    if driver_id == VK_DRIVER_ID_GOOGLE_VROOOM || lower.contains("vrooom") {
        VulkanSoftwareDriverKind::GoogleVrooom
    } else if driver_id == VK_DRIVER_ID_MESA_LLVMPIPE || lower.contains("llvmpipe") || lower.contains("lavapipe") {
        VulkanSoftwareDriverKind::MesaLavapipe
    } else if driver_id == VK_DRIVER_ID_GOOGLE_SWIFTSHADER || lower.contains("swiftshader") {
        VulkanSoftwareDriverKind::SwiftShader
    } else {
        VulkanSoftwareDriverKind::OtherCpu
    }
}

/// Returns `true` iff the physical device type is eligible for hardware GPU qualification.
pub const fn is_hardware_qualified(device_type: ash::vk::PhysicalDeviceType) -> bool {
    !matches!(device_type, ash::vk::PhysicalDeviceType::CPU)
}

/// Formats an explicit qualification telemetry tag for software CPU ICDs, or `None` for hardware.
pub fn format_software_driver_telemetry(
    driver: VulkanSoftwareDriverKind,
    conformance_version: (u8, u8, u8, u8),
) -> Option<String> {
    let (maj, min, sub, pat) = conformance_version;
    match driver {
        VulkanSoftwareDriverKind::None => None,
        VulkanSoftwareDriverKind::GoogleVrooom => {
            Some(format!("[Software: Google VROOOM CPU {maj}.{min}.{sub}.{pat}]"))
        }
        VulkanSoftwareDriverKind::MesaLavapipe => {
            Some(format!("[Software: Mesa Lavapipe CPU {maj}.{min}.{sub}.{pat}]"))
        }
        VulkanSoftwareDriverKind::SwiftShader => {
            Some(format!("[Software: SwiftShader CPU {maj}.{min}.{sub}.{pat}]"))
        }
        VulkanSoftwareDriverKind::OtherCpu => {
            Some(format!("[Software: Vulkan CPU {maj}.{min}.{sub}.{pat}]"))
        }
    }
}

/// How an application wants Vulkan to be set up.
#[derive(Clone, Default)]
pub struct VulkanOptions {
    pub vulkan_instance_creation_options: VulkanInstanceCreationOptions,
    pub vulkan_device_creation_options: VulkanDeviceCreationOptions,
    /// A device of the application that every context renders with, in
    /// place of an instance and devices the platform graphics create.
    pub custom_shared_device: Option<Arc<dyn IVulkanDevice>>,
}

impl VulkanOptions {
    /// Sets the software Vulkan CPU driver selection policy on the device creation options.
    pub fn with_software_driver_policy(mut self, policy: VulkanSoftwareDriverPolicy) -> Self {
        self.vulkan_device_creation_options.software_driver_policy = policy;
        self
    }

    /// Returns the configured software Vulkan CPU driver selection policy.
    pub const fn software_driver_policy(&self) -> VulkanSoftwareDriverPolicy {
        self.vulkan_device_creation_options.software_driver_policy
    }
}

#[derive(Clone)]
pub struct VulkanInstanceCreationOptions {
    /// Replaces the way the platform finds the entry points of Vulkan.
    pub custom_get_proc_address_delegate: Option<VkGetInstanceProcAddressDelegate>,

    /// Sets the application name of the vulkan instance
    pub application_name: Option<String>,

    /// Specifies the vulkan api version to use
    pub vulkan_version: Version,

    /// Specifies additional extensions to enable if available on the instance
    pub instance_extensions: Vec<String>,

    /// Specifies layers to enable if available on the instance
    pub enabled_layers: Vec<String>,

    /// Enables the debug layer
    pub use_debug: bool,

    /// Requires and enables VK_KHR_surface on the created instance. Disable for offscreen-only
    /// rendering with drivers that don't expose the extension.
    pub require_surface_extension: bool,
}

impl Default for VulkanInstanceCreationOptions {
    fn default() -> Self {
        Self {
            custom_get_proc_address_delegate: None,
            application_name: None,
            vulkan_version: Version::new(1, 1, 0),
            instance_extensions: Vec::new(),
            enabled_layers: Vec::new(),
            use_debug: false,
            require_surface_extension: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VulkanDeviceCreationOptions {
    /// Specifies extensions to enable if available on the logical device
    pub device_extensions: Vec<String>,

    /// Selects the first suitable discrete gpu available
    pub prefer_discrete_gpu: bool,

    pub require_compute_bit: bool,

    /// Requires and enables VK_KHR_swapchain on the created device. Disable for offscreen-only
    /// rendering with drivers that don't expose the extension.
    pub require_swapchain_extension: bool,

    /// Controls ranking and admission of software Vulkan CPU ICDs (Google VROOOM, Mesa Lavapipe).
    pub software_driver_policy: VulkanSoftwareDriverPolicy,
}

impl Default for VulkanDeviceCreationOptions {
    fn default() -> Self {
        Self {
            device_extensions: Vec::new(),
            prefer_discrete_gpu: false,
            require_compute_bit: false,
            require_swapchain_extension: true,
            software_driver_policy: VulkanSoftwareDriverPolicy::Auto,
        }
    }
}

/// What a windowing platform adds to the options of the application.
#[derive(Clone, Default)]
pub struct VulkanPlatformSpecificOptions {
    /// The instance extensions the surfaces of the platform need.
    pub required_instance_extensions: Vec<String>,

    /// How the platform finds the entry points of Vulkan.
    pub get_proc_address_delegate: Option<VkGetInstanceProcAddressDelegate>,

    /// Creates a surface the physical devices are asked about: a device
    /// whose queues cannot present to it is not taken.
    pub device_check_surface_factory: Option<VulkanDeviceCheckSurfaceFactory>,

    /// The features every context of the platform has, by the type that
    /// names the feature. A value holds an `Arc` of that type (for
    /// `TypeId::of::<dyn IFoo>()` an `Arc<dyn IFoo>`).
    pub platform_features: HashMap<TypeId, Arc<dyn Any + Send + Sync>>,
}

impl VulkanPlatformSpecificOptions {
    /// Registers the factory of the surfaces of the platform among the
    /// platform features.
    pub fn set_khr_surface_factory(&mut self, factory: Arc<dyn IVulkanKhrSurfacePlatformSurfaceFactory>) {
        self.platform_features
            .insert(TypeId::of::<dyn IVulkanKhrSurfacePlatformSurfaceFactory>(), Arc::new(factory));
    }

    /// The factory of the surfaces of the platform, when one is registered.
    pub fn khr_surface_factory(&self) -> Option<Arc<dyn IVulkanKhrSurfacePlatformSurfaceFactory>> {
        khr_surface_factory_of(&self.platform_features)
    }
}

/// The factory of the surfaces of a platform among its platform features.
pub(crate) fn khr_surface_factory_of(
    platform_features: &HashMap<TypeId, Arc<dyn Any + Send + Sync>>,
) -> Option<Arc<dyn IVulkanKhrSurfacePlatformSurfaceFactory>> {
    platform_features
        .get(&TypeId::of::<dyn IVulkanKhrSurfacePlatformSurfaceFactory>())?
        .downcast_ref::<Arc<dyn IVulkanKhrSurfacePlatformSurfaceFactory>>()
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{IVulkanKhrSurfacePlatformSurface, IVulkanPlatformGraphicsContext};
    use ferroui_rendering_contracts::platform::surfaces::IPlatformRenderSurface;
    use std::rc::Rc;

    #[test]
    fn the_defaults_are_those_of_the_reference() {
        let options = VulkanOptions::default();
        let instance = &options.vulkan_instance_creation_options;
        assert!(instance.custom_get_proc_address_delegate.is_none());
        assert_eq!(instance.application_name, None);
        assert_eq!(instance.vulkan_version, Version::new(1, 1, 0));
        assert!(instance.instance_extensions.is_empty());
        assert!(instance.enabled_layers.is_empty());
        assert!(!instance.use_debug);
        assert!(instance.require_surface_extension);

        let device = &options.vulkan_device_creation_options;
        assert!(device.device_extensions.is_empty());
        assert!(!device.prefer_discrete_gpu);
        assert!(!device.require_compute_bit);
        assert!(device.require_swapchain_extension);

        assert!(options.custom_shared_device.is_none());

        let platform = VulkanPlatformSpecificOptions::default();
        assert!(platform.required_instance_extensions.is_empty());
        assert!(platform.get_proc_address_delegate.is_none());
        assert!(platform.device_check_surface_factory.is_none());
        assert!(platform.platform_features.is_empty());
        assert!(platform.khr_surface_factory().is_none());
    }

    #[test]
    fn a_version_prints_its_three_parts() {
        assert_eq!(Version::new(1, 1, 0).to_string(), "1.1.0");
    }

    struct Factory;

    impl IVulkanKhrSurfacePlatformSurfaceFactory for Factory {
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
            unreachable!()
        }
    }

    #[test]
    fn the_surface_factory_is_a_platform_feature() {
        let mut platform = VulkanPlatformSpecificOptions::default();
        let factory: Arc<dyn IVulkanKhrSurfacePlatformSurfaceFactory> = Arc::new(Factory);
        platform.set_khr_surface_factory(factory.clone());

        assert_eq!(platform.platform_features.len(), 1);
        let found = platform.khr_surface_factory().expect("the factory is registered");
        assert!(Arc::ptr_eq(&found, &factory));

        // The options are copied into the platform graphics: the copy has the feature too.
        let copy = platform.clone();
        assert!(Arc::ptr_eq(&copy.khr_surface_factory().unwrap(), &factory));
    }
}
