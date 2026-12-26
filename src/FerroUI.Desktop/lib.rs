//! ferroui-desktop
//!
//! The desktop entry point: selects the windowing, rendering and text
//! shaping subsystems for the operating system the application runs on.

mod app_builder_desktop_extensions;

pub use app_builder_desktop_extensions::{register_platform_app_notifications, AppBuilderDesktopExtensions};
#[cfg(any(feature = "skia", feature = "vello"))]
pub use ferroui_platform_integration::HarfBuzzApplicationExtensions;
#[cfg(feature = "skia")]
pub use ferroui_platform_integration::SkiaApplicationExtensions;
#[cfg(feature = "vello")]
pub use ferroui_platform_integration::VelloApplicationExtensions;
#[cfg(all(feature = "quartz", any(target_os = "macos", target_os = "ios")))]
pub use ferroui_platform_integration::QuartzApplicationExtensions;
#[cfg(all(feature = "direct2d", windows))]
pub use ferroui_platform_integration::Direct2DApplicationExtensions;
#[cfg(target_os = "linux")]
pub use ferroui_platform_integration::{initialize_x11_platform, FerroX11PlatformExtensions, XEmbedPlug};
#[cfg(windows)]
pub use ferroui_platform_integration::{initialize_win32_platform, Win32ApplicationExtensions};
