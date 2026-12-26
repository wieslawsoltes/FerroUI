//! Access to the platform render interface.

use crate::ferro_locator::FrequentService;
use crate::platform::IPlatformRenderInterface;
use crate::{FerroLocator, LocatorExtensions};
use std::rc::Rc;

crate::ferro_thread_local! {
    static CURRENT: FrequentService<dyn IPlatformRenderInterface> = const { FrequentService::new() };
}

/// Whether this thread has a renderer: the same look as [`render_interface`], for a binding of another language that gives a thread one.
#[cfg(feature = "language-binding")]
#[doc(hidden)]
pub fn has_render_interface() -> bool {
    CURRENT.with(FrequentService::get).is_some()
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
