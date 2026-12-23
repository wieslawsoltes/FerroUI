//! Native OS-level interaction and screen/window capture backends for macOS, Windows, and Linux.
//!
//! Enables real desktop mouse/keyboard injection and OS compositor screen capture alongside
//! FerroUI's semantic element queries.

use crate::annotation::ImageBuffer;
use crate::error::Result;
use crate::protocol::{MouseButton, PointF};

#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(windows)]
pub mod windows;
#[cfg(target_os = "linux")]
pub mod linux;

/// Cross-platform OS-level input & capture capabilities.
pub trait OsInteraction {
    /// Name of the active OS backend (e.g., `"macos-cgevent"`, `"windows-sendinput"`, `"linux-xtest"`).
    fn backend_name(&self) -> &'static str;

    /// Returns `Ok(())` if the current process has OS permission/display access to inject input.
    fn check_ready(&self) -> Result<()>;

    /// Moves the real OS pointer to desktop coordinates `(x, y)`.
    fn mouse_move(&self, point: PointF) -> Result<()>;

    /// Clicks the real OS mouse button at desktop coordinates `(x, y)`.
    fn mouse_click(&self, point: PointF, button: MouseButton) -> Result<()>;

    /// Types UTF-8 text through OS keyboard events.
    fn type_text(&self, text: &str) -> Result<()>;

    /// Captures the real desktop screen (or active window) as an RGBA8 [`ImageBuffer`].
    fn capture_screen(&self) -> Result<ImageBuffer>;
}

/// Returns the native OS interaction backend for the current target OS, if supported.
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
