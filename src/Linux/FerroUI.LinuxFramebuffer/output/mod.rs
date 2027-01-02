//! The outputs of the platform: what the one top-level is drawn onto.

pub mod drm;
pub mod drm_atomic;
pub mod drm_cursor;
#[cfg(feature = "dawn")]
pub mod dawn_drm_output;
mod drm_bindings;
mod drm_output;
pub mod drm_scanout;
mod fb_dev_back_buffer;
mod fb_dev_output_options;
mod fb_device;
mod fbdev_output;
mod i_gl_output_backend;
mod i_output_backend;
pub mod output_backend_selection;
pub mod progpu_drm_output;
#[cfg(feature = "vulkan")]
pub mod vulkan_drm_output;

pub use drm::{DrmModeConnection, DrmModeSubPixel};
pub use drm_atomic::{
    AtomicPlaneState, DrmAtomicController, DrmAtomicStats, DrmCapabilities, DrmDpmsMode, DrmFormatModifierSet,
    DrmPlaneInfo, DrmPlaneProps, DrmPlaneType,
};
pub use drm_cursor::{
    logical_to_physical_cursor_position, CursorImageData, DrmCursorFactory, DrmCursorImpl,
    DrmHardwareCursorController, HardwareCursorStats,
};
pub use drm_bindings::{DrmCard, DrmConnector, DrmModeInfo, DrmResources};
#[cfg(target_os = "linux")]
pub use drm_output::DrmOutput;
#[cfg(feature = "dawn")]
pub use dawn_drm_output::{
    prepare_drm_dawn_options, resolve_drm_dawn_backends, DawnDrmOutput, DawnDrmOutputOptions,
    DawnDrmPresentationMode, DawnDrmScanoutBuffer, DawnDrmScanoutHooks,
};
pub use fb_dev_output_options::FbDevOutputOptions;
#[cfg(target_os = "linux")]
pub use fb_device::LinuxFbDevice;
pub use fb_device::{FbMapping, FileFbDevice, IFbDevice};
pub use fbdev_output::FbdevOutput;
#[doc(hidden)]
pub use fbdev_output::FbdevFrames;
pub use i_gl_output_backend::IGlOutputBackend;
pub use i_output_backend::{DrmPlatformHandle, IOutputBackend};
pub use output_backend_selection::{
    DrmOutputBackendPreference, OutputBackendKind, VulkanDrmPresentationMode,
};
pub use progpu_drm_output::{
    ExternalDmaBufDescriptor, ProGpuDrmOutput, ProGpuDrmOutputOptions, ProGpuScanoutAllocationMode,
};
#[cfg(feature = "vulkan")]
pub use vulkan_drm_output::VulkanDrmOutputOptions;
#[cfg(all(target_os = "linux", feature = "vulkan"))]
pub use vulkan_drm_output::VulkanDrmOutput;
