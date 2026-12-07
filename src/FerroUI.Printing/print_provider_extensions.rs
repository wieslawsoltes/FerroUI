//! `TopLevel.PrintProvider` as an extension of the top level, and the choice of the managed
//! provider on the application builder.
//!
//! `ferroui-controls` does not depend on this crate (hello world links none of printing), so the
//! top level has no field for the provider: the providers are kept here, per top level, held
//! weakly by the top level's side.

use crate::i_print_provider::{IPrintProvider, IPrintProviderFactory};
use crate::managed_print_provider::ManagedPrintProvider;
use ferroui_base::platform::IOptionalFeatureProvider;
use ferroui_base::{FerroLocator, LocatorExtensions, Ref, WeakRef};
use ferroui_controls::platform::ManagedSystemDialogsPreference;
use ferroui_controls::{AppBuilder, TopLevel};
use std::cell::RefCell;
use std::rc::Rc;

thread_local! {
    /// The print provider of each top level of the thread, created on first use. An entry whose
    /// top level is gone is dropped at the next lookup.
    static PROVIDERS: RefCell<Vec<(WeakRef<TopLevel>, Rc<dyn IPrintProvider>)>> = const { RefCell::new(Vec::new()) };
}

/// The print service of a top level (upstream-style `TopLevel.PrintProvider`), as
/// [`TopLevel::storage_provider`] is its file service.
pub trait TopLevelPrintExtensions {
    /// The print provider of the top level, created on first use and kept: the provider of the
    /// registered [`IPrintProviderFactory`]; else the [`ManagedPrintProvider`] when the
    /// application chose the managed system dialogs; else the platform's provider (the optional
    /// feature `dyn IPrintProvider` of the top level's platform implementation); else the
    /// [`ManagedPrintProvider`].
    fn print_provider(&self) -> Rc<dyn IPrintProvider>;
}

impl TopLevelPrintExtensions for TopLevel {
    fn print_provider(&self) -> Rc<dyn IPrintProvider> {
        let this: Ref<TopLevel> = self.to_ref();
        let (cached, gone) = PROVIDERS.with_borrow_mut(|providers| {
            let (live, gone): (Vec<_>, Vec<_>) =
                std::mem::take(providers).into_iter().partition(|(top_level, _)| top_level.upgrade().is_some());
            *providers = live;
            let cached = providers
                .iter()
                .find(|(top_level, _)| top_level.upgrade().is_some_and(|t| t == this))
                .map(|(_, provider)| provider.clone());
            (cached, gone)
        });
        // The providers of closed top levels are dropped outside the borrow: a provider may own
        // anything.
        drop(gone);
        if let Some(provider) = cached {
            return provider;
        }
        let provider = create_provider(&this);
        PROVIDERS.with_borrow_mut(|providers| providers.push((this.downgrade(), provider.clone())));
        provider
    }
}

/// The provider of a top level that has none yet; see [`TopLevelPrintExtensions::print_provider`].
fn create_provider(top_level: &Ref<TopLevel>) -> Rc<dyn IPrintProvider> {
    let locator = FerroLocator::current();
    if let Some(factory) = locator.get_service::<dyn IPrintProviderFactory>() {
        return factory.create_provider(top_level);
    }
    if locator.get_service::<ManagedSystemDialogsPreference>().is_none() {
        if let Some(platform_impl) = top_level.platform_impl() {
            let features: &dyn IOptionalFeatureProvider = &*platform_impl;
            if let Some(provider) = features.try_get::<dyn IPrintProvider>() {
                return provider;
            }
        }
        if let Some(provider) = native_provider(top_level) {
            return provider;
        }
    }
    Rc::new(ManagedPrintProvider::new(Some(top_level)))
}

/// The native provider of this crate for a top level of a platform whose crate cannot depend on
/// printing: the system's print dialogs of a Win32 window (#1887), the print portal of an X11 or
/// Wayland window (#1891).
#[allow(unused_variables)]
fn native_provider(top_level: &Ref<TopLevel>) -> Option<Rc<dyn IPrintProvider>> {
    #[cfg(windows)]
    if top_level.try_get_platform_handle().is_some_and(|handle| handle.handle_descriptor() == Some("HWND")) {
        return Some(crate::win32_print_provider::create(top_level));
    }
    #[cfg(target_os = "linux")]
    {
        let platform_impl = top_level.platform_impl()?;
        let features: &dyn IOptionalFeatureProvider = &*platform_impl;
        if let Some(window) = features.try_get::<dyn ferroui_freedesktop::IPortalParentWindow>() {
            return Some(crate::portal_print_provider::create(top_level, window));
        }
    }
    None
}

/// The factory of managed print providers.
struct ManagedPrintProviderFactory;

impl IPrintProviderFactory for ManagedPrintProviderFactory {
    fn create_provider(&self, top_level: &Ref<TopLevel>) -> Rc<dyn IPrintProvider> {
        Rc::new(ManagedPrintProvider::new(Some(top_level)))
    }
}

/// The printing extension of the application builder.
pub trait PrintingAppBuilderExtensions {
    /// Uses the [`ManagedPrintProvider`] for every top level, whatever the platform has. The
    /// managed system dialogs (`use_managed_system_dialogs` of `ferroui-dialogs`) choose it too.
    fn use_managed_print_provider(&self) -> AppBuilder;

    /// Uses the providers of `factory` for every top level.
    fn use_print_provider_factory(&self, factory: Rc<dyn IPrintProviderFactory>) -> AppBuilder;
}

impl PrintingAppBuilderExtensions for AppBuilder {
    fn use_managed_print_provider(&self) -> AppBuilder {
        self.use_print_provider_factory(Rc::new(ManagedPrintProviderFactory))
    }

    fn use_print_provider_factory(&self, factory: Rc<dyn IPrintProviderFactory>) -> AppBuilder {
        self.after_setup(move |_| {
            FerroLocator::current_mutable().bind::<dyn IPrintProviderFactory>().to_constant(factory.clone());
        })
    }
}
