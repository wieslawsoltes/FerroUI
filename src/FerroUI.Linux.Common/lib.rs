//! Shared Unix/Linux windowing helpers for `ferroui-x11`, `ferroui-wayland`, and
//! `ferroui-linuxframebuffer`, extracted so Wayland and framebuffer backends have zero
//! dependency on `ferroui-x11`.

pub mod scan_code_key_map;

#[cfg(unix)]
pub mod dispatching;
#[cfg(unix)]
pub mod interop;
#[cfg(unix)]
pub mod pixel_buffer;
#[cfg(unix)]
pub mod raw_event_grouping;
#[cfg(unix)]
pub mod selections;
#[cfg(unix)]
pub mod x11_icon_loader;

pub use scan_code_key_map::physical_key_from_scan_code;
#[cfg(unix)]
pub use x11_icon_loader::{X11IconData as LinuxIconData, X11IconLoader as LinuxIconLoader};
