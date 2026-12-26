//! Input of the Windows backend: the key tables, the devices, the input
//! method of the system and its input pane.

mod imm32_caret_manager;
mod imm32_context;
mod imm32_input_method;
mod key_interop;
mod keyboard_layout_table;
mod windows_input_pane;
mod windows_keyboard_device;
#[cfg(windows)]
mod windows_mouse_device;

pub use key_interop::KeyInterop;
#[cfg(windows)]
pub(crate) use keyboard_layout_table::KeyboardLayoutTable;
pub use windows_keyboard_device::WindowsKeyboardDevice;
#[cfg(windows)]
pub use windows_mouse_device::{release_window_capture, set_window_capture};

#[cfg(windows)]
pub(crate) use imm32_input_method::{Imm32InputMethod, Imm32Parent};
#[cfg(windows)]
pub(crate) use windows_input_pane::WindowsInputPane;
