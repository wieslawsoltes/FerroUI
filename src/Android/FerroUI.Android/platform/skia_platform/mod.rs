//! The top-level and its surfaces.

pub(crate) mod android_framebuffer;

#[cfg(target_os = "android")]
mod framebuffer_manager;
#[cfg(target_os = "android")]
mod invalidation_aware_surface_view;
#[cfg(target_os = "android")]
mod top_level_impl;

#[cfg(target_os = "android")]
pub(crate) use invalidation_aware_surface_view::SurfaceProperties;
// The surface of the Vulkan mode (`platform/vulkan`).
#[cfg(all(target_os = "android", any(feature = "vulkan", feature = "dawn")))]
pub(crate) use invalidation_aware_surface_view::SurfaceViewHandle;
#[cfg(target_os = "android")]
pub use top_level_impl::{
    clear_android_extra_feature_providers, register_android_extra_feature_provider,
    register_android_move_focus_next_hook, register_android_redraw_needed_async_hook, AndroidExtraFeatureProvider,
    AndroidMoveFocusNextHook, AndroidRedrawNeededAsyncHook, TopLevelImpl,
};
