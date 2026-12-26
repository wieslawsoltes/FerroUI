//! Access to the platform render interface.

use crate::ferro_locator::FrequentService;
use crate::platform::IPlatformRenderInterface;
use crate::{FerroLocator, LocatorExtensions};
use std::rc::Rc;

crate::ferro_thread_local! {
    static CURRENT: FrequentService<dyn IPlatformRenderInterface> = const { FrequentService::new() };
}

/// The platform render interface registered by the rendering backend.
///
/// Panics if no rendering backend has been registered.
pub fn render_interface() -> Rc<dyn IPlatformRenderInterface> {
    match CURRENT.with(FrequentService::get) {
        Some(render_interface) => render_interface,
        None => FerroLocator::current().get_required_service::<dyn IPlatformRenderInterface>(),
    }
}
