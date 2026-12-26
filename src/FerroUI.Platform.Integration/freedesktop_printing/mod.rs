//! FreeDesktop print portal (`org.freedesktop.portal.Print`) integration for FerroUI top levels.
//!
//! Lives in `ferroui-platform-integration` so `ferroui-freedesktop`, `ferroui-x11`, and
//! `ferroui-wayland` stay completely decoupled from `ferroui-printing`, `ferroui-base`,
//! and `ferroui-controls`.

mod portal_print_mapping;
#[cfg(all(unix, not(target_os = "macos"), not(target_os = "ios")))]
mod portal_print_provider;

#[cfg(all(unix, not(target_os = "macos"), not(target_os = "ios")))]
pub use portal_print_provider::PortalPrintProvider;

#[cfg(all(unix, not(target_os = "macos"), not(target_os = "ios")))]
use ferroui_base::platform::IOptionalFeatureProvider;
#[cfg(all(unix, not(target_os = "macos"), not(target_os = "ios")))]
use ferroui_base::{FerroLocator, LocatorExtensions, Ref};
#[cfg(all(unix, not(target_os = "macos"), not(target_os = "ios")))]
use ferroui_controls::platform::ManagedSystemDialogsPreference;
#[cfg(all(unix, not(target_os = "macos"), not(target_os = "ios")))]
use ferroui_controls::TopLevel;
#[cfg(all(unix, not(target_os = "macos"), not(target_os = "ios")))]
use ferroui_printing::{IPrintProvider, IPrintProviderFactory, ManagedPrintProvider};
#[cfg(all(unix, not(target_os = "macos"), not(target_os = "ios")))]
use std::rc::Rc;

/// Factory creating [`PortalPrintProvider`] for top-level windows exposing
/// [`ferroui_freedesktop::IPortalParentWindow`].
#[cfg(all(unix, not(target_os = "macos"), not(target_os = "ios")))]
pub struct PortalPrintProviderFactory;

#[cfg(all(unix, not(target_os = "macos"), not(target_os = "ios")))]
impl IPrintProviderFactory for PortalPrintProviderFactory {
    fn create_provider(&self, top_level: &Ref<TopLevel>) -> Rc<dyn IPrintProvider> {
        if FerroLocator::current().get_service::<ManagedSystemDialogsPreference>().is_none() {
            if let Some(platform_impl) = top_level.platform_impl() {
                let features: &dyn IOptionalFeatureProvider = &*platform_impl;
                if let Some(parent) = features.try_get::<dyn ferroui_freedesktop::IPortalParentWindow>() {
                    return Rc::new(PortalPrintProvider::new(top_level, parent));
                }
            }
        }
        Rc::new(ManagedPrintProvider::new(Some(top_level)))
    }
}

/// Registers [`PortalPrintProviderFactory`] in the global service locator if no
/// [`IPrintProviderFactory`] is registered yet.
#[cfg(all(unix, not(target_os = "macos"), not(target_os = "ios")))]
pub fn register_portal_print_provider() {
    if FerroLocator::current().get_service::<dyn IPrintProviderFactory>().is_none() {
        FerroLocator::current_mutable()
            .bind::<dyn IPrintProviderFactory>()
            .to_constant(Rc::new(PortalPrintProviderFactory) as Rc<dyn IPrintProviderFactory>);
    }
}
