//! Android `AHardwareBuffer` external-memory import into a Vulkan device (`#1754`, `#1759`).
//!
//! Imports an `AHardwareBuffer*` (`VK_ANDROID_external_memory_android_hardware_buffer`) as a
//! dedicated `VkImage` + `VkDeviceMemory` in the foreign queue family so Skia Ganesh Vulkan
//! and Skia Graphite Vulkan can borrow and sample WebView2 / media GPU frames without readback.
//!
//! Retired images wait for the graphics queue's next submitted fence before destroying their
//! `VkImage` and freeing their `VkDeviceMemory`, matching [`crate::dma_buf::VulkanDmaBufImporter`].

use crate::IVulkanPlatformGraphicsContext;
use ash::vk::{self, Handle};
use std::ffi::{c_void, CStr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Device extensions required for zero-copy `AHardwareBuffer` Vulkan import.
/// Requested optionally during `VulkanDevice::create` on Android so devices without them keep working.
pub const AHB_DEVICE_EXTENSIONS: [&str; 5] = [
    "VK_ANDROID_external_memory_android_hardware_buffer",
    "VK_KHR_external_memory",
    "VK_KHR_dedicated_allocation",
    "VK_KHR_sampler_ycbcr_conversion",
    "VK_EXT_queue_family_foreign",
];

/// Required device extension for single-plane RGBA/BGRA `AHardwareBuffer` import.
/// `VK_KHR_external_memory` and `VK_KHR_dedicated_allocation` are core in Vulkan 1.1 on Android,
/// and `VK_EXT_queue_family_foreign` is optional (falling back to core `VK_QUEUE_FAMILY_EXTERNAL`).
const REQUIRED_AHB_EXTENSION: &str = "VK_ANDROID_external_memory_android_hardware_buffer";

struct AhbAllocation {
    api: ash::Device,
    image: vk::Image,
    memory: vk::DeviceMemory,
}

impl Drop for AhbAllocation {
    fn drop(&mut self) {
        // SAFETY: the importer only drops an allocation once the queue fence retires it.
        unsafe {
            self.api.destroy_image(self.image, None);
            self.api.free_memory(self.memory, None);
        }
    }
}

#[derive(Default)]
struct Retired {
    images: Mutex<Vec<AhbAllocation>>,
    closed: AtomicBool,
}

/// An imported `AHardwareBuffer` as a `VkImage` of the device.
///
/// When the last owner drops, the underlying Vulkan image and memory wait in the importer until
/// the queue has finished everything submitted after the renderer's next flush.
pub struct VulkanAhbImage {
    allocation: Option<AhbAllocation>,
    allocation_size: u64,
    format: vk::Format,
    size: (u32, u32),
    retired: Arc<Retired>,
}

impl VulkanAhbImage {
    pub fn image(&self) -> vk::Image {
        self.allocation.as_ref().expect("image alive until drop").image
    }

    pub fn memory(&self) -> vk::DeviceMemory {
        self.allocation.as_ref().expect("image alive until drop").memory
    }

    pub fn allocation_size(&self) -> u64 {
        self.allocation_size
    }

    pub fn format(&self) -> vk::Format {
        self.format
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }
}

impl Drop for VulkanAhbImage {
    fn drop(&mut self) {
        let Some(allocation) = self.allocation.take() else {
            return;
        };
        if self.retired.closed.load(Ordering::Acquire) {
            std::mem::forget(allocation);
            return;
        }
        self.retired.images.lock().unwrap_or_else(|e| e.into_inner()).push(allocation);
    }
}

struct Waiting {
    allocation: AhbAllocation,
    at_flush: u64,
    fence: Option<vk::Fence>,
}

/// Imports Android `AHardwareBuffer*` frames into the Vulkan device of a graphics context.
pub struct VulkanAhbImporter {
    context: std::rc::Rc<dyn IVulkanPlatformGraphicsContext>,
    api: ash::Device,
    get_ahb_properties: vk::PFN_vkGetAndroidHardwareBufferPropertiesANDROID,
    uuid: Vec<u8>,
    use_foreign_queue_family: bool,
    retired: Arc<Retired>,
    waiting: Mutex<Vec<Waiting>>,
}

impl VulkanAhbImporter {
    /// Creates an importer when the Vulkan device has `VK_ANDROID_external_memory_android_hardware_buffer`
    /// enabled and resolves `vkGetAndroidHardwareBufferPropertiesANDROID`.
    pub fn new(context: std::rc::Rc<dyn IVulkanPlatformGraphicsContext>) -> Option<Self> {
        let device = context.device();
        let enabled = device.enabled_extensions();
        if !enabled.iter().any(|found| found == REQUIRED_AHB_EXTENSION) {
            if let Some(log) =
                ferroui_base::logging::Logger::try_get(ferroui_base::logging::LogEventLevel::Warning, "Vulkan")
            {
                let count = enabled.len();
                log.log_with_values(
                    None,
                    "VulkanAhbImporter unavailable: missing VK_ANDROID_external_memory_android_hardware_buffer (enabled={Count})",
                    &[&count],
                );
            }
            return None;
        }
        let use_foreign_queue_family = enabled.iter().any(|found| found == "VK_EXT_queue_family_foreign");
        let instance = device.instance();
        let (instance_handle, device_handle) = (instance.handle(), device.handle());
        let physical = vk::PhysicalDevice::from_raw(device.physical_device_handle() as u64);
        let device_proc = |name: &str| instance.get_device_proc_address(device_handle, name) as *const c_void;
        let instance_proc = |name: &str| instance.get_instance_proc_address(instance_handle, name) as *const c_void;
        let ahb_props_proc = device_proc("vkGetAndroidHardwareBufferPropertiesANDROID");
        let mut id_props_proc = instance_proc("vkGetPhysicalDeviceProperties2");
        if id_props_proc.is_null() {
            id_props_proc = instance_proc("vkGetPhysicalDeviceProperties2KHR");
        }
        if ahb_props_proc.is_null() || id_props_proc.is_null() {
            if let Some(log) =
                ferroui_base::logging::Logger::try_get(ferroui_base::logging::LogEventLevel::Warning, "Vulkan")
            {
                let has_ahb_fn = !ahb_props_proc.is_null();
                let has_props_fn = !id_props_proc.is_null();
                log.log_with_values(
                    None,
                    "VulkanAhbImporter unavailable: missing proc (ahb={HasAhb}, props2={HasProps})",
                    &[&has_ahb_fn, &has_props_fn],
                );
            }
            return None;
        }
        // SAFETY: non-null entry points resolved for this instance/device with exact Vulkan signatures.
        let (get_ahb_properties, get_properties) = unsafe {
            (
                std::mem::transmute::<*const c_void, vk::PFN_vkGetAndroidHardwareBufferPropertiesANDROID>(
                    ahb_props_proc,
                ),
                std::mem::transmute::<*const c_void, vk::PFN_vkGetPhysicalDeviceProperties2>(id_props_proc),
            )
        };
        let mut id = vk::PhysicalDeviceIDProperties::default();
        {
            let mut properties = vk::PhysicalDeviceProperties2::default().push_next(&mut id);
            // SAFETY: valid physical device handle and writable output structure.
            unsafe { get_properties(physical, &mut properties) };
        }
        // SAFETY: device entry points resolved from the instance that owns `device_handle`.
        let api = unsafe {
            ash::Device::load_with(
                |name: &CStr| {
                    name.to_str().map_or(std::ptr::null(), |name| {
                        instance.get_device_proc_address(device_handle, name) as *const c_void
                    })
                },
                vk::Device::from_raw(device_handle as u64),
            )
        };
        Some(Self {
            context,
            api,
            get_ahb_properties,
            uuid: id.device_uuid.to_vec(),
            use_foreign_queue_family,
            retired: Arc::new(Retired::default()),
            waiting: Mutex::new(Vec::new()),
        })
    }

    pub fn device_uuid(&self) -> &[u8] {
        &self.uuid
    }

    /// Queue family index representing the external `AHardwareBuffer` producer when wrapping the
    /// imported `VkImage`: `VK_QUEUE_FAMILY_FOREIGN_EXT` if `VK_EXT_queue_family_foreign` is
    /// enabled on the device, otherwise Vulkan 1.1 core `VK_QUEUE_FAMILY_EXTERNAL`.
    pub fn external_queue_family_index(&self) -> u32 {
        if self.use_foreign_queue_family {
            vk::QUEUE_FAMILY_FOREIGN_EXT
        } else {
            vk::QUEUE_FAMILY_EXTERNAL
        }
    }

    /// Imports an `AHardwareBuffer*` as a sampled `VkImage` of `(width, height)`.
    ///
    /// # Safety
    /// `buffer` must be a valid, non-null `AHardwareBuffer*` whose reference count stays non-zero
    /// until the returned [`VulkanAhbImage`] (and its Vulkan device memory) is retired.
    pub unsafe fn import(
        &self,
        buffer: *const c_void,
        (width, height): (u32, u32),
    ) -> Result<Arc<VulkanAhbImage>, String> {
        if buffer.is_null() {
            return Err("AHardwareBuffer pointer must not be null".to_owned());
        }
        if width == 0 || height == 0 {
            return Err("AHardwareBuffer dimensions must be positive".to_owned());
        }
        let api = &self.api;
        let failed = |what: &str, error: vk::Result| format!("{what} failed: {error:?}");

        let mut format_props = vk::AndroidHardwareBufferFormatPropertiesANDROID::default();
        let (allocation_size, memory_type_bits) = {
            let mut ahb_props = vk::AndroidHardwareBufferPropertiesANDROID::default().push_next(&mut format_props);
            // SAFETY: `buffer` is a valid `AHardwareBuffer*` for the duration of the call.
            unsafe {
                (self.get_ahb_properties)(api.handle(), buffer as *const vk::AHardwareBuffer, &mut ahb_props)
                    .result()
                    .map_err(|error| failed("vkGetAndroidHardwareBufferPropertiesANDROID", error))?;
            }
            (ahb_props.allocation_size, ahb_props.memory_type_bits)
        };
        let format = match format_props.format {
            vk::Format::R8G8B8A8_UNORM | vk::Format::B8G8R8A8_UNORM => format_props.format,
            other => {
                return Err(format!(
                    "unsupported AHardwareBuffer Vulkan format {other:?} (external_format={})",
                    format_props.external_format
                ));
            }
        };

        let mut external_image = vk::ExternalMemoryImageCreateInfo::default()
            .handle_types(vk::ExternalMemoryHandleTypeFlags::ANDROID_HARDWARE_BUFFER_ANDROID);
        let image_info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(format)
            .extent(vk::Extent3D { width, height, depth: 1 })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(vk::ImageUsageFlags::SAMPLED)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .push_next(&mut external_image);

        // SAFETY: valid device and create info; cleaned up on any subsequent error.
        unsafe {
            let image = api.create_image(&image_info, None).map_err(|error| failed("vkCreateImage", error))?;
            let reqs = api.get_image_memory_requirements(image);
            let effective_size = if allocation_size != 0 { allocation_size } else { reqs.size };
            let effective_bits = if memory_type_bits != 0 { memory_type_bits } else { reqs.memory_type_bits };
            if effective_bits == 0 || effective_size == 0 {
                api.destroy_image(image, None);
                return Err(format!(
                    "AHardwareBuffer reported no compatible Vulkan memory type (ahb_size={allocation_size}, ahb_bits={memory_type_bits:#x}, req_size={}, req_bits={:#x})",
                    reqs.size, reqs.memory_type_bits
                ));
            }
            let mut import_info =
                vk::ImportAndroidHardwareBufferInfoANDROID::default().buffer(buffer as *mut vk::AHardwareBuffer);
            let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(image);
            let alloc_info = vk::MemoryAllocateInfo::default()
                .allocation_size(effective_size)
                .memory_type_index(effective_bits.trailing_zeros())
                .push_next(&mut import_info)
                .push_next(&mut dedicated);
            let memory = match api.allocate_memory(&alloc_info, None) {
                Ok(memory) => memory,
                Err(error) => {
                    api.destroy_image(image, None);
                    return Err(format!(
                        "{} (ahb_size={allocation_size}, ahb_bits={memory_type_bits:#x}, eff_size={effective_size}, eff_bits={effective_bits:#x})",
                        failed("vkAllocateMemory", error)
                    ));
                }
            };
            if let Err(error) = api.bind_image_memory(image, memory, 0) {
                api.destroy_image(image, None);
                api.free_memory(memory, None);
                return Err(failed("vkBindImageMemory", error));
            }
            Ok(Arc::new(VulkanAhbImage {
                allocation: Some(AhbAllocation { api: api.clone(), image, memory }),
                allocation_size: effective_size,
                format,
                size: (width, height),
                retired: self.retired.clone(),
            }))
        }
    }

    /// Destroys retired AHB images once the graphics queue finishes everything submitted after the
    /// renderer's next flush.
    pub fn collect(&self, flush_count: u64) {
        let mut waiting = self.waiting.lock().unwrap_or_else(|e| e.into_inner());
        let retired = std::mem::take(&mut *self.retired.images.lock().unwrap_or_else(|e| e.into_inner()));
        waiting.extend(retired.into_iter().map(|allocation| Waiting { allocation, at_flush: flush_count, fence: None }));
        if waiting.is_empty() {
            return;
        }
        let device = self.context.device();
        let lock = device.lock();
        let queue = vk::Queue::from_raw(device.main_queue_handle() as u64);
        let api = &self.api;
        waiting.retain_mut(|entry| {
            // SAFETY: fence belongs to this importer and the device queue lock is held.
            unsafe {
                if entry.fence.is_none() && flush_count > entry.at_flush {
                    if let Ok(fence) = api.create_fence(&vk::FenceCreateInfo::default(), None) {
                        if api.queue_submit(queue, &[], fence).is_ok() {
                            entry.fence = Some(fence);
                        } else {
                            api.destroy_fence(fence, None);
                        }
                    }
                }
                match entry.fence {
                    Some(fence) if !matches!(api.get_fence_status(fence), Ok(false)) => {
                        api.destroy_fence(fence, None);
                        false
                    }
                    _ => true,
                }
            }
        });
        lock.dispose();
    }

    /// Leaves retired images to a lost device without calling Vulkan APIs on it.
    pub fn abandon(&self) {
        self.retired.closed.store(true, Ordering::Release);
        for entry in self.waiting.lock().unwrap_or_else(|e| e.into_inner()).drain(..) {
            std::mem::forget(entry.allocation);
        }
        for alloc in self.retired.images.lock().unwrap_or_else(|e| e.into_inner()).drain(..) {
            std::mem::forget(alloc);
        }
    }

    /// Waits for the queue to go idle and destroys all retired AHB images before device teardown.
    pub fn release_all(&self) {
        self.retired.closed.store(true, Ordering::Release);
        let device = self.context.device();
        let lock = device.lock();
        let queue = vk::Queue::from_raw(device.main_queue_handle() as u64);
        // SAFETY: queue lock held.
        let _ = unsafe { self.api.queue_wait_idle(queue) };
        for entry in self.waiting.lock().unwrap_or_else(|e| e.into_inner()).drain(..) {
            if let Some(fence) = entry.fence {
                // SAFETY: queue is idle, fence is no longer in use.
                unsafe { self.api.destroy_fence(fence, None) };
            }
        }
        self.retired.images.lock().unwrap_or_else(|e| e.into_inner()).clear();
        lock.dispose();
    }
}
