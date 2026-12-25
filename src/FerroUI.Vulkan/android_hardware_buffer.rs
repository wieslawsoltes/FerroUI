//! Android `AHardwareBuffer` (`VK_ANDROID_external_memory_android_hardware_buffer` v5),
//! `VK_ANDROID_external_format_resolve` v1, and kernel `sync_file` FD external-object contracts
//! for `ferroui-vulkan` (#1759, #2487).
//!
//! Pure ownership, 16 KB page-alignment, extension negotiation, and format-resolution state
//! machines compile and unit-test on every host. Live Android `vkGetAndroidHardwareBufferPropertiesANDROID`
//! and `VkImportAndroidHardwareBufferInfoANDROID` calls compile under `#[cfg(target_os = "android")]`.

use crate::{IVulkanPlatformGraphicsContext, VulkanError};
use ash::vk;

/// 16 KB ELF / Android 15+ `TARGET_BOOTS_16K` page alignment boundary in bytes.
pub const ANDROID_PAGE_SIZE_16K: u64 = 16 * 1024;

/// Maximum image dimension accepted for imported Android `AHardwareBuffer` frames.
pub const MAX_AHB_FRAME_SIDE: u32 = 8192;

/// Minimum Vulkan device extensions required to import Android `AHardwareBuffer` images and
/// kernel `sync_file` fences.
pub const AHB_CORE_DEVICE_EXTENSIONS: [&str; 4] = [
    "VK_ANDROID_external_memory_android_hardware_buffer",
    "VK_KHR_external_memory",
    "VK_KHR_dedicated_allocation",
    "VK_KHR_external_semaphore_fd",
];

/// Full optional Vulkan device extension list requested on Android devices for zero-copy
/// `AHardwareBuffer` import, YCbCr sampling, and `VK_ANDROID_external_format_resolve` v1
/// (RGBA8-to-NV12 2x2 downsample on VROOOM Android 18 SP-HAL and hardware drivers).
pub const AHB_DEVICE_EXTENSIONS: [&str; 9] = [
    "VK_ANDROID_external_memory_android_hardware_buffer",
    "VK_KHR_external_memory",
    "VK_KHR_dedicated_allocation",
    "VK_KHR_external_semaphore_fd",
    "VK_KHR_sampler_ycbcr_conversion",
    "VK_KHR_bind_memory2",
    "VK_KHR_get_memory_requirements2",
    "VK_EXT_queue_family_foreign",
    "VK_ANDROID_external_format_resolve",
];

/// Capabilities discovered on a Vulkan device for Android `AHardwareBuffer` interop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct AndroidHardwareBufferCapabilities {
    /// Device enables `VK_ANDROID_external_memory_android_hardware_buffer` + core external memory/semaphore extensions.
    pub supports_ahb_import: bool,
    /// Device enables `VK_ANDROID_external_format_resolve` (v1) for direct external-format rendering/resolve.
    pub supports_external_format_resolve: bool,
    /// Device enables `VK_KHR_sampler_ycbcr_conversion` for external YUV/NV12 camera & video formats.
    pub supports_ycbcr_conversion: bool,
    /// Device enables `VK_EXT_queue_family_foreign` for cross-subsystem ownership transfer.
    pub supports_foreign_queue_family: bool,
}

impl AndroidHardwareBufferCapabilities {
    /// Derives AHB import capabilities from a device's enabled Vulkan extension list.
    pub fn from_enabled_extensions(enabled: &[String]) -> Self {
        let has = |name: &str| enabled.iter().any(|ext| ext == name);
        let supports_ahb_import = AHB_CORE_DEVICE_EXTENSIONS.iter().all(|name| has(name));
        Self {
            supports_ahb_import,
            supports_external_format_resolve: supports_ahb_import && has("VK_ANDROID_external_format_resolve"),
            supports_ycbcr_conversion: supports_ahb_import && has("VK_KHR_sampler_ycbcr_conversion"),
            supports_foreign_queue_family: supports_ahb_import && has("VK_EXT_queue_family_foreign"),
        }
    }
}

/// Rounds `size` up to the Android 16 KB page boundary (`ANDROID_PAGE_SIZE_16K`), saturating on overflow.
pub const fn align_to_16k_page(size: u64) -> u64 {
    if size == 0 {
        return 0;
    }
    let mask = ANDROID_PAGE_SIZE_16K - 1;
    match size.checked_add(mask) {
        Some(added) => added & !mask,
        None => u64::MAX & !mask,
    }
}

/// Returns `true` iff `offset` is aligned to `ANDROID_PAGE_SIZE_16K` (16,384 bytes).
pub const fn is_16k_aligned(offset: u64) -> bool {
    offset % ANDROID_PAGE_SIZE_16K == 0
}

/// Reference-count lifecycle state of an imported `AHardwareBuffer*` handle.
///
/// Matches the Vulkan specification (`VkImportAndroidHardwareBufferInfoANDROID`):
/// `vkAllocateMemory` acquires its own internal reference on success, so the caller
/// must retain its reference through allocation and release its own reference once.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AhbRefCountState {
    /// Non-null pointer borrowed from producer (`ref_delta == 0`).
    Borrowed,
    /// Explicitly acquired by importer (`AHardwareBuffer_acquire`, `ref_delta == 1`).
    Acquired,
    /// Released back to Android runtime (`AHardwareBuffer_release`, `ref_delta == 0`).
    Released,
}

impl AhbRefCountState {
    /// Transitions `Borrowed -> Acquired` when retaining an `AHardwareBuffer*` across async GPU work.
    pub const fn acquire(self) -> Option<Self> {
        match self {
            Self::Borrowed => Some(Self::Acquired),
            Self::Acquired | Self::Released => None,
        }
    }

    /// Transitions `Acquired -> Released`, guaranteeing each acquisition is released at most once.
    pub const fn release(self) -> Option<Self> {
        match self {
            Self::Acquired => Some(Self::Released),
            Self::Borrowed | Self::Released => None,
        }
    }

    /// Net reference count delta held by the importer (`1` while `Acquired`, `0` otherwise).
    pub const fn net_ref_delta(self) -> u32 {
        match self {
            Self::Acquired => 1,
            Self::Borrowed | Self::Released => 0,
        }
    }
}

/// Ownership state of an Android kernel `sync_file` fence FD across Vulkan temporary semaphore import.
///
/// Per Vulkan 1.4 Section 7.4 (`VK_EXTERNAL_SEMAPHORE_HANDLE_TYPE_SYNC_FD_BIT`):
/// - Importing a valid `sync_file` FD with `VK_SEMAPHORE_IMPORT_TEMPORARY_BIT` transfers
///   FD ownership to Vulkan *only* on `VK_SUCCESS`.
/// - On import failure, the caller still owns the FD and must close it.
/// - `-1` represents an already-signaled fence (no FD owned or transferred).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SyncFdOwnership {
    /// No FD (`fd < 0`, already signaled).
    SignaledEmpty,
    /// Caller owns the open `sync_file` FD and is responsible for closing it.
    CallerOwned(i32),
    /// Vulkan consumed the FD on successful `vkImportSemaphoreFdKHR(SYNC_FD_BIT | TEMPORARY)`.
    TransferredToVulkan,
    /// Caller explicitly closed the FD (on failure or drop without transfer).
    ClosedByCaller,
}

impl SyncFdOwnership {
    /// Creates an ownership tracker from a raw POSIX/Android `sync_file` FD (`-1` => signaled).
    pub const fn from_raw_fd(fd: i32) -> Self {
        if fd < 0 {
            Self::SignaledEmpty
        } else {
            Self::CallerOwned(fd)
        }
    }

    /// Applies the Vulkan specification ownership-transfer rule for `vkImportSemaphoreFdKHR`.
    pub const fn on_vk_import_result(self, vk_succeeded: bool) -> Self {
        match self {
            Self::CallerOwned(_) if vk_succeeded => Self::TransferredToVulkan,
            Self::CallerOwned(fd) => Self::CallerOwned(fd),
            other => other,
        }
    }

    /// Returns whether the caller must call `close(fd)` upon teardown (never true after Vulkan transfer).
    pub const fn caller_must_close(self) -> Option<i32> {
        match self {
            Self::CallerOwned(fd) => Some(fd),
            Self::SignaledEmpty | Self::TransferredToVulkan | Self::ClosedByCaller => None,
        }
    }

    /// Marks the FD as closed by the caller after `close(fd)`.
    pub const fn mark_closed(self) -> Self {
        match self {
            Self::CallerOwned(_) => Self::ClosedByCaller,
            other => other,
        }
    }
}

/// Properties resolved for an Android `AHardwareBuffer` prior to creating a `VkImage`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AndroidHardwareBufferImageSpec {
    pub width: u32,
    pub height: u32,
    /// Vulkan format if directly mapped (`vk::Format::UNDEFINED` when `external_format != 0`).
    pub vk_format: vk::Format,
    /// Non-zero Android external format identifier (`VkExternalFormatANDROID::external_format`)
    /// for opaque vendor/YUV formats (e.g. `AHARDWAREBUFFER_FORMAT_Y8Cb8Cr8_420` / NV12).
    pub external_format: u64,
    /// Required Vulkan allocation size from `vkGetAndroidHardwareBufferPropertiesANDROID`.
    pub allocation_size: u64,
    /// Allowed Vulkan memory type bitmask from `vkGetAndroidHardwareBufferPropertiesANDROID`.
    pub memory_type_bits: u32,
    /// Whether `VK_ANDROID_external_format_resolve` v1 can resolve directly to this external format.
    pub use_external_format_resolve: bool,
}

impl AndroidHardwareBufferImageSpec {
    /// Validates basic Vulkan & Android bounds before issuing `vkCreateImage` / `vkAllocateMemory`.
    pub fn validate(&self) -> Result<(), VulkanError> {
        if self.width == 0 || self.height == 0 || self.width > MAX_AHB_FRAME_SIDE || self.height > MAX_AHB_FRAME_SIDE {
            return Err(VulkanError::new(format!(
                "Invalid AHardwareBuffer dimensions {}x{} (max {})",
                self.width, self.height, MAX_AHB_FRAME_SIDE
            )));
        }
        if self.vk_format == vk::Format::UNDEFINED && self.external_format == 0 {
            return Err(VulkanError::new(
                "AHardwareBuffer has neither a concrete VkFormat nor a non-zero VkExternalFormatANDROID",
            ));
        }
        if self.allocation_size == 0 || self.memory_type_bits == 0 {
            return Err(VulkanError::new(
                "AHardwareBuffer properties returned zero allocation_size or empty memory_type_bits",
            ));
        }
        Ok(())
    }

    /// Computes the 16 KB page-aligned backing reservation size for Android `TARGET_BOOTS_16K`.
    pub const fn aligned_allocation_size_16k(&self) -> u64 {
        align_to_16k_page(self.allocation_size)
    }
}

/// Checks whether a Vulkan graphics context supports Android `AHardwareBuffer` imports.
pub fn context_ahb_capabilities(context: &dyn IVulkanPlatformGraphicsContext) -> AndroidHardwareBufferCapabilities {
    let enabled = context.device().enabled_extensions();
    AndroidHardwareBufferCapabilities::from_enabled_extensions(&enabled)
}

/// Live Android `AHardwareBuffer` Vulkan importer (`#[cfg(target_os = "android")]`).
#[cfg(target_os = "android")]
pub mod android_live {
    use super::*;
    use std::ffi::{c_void, CStr};
    use std::ptr;

    /// Imported Vulkan `VkImage` + `VkDeviceMemory` backed by an Android `AHardwareBuffer`.
    pub struct ImportedAndroidHardwareBuffer {
        api: ash::Device,
        image: vk::Image,
        memory: vk::DeviceMemory,
        spec: AndroidHardwareBufferImageSpec,
    }

    impl ImportedAndroidHardwareBuffer {
        pub fn image(&self) -> vk::Image {
            self.image
        }

        pub fn memory(&self) -> vk::DeviceMemory {
            self.memory
        }

        pub fn spec(&self) -> AndroidHardwareBufferImageSpec {
            self.spec
        }

        /// Imports a live `AHardwareBuffer*` pointer into `context`'s Vulkan device using
        /// `VK_ANDROID_external_memory_android_hardware_buffer` (v5) and optional
        /// `VK_ANDROID_external_format_resolve` (v1), without any CPU pixel readback.
        ///
        /// # Safety
        /// `ahb_ptr` must be a valid, live `AHardwareBuffer*` owned or retained by the caller
        /// for at least the duration of this call.
        pub unsafe fn import(
            context: &dyn IVulkanPlatformGraphicsContext,
            ahb_ptr: *mut vk::AHardwareBuffer,
            width: u32,
            height: u32,
        ) -> Result<Self, VulkanError> {
            if ahb_ptr.is_null() {
                return Err(VulkanError::new("AHardwareBuffer pointer is null"));
            }
            let caps = context_ahb_capabilities(context);
            if !caps.supports_ahb_import {
                return Err(VulkanError::new(
                    "Vulkan device does not enable VK_ANDROID_external_memory_android_hardware_buffer",
                ));
            }
            let device = context.device();
            let instance = device.instance();
            let device_handle = device.handle();
            let raw_fn = instance
                .get_device_proc_address(device_handle, "vkGetAndroidHardwareBufferPropertiesANDROID")
                as *const c_void;
            if raw_fn.is_null() {
                return Err(VulkanError::new("vkGetAndroidHardwareBufferPropertiesANDROID is unavailable"));
            }
            // SAFETY: resolved directly from the live Vulkan device for this exact signature.
            let get_ahb_props: vk::PFN_vkGetAndroidHardwareBufferPropertiesANDROID =
                unsafe { std::mem::transmute(raw_fn) };

            let mut format_props = vk::AndroidHardwareBufferFormatPropertiesANDROID::default();
            let mut ahb_props = vk::AndroidHardwareBufferPropertiesANDROID::default().push_next(&mut format_props);
            // SAFETY: `ahb_ptr` is valid per caller contract and structs outlive the call.
            let res = unsafe { get_ahb_props(context.device_handle(), ahb_ptr, &mut ahb_props) };
            if res != vk::Result::SUCCESS {
                return Err(VulkanError::new(format!(
                    "vkGetAndroidHardwareBufferPropertiesANDROID returned {res:?}"
                )));
            }

            let spec = AndroidHardwareBufferImageSpec {
                width,
                height,
                vk_format: format_props.format,
                external_format: format_props.external_format,
                allocation_size: ahb_props.allocation_size,
                memory_type_bits: ahb_props.memory_type_bits,
                use_external_format_resolve: caps.supports_external_format_resolve
                    && format_props.format == vk::Format::UNDEFINED
                    && format_props.external_format != 0,
            };
            spec.validate()?;

            // SAFETY: device handle and proc loader belong to `context`.
            let api = unsafe {
                ash::Device::load_with(
                    |name: &CStr| {
                        name.to_str().map_or(ptr::null(), |n| {
                            instance.get_device_proc_address(device_handle, n) as *const c_void
                        })
                    },
                    context.device_handle(),
                )
            };

            let mut external_mem_info = vk::ExternalMemoryImageCreateInfo::default()
                .handle_types(vk::ExternalMemoryHandleTypeFlags::ANDROID_HARDWARE_BUFFER_ANDROID);
            let mut external_format_info =
                vk::ExternalFormatANDROID::default().external_format(spec.external_format);
            let mut usage = vk::ImageUsageFlags::SAMPLED;
            if spec.vk_format != vk::Format::UNDEFINED || spec.use_external_format_resolve {
                usage |= vk::ImageUsageFlags::COLOR_ATTACHMENT;
            }
            let mut image_info = vk::ImageCreateInfo::default()
                .image_type(vk::ImageType::TYPE_2D)
                .format(spec.vk_format)
                .extent(vk::Extent3D { width: spec.width, height: spec.height, depth: 1 })
                .mip_levels(1)
                .array_layers(1)
                .samples(vk::SampleCountFlags::TYPE_1)
                .tiling(vk::ImageTiling::OPTIMAL)
                .usage(usage)
                .sharing_mode(vk::SharingMode::EXCLUSIVE)
                .initial_layout(vk::ImageLayout::UNDEFINED)
                .push_next(&mut external_mem_info);
            if spec.vk_format == vk::Format::UNDEFINED && spec.external_format != 0 {
                image_info = image_info.push_next(&mut external_format_info);
            }

            // SAFETY: `image_info` and its pNext chain live through the call.
            let image = unsafe { api.create_image(&image_info, None) }
                .map_err(|e| VulkanError::new(format!("vkCreateImage (AHB) failed: {e:?}")))?;

            let memory_type_index = spec.memory_type_bits.trailing_zeros();
            let mut import_info = vk::ImportAndroidHardwareBufferInfoANDROID::default().buffer(ahb_ptr);
            let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(image);
            let alloc_info = vk::MemoryAllocateInfo::default()
                .allocation_size(spec.allocation_size)
                .memory_type_index(memory_type_index)
                .push_next(&mut import_info)
                .push_next(&mut dedicated);

            // SAFETY: `alloc_info` and chained structs live through the call; `ahb_ptr` is valid.
            let memory = match unsafe { api.allocate_memory(&alloc_info, None) } {
                Ok(mem) => mem,
                Err(e) => {
                    // SAFETY: `image` was just created and not yet bound.
                    unsafe { api.destroy_image(image, None) };
                    return Err(VulkanError::new(format!("vkAllocateMemory (AHB) failed: {e:?}")));
                }
            };

            // SAFETY: `image` and `memory` belong to the same device and match dedicated allocation.
            if let Err(e) = unsafe { api.bind_image_memory(image, memory, 0) } {
                // SAFETY: clean up both handles on bind error.
                unsafe {
                    api.destroy_image(image, None);
                    api.free_memory(memory, None);
                }
                return Err(VulkanError::new(format!("vkBindImageMemory (AHB) failed: {e:?}")));
            }

            Ok(Self { api, image, memory, spec })
        }
    }

    impl Drop for ImportedAndroidHardwareBuffer {
        fn drop(&mut self) {
            // SAFETY: handles are exclusively owned by this struct.
            unsafe {
                self.api.destroy_image(self.image, None);
                self.api.free_memory(self.memory, None);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_alignment_16k_rounds_up_and_preserves_aligned_values() {
        assert_eq!(align_to_16k_page(0), 0);
        assert_eq!(align_to_16k_page(1), ANDROID_PAGE_SIZE_16K);
        assert_eq!(align_to_16k_page(ANDROID_PAGE_SIZE_16K), ANDROID_PAGE_SIZE_16K);
        assert_eq!(align_to_16k_page(ANDROID_PAGE_SIZE_16K + 1), 2 * ANDROID_PAGE_SIZE_16K);
        assert!(is_16k_aligned(0));
        assert!(is_16k_aligned(ANDROID_PAGE_SIZE_16K));
        assert!(!is_16k_aligned(4096));
    }

    #[test]
    fn ahb_refcount_state_prevents_double_acquire_and_double_release() {
        let s = AhbRefCountState::Borrowed;
        assert_eq!(s.net_ref_delta(), 0);
        assert_eq!(s.release(), None);

        let acquired = s.acquire().expect("Borrowed -> Acquired");
        assert_eq!(acquired.net_ref_delta(), 1);
        assert_eq!(acquired.acquire(), None);

        let released = acquired.release().expect("Acquired -> Released");
        assert_eq!(released.net_ref_delta(), 0);
        assert_eq!(released.release(), None);
        assert_eq!(released.acquire(), None);
    }

    #[test]
    fn sync_fd_ownership_transfers_only_on_vk_success() {
        assert_eq!(SyncFdOwnership::from_raw_fd(-1), SyncFdOwnership::SignaledEmpty);
        assert_eq!(SyncFdOwnership::from_raw_fd(-1).caller_must_close(), None);

        let owned = SyncFdOwnership::from_raw_fd(42);
        assert_eq!(owned.caller_must_close(), Some(42));

        // Failure leaves FD owned by caller so it gets closed cleanly without leaking.
        let after_err = owned.on_vk_import_result(false);
        assert_eq!(after_err.caller_must_close(), Some(42));
        assert_eq!(after_err.mark_closed().caller_must_close(), None);

        // Success transfers FD ownership to Vulkan so caller never double-closes it.
        let after_ok = owned.on_vk_import_result(true);
        assert_eq!(after_ok, SyncFdOwnership::TransferredToVulkan);
        assert_eq!(after_ok.caller_must_close(), None);
    }

    #[test]
    fn ahb_capabilities_and_spec_validation() {
        let minimal: Vec<String> = AHB_CORE_DEVICE_EXTENSIONS.iter().map(|s| (*s).to_string()).collect();
        let caps = AndroidHardwareBufferCapabilities::from_enabled_extensions(&minimal);
        assert!(caps.supports_ahb_import);
        assert!(!caps.supports_external_format_resolve);

        let full: Vec<String> = AHB_DEVICE_EXTENSIONS.iter().map(|s| (*s).to_string()).collect();
        let full_caps = AndroidHardwareBufferCapabilities::from_enabled_extensions(&full);
        assert!(full_caps.supports_ahb_import);
        assert!(full_caps.supports_external_format_resolve);
        assert!(full_caps.supports_ycbcr_conversion);
        assert!(full_caps.supports_foreign_queue_family);

        let valid_rgba = AndroidHardwareBufferImageSpec {
            width: 1920,
            height: 1080,
            vk_format: vk::Format::R8G8B8A8_UNORM,
            external_format: 0,
            allocation_size: 1920 * 1080 * 4,
            memory_type_bits: 0x1,
            use_external_format_resolve: false,
        };
        assert!(valid_rgba.validate().is_ok());
        assert!(is_16k_aligned(valid_rgba.aligned_allocation_size_16k()));

        let valid_nv12_ext = AndroidHardwareBufferImageSpec {
            width: 1280,
            height: 720,
            vk_format: vk::Format::UNDEFINED,
            external_format: 0x23,
            allocation_size: 1280 * 720 * 3 / 2,
            memory_type_bits: 0x2,
            use_external_format_resolve: true,
        };
        assert!(valid_nv12_ext.validate().is_ok());

        let invalid = AndroidHardwareBufferImageSpec {
            width: 0,
            height: 720,
            vk_format: vk::Format::UNDEFINED,
            external_format: 0,
            allocation_size: 0,
            memory_type_bits: 0,
            use_external_format_resolve: false,
        };
        assert!(invalid.validate().is_err());
    }
}
