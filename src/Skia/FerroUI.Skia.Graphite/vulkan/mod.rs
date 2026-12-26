//! Rendering with Vulkan on Skia's Graphite backend (`#1365`, `#2423`).

mod graphite_vulkan;
mod graphite_vulkan_external_objects_feature;
mod graphite_vulkan_gpu;
#[cfg(all(test, feature = "vulkan"))]
mod graphite_vulkan_layer_tests;
#[cfg(feature = "media3d")]
pub(crate) mod scene3d;

pub use graphite_vulkan::{graphite_backend_texture, GraphiteVulkanContext};
pub use graphite_vulkan_external_objects_feature::GraphiteVulkanExternalObjectsFeature;
pub use graphite_vulkan_gpu::{
    selects_graphite_preference, GraphiteVulkanRenderTarget, GraphiteVulkanSkiaGpu,
};

use ferroui_rendering_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_rendering_contracts::platform::IOptionalFeatureProvider;
use ferroui_vulkan::{
    try_get_vulkan_khr_surface, try_get_vulkan_render_target_surface,
    IVulkanKhrSurfacePlatformSurfaceFactory, IVulkanPlatformGraphicsContext, VulkanImageInfo,
};
use skia_safe::gpu::vk::{self, BackendContext, GetProcOf, Version};
use skia_safe::SurfaceProps;
use std::ffi::{c_void, CStr};
use std::sync::Arc;

/// What a wrapped surface depends on: the image (all of its description except its current
/// layout), the orientation, the channel order, and the surface properties.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct WrappedSurfaceKey {
    image: VulkanImageInfo,
    y_flipped: bool,
    rgba: bool,
    props: SurfaceProps,
}

impl WrappedSurfaceKey {
    pub(crate) fn new(image: VulkanImageInfo, y_flipped: bool, rgba: bool, props: SurfaceProps) -> Self {
        Self { image: VulkanImageInfo { layout: 0, ..image }, y_flipped, rgba, props }
    }
}

/// The layout of an image as Skia names it, for Vulkan 1.0 layouts and `PRESENT_SRC_KHR`.
pub(crate) fn sk_image_layout(layout: u32) -> Option<vk::ImageLayout> {
    use ferroui_vulkan::ash::vk::ImageLayout;
    let layout = ImageLayout::from_raw(layout as i32);
    Some(match layout {
        ImageLayout::UNDEFINED => vk::ImageLayout::UNDEFINED,
        ImageLayout::GENERAL => vk::ImageLayout::GENERAL,
        ImageLayout::COLOR_ATTACHMENT_OPTIMAL => vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
        ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL => vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
        ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL => vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL,
        ImageLayout::SHADER_READ_ONLY_OPTIMAL => vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
        ImageLayout::TRANSFER_SRC_OPTIMAL => vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
        ImageLayout::TRANSFER_DST_OPTIMAL => vk::ImageLayout::TRANSFER_DST_OPTIMAL,
        ImageLayout::PREINITIALIZED => vk::ImageLayout::PREINITIALIZED,
        ImageLayout::PRESENT_SRC_KHR => vk::ImageLayout::PRESENT_SRC_KHR,
        _ => return None,
    })
}

/// Whether the first of `surfaces` that the device of `vulkan` can render to is ready.
pub(crate) fn is_ready_to_render(
    vulkan: &dyn IVulkanPlatformGraphicsContext,
    surfaces: &[Arc<dyn IPlatformRenderSurface>],
) -> bool {
    let features: &dyn IOptionalFeatureProvider = vulkan;
    let factory = features.try_get_shared::<dyn IVulkanKhrSurfacePlatformSurfaceFactory>();
    for surface in surfaces {
        if try_get_vulkan_khr_surface(&**surface).is_some()
            || try_get_vulkan_render_target_surface(&**surface).is_some()
            || factory
                .as_ref()
                .is_some_and(|factory| factory.can_render_to_surface(vulkan, surface))
        {
            return surface.is_ready();
        }
    }
    false
}

/// Runs `f` with the Skia Vulkan `BackendContext` of `vulkan`. The caller made the context current.
pub(crate) fn with_backend_context<R>(
    vulkan: &dyn IVulkanPlatformGraphicsContext,
    f: impl FnOnce(&BackendContext) -> R,
) -> R {
    let device = vulkan.device();
    let instance = vulkan.instance();

    let get_proc_address_wrapper = |name: &str, instance_handle: isize, device_handle: isize| -> isize {
        if device_handle != 0 {
            let addr = instance.get_device_proc_address(device_handle, name);
            if addr != 0 {
                return addr;
            }
        }
        if instance_handle != 0 {
            let addr = instance.get_instance_proc_address(instance_handle, name);
            if addr != 0 {
                return addr;
            }
        }
        instance.get_instance_proc_address(0, name)
    };
    let get_proc = |of: GetProcOf| -> *const c_void {
        let (name, instance_handle, device_handle) = match of {
            GetProcOf::Instance(instance, name) => (name, instance as usize as isize, 0),
            GetProcOf::Device(device, name) => (name, 0, device as usize as isize),
        };
        // SAFETY: Skia passes a NUL-terminated proc name for the duration of the call.
        let name = unsafe { CStr::from_ptr(name) };
        match name.to_str() {
            Ok(name) => get_proc_address_wrapper(name, instance_handle, device_handle) as *const c_void,
            Err(_) => std::ptr::null(),
        }
    };

    let instance_extensions = instance.enabled_extensions();
    let device_extensions = device.enabled_extensions();
    let instance_ext_refs: Vec<&str> = instance_extensions.iter().map(String::as_str).collect();
    let device_ext_refs: Vec<&str> = device_extensions.iter().map(String::as_str).collect();

    // SAFETY: the handles belong to `vulkan`, which outlives the Skia context.
    let ctx = unsafe {
        BackendContext::new_builder(
            device.instance().handle() as usize as _,
            device.physical_device_handle() as usize as _,
            device.handle() as usize as _,
            (device.main_queue_handle() as usize as _, device.graphics_queue_family_index() as usize),
            &get_proc,
            Some(Version::new(1, 1, 0)),
        )
        .with_extensions(&instance_ext_refs, &device_ext_refs)
        .build()
    };
    f(&ctx)
}
