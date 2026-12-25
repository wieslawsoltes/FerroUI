use super::VulkanDevice;
use crate::unmanaged_interop::vulkan_global_api::fixed_name;
use crate::unmanaged_interop::{Utf8BufferArray, VulkanInstanceApi};
use crate::{
    identify_software_driver, IVulkanDevice, IVulkanInstance, VulkanAdapterTelemetry, VulkanDeviceCreationOptions,
    VulkanError, VulkanExternalObjectsFeature, VulkanPlatformSpecificOptions, VulkanResultExtensions,
    VulkanSoftwareDriverKind, VulkanSoftwareDriverPolicy,
};
use ash::vk;
use ferroui_base::logging::{LogEventLevel, Logger};
use std::sync::Arc;

const VK_KHR_SWAPCHAIN: &str = "VK_KHR_swapchain";

/// A physical device the framework can render with, and the queue family
/// it would use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DeviceInfo {
    pub physical_device: vk::PhysicalDevice,
    pub queue_family_index: u32,
    pub type_: vk::PhysicalDeviceType,
    pub extensions: Vec<String>,
    pub queue_count: u32,
    pub device_name: String,
    pub driver_id: u32,
    pub api_version: u32,
    pub conformance_version: (u8, u8, u8, u8),
}

impl DeviceInfo {
    pub(crate) fn software_driver(&self) -> VulkanSoftwareDriverKind {
        identify_software_driver(self.type_, &self.device_name, self.driver_id)
    }

    pub(crate) fn telemetry(&self) -> VulkanAdapterTelemetry {
        VulkanAdapterTelemetry {
            device_name: self.device_name.clone(),
            device_type: self.type_,
            driver_id: self.driver_id,
            api_version: self.api_version,
            conformance_version: self.conformance_version,
            software_driver: self.software_driver(),
        }
    }
}

/// Computes the deterministic selection rank for a candidate Vulkan physical device under
/// `prefer_discrete_gpu` and [`VulkanSoftwareDriverPolicy`], or `None` if rejected.
///
/// Invariants (machine-checked in `FerroLean`):
/// - Under [`VulkanSoftwareDriverPolicy::Auto`], every hardware/non-CPU device type strictly
///   outranks every `VK_PHYSICAL_DEVICE_TYPE_CPU` ICD so `VK_ADD_DRIVER_FILES` never shadows
///   a working hardware GPU.
/// - Under [`VulkanSoftwareDriverPolicy::DisallowSoftware`], `CPU` devices return `None`.
/// - Under [`VulkanSoftwareDriverPolicy::PreferVrooom`] / `PreferLavapipe`, the named software
///   CPU ICD receives the highest rank (`600`), outranking other CPU ICDs and hardware GPUs.
pub fn rank_physical_device(
    device_type: vk::PhysicalDeviceType,
    driver_kind: VulkanSoftwareDriverKind,
    prefer_discrete_gpu: bool,
    policy: VulkanSoftwareDriverPolicy,
) -> Option<i32> {
    if device_type == vk::PhysicalDeviceType::CPU {
        return match policy {
            VulkanSoftwareDriverPolicy::DisallowSoftware => None,
            VulkanSoftwareDriverPolicy::Auto => Some(match driver_kind {
                VulkanSoftwareDriverKind::GoogleVrooom => 60,
                VulkanSoftwareDriverKind::MesaLavapipe => 55,
                VulkanSoftwareDriverKind::SwiftShader => 52,
                VulkanSoftwareDriverKind::OtherCpu | VulkanSoftwareDriverKind::None => 50,
            }),
            VulkanSoftwareDriverPolicy::PreferVrooom => Some(match driver_kind {
                VulkanSoftwareDriverKind::GoogleVrooom => 600,
                VulkanSoftwareDriverKind::MesaLavapipe => 450,
                VulkanSoftwareDriverKind::SwiftShader => 440,
                VulkanSoftwareDriverKind::OtherCpu | VulkanSoftwareDriverKind::None => 430,
            }),
            VulkanSoftwareDriverPolicy::PreferLavapipe => Some(match driver_kind {
                VulkanSoftwareDriverKind::MesaLavapipe => 600,
                VulkanSoftwareDriverKind::GoogleVrooom => 450,
                VulkanSoftwareDriverKind::SwiftShader => 440,
                VulkanSoftwareDriverKind::OtherCpu | VulkanSoftwareDriverKind::None => 430,
            }),
        };
    }

    let hw_rank = match device_type {
        vk::PhysicalDeviceType::DISCRETE_GPU => {
            if prefer_discrete_gpu {
                400
            } else {
                300
            }
        }
        vk::PhysicalDeviceType::INTEGRATED_GPU => 300,
        vk::PhysicalDeviceType::VIRTUAL_GPU => 200,
        vk::PhysicalDeviceType::OTHER => 150,
        _ => 100,
    };
    Some(hw_rank)
}

impl VulkanDevice {
    /// Creates a device on the best suitable physical device of the
    /// instance according to `prefer_discrete_gpu` and `software_driver_policy`
    /// (ranking hardware GPUs strictly above CPU software ICDs under `Auto`),
    /// with all queues of the first queue family that has the required
    /// capabilities and can present to the surface the platform probes
    /// with.
    pub fn create(
        instance: Arc<dyn IVulkanInstance>,
        options: &VulkanDeviceCreationOptions,
        platform_options: &VulkanPlatformSpecificOptions,
    ) -> Result<Arc<dyn IVulkanDevice>, VulkanError> {
        let api = VulkanInstanceApi::new(instance.clone());
        let vk_instance: vk::Instance = vk::Handle::from_raw(instance.handle() as u64);
        let devices = api.enumerate_physical_devices(vk_instance).throw_on_error("vkEnumeratePhysicalDevices")?;

        if devices.is_empty() {
            return Err(VulkanError::new("No devices found"));
        }

        let surface_for_probe_ptr =
            platform_options.device_check_surface_factory.as_ref().map(|factory| factory(&instance)).transpose()?;
        let surface_for_probe: Option<vk::SurfaceKHR> =
            surface_for_probe_ptr.filter(|surface| *surface != 0).map(vk::Handle::from_raw);

        let effective_policy = match options.software_driver_policy {
            VulkanSoftwareDriverPolicy::Auto => {
                VulkanSoftwareDriverPolicy::from_env().unwrap_or(VulkanSoftwareDriverPolicy::Auto)
            }
            explicit => explicit,
        };

        let failure = std::cell::RefCell::new(None);
        let compatible_device = select_device_with_policy(
            devices.iter().map(|device| match Self::check_device(&api, *device, options, surface_for_probe) {
                Ok(info) => info,
                Err(error) => {
                    failure.borrow_mut().get_or_insert(error);
                    None
                }
            }),
            options.prefer_discrete_gpu,
            effective_policy,
            || failure.borrow().is_some(),
        );
        if let Some(failure) = failure.into_inner() {
            return Err(failure);
        }

        let dev = compatible_device.ok_or_else(|| VulkanError::new("No compatible devices found"))?;
        let telemetry = dev.telemetry();
        if let Some(tag) = telemetry.software_telemetry_tag() {
            if let Some(logger) = Logger::try_get(LogEventLevel::Information, "Vulkan") {
                logger.log(
                    None,
                    &format!(
                        "Selected software Vulkan CPU device '{}' {} (not hardware-qualified).",
                        telemetry.device_name, tag
                    ),
                );
            }
        }

        let queue_priorities = vec![1f32; dev.queue_count as usize];

        let queue_create_infos = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(dev.queue_family_index)
            .queue_priorities(&queue_priorities)];

        // The import of DMA-BUF frames is optional and off by default (#575): each extension is
        // enabled only where the device has it, as the extensions of the options are.
        // Request VK_KHR_driver_properties whenever advertised so Skia Graphite can apply
        // GPU-specific driver workarounds cleanly (#2403).
        let mut asked_extensions: Vec<String> = options.device_extensions.clone();
        asked_extensions.push("VK_KHR_driver_properties".to_owned());
        #[cfg(target_os = "linux")]
        if crate::dma_buf::dma_buf_switched_on() {
            asked_extensions.extend(crate::dma_buf::DMA_BUF_DEVICE_EXTENSIONS.iter().map(|name| (*name).to_owned()));
        }
        #[cfg(target_os = "android")]
        {
            asked_extensions.extend(
                crate::android_hardware_buffer::AHB_DEVICE_EXTENSIONS.iter().map(|name| (*name).to_owned()),
            );
        }
        let enabled_extensions = device_extensions(
            &asked_extensions,
            VulkanExternalObjectsFeature::required_device_extensions(),
            &dev.extensions,
            options.require_swapchain_extension,
        );

        let p_enabled_extensions = Utf8BufferArray::new(&enabled_extensions);
        let create_info = vk::DeviceCreateInfo::default()
            .queue_create_infos(&queue_create_infos)
            .enabled_extension_names(p_enabled_extensions.as_slice());

        let created_device = api.create_device(dev.physical_device, &create_info).throw_on_error("vkCreateDevice")?;

        let created_queue = api.get_device_queue(created_device, dev.queue_family_index, 0);

        Ok(VulkanDevice::new(
            api,
            created_device,
            dev.physical_device,
            created_queue,
            dev.queue_family_index,
            enabled_extensions,
            telemetry,
        ))
    }

    fn get_device_extensions(instance: &VulkanInstanceApi, physical_device: vk::PhysicalDevice) -> Vec<String> {
        // A failure of the enumeration is a device without extensions, as in
        // the reference, which does not read the result.
        instance
            .enumerate_device_extension_properties(physical_device)
            .unwrap_or_default()
            .iter()
            .map(|properties| fixed_name(&properties.extension_name))
            .collect()
    }

    fn query_driver_properties(
        instance: &VulkanInstanceApi,
        physical_device: vk::PhysicalDevice,
        api_version: u32,
        supported_extensions: &[String],
    ) -> (u32, (u8, u8, u8, u8)) {
        let supports_driver_props = api_version >= vk::make_api_version(0, 1, 2, 0)
            || supported_extensions.iter().any(|ext| ext == "VK_KHR_driver_properties");
        if !supports_driver_props {
            return (0, (0, 0, 0, 0));
        }
        let raw_instance = instance.instance();
        if raw_instance.get_instance_proc_address(raw_instance.handle(), "vkGetPhysicalDeviceProperties2") == 0 {
            return (0, (0, 0, 0, 0));
        }
        let mut driver_props = vk::PhysicalDeviceDriverProperties::default();
        let mut props2 = vk::PhysicalDeviceProperties2::default().push_next(&mut driver_props);
        instance.get_physical_device_properties2(physical_device, &mut props2);
        let c = driver_props.conformance_version;
        (driver_props.driver_id.as_raw() as u32, (c.major, c.minor, c.subminor, c.patch))
    }

    fn check_device(
        instance: &VulkanInstanceApi,
        physical_device: vk::PhysicalDevice,
        options: &VulkanDeviceCreationOptions,
        surface: Option<vk::SurfaceKHR>,
    ) -> Result<Option<DeviceInfo>, VulkanError> {
        let properties = instance.get_physical_device_properties(physical_device);
        let device_name = fixed_name(&properties.device_name);

        let supported_extensions = Self::get_device_extensions(instance, physical_device);
        if options.require_swapchain_extension && !supported_extensions.iter().any(|name| name == VK_KHR_SWAPCHAIN) {
            return Ok(None);
        }

        let family_properties = instance.get_physical_device_queue_family_properties(physical_device);
        let family = select_queue_family(&family_properties, options.require_compute_bit, |c| match surface {
            Some(surface) => instance
                .get_physical_device_surface_support_khr(physical_device, c, surface)
                .throw_on_error("vkGetPhysicalDeviceSurfaceSupportKHR"),
            None => Ok(true),
        })?;

        let Some(c) = family else {
            return Ok(None);
        };
        let (driver_id, conformance_version) =
            Self::query_driver_properties(instance, physical_device, properties.api_version, &supported_extensions);

        Ok(Some(DeviceInfo {
            physical_device,
            extensions: supported_extensions,
            type_: properties.device_type,
            queue_family_index: c,
            queue_count: family_properties[c as usize].queue_count,
            device_name,
            driver_id,
            api_version: properties.api_version,
            conformance_version,
        }))
    }
}

/// The first queue family that has graphics (and compute, when required)
/// and that `supports_surface`.
pub(crate) fn select_queue_family(
    family_properties: &[vk::QueueFamilyProperties],
    require_compute_bit: bool,
    mut supports_surface: impl FnMut(u32) -> Result<bool, VulkanError>,
) -> Result<Option<u32>, VulkanError> {
    let mut required_flags = vk::QueueFlags::GRAPHICS;
    if require_compute_bit {
        required_flags |= vk::QueueFlags::COMPUTE;
    }

    for (c, family) in family_properties.iter().enumerate() {
        if (family.queue_flags & required_flags) != required_flags {
            continue;
        }
        if !supports_surface(c as u32)? {
            continue;
        }
        return Ok(Some(c as u32));
    }

    Ok(None)
}

/// Selects the highest-ranked compatible physical device under
/// [`VulkanSoftwareDriverPolicy::Auto`].
#[allow(dead_code)]
pub(crate) fn select_device(
    devices: impl Iterator<Item = Option<DeviceInfo>>,
    prefer_discrete_gpu: bool,
    stop: impl Fn() -> bool,
) -> Option<DeviceInfo> {
    select_device_with_policy(devices, prefer_discrete_gpu, VulkanSoftwareDriverPolicy::Auto, stop)
}

/// Selects the highest-ranked compatible physical device under the given
/// `prefer_discrete_gpu` and [`VulkanSoftwareDriverPolicy`], preserving enumeration order
/// among equal-ranked candidates and stopping immediately if `stop()` becomes true.
pub(crate) fn select_device_with_policy(
    devices: impl Iterator<Item = Option<DeviceInfo>>,
    prefer_discrete_gpu: bool,
    policy: VulkanSoftwareDriverPolicy,
    stop: impl Fn() -> bool,
) -> Option<DeviceInfo> {
    let mut best: Option<(i32, DeviceInfo)> = None;
    for info in devices {
        if stop() {
            break;
        }
        let Some(info) = info else {
            continue;
        };
        let Some(rank) = rank_physical_device(info.type_, info.software_driver(), prefer_discrete_gpu, policy) else {
            continue;
        };
        if best.as_ref().is_none_or(|(best_rank, _)| rank > *best_rank) {
            best = Some((rank, info));
        }
    }

    best.map(|(_, info)| info)
}

/// The device extensions to enable: those the options and the external
/// objects feature ask for that the device has, each once, and the swap
/// chain extension when it is required.
pub(crate) fn device_extensions(
    options_extensions: &[String],
    external_objects_extensions: &[&str],
    supported_extensions: &[String],
    require_swapchain_extension: bool,
) -> Vec<String> {
    let mut enabled_extensions: Vec<String> = Vec::new();
    let asked = options_extensions.iter().map(String::as_str).chain(external_objects_extensions.iter().copied());
    for name in asked {
        if supported_extensions.iter().any(|supported| supported == name)
            && !enabled_extensions.iter().any(|enabled| enabled == name)
        {
            enabled_extensions.push(name.to_string());
        }
    }
    if require_swapchain_extension && !enabled_extensions.iter().any(|enabled| enabled == VK_KHR_SWAPCHAIN) {
        enabled_extensions.push(VK_KHR_SWAPCHAIN.to_string());
    }
    enabled_extensions
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        format_software_driver_telemetry, is_hardware_qualified, VK_DRIVER_ID_GOOGLE_VROOOM, VK_DRIVER_ID_MESA_LLVMPIPE,
    };

    fn family(flags: vk::QueueFlags, count: u32) -> vk::QueueFamilyProperties {
        vk::QueueFamilyProperties { queue_flags: flags, queue_count: count, ..Default::default() }
    }

    fn named_info(
        id: u64,
        type_: vk::PhysicalDeviceType,
        device_name: &str,
        driver_id: u32,
    ) -> Option<DeviceInfo> {
        Some(DeviceInfo {
            physical_device: vk::Handle::from_raw(id),
            queue_family_index: 0,
            type_,
            extensions: Vec::new(),
            queue_count: 1,
            device_name: device_name.to_string(),
            driver_id,
            api_version: vk::make_api_version(0, 1, 4, 0),
            conformance_version: (0, 0, 0, 0),
        })
    }

    fn info(id: u64, type_: vk::PhysicalDeviceType) -> Option<DeviceInfo> {
        named_info(id, type_, "", 0)
    }

    fn id(info: Option<DeviceInfo>) -> Option<u64> {
        info.map(|info| vk::Handle::as_raw(info.physical_device))
    }

    #[test]
    fn the_first_family_with_graphics_is_taken() {
        let families = [
            family(vk::QueueFlags::TRANSFER, 1),
            family(vk::QueueFlags::GRAPHICS | vk::QueueFlags::TRANSFER, 4),
            family(vk::QueueFlags::GRAPHICS | vk::QueueFlags::COMPUTE, 2),
        ];
        assert_eq!(select_queue_family(&families, false, |_| Ok(true)).unwrap(), Some(1));
        assert_eq!(select_queue_family(&families, true, |_| Ok(true)).unwrap(), Some(2));
        assert_eq!(select_queue_family(&families[..1], false, |_| Ok(true)).unwrap(), None);
    }

    #[test]
    fn a_family_that_cannot_present_is_passed_over() {
        let families = [family(vk::QueueFlags::GRAPHICS, 1), family(vk::QueueFlags::GRAPHICS, 1)];
        let mut asked = Vec::new();
        let chosen = select_queue_family(&families, false, |c| {
            asked.push(c);
            Ok(c == 1)
        })
        .unwrap();
        assert_eq!(chosen, Some(1));
        assert_eq!(asked, [0, 1]);
        assert_eq!(select_queue_family(&families, false, |_| Ok(false)).unwrap(), None);
    }

    #[test]
    fn a_failure_of_the_surface_query_is_the_failure_of_the_check() {
        let families = [family(vk::QueueFlags::GRAPHICS, 1)];
        let error =
            select_queue_family(&families, false, |_| Err(VulkanError::new("lost"))).unwrap_err();
        assert_eq!(error.message(), "lost");
    }

    #[test]
    fn hardware_gpu_strictly_outranks_cpu_even_when_cpu_is_listed_first() {
        // Guards against VK_ADD_DRIVER_FILES placing a CPU ICD ahead of a hardware GPU (#2483).
        let devices = [
            None,
            named_info(2, vk::PhysicalDeviceType::CPU, "Google VROOOM", VK_DRIVER_ID_GOOGLE_VROOOM),
            named_info(3, vk::PhysicalDeviceType::DISCRETE_GPU, "RTX", 0),
        ];
        assert_eq!(id(select_device(devices.clone().into_iter(), false, || false)), Some(3));
        assert_eq!(id(select_device(devices.into_iter(), true, || false)), Some(3));

        let integrated_after_cpu = [
            named_info(1, vk::PhysicalDeviceType::CPU, "llvmpipe (LLVM 20.1.2)", VK_DRIVER_ID_MESA_LLVMPIPE),
            named_info(2, vk::PhysicalDeviceType::INTEGRATED_GPU, "Intel Iris", 0),
        ];
        assert_eq!(id(select_device(integrated_after_cpu.into_iter(), false, || false)), Some(2));
    }

    #[test]
    fn software_driver_policy_selects_or_disallows_cpu_icds_explicitly() {
        let mixed = || {
            [
                named_info(1, vk::PhysicalDeviceType::DISCRETE_GPU, "Hardware GPU", 0),
                named_info(2, vk::PhysicalDeviceType::CPU, "llvmpipe (LLVM 20.1.2)", VK_DRIVER_ID_MESA_LLVMPIPE),
                named_info(3, vk::PhysicalDeviceType::CPU, "Google VROOOM", VK_DRIVER_ID_GOOGLE_VROOOM),
            ]
            .into_iter()
        };
        assert_eq!(
            id(select_device_with_policy(mixed(), false, VulkanSoftwareDriverPolicy::Auto, || false)),
            Some(1)
        );
        assert_eq!(
            id(select_device_with_policy(mixed(), false, VulkanSoftwareDriverPolicy::PreferVrooom, || false)),
            Some(3)
        );
        assert_eq!(
            id(select_device_with_policy(mixed(), false, VulkanSoftwareDriverPolicy::PreferLavapipe, || false)),
            Some(2)
        );

        let cpu_only = || {
            [
                named_info(2, vk::PhysicalDeviceType::CPU, "llvmpipe (LLVM 20.1.2)", VK_DRIVER_ID_MESA_LLVMPIPE),
                named_info(3, vk::PhysicalDeviceType::CPU, "Google VROOOM", VK_DRIVER_ID_GOOGLE_VROOOM),
            ]
            .into_iter()
        };
        assert_eq!(
            id(select_device_with_policy(cpu_only(), false, VulkanSoftwareDriverPolicy::DisallowSoftware, || false)),
            None
        );
        assert_eq!(
            id(select_device_with_policy(cpu_only(), false, VulkanSoftwareDriverPolicy::PreferVrooom, || false)),
            Some(3)
        );
        assert_eq!(
            id(select_device_with_policy(cpu_only(), false, VulkanSoftwareDriverPolicy::PreferLavapipe, || false)),
            Some(2)
        );
    }

    #[test]
    fn software_telemetry_is_explicit_and_never_hardware_qualified() {
        assert!(!is_hardware_qualified(vk::PhysicalDeviceType::CPU));
        assert!(is_hardware_qualified(vk::PhysicalDeviceType::DISCRETE_GPU));
        assert!(is_hardware_qualified(vk::PhysicalDeviceType::INTEGRATED_GPU));
        assert_eq!(
            format_software_driver_telemetry(VulkanSoftwareDriverKind::GoogleVrooom, (0, 0, 0, 0)),
            Some("[Software: Google VROOOM CPU 0.0.0.0]".to_string())
        );
        assert_eq!(
            format_software_driver_telemetry(VulkanSoftwareDriverKind::MesaLavapipe, (1, 3, 0, 0)),
            Some("[Software: Mesa Lavapipe CPU 1.3.0.0]".to_string())
        );
        assert_eq!(format_software_driver_telemetry(VulkanSoftwareDriverKind::None, (1, 4, 0, 0)), None);
    }

    #[test]
    fn a_discrete_device_is_preferred_when_asked_for() {
        let devices = || {
            [
                info(1, vk::PhysicalDeviceType::INTEGRATED_GPU),
                info(2, vk::PhysicalDeviceType::DISCRETE_GPU),
                info(3, vk::PhysicalDeviceType::DISCRETE_GPU),
            ]
            .into_iter()
        };
        assert_eq!(id(select_device(devices(), true, || false)), Some(2));
        assert_eq!(id(select_device(devices(), false, || false)), Some(1));
        // Without a discrete one the first compatible one stays.
        let devices = [info(1, vk::PhysicalDeviceType::INTEGRATED_GPU), info(2, vk::PhysicalDeviceType::CPU)];
        assert_eq!(id(select_device(devices.into_iter(), true, || false)), Some(1));
    }

    #[test]
    fn no_compatible_device_is_none() {
        assert_eq!(select_device([None, None].into_iter(), true, || false), None);
        assert_eq!(select_device(std::iter::empty(), false, || false), None);
    }

    #[test]
    fn asked_extensions_are_enabled_when_the_device_has_them() {
        let supported: Vec<String> =
            ["VK_KHR_swapchain", "VK_KHR_external_memory", "VK_B", "VK_KHR_dedicated_allocation"]
                .iter()
                .map(|s| s.to_string())
                .collect();
        let options = vec!["VK_A".to_string(), "VK_B".to_string(), "VK_B".to_string()];
        let external = ["VK_KHR_external_memory", "VK_KHR_external_semaphore", "VK_KHR_dedicated_allocation"];
        assert_eq!(
            device_extensions(&options, &external, &supported, true),
            ["VK_B", "VK_KHR_external_memory", "VK_KHR_dedicated_allocation", "VK_KHR_swapchain"]
        );
        assert_eq!(
            device_extensions(&options, &external, &supported, false),
            ["VK_B", "VK_KHR_external_memory", "VK_KHR_dedicated_allocation"]
        );
    }

    #[test]
    fn the_swap_chain_extension_is_enabled_once() {
        let supported = vec!["VK_KHR_swapchain".to_string()];
        let options = vec!["VK_KHR_swapchain".to_string()];
        assert_eq!(device_extensions(&options, &[], &supported, true), ["VK_KHR_swapchain"]);
        // Required and not reported: asked of the device anyway, which then refuses.
        assert_eq!(device_extensions(&[], &[], &[], true), ["VK_KHR_swapchain"]);
    }
}
