//! ferroui-uwp
//!
//! FerroUI as a UWP application host on `CoreWindow`, without XAML: the view of
//! `CoreApplication`, a dispatcher on the `CoreDispatcher` of the window,
//! Skia rendering through ANGLE into a flip-model DXGI swap chain created with
//! `CreateSwapChainForCoreWindow`, gamepad & keyboard input, and WinRT on-screen
//! keyboard / IME support (`CoreTextEditContext` + `InputPane`).
//!
//! The design, decisions, console limits, and reuse from `ferroui-win32` are
//! documented in `docs/porting/uwp-xbox.md` (and compared against Xbox GDK in
//! `docs/gaming/xbox-gdk-and-consoles.md`). The crate compiles on every host;
//! Windows Runtime and DXGI calls compile on `cfg(windows)`, while all mapping,
//! layout, range-normalization, and WinRT IID verification logic compiles and
//! runs unit tests everywhere.
//!
//! An application calls [`run_app`] from `main` with a function that
//! configures its builder:
//!
//! ```ignore
//! fn main() {
//!     ferroui_uwp::run_app(|| AppBuilder::configure::<App>().use_skia().use_harfbuzz());
//! }
//! ```
//!
//! and sets its main view from `on_framework_initialization_completed`
//! through the single-view lifetime (`ISingleViewApplicationLifetime`).

#![cfg_attr(not(windows), allow(dead_code))]

#[macro_use]
mod interop;

mod app_data;
mod composition_surface;
mod core_window_surface;
#[cfg(all(windows, feature = "debug-server"))]
pub mod debug_server;
mod framework_view;
pub mod gamepad_state;
mod process_end;
mod uwp_dispatcher_impl;
#[cfg(windows)]
mod uwp_gamepad;
mod uwp_input;
mod uwp_log;
mod uwp_platform;
pub mod uwp_text_input;

#[cfg(windows)]
pub use app_data::{
    app_memory_usage, app_memory_usage_level, app_memory_usage_limit, log_app_memory,
};
pub use app_data::{
    is_high_memory_pressure, mebibytes, suggested_gpu_cache_bytes, HIGH_MEMORY_PRESSURE_LEVEL,
};
pub use composition_surface::SWAP_CHAIN_PANEL_DESCRIPTOR;
pub use core_window_surface::CORE_WINDOW_DESCRIPTOR;
#[cfg(windows)]
pub use core_window_surface::trim_graphics_device;
#[cfg(windows)]
pub use framework_view::{run_app, run_app_with_surface, run_raw_app, RawWindow};
pub use framework_view::UwpSurfaceKind;
pub use gamepad_state::{follow_active_gamepad, GamepadButtons, GamepadMotors, GamepadState};
#[cfg(windows)]
pub mod hdmi;

/// The package's persistent LocalState directory.
#[cfg(windows)]
pub fn local_state() -> Option<std::path::PathBuf> {
    app_data::local_folder()
}

/// The package's writable LocalCache directory (falling back to LocalState when unavailable).
#[cfg(windows)]
pub fn local_cache() -> Option<std::path::PathBuf> {
    app_data::local_cache_folder().or_else(app_data::local_folder)
}

/// Writes an application message to the host's diagnostics log.
#[cfg(windows)]
pub fn log_info(message: &str) {
    uwp_log::info(message);
}

#[cfg(windows)]
pub use process_end::end_process;
pub use uwp_input::{
    gamepad_key, is_gamepad_virtual_key, keyboard_modifiers, resolve_key_event, send_framework_key,
    virtual_keys, KeyAction, KeyInput,
};
#[cfg(windows)]
pub use uwp_platform::{current_hdmi_mode_summary, UwpLifetime};
pub use uwp_platform::{
    render_fps_from_refresh_hz, HdmiModeSummary, DEFAULT_RENDER_FPS, MAX_RENDER_FPS, MIN_RENDER_FPS,
};
pub use uwp_text_input::{
    core_text_scope_for_content_type, input_pane_transition, normalize_core_text_range,
    occluded_rect_from_winrt, received_text,
};
#[cfg(windows)]
pub use uwp_text_input::{UwpInputPane, UwpTextInputMethod};
