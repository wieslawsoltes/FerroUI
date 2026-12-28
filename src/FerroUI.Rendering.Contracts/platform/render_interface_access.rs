//! Access to the platform render interface.

use crate::ferro_locator::FrequentService;
use crate::platform::IPlatformRenderInterface;
use crate::{FerroLocator, LocatorExtensions};
use std::rc::Rc;

crate::ferro_thread_local! {
    static CURRENT: FrequentService<dyn IPlatformRenderInterface> = const { FrequentService::new() };
}

/// What makes the renderer of a thread that has none ([`set_render_interface_of_threads`]).
#[cfg(feature = "language-binding")]
static OF_THREADS: std::sync::OnceLock<fn() -> Rc<dyn IPlatformRenderInterface>> = std::sync::OnceLock::new();

/// Gives every thread without a renderer one when it first asks for it. The program of a binding of another language makes bitmaps on any thread, and
/// the services of FerroUI are those of a thread. The first of them stays.
#[cfg(feature = "language-binding")]
#[doc(hidden)]
pub fn set_render_interface_of_threads(make: fn() -> Rc<dyn IPlatformRenderInterface>) {
    OF_THREADS.get_or_init(|| make);
}

/// The platform render interface registered by the rendering backend.
///
/// Panics if no rendering backend has been registered.
pub fn render_interface() -> Rc<dyn IPlatformRenderInterface> {
    CURRENT.with(FrequentService::get).unwrap_or_else(first_render_interface)
}

#[cold]
fn first_render_interface() -> Rc<dyn IPlatformRenderInterface> {
    #[cfg(feature = "language-binding")]
    if let Some(make) = OF_THREADS.get() {
        FerroLocator::current_mutable().bind::<dyn IPlatformRenderInterface>().to_constant(make());
    }
    FerroLocator::current().get_required_service::<dyn IPlatformRenderInterface>()
}
