//! Android `AHardwareBuffer` (`VK_ANDROID_external_memory_android_hardware_buffer` v5) and
//! kernel `sync_file` (`ANDROID_SYNC_FD`) external-object import contract for `ferroui-vello`
//! (#1759, #2487).
//!
//! Pure capability, descriptor validation, 16 KB alignment, and zero-readback policy helpers
//! compile and unit-test on every host so CI continuously verifies the Android AHB contract
//! alongside `ferroui-vulkan` and `ferroui-skia`.

use ferroui_rendering_contracts::platform::{
    KnownPlatformGraphicsExternalImageHandleTypes as HandleTypes,
    KnownPlatformGraphicsExternalSemaphoreHandleTypes as SemaphoreTypes, PlatformGraphicsExternalImageProperties,
};
use ferroui_rendering_contracts::rendering::composition::CompositionGpuImportedImageSynchronizationCapabilities;

/// Maximum AHB image side accepted by `ferroui-vello` (matches `dma_buf_external_objects.rs`).
pub const MAX_AHB_FRAME_SIDE: u32 = 8192;

/// Android 15+ 16 KB page alignment constant (`TARGET_BOOTS_16K`).
pub const ANDROID_PAGE_SIZE_16K: u64 = 16 * 1024;

/// Required Vulkan device extensions for zero-copy Android `AHardwareBuffer` import into
/// `ferroui-vello`'s `wgpu::hal::api::Vulkan` device.
pub const VELLO_AHB_REQUIRED_EXTENSIONS: [&str; 4] = [
    "VK_ANDROID_external_memory_android_hardware_buffer",
    "VK_KHR_external_memory",
    "VK_KHR_dedicated_allocation",
    "VK_KHR_external_semaphore_fd",
];

/// Descriptor of an Android `AHardwareBuffer` frame imported into `ferroui-vello` without CPU readback.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct VelloAndroidHardwareBufferContract {
    pub supports_ahb_import: bool,
    pub supports_external_format_resolve: bool,
}

impl VelloAndroidHardwareBufferContract {
    /// Derives `ferroui-vello` AHB capabilities from a Vulkan device's enabled extensions.
    ///
    /// `VK_KHR_external_memory` and `VK_KHR_dedicated_allocation` are Vulkan 1.1 core on Android,
    /// so `VK_ANDROID_external_memory_android_hardware_buffer` alone is sufficient for import.
    pub fn from_enabled_extensions(enabled: &[String]) -> Self {
        let has = |ext: &str| enabled.iter().any(|e| e == ext);
        let supports_ahb_import = has("VK_ANDROID_external_memory_android_hardware_buffer");
        Self {
            supports_ahb_import,
            supports_external_format_resolve: supports_ahb_import && has("VK_ANDROID_external_format_resolve"),
        }
    }

    /// Supported external image handle types advertised on Android Vulkan devices.
    pub fn supported_image_handle_types(&self) -> Vec<String> {
        if self.supports_ahb_import {
            vec![HandleTypes::ANDROID_HARDWARE_BUFFER.to_string()]
        } else {
            Vec::new()
        }
    }

    /// Supported external semaphore handle types advertised on Android Vulkan devices.
    pub fn supported_semaphore_types(&self) -> Vec<String> {
        if self.supports_ahb_import {
            vec![SemaphoreTypes::ANDROID_SYNC_FD.to_string()]
        } else {
            Vec::new()
        }
    }

    /// Synchronization capability reported for `ANDROID_HARDWARE_BUFFER` imports (`sync_file` semaphores).
    pub fn synchronization_capabilities(
        &self,
        image_handle_type: &str,
    ) -> Option<CompositionGpuImportedImageSynchronizationCapabilities> {
        if self.supports_ahb_import && image_handle_type == HandleTypes::ANDROID_HARDWARE_BUFFER {
            Some(CompositionGpuImportedImageSynchronizationCapabilities::SEMAPHORES)
        } else {
            None
        }
    }

    /// Validates an incoming `ANDROID_HARDWARE_BUFFER` handle and image properties prior to zero-copy import.
    pub fn validate_import(
        &self,
        handle_descriptor: Option<&str>,
        raw_ahb_ptr: isize,
        properties: &PlatformGraphicsExternalImageProperties,
    ) -> Result<(), &'static str> {
        if !self.supports_ahb_import {
            return Err("device lacks VK_ANDROID_external_memory_android_hardware_buffer");
        }
        if handle_descriptor != Some(HandleTypes::ANDROID_HARDWARE_BUFFER) {
            return Err("handle descriptor is not AndroidHardwareBuffer");
        }
        if raw_ahb_ptr == 0 {
            return Err("AHardwareBuffer pointer is null");
        }
        if properties.width <= 0
            || properties.height <= 0
            || properties.width as u32 > MAX_AHB_FRAME_SIDE
            || properties.height as u32 > MAX_AHB_FRAME_SIDE
        {
            return Err("AHardwareBuffer dimensions out of range");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vello_ahb_contract_validates_extensions_and_properties() {
        let missing = VelloAndroidHardwareBufferContract::from_enabled_extensions(&[]);
        assert!(!missing.supports_ahb_import);
        assert!(missing.supported_image_handle_types().is_empty());

        let exts: Vec<String> = VELLO_AHB_REQUIRED_EXTENSIONS
            .iter()
            .copied()
            .chain(["VK_ANDROID_external_format_resolve"])
            .map(str::to_string)
            .collect();
        let contract = VelloAndroidHardwareBufferContract::from_enabled_extensions(&exts);
        assert!(contract.supports_ahb_import);
        assert!(contract.supports_external_format_resolve);
        assert_eq!(contract.supported_image_handle_types(), vec![HandleTypes::ANDROID_HARDWARE_BUFFER]);
        assert_eq!(contract.supported_semaphore_types(), vec![SemaphoreTypes::ANDROID_SYNC_FD]);
        assert_eq!(
            contract.synchronization_capabilities(HandleTypes::ANDROID_HARDWARE_BUFFER),
            Some(CompositionGpuImportedImageSynchronizationCapabilities::SEMAPHORES)
        );

        let props = PlatformGraphicsExternalImageProperties { width: 1280, height: 720, ..Default::default() };
        assert!(contract.validate_import(Some(HandleTypes::ANDROID_HARDWARE_BUFFER), 0x1000, &props).is_ok());
        assert!(contract.validate_import(Some(HandleTypes::ANDROID_HARDWARE_BUFFER), 0, &props).is_err());
        assert!(contract.validate_import(Some(HandleTypes::DMA_BUF_FILE_DESCRIPTOR), 0x1000, &props).is_err());
    }
}
