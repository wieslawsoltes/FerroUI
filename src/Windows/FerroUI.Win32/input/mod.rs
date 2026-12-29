//! Input of the Windows backend: the key tables, the devices, the input
//! method of the system and its input pane.

mod game_input;
mod imm32_caret_manager;
mod imm32_context;
mod imm32_input_method;
mod key_interop;
mod keyboard_layout_table;
mod windows_input_pane;
mod windows_keyboard_device;
#[cfg(windows)]
mod windows_mouse_device;
mod xbox_osk;

pub use game_input::{
    decode_game_input_reading, decode_xinput_reading, game_input_buttons, map_game_input_buttons,
    map_xinput_buttons, probe_windows_gamepad_backend, select_windows_gamepad_backend,
    DecodedWindowsGamepad, GameInputBackendKind, GameInputGamepadReading, GameInputRumbleParams,
    XInputGamepadReading,
};
pub use key_interop::KeyInterop;
#[cfg(windows)]
pub(crate) use keyboard_layout_table::KeyboardLayoutTable;
pub use windows_keyboard_device::WindowsKeyboardDevice;
#[cfg(windows)]
pub use windows_mouse_device::{release_window_capture, set_window_capture};
pub use xbox_osk::{
    map_content_type_to_xbox_scope, XGameUiTextEntryInputScope, XboxOskState, XboxTextInputMethod,
};

#[cfg(windows)]
pub(crate) use imm32_input_method::{Imm32InputMethod, Imm32Parent};
#[cfg(windows)]
pub(crate) use windows_input_pane::WindowsInputPane;
