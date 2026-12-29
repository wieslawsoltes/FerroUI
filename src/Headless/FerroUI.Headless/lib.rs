//! The standalone headless windowing platform of FerroUI.
//!
//! Provides virtual windows (`HeadlessWindowImpl`), framebuffer capture (`HeadlessFrame`),
//! deterministic manual clock and render timer (`HeadlessRenderTimer`), and the no-op
//! `HeadlessPlatformRenderInterface`, with zero dependency on `ferroui-base`,
//! `ferroui-controls`, or any renderer backend.
//!
//! FerroUI `AppBuilder`, `HeadlessWindowExtensions`, and `HeadlessUnitTestSession`
//! integration lives in `ferroui-platform-integration::headless`.

pub mod ferro_headless_platform;
mod headless_bitmap_memory;
pub mod headless_clock;
pub mod headless_platform_render_interface;
pub mod headless_platform_stubs;
pub mod headless_render_timer;
pub mod headless_window_impl;
pub mod headless_window_surface;
pub mod i_headless_touch_pointer;

pub use ferro_headless_platform::{
    headless_window_of, register_headless_extra_feature_provider, register_headless_force_tick_hook,
    register_headless_post_tick_hook, FerroHeadlessPlatform, FerroHeadlessPlatformOptions,
    HeadlessExtraFeatureProvider, HeadlessForceTickHook, HeadlessPostTickHook, HeadlessPlatform,
    HeadlessWindowingPlatform, SharedHeadlessOptions,
};
pub use headless_platform_render_interface::{headless_render_interface, HeadlessPlatformRenderInterface};
pub use headless_platform_stubs::{
    HeadlessClipboardImplStub, HeadlessCursorFactoryStub, HeadlessFontManagerStub, HeadlessIconLoaderStub,
    HeadlessScreensStub,
};
pub use headless_window_impl::HeadlessWindowImpl;
pub use headless_window_surface::HeadlessFrame;
pub use i_headless_touch_pointer::IHeadlessTouchPointer;

#[cfg(feature = "vulkan")]
pub use ferroui_vulkan::offscreen::{
    OffscreenFramePresentation, OffscreenVulkanGraphics, OffscreenVulkanOptions, OffscreenVulkanSurface,
};
#[cfg(all(target_os = "macos", feature = "metal"))]
pub use ferroui_metal::offscreen::{
    OffscreenFramePresentation as MetalFramePresentation, OffscreenMetalGraphics, OffscreenMetalSurface,
};

#[cfg(feature = "testing")]
pub mod testing;
