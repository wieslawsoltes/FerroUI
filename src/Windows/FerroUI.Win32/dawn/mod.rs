//! Optional Dawn (WebGPU) rendering mode for Windows (`FerroUI.Win32`, #2417).
//!
//! Compiled only when the `dawn` feature is enabled, keeping default ANGLE/software builds
//! free of any Dawn dependency or runtime overhead.
//!
//! Supports Windows Dawn backend fallback (`D3D12 -> D3D11 -> Vulkan`) and all Win32 composition
//! modes (`HWND` redirection / low-latency DXGI, `DirectComposition`, and `WinUIComposition` for
//! Mica/Acrylic backdrops).

mod win32_dawn_platform_graphics;
mod win32_dawn_surface;

pub use win32_dawn_platform_graphics::{
    prepare_win32_dawn_options, resolve_windows_dawn_backends, Win32DawnPlatformGraphics, Win32DawnSupport,
};
pub use win32_dawn_surface::{
    requires_no_redirection_bitmap, select_win32_dawn_composition_mode, Win32DawnCompositionBinding,
    Win32DawnSurface, Win32DawnSurfaceFactory, Win32DawnSurfaceHooks, MIN_WINUI_COMPOSITION_VERSION,
};
