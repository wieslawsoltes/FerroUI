//! Full native OS-level interaction, window management, clipboard, accessibility, display, and
//! screen/window capture backends across ALL 6 supported FerroUI platforms:
//! - Desktop macOS (`macos::MacOsBackend` — CoreGraphics `CGEventPost`, `CGWindowListCopyWindowInfo`,
//!   `AXUIElement` window/dialog/tree control, `screencapture`, `pbcopy`/`pbpaste`)
//! - Desktop Windows (`windows::WindowsOsBackend` — Win32 Per-Monitor DPI v2 `SendInput`,
//!   `InitializeTouchInjection`/`InjectTouchInput`, `EnumWindows`/`SetWindowPos`/`SW_*`, `BitBlt`/
//!   `PrintWindow`, Win32 `CF_UNICODETEXT` Clipboard, `#32770` native dialog control)
//! - Desktop Linux (`linux::LinuxX11Backend` — runtime `dlopen` of `libX11` + `libXtst`, `XTest`,
//!   `XGetImage`, EWMH `_NET_WM_PID`/`_NET_WM_STATE`/`_NET_CLOSE_WINDOW`, `XMoveResizeWindow`,
//!   clipboard, works on X11 & Xvfb with zero build-time X11 link dependencies)
//! - Browser WASM (`browser::BrowserCdpOsBackend` — Chrome DevTools Protocol `Input.*`, multi-touch
//!   pinch, `Page.captureScreenshot`, `Page.handleJavaScriptDialog`, `Emulation.*`, `Browser.*`,
//!   `Accessibility.getFullAXTree`, Clipboard)
//! - Mobile Android (`android::AndroidAdbBackend` — `adb shell input`, `keycombination`, `wm`,
//!   `screencap`, `uiautomator dump` accessibility & native `AlertDialog` tapping, `cmd uimode`,
//!   `cmd clipboard`, `user_rotation`)
//! - Mobile iOS Simulator (`ios::IosSimctlBackend` — `xcrun simctl` + macOS Quartz/AX
//!   `Simulator.app` canvas injection, Option-drag 2-finger pinch, `pbcopy`/`pbpaste`,
//!   `ui appearance`, window/AX tree inspection)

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

/// Native OS display metrics reported by [`OsInteraction::screen_info`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OsScreenInfo {
    /// Display width in OS pixels (or logical points on macOS/Browser).
    pub width: u32,
    /// Display height in OS pixels (or logical points on macOS/Browser).
    pub height: u32,
    /// Native display pixel density / DPI scale factor (e.g., `1.0`, `2.0`, `2.625`, `3.0`).
    pub scale: f64,
    /// Current screen orientation (`"landscape"` or `"portrait"`).
    pub orientation: String,
}

/// Top-level native OS window descriptor returned by [`OsInteraction::list_windows`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OsWindowInfo {
    /// Native OS window handle / CGWindowID / X11 Window ID.
    pub id: u64,
    /// Owner process identifier (0 if unavailable).
    pub pid: u32,
    /// Native OS window title.
    pub title: String,
    /// Window rectangle in OS coordinate space.
    pub bounds: OsWindowRect,
    /// Whether this window currently holds OS foreground focus.
    pub focused: bool,
    /// Whether this window is currently minimized / iconified.
    pub minimized: bool,
}

/// Advertised native capability flags for an [`OsInteraction`] backend.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OsCapabilities {
    pub mouse: bool,
    pub keyboard: bool,
    pub touch: bool,
    pub multi_touch: bool,
    pub window_management: bool,
    pub clipboard: bool,
    pub native_dialogs: bool,
    pub accessibility_tree: bool,
    pub appearance: bool,
    pub orientation: bool,
}

/// Parses a human-readable key chord such as `"Ctrl+Shift+A"`, `"Cmd+C"`, or `"Alt+F4"` into
/// `(key_name, Modifiers)`.
pub fn parse_key_chord(gesture: &str) -> (String, Modifiers) {
    let mut mods = Modifiers::NONE;
    let mut main_key = String::new();
    for part in gesture.split('+').map(str::trim).filter(|s| !s.is_empty()) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => mods.ctrl = true,
            "shift" => mods.shift = true,
            "alt" | "opt" | "option" => mods.alt = true,
            "meta" | "cmd" | "command" | "super" | "win" => mods.meta = true,
            _ => main_key = part.to_owned(),
        }
    }
    if main_key.is_empty() {
        main_key = gesture.trim().to_owned();
    }
    (main_key, mods)
}

/// Normalizes a virtual-screen pixel coordinate into Win32 `SendInput` `MOUSEEVENTF_ABSOLUTE`
/// `[0, 65535]` space (shared across Windows backend & cross-platform formal verification).
pub fn normalize_win32_absolute(coord: f64, origin: f64, extent: f64) -> i32 {
    let span = extent.max(1.0);
    let raw = (((coord - origin + 0.5) * 65536.0) / span).floor() as i32;
    raw.clamp(0, 65535)
}

/// Maps an iOS logical point inside `(ios_width, ios_height)` onto the live macOS `Simulator.app`
/// canvas rectangle `rect`. Returns `None` if either geometry has non-positive extents.
pub fn map_ios_canvas_point(
    ios_point: PointF,
    ios_width: f64,
    ios_height: f64,
    rect: OsWindowRect,
) -> Option<PointF> {
    if ios_width <= 1.0 || ios_height <= 1.0 || rect.width <= 1.0 || rect.height <= 1.0 {
        return None;
    }
    let sx = rect.width / ios_width;
    let sy = rect.height / ios_height;
    Some(PointF::new(
        rect.x + ios_point.x * sx,
        rect.y + ios_point.y * sy,
    ))
}

/// Computes Chrome DevTools Protocol `Input.dispatchKeyEvent` modifier bitmask
/// (`Alt = 1`, `Ctrl = 2`, `Meta = 4`, `Shift = 8`).
pub fn cdp_modifiers_mask(mods: Modifiers) -> u32 {
    let mut m = 0u32;
    if mods.alt {
        m |= 1;
    }
    if mods.ctrl {
        m |= 2;
    }
    if mods.meta {
        m |= 4;
    }
    if mods.shift {
        m |= 8;
    }
    m
}

/// Cross-platform full native OS-level input, windowing, clipboard, accessibility & capture trait.
pub trait OsInteraction {
    /// Name of the active OS backend (e.g., `"macos-cgevent"`, `"windows-sendinput"`,
    /// `"linux-xtest"`, `"browser-cdp-input"`, `"android-adb"`, `"ios-simctl"`).
    fn backend_name(&self) -> &'static str;

    /// Reports the native capabilities supported by this OS backend.
    fn capabilities(&self) -> OsCapabilities {
        OsCapabilities {
            mouse: true,
            keyboard: true,
            touch: false,
            multi_touch: false,
            window_management: false,
            clipboard: false,
            native_dialogs: false,
            accessibility_tree: false,
            appearance: false,
            orientation: false,
        }
    }

    /// Returns `Ok(())` if the current environment has OS permission/display/device access.
    fn check_ready(&self) -> Result<()>;

    /// Queries native display resolution, DPI scale factor, and orientation.
    fn screen_info(&self) -> Result<OsScreenInfo> {
        let shot = self.capture_screen()?;
        Ok(OsScreenInfo {
            width: shot.width,
            height: shot.height,
            scale: 1.0,
            orientation: if shot.height > shot.width {
                "portrait".to_owned()
            } else {
                "landscape".to_owned()
            },
        })
    }

    // -------------------------------------------------------------------------
    // Pointer / Mouse Input
    // -------------------------------------------------------------------------

    /// Moves the real OS pointer to OS coordinates `(x, y)`.
    fn mouse_move(&self, point: PointF) -> Result<()>;

    /// Presses and holds the real OS mouse `button` at `point`.
    fn mouse_down(&self, point: PointF, button: MouseButton) -> Result<()> {
        let _ = (point, button);
        Err(AutomationError::unsupported(format!(
            "{} does not implement mouse_down",
            self.backend_name()
        )))
    }

    /// Releases the real OS mouse `button` at `point`.
    fn mouse_up(&self, point: PointF, button: MouseButton) -> Result<()> {
        let _ = (point, button);
        Err(AutomationError::unsupported(format!(
            "{} does not implement mouse_up",
            self.backend_name()
        )))
    }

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

    // -------------------------------------------------------------------------
    // Keyboard Input
    // -------------------------------------------------------------------------

    /// Presses and holds a single named key without releasing it.
    fn key_down(&self, key: &str) -> Result<()> {
        let _ = key;
        Err(AutomationError::unsupported(format!(
            "{} does not implement key_down",
            self.backend_name()
        )))
    }

    /// Releases a previously held named key.
    fn key_up(&self, key: &str) -> Result<()> {
        let _ = key;
        Err(AutomationError::unsupported(format!(
            "{} does not implement key_up",
            self.backend_name()
        )))
    }

    /// Presses and releases a named key (e.g. `"Return"`, `"Escape"`, `"Tab"`, `"F5"`, `"A"`) with modifiers.
    fn key_press(&self, key: &str, modifiers: Modifiers) -> Result<()>;

    /// Parses and sends a chord gesture (e.g. `"Ctrl+A"`, `"Cmd+C"`, `"Shift+Tab"`).
    fn key_chord(&self, gesture: &str) -> Result<()> {
        let (key, mods) = parse_key_chord(gesture);
        self.key_press(&key, mods)
    }

    /// Types UTF-8 text through OS keyboard events.
    fn type_text(&self, text: &str) -> Result<()>;

    // -------------------------------------------------------------------------
    // Touch & Multi-Touch Gestures
    // -------------------------------------------------------------------------

    /// Performs a real OS touch tap (natively on Android/iOS/Browser CDP/Windows Touch; falls back to primary click on desktop).
    fn touch_tap(&self, point: PointF) -> Result<()> {
        self.mouse_click(point, MouseButton::Left)
    }

    /// Performs a real OS touch double-tap at `point`.
    fn touch_double_tap(&self, point: PointF) -> Result<()> {
        self.touch_tap(point)?;
        thread::sleep(Duration::from_millis(60));
        self.touch_tap(point)
    }

    /// Performs a real OS touch long-press at `point` for `duration_ms`.
    fn touch_long_press(&self, point: PointF, duration_ms: u32) -> Result<()> {
        let dur = Duration::from_millis(u64::from(duration_ms.clamp(150, 4000)));
        if self.mouse_down(point, MouseButton::Left).is_ok() {
            thread::sleep(dur);
            self.mouse_up(point, MouseButton::Left)
        } else {
            self.touch_swipe(point, point, duration_ms)
        }
    }

    /// Performs a real OS touch swipe gesture from `from` to `to` over `duration_ms`.
    fn touch_swipe(&self, from: PointF, to: PointF, duration_ms: u32) -> Result<()> {
        let steps = (duration_ms / 20).clamp(4, 30);
        self.mouse_drag(from, to, MouseButton::Left, steps)
    }

    /// Performs a real OS 2-finger pinch gesture centered at `center` moving from `start_radius`
    /// to `end_radius` over `duration_ms` (`end_radius > start_radius` zooms in / spreads apart).
    fn touch_pinch(
        &self,
        center: PointF,
        start_radius: f64,
        end_radius: f64,
        duration_ms: u32,
    ) -> Result<()> {
        let _ = (center, start_radius, end_radius, duration_ms);
        Err(AutomationError::unsupported(format!(
            "{} does not implement native multi-touch pinch",
            self.backend_name()
        )))
    }

    // -------------------------------------------------------------------------
    // Screen & Window Capture
    // -------------------------------------------------------------------------

    /// Captures the real OS screen / browser viewport / device framebuffer as an RGBA8 [`ImageBuffer`].
    fn capture_screen(&self) -> Result<ImageBuffer>;

    /// Captures the specific application window owned by `pid` when supported (falls back to `capture_screen`).
    fn capture_window_for_pid(&self, _pid: u32) -> Result<ImageBuffer> {
        self.capture_screen()
    }

    // -------------------------------------------------------------------------
    // Native OS Window Management
    // -------------------------------------------------------------------------

    /// Lists visible top-level OS windows.
    fn list_windows(&self) -> Result<Vec<OsWindowInfo>> {
        Ok(Vec::new())
    }

    /// Lists visible top-level OS windows owned by `pid`.
    fn list_windows_for_pid(&self, pid: u32) -> Result<Vec<OsWindowInfo>> {
        Ok(self
            .list_windows()?
            .into_iter()
            .filter(|w| pid == 0 || w.pid == pid)
            .collect())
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

    /// Moves the primary native OS window owned by `pid` to `(x, y)` in OS coordinates.
    fn move_window_for_pid(&self, _pid: u32, _x: f64, _y: f64) -> Result<()> {
        Err(AutomationError::unsupported(format!(
            "{} does not implement move_window_for_pid",
            self.backend_name()
        )))
    }

    /// Resizes the primary native OS window owned by `pid` to `(width, height)` in OS coordinates.
    fn resize_window_for_pid(&self, _pid: u32, _width: f64, _height: f64) -> Result<()> {
        Err(AutomationError::unsupported(format!(
            "{} does not implement resize_window_for_pid",
            self.backend_name()
        )))
    }

    /// Minimizes / iconifies the primary native OS window owned by `pid`.
    fn minimize_window_for_pid(&self, _pid: u32) -> Result<()> {
        Err(AutomationError::unsupported(format!(
            "{} does not implement minimize_window_for_pid",
            self.backend_name()
        )))
    }

    /// Maximizes / zooms the primary native OS window owned by `pid`.
    fn maximize_window_for_pid(&self, _pid: u32) -> Result<()> {
        Err(AutomationError::unsupported(format!(
            "{} does not implement maximize_window_for_pid",
            self.backend_name()
        )))
    }

    /// Restores the primary native OS window owned by `pid` from minimized/maximized state.
    fn restore_window_for_pid(&self, _pid: u32) -> Result<()> {
        Err(AutomationError::unsupported(format!(
            "{} does not implement restore_window_for_pid",
            self.backend_name()
        )))
    }

    /// Politely requests the primary native OS window owned by `pid` to close.
    fn close_window_for_pid(&self, _pid: u32) -> Result<()> {
        Err(AutomationError::unsupported(format!(
            "{} does not implement close_window_for_pid",
            self.backend_name()
        )))
    }

    // -------------------------------------------------------------------------
    // Native OS Clipboard
    // -------------------------------------------------------------------------

    /// Reads plain UTF-8 text from the real OS system clipboard.
    fn get_clipboard(&self) -> Result<String> {
        Err(AutomationError::unsupported(format!(
            "{} does not implement get_clipboard",
            self.backend_name()
        )))
    }

    /// Writes plain UTF-8 text to the real OS system clipboard.
    fn set_clipboard(&self, _text: &str) -> Result<()> {
        Err(AutomationError::unsupported(format!(
            "{} does not implement set_clipboard",
            self.backend_name()
        )))
    }

    // -------------------------------------------------------------------------
    // Native OS Dialogs, Accessibility & System Appearance / Orientation
    // -------------------------------------------------------------------------

    /// Clicks a button with `button_label` on a native OS modal dialog/sheet owned by `pid`
    /// (macOS `AXSheets` `AXPress`, Windows `#32770` `BM_CLICK`, Android `uiautomator` tap,
    /// Browser CDP `Page.handleJavaScriptDialog`, Linux `WM_TRANSIENT_FOR`).
    /// Returns `Ok(true)` if a matching native dialog button was found and pressed, `Ok(false)` otherwise.
    fn click_native_dialog_button(&self, _pid: u32, _button_label: &str) -> Result<bool> {
        Ok(false)
    }

    /// Returns a text/XML/JSON summary of the native OS accessibility / window tree for `pid`.
    fn native_accessibility_summary(&self, _pid: u32) -> Result<String> {
        Err(AutomationError::unsupported(format!(
            "{} does not implement native_accessibility_summary",
            self.backend_name()
        )))
    }

    /// Switches native OS dark/light appearance where supported (iOS, Android, Browser CDP).
    fn set_appearance(&self, _dark: bool) -> Result<()> {
        Err(AutomationError::unsupported(format!(
            "{} does not implement set_appearance",
            self.backend_name()
        )))
    }

    /// Switches native OS screen orientation where supported (Android, Browser CDP, iOS).
    fn set_orientation(&self, _landscape: bool) -> Result<()> {
        Err(AutomationError::unsupported(format!(
            "{} does not implement set_orientation",
            self.backend_name()
        )))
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
