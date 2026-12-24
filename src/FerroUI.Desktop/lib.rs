//! ferroui-desktop
//!
//! The desktop entry point: selects the windowing, rendering and text
//! shaping subsystems for the operating system the application runs on.

mod app_builder_desktop_extensions;

pub use app_builder_desktop_extensions::{register_platform_app_notifications, AppBuilderDesktopExtensions};
