//! Platform-neutral raw native window and display handle extraction over `raw-window-handle` 0.6.
//!
//! Designed for external GPU swapchains (`ProGPU`, `wgpu`, Vulkan/Metal/DX12/OpenGL) and
//! C ABI hosts (`ferroui-host-capi`) that need numeric handles without depending on OS-specific
//! Rust types.

use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};

/// Native window handle discriminator extracted from `raw-window-handle` 0.6.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum RawWindowKind {
    /// Headless or virtual window with no native OS window handle.
    Headless = 0,
    /// Windows Win32 `HWND` (`extra_ptr` carries optional `HINSTANCE`).
    Win32 = 1,
    /// macOS AppKit `NSView*`.
    AppKit = 2,
    /// iOS UIKit `UIView*` (`extra_ptr` carries optional `UIViewController*`).
    UiKit = 3,
    /// Linux/Unix Xlib `Window` (`extra_ptr` carries optional visual ID).
    Xlib = 4,
    /// Linux/Unix XCB `xcb_window_t` (`extra_ptr` carries optional visual ID).
    Xcb = 5,
    /// Linux Wayland `wl_surface*`.
    Wayland = 6,
    /// Android NDK `ANativeWindow*`.
    Android = 7,
    /// Web / DOM canvas handle (numeric canvas ID or `JsValue*`).
    Web = 8,
    /// Linux DRM plane handle.
    Drm = 9,
    /// Linux GBM `gbm_surface*`.
    Gbm = 10,
    /// Windows WinRT `CoreWindow*`.
    WinRt = 11,
}

/// Native display handle discriminator extracted from `raw-window-handle` 0.6.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum RawDisplayKind {
    /// Headless or unavailable display handle.
    Headless = 0,
    /// Windows display target (stateless, `display_ptr == 0`).
    Windows = 1,
    /// macOS AppKit display target (stateless, `display_ptr == 0`).
    AppKit = 2,
    /// iOS UIKit display target (stateless, `display_ptr == 0`).
    UiKit = 3,
    /// Linux/Unix Xlib `Display*`.
    Xlib = 4,
    /// Linux/Unix XCB `xcb_connection_t*`.
    Xcb = 5,
    /// Linux Wayland `wl_display*`.
    Wayland = 6,
    /// Android display target (stateless, `display_ptr == 0`).
    Android = 7,
    /// Web display target (stateless, `display_ptr == 0`).
    Web = 8,
    /// Linux DRM file descriptor.
    Drm = 9,
    /// Linux GBM `gbm_device*`.
    Gbm = 10,
}

/// Numeric snapshot of native OS window and display handles extracted from `raw-window-handle` 0.6.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawHandlesInfo {
    /// Kind of native window handle stored in [`window_ptr`](Self::window_ptr).
    pub window_kind: RawWindowKind,
    /// Numeric value or pointer address of the native window handle (`0` when headless).
    pub window_ptr: usize,
    /// Auxiliary platform handle or metadata (e.g. Win32 `HINSTANCE`, X11 visual ID, UIKit `UIViewController*`).
    pub extra_ptr: usize,
    /// Kind of native display handle stored in [`display_ptr`](Self::display_ptr).
    pub display_kind: RawDisplayKind,
    /// Numeric value or pointer address of the native display connection (`0` for stateless/headless targets).
    pub display_ptr: usize,
}

impl Default for RawHandlesInfo {
    fn default() -> Self {
        Self::headless()
    }
}

impl RawHandlesInfo {
    /// Constructs a headless handle info value with all pointers zeroed.
    pub const fn headless() -> Self {
        Self {
            window_kind: RawWindowKind::Headless,
            window_ptr: 0,
            extra_ptr: 0,
            display_kind: RawDisplayKind::Headless,
            display_ptr: 0,
        }
    }

    /// Returns `true` if this handle info describes a headless window with no native OS handle.
    pub const fn is_headless(&self) -> bool {
        matches!(self.window_kind, RawWindowKind::Headless)
    }

    /// Extracts numeric handles from optional `raw-window-handle` 0.6 window and display handles.
    pub fn from_raw(window: Option<RawWindowHandle>, display: Option<RawDisplayHandle>) -> Self {
        let (window_kind, window_ptr, extra_ptr) = match window {
            Some(RawWindowHandle::Win32(h)) => (
                RawWindowKind::Win32,
                h.hwnd.get() as usize,
                h.hinstance.map_or(0, |hi| hi.get() as usize),
            ),
            Some(RawWindowHandle::WinRt(h)) => (RawWindowKind::WinRt, h.core_window.as_ptr() as usize, 0),
            Some(RawWindowHandle::AppKit(h)) => (RawWindowKind::AppKit, h.ns_view.as_ptr() as usize, 0),
            Some(RawWindowHandle::UiKit(h)) => (
                RawWindowKind::UiKit,
                h.ui_view.as_ptr() as usize,
                h.ui_view_controller.map_or(0, |vc| vc.as_ptr() as usize),
            ),
            Some(RawWindowHandle::Xlib(h)) => (RawWindowKind::Xlib, h.window as usize, h.visual_id as usize),
            Some(RawWindowHandle::Xcb(h)) => (
                RawWindowKind::Xcb,
                h.window.get() as usize,
                h.visual_id.map_or(0, |v| v.get() as usize),
            ),
            Some(RawWindowHandle::Wayland(h)) => (RawWindowKind::Wayland, h.surface.as_ptr() as usize, 0),
            Some(RawWindowHandle::AndroidNdk(h)) => (RawWindowKind::Android, h.a_native_window.as_ptr() as usize, 0),
            Some(RawWindowHandle::Web(h)) => (RawWindowKind::Web, h.id as usize, 0),
            Some(RawWindowHandle::WebCanvas(h)) => (RawWindowKind::Web, h.obj.as_ptr() as usize, 0),
            Some(RawWindowHandle::WebOffscreenCanvas(h)) => (RawWindowKind::Web, h.obj.as_ptr() as usize, 0),
            Some(RawWindowHandle::Drm(h)) => (RawWindowKind::Drm, h.plane as usize, 0),
            Some(RawWindowHandle::Gbm(h)) => (RawWindowKind::Gbm, h.gbm_surface.as_ptr() as usize, 0),
            _ => (RawWindowKind::Headless, 0, 0),
        };

        let (display_kind, display_ptr) = match display {
            Some(RawDisplayHandle::Windows(_)) => (RawDisplayKind::Windows, 0),
            Some(RawDisplayHandle::AppKit(_)) => (RawDisplayKind::AppKit, 0),
            Some(RawDisplayHandle::UiKit(_)) => (RawDisplayKind::UiKit, 0),
            Some(RawDisplayHandle::Xlib(h)) => (
                RawDisplayKind::Xlib,
                h.display.map_or(0, |d| d.as_ptr() as usize),
            ),
            Some(RawDisplayHandle::Xcb(h)) => (
                RawDisplayKind::Xcb,
                h.connection.map_or(0, |c| c.as_ptr() as usize),
            ),
            Some(RawDisplayHandle::Wayland(h)) => (RawDisplayKind::Wayland, h.display.as_ptr() as usize),
            Some(RawDisplayHandle::Android(_)) => (RawDisplayKind::Android, 0),
            Some(RawDisplayHandle::Web(_)) => (RawDisplayKind::Web, 0),
            Some(RawDisplayHandle::Drm(h)) => (RawDisplayKind::Drm, h.fd as usize),
            Some(RawDisplayHandle::Gbm(h)) => (RawDisplayKind::Gbm, h.gbm_device.as_ptr() as usize),
            _ => (RawDisplayKind::Headless, 0),
        };

        Self { window_kind, window_ptr, extra_ptr, display_kind, display_ptr }
    }

    /// Extracts numeric handles directly from any type implementing `raw-window-handle` 0.6
    /// [`HasWindowHandle`] and [`HasDisplayHandle`].
    pub fn from_has_handles<W: HasWindowHandle + HasDisplayHandle + ?Sized>(source: &W) -> Self {
        let window = source.window_handle().ok().map(|h| h.as_raw());
        let display = source.display_handle().ok().map(|h| h.as_raw());
        Self::from_raw(window, display)
    }
}
