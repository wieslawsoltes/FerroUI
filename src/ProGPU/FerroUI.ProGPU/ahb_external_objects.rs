//! Android `AHardwareBuffer` (`VK_ANDROID_external_memory_android_hardware_buffer` v5) and
//! kernel `sync_file` (`ANDROID_SYNC_FD`) external-object import contract for `ferroui-progpu`
//! (#1759, #2487).
//!
//! Aligns ProGPU's Android Vulkan / Dawn zero-copy AHardwareBuffer media path (ProGPU #599)
//! with FerroUI's `IExternalObjectsRenderInterfaceContextFeature` matrix (#1759) with zero CPU
//! preview readback.

use ferroui_rendering_contracts::platform::{
    KnownPlatformGraphicsExternalImageHandleTypes as HandleTypes,
    KnownPlatformGraphicsExternalSemaphoreHandleTypes as SemaphoreTypes, PlatformGraphicsExternalImageProperties,
};
use ferroui_rendering_contracts::rendering::composition::CompositionGpuImportedImageSynchronizationCapabilities;

/// Maximum AHB image side accepted by `ferroui-progpu`.
pub const MAX_AHB_FRAME_SIDE: u32 = 8192;

/// Vulkan device extensions required on Android 64-bit devices (including VROOOM Android 18 SP-HAL)
/// for zero-copy `AHardwareBuffer` imports into ProGPU.
pub const PROGPU_AHB_REQUIRED_EXTENSIONS: [&str; 4] = [
    "VK_ANDROID_external_memory_android_hardware_buffer",
    "VK_KHR_external_memory",
    "VK_KHR_dedicated_allocation",
    "VK_KHR_external_semaphore_fd",
];

/// Capability and validation contract for zero-copy `ANDROID_HARDWARE_BUFFER` imports in `ferroui-progpu`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ProGpuAndroidHardwareBufferContract {
    pub supports_ahb_import: bool,
    pub supports_external_format_resolve: bool,
}

impl ProGpuAndroidHardwareBufferContract {
    /// Evaluates Android AHB import support from the device's enabled Vulkan extensions.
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

    pub fn supported_image_handle_types(&self) -> Vec<String> {
        if self.supports_ahb_import {
            vec![HandleTypes::ANDROID_HARDWARE_BUFFER.to_string()]
        } else {
            Vec::new()
        }
    }

    pub fn supported_semaphore_types(&self) -> Vec<String> {
        if self.supports_ahb_import {
            vec![SemaphoreTypes::ANDROID_SYNC_FD.to_string()]
        } else {
            Vec::new()
        }
    }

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

    pub fn validate_import(
        &self,
        handle_descriptor: Option<&str>,
        raw_ahb_ptr: isize,
        properties: &PlatformGraphicsExternalImageProperties,
    ) -> Result<(), &'static str> {
        if !self.supports_ahb_import {
            return Err("ProGPU Vulkan device lacks VK_ANDROID_external_memory_android_hardware_buffer");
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
    fn progpu_ahb_contract_validates_zero_copy_android_imports() {
        let exts: Vec<String> = PROGPU_AHB_REQUIRED_EXTENSIONS
            .iter()
            .copied()
            .chain(["VK_ANDROID_external_format_resolve"])
            .map(str::to_string)
            .collect();
        let contract = ProGpuAndroidHardwareBufferContract::from_enabled_extensions(&exts);
        assert!(contract.supports_ahb_import);
        assert!(contract.supports_external_format_resolve);
        assert_eq!(contract.supported_image_handle_types(), vec![HandleTypes::ANDROID_HARDWARE_BUFFER]);
        assert_eq!(contract.supported_semaphore_types(), vec![SemaphoreTypes::ANDROID_SYNC_FD]);
        assert_eq!(
            contract.synchronization_capabilities(HandleTypes::ANDROID_HARDWARE_BUFFER),
            Some(CompositionGpuImportedImageSynchronizationCapabilities::SEMAPHORES)
        );

        let props = PlatformGraphicsExternalImageProperties { width: 1920, height: 1080, ..Default::default() };
        assert!(contract.validate_import(Some(HandleTypes::ANDROID_HARDWARE_BUFFER), 0x2000, &props).is_ok());
        assert!(contract.validate_import(Some(HandleTypes::ANDROID_HARDWARE_BUFFER), 0, &props).is_err());
    }
}
