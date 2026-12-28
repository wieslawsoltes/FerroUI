//! The headless platform.
//!
//! An application runs without a screen: its windows are sized and
//! activated like the windows of a desktop platform, input is simulated
//! through the extensions of a top-level ([`HeadlessWindowExtensions`]) and
//! frames are rendered when the render timer ticks, which a test can force
//! ([`FerroHeadlessPlatform::force_render_timer_tick`]).
//!
//! With the headless drawing (the default of
//! [`FerroHeadlessPlatformOptions`]) nothing is drawn: geometries behave
//! like their bounds and bitmaps have a size and no content. With another
//! rendering backend the frames of a window are kept, and
//! [`HeadlessWindowExtensions::get_last_rendered_frame`] returns the last
//! one.
//!
//! An application uses the platform with
//! [`FerroHeadlessPlatformExtensions::use_headless`] on its builder.

mod ferro_headless_platform;
mod headless_bitmap_memory;
mod headless_clock;
mod ferro_test_application_attribute;
mod headless_platform_render_interface;
mod headless_platform_stubs;
mod headless_render_timer;
mod headless_unit_test_isolation_attribute;
mod headless_unit_test_session;
mod headless_window_extensions;
mod headless_window_impl;
mod headless_window_surface;
mod i_headless_touch_pointer;
#[cfg(feature = "language-binding")]
mod stand_ins;

pub use ferro_headless_platform::{FerroHeadlessPlatform, FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions};
#[cfg(feature = "language-binding")]
pub use ferro_headless_platform::SharedHeadlessOptions;
#[cfg(feature = "language-binding")]
pub use headless_platform_render_interface::headless_render_interface;
#[cfg(feature = "language-binding")]
pub use stand_ins::stand_in;
#[cfg(feature = "vulkan")]
pub use ferro_headless_platform::FerroHeadlessVulkanExtensions;
#[cfg(feature = "vulkan")]
pub use ferroui_vulkan::offscreen::{
    OffscreenFramePresentation, OffscreenVulkanGraphics, OffscreenVulkanOptions, OffscreenVulkanSurface,
};
#[cfg(all(target_os = "macos", feature = "metal"))]
pub use ferro_headless_platform::FerroHeadlessMetalExtensions;
#[cfg(all(target_os = "macos", feature = "metal"))]
pub use ferroui_metal::offscreen::{
    OffscreenFramePresentation as MetalFramePresentation, OffscreenMetalGraphics, OffscreenMetalSurface,
};
pub use ferro_test_application_attribute::FerroTestApplicationAttribute;
pub use headless_unit_test_isolation_attribute::{FerroTestIsolationAttribute, FerroTestIsolationLevel};
pub use headless_unit_test_session::{FerroTestAssembly, HeadlessUnitTestSession, HeadlessUnitTestTask};
pub use headless_window_extensions::{
    is_headless_window, key_event, last_frame, last_frame_number, HeadlessWindowExtensions,
};
pub use headless_window_surface::HeadlessFrame;
pub use i_headless_touch_pointer::IHeadlessTouchPointer;

#[cfg(feature = "testing")]
pub mod testing;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod unit_tests;
