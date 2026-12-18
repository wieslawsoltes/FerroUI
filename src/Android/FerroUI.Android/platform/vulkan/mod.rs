//! The Vulkan rendering mode of the platform: the loader of the system and
//! the surfaces of the surface view (`VK_KHR_android_surface`).

// The mode is opt-in (the feature `vulkan`); the tests of the interop run on every host.
#[cfg(any(test, feature = "vulkan"))]
mod vulkan_native_interop;
#[cfg(all(target_os = "android", feature = "vulkan"))]
mod vulkan_support;

#[cfg(all(target_os = "android", feature = "vulkan"))]
pub(crate) use vulkan_support::VulkanSupport;
