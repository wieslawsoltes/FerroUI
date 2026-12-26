//! Process-wide optional application name hook.
//!
//! Allows standalone platform layers (such as AT-SPI) to query a human-readable
//! application name without depending on `ferroui-controls::Application`.

use std::cell::Cell;
use std::sync::RwLock;

static APPLICATION_NAME_PROVIDER: RwLock<Option<fn() -> Option<String>>> = RwLock::new(None);
static APPLICATION_NAME_OVERRIDE: RwLock<Option<String>> = RwLock::new(None);

crate::ferro_thread_local! {
    static IS_DESIGN_MODE: Cell<bool> = const { Cell::new(false) };
}

/// Registers a provider returning the current application's display name.
pub fn register_application_name_provider(provider: fn() -> Option<String>) {
    if let Ok(mut guard) = APPLICATION_NAME_PROVIDER.write() {
        *guard = Some(provider);
    }
}

/// Sets or clears an explicit standalone application display name override.
///
/// Standalone hosts without `ferroui-controls::Application` can call this so
/// platform backends (macOS menu bar/dock, Linux AT-SPI) pick up the app name.
pub fn set_application_name(name: Option<String>) {
    if let Ok(mut guard) = APPLICATION_NAME_OVERRIDE.write() {
        *guard = name;
    }
}

/// Returns the current application name from an explicit override or registered provider.
pub fn application_name() -> Option<String> {
    if let Ok(guard) = APPLICATION_NAME_OVERRIDE.read() {
        if let Some(name) = guard.as_ref() {
            return Some(name.clone());
        }
    }
    let provider = APPLICATION_NAME_PROVIDER.read().ok().and_then(|guard| *guard);
    provider.and_then(|f| f())
}

/// Returns whether the current thread is running in design mode (e.g., XAML previewer).
pub fn is_design_mode() -> bool {
    IS_DESIGN_MODE.get()
}

/// Sets whether the current thread is running in design mode.
pub fn set_is_design_mode(value: bool) {
    IS_DESIGN_MODE.set(value);
}
