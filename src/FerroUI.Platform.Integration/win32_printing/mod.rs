//! Windows native print dialogs and WinRT `PrintManager` integration for FerroUI top levels.
//!
//! Lives in `ferroui-platform-integration` so `ferroui-win32` stays completely decoupled from
//! `ferroui-printing`, `ferroui-base`, `ferroui-controls`, and the `windows` WinRT bindings.

mod win32_print_mapping;
#[cfg(windows)]
mod win32_print_provider;
#[cfg(windows)]
mod win32_print_ui;

#[cfg(windows)]
use ferroui_base::{FerroLocator, LocatorExtensions, Ref};
#[cfg(windows)]
use ferroui_controls::TopLevel;
#[cfg(windows)]
use ferroui_printing::{IPrintProvider, IPrintProviderFactory};
#[cfg(windows)]
use std::rc::Rc;

/// Creates the native Windows print provider for `top_level`.
#[cfg(windows)]
pub fn create_win32_print_provider(top_level: &Ref<TopLevel>) -> Rc<dyn IPrintProvider> {
    win32_print_provider::create(top_level)
}

/// Factory creating the native Windows print provider for FerroUI top-level windows.
#[cfg(windows)]
pub struct Win32PrintProviderFactory;

#[cfg(windows)]
impl IPrintProviderFactory for Win32PrintProviderFactory {
    fn create_provider(&self, top_level: &Ref<TopLevel>) -> Rc<dyn IPrintProvider> {
        win32_print_provider::create(top_level)
    }
}

/// Registers [`Win32PrintProviderFactory`] in the global service locator if no
/// [`IPrintProviderFactory`] is registered yet.
#[cfg(windows)]
pub fn register_win32_print_provider() {
    if FerroLocator::current().get_service::<dyn IPrintProviderFactory>().is_none() {
        FerroLocator::current_mutable()
            .bind::<dyn IPrintProviderFactory>()
            .to_constant(Rc::new(Win32PrintProviderFactory) as Rc<dyn IPrintProviderFactory>);
    }
}
