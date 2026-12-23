//! Native OS-level interaction and screen/window capture backends across ALL 6 supported
//! FerroUI platforms:
//! - Desktop macOS (`macos::MacOsBackend` — CoreGraphics `CGEventPost`, Accessibility, `screencapture`)
//! - Desktop Windows (`windows::WindowsOsBackend` — Win32 `SendInput`, `BitBlt` + `PrintWindow`)
//! - Desktop Linux (`linux::LinuxX11Backend` — runtime `dlopen` of `libX11` + `libXtst`, works on X11 & Xvfb)
//! - Browser WASM (`browser::BrowserCdpOsBackend` — Chrome DevTools Protocol `Input.*` & `Page.captureScreenshot`)
//! - Mobile Android (`android::AndroidAdbBackend` — `adb shell input` & `adb exec-out screencap`)
//! - Mobile iOS Simulator (`ios::IosSimctlBackend` — `xcrun simctl` + macOS Simulator `CGEventPost` canvas injection)

use crate::annotation::ImageBuffer;
use crate::error::{AutomationError, Result};
use crate::protocol::{Modifiers, MouseButton, PointF};
use std::thread;
use std::time::Duration;

#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(windows)]
pub mod windows;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(not(target_arch = "wasm32"))]
pub mod browser;
#[cfg(not(target_arch = "wasm32"))]
pub mod android;
#[cfg(not(target_arch = "wasm32"))]
pub mod ios;

/// Geometry of a target application's client area in OS input coordinate space.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OsWindowRect {
    /// X coordinate of the client-area top-left in OS input coordinates.
    pub x: f64,
    /// Y coordinate of the client-area top-left in OS input coordinates.
    pub y: f64,
    /// Client-area width in OS input coordinates.
    pub width: f64,
    /// Client-area height in OS input coordinates.
    pub height: f64,
    /// Scale factor from FerroUI logical DIPs to OS input coordinates (`1.0` on macOS/Browser,
    /// DPI scale on Win32/X11, display density on Android, canvas scale on iOS Simulator).
    pub input_scale: f64,
}

impl OsWindowRect {
    /// Maps a point in FerroUI logical DIPs (window-local) to OS input coordinates.
    pub fn client_to_os(&self, point: PointF) -> PointF {
        let scale = if self.input_scale > 0.0 {
            self.input_scale
        } else {
            1.0
        };
        PointF::new(self.x + point.x * scale, self.y + point.y * scale)
    }
}

/// Cross-platform OS-level input & screen capture capabilities.
pub trait OsInteraction {
    /// Name of the active OS backend (e.g., `"macos-cgevent"`, `"windows-sendinput"`,
    /// `"linux-xtest"`, `"browser-cdp-input"`, `"android-adb"`, `"ios-simctl"`).
    fn backend_name(&self) -> &'static str;

    /// Returns `Ok(())` if the current environment has OS permission/display/device access.
    fn check_ready(&self) -> Result<()>;

    /// Moves the real OS pointer to OS coordinates `(x, y)`.
    fn mouse_move(&self, point: PointF) -> Result<()>;

    /// Clicks the real OS mouse button at OS coordinates `(x, y)`.
    fn mouse_click(&self, point: PointF, button: MouseButton) -> Result<()>;

    /// Double-clicks the real OS mouse button at OS coordinates `(x, y)`.
    fn mouse_double_click(&self, point: PointF, button: MouseButton) -> Result<()> {
        self.mouse_click(point, button)?;
        thread::sleep(Duration::from_millis(35));
        self.mouse_click(point, button)
    }

    /// Drags the real OS pointer from `from` to `to` while holding `button`.
    fn mouse_drag(
        &self,
        from: PointF,
        to: PointF,
        button: MouseButton,
        steps: u32,
    ) -> Result<()>;

    /// Dispatches a real OS mouse wheel scroll at `point` (`delta_y > 0` scrolls up, `< 0` scrolls down).
    fn mouse_wheel(&self, point: PointF, delta_x: f64, delta_y: f64) -> Result<()>;

    /// Presses and releases a named key (e.g. `"Return"`, `"Escape"`, `"Tab"`, `"A"`) with modifiers.
    fn key_press(&self, key: &str, modifiers: Modifiers) -> Result<()>;

    /// Types UTF-8 text through OS keyboard events.
    fn type_text(&self, text: &str) -> Result<()>;

    /// Performs a real OS touch tap (natively on Android/iOS/Browser CDP; falls back to primary click on desktop).
    fn touch_tap(&self, point: PointF) -> Result<()> {
        self.mouse_click(point, MouseButton::Left)
    }

    /// Performs a real OS touch swipe gesture from `from` to `to` over `duration_ms`.
    fn touch_swipe(&self, from: PointF, to: PointF, duration_ms: u32) -> Result<()> {
        let steps = (duration_ms / 20).clamp(4, 30);
        self.mouse_drag(from, to, MouseButton::Left, steps)
    }

    /// Captures the real OS screen / browser viewport / device framebuffer as an RGBA8 [`ImageBuffer`].
    fn capture_screen(&self) -> Result<ImageBuffer>;

    /// Captures the specific application window owned by `pid` when supported (falls back to `capture_screen`).
    fn capture_window_for_pid(&self, _pid: u32) -> Result<ImageBuffer> {
        self.capture_screen()
    }

    /// Returns the client-area rect in OS input coordinates for the window owned by `pid`.
    fn window_rect_for_pid(&self, _pid: u32) -> Result<OsWindowRect> {
        Err(AutomationError::unsupported(format!(
            "{} does not implement window_rect_for_pid",
            self.backend_name()
        )))
    }

    /// Brings the target application window owned by `pid` to the foreground for OS input.
    fn focus_window_for_pid(&self, _pid: u32) -> Result<()> {
        Ok(())
    }

    /// Clicks a button with `button_label` on a native OS modal dialog/sheet owned by `pid`
    /// (e.g., macOS `NSAlert` sheet via `AXSheets` -> `AXButton` -> `AXPress`).
    /// Returns `Ok(true)` if a matching native dialog button was found and pressed, `Ok(false)` otherwise.
    fn click_native_dialog_button(&self, _pid: u32, _button_label: &str) -> Result<bool> {
        Ok(false)
    }
}

/// Returns the native desktop OS interaction backend for the current host OS, if supported.
pub fn native_os() -> Option<Box<dyn OsInteraction>> {
    #[cfg(target_os = "macos")]
    {
        Some(Box::new(macos::MacOsBackend))
    }
    #[cfg(windows)]
    {
        Some(Box::new(windows::WindowsOsBackend))
    }
    #[cfg(target_os = "linux")]
    {
        Some(Box::new(linux::LinuxX11Backend))
    }
    #[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
    {
        None
    }
}
