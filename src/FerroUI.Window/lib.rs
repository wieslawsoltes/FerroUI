//! Cross-platform OS windowing facade for FerroUI.
//!
//! Unifies [`ferroui_windowing_contracts`], [`ferroui_platform_core`],
//! `raw-window-handle` 0.6, and optional OS windowing backends (`x11`, `wayland`,
//! `macos`, `win32`).

pub use ferroui_platform_core as core;
pub use ferroui_windowing_contracts as contracts;
pub use ferroui_windowing_contracts::{
    INativePlatformHandleSurface, IPlatformHandle, IPlatformIconLoader, IPopupImpl, IScreenImpl, ITopLevelImpl,
    IWindowBaseImpl, IWindowIconImpl, IWindowImpl, IWindowingPlatform, PlatformHandle, PlatformRawHandle, Screen,
};
pub use raw_window_handle::{
    self, DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle,
    WindowHandle,
};

#[cfg(all(feature = "x11", target_os = "linux"))]
pub use ferroui_x11 as x11;
#[cfg(all(feature = "wayland", target_os = "linux"))]
pub use ferroui_wayland as wayland;
#[cfg(all(feature = "macos", target_os = "macos"))]
pub use ferroui_native as macos;
#[cfg(all(feature = "win32", windows))]
pub use ferroui_win32 as win32;
