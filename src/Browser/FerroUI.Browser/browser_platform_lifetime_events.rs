use ferroui_platform_core::{Disposable, IDisposable};
use ferroui_platform_core::utilities::HandlerList;
use ferroui_windowing_contracts::platform::ShutdownRequestedEventArgs;
use ferroui_windowing_contracts::platform::IPlatformLifetimeEventsImpl;
use std::rc::Rc;

/// Platform application lifetime events for the browser backend.
///
/// Raised on final non-BFCache page teardown (`pagehide` when `event.persisted` is
/// `false`) after `BrowserAppState::on_before_unload` has flushed and persisted
/// open child window snapshots. Keeping `shutdown_requested` out of `beforeunload`
/// ensures canceling an unload prompt ("Stay on page") never destroys child windows
/// or shuts down `Dispatcher::ui_thread()`.
#[derive(Default)]
pub struct BrowserPlatformLifetimeEvents {
    shutdown_requested: Rc<HandlerList<dyn Fn(&ShutdownRequestedEventArgs)>>,
}

impl BrowserPlatformLifetimeEvents {
    pub fn new() -> Rc<Self> {
        Rc::new(Self::default())
    }

    /// Raises `shutdown_requested`. Returns `true` if any subscriber canceled shutdown.
    pub fn raise_shutdown_requested(&self) -> bool {
        let args = ShutdownRequestedEventArgs::new();
        for (_, handler) in self.shutdown_requested.snapshot().iter() {
            handler(&args);
        }
        args.cancel()
    }
}

impl IPlatformLifetimeEventsImpl for BrowserPlatformLifetimeEvents {
    fn shutdown_requested(&self, handler: Rc<dyn Fn(&ShutdownRequestedEventArgs)>) -> Rc<dyn IDisposable> {
        let token = self.shutdown_requested.add(handler);
        let handlers = self.shutdown_requested.clone();
        Disposable::create(move || {
            handlers.remove(token);
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn shutdown_requested_is_not_canceled_by_default() {
        let events = BrowserPlatformLifetimeEvents::new();
        assert!(!events.raise_shutdown_requested());
    }

    #[test]
    fn shutdown_requested_propagates_cancel_and_disposes_subscription() {
        let events = BrowserPlatformLifetimeEvents::new();
        let called = Rc::new(Cell::new(0));
        let sub = events.shutdown_requested({
            let called = called.clone();
            Rc::new(move |args| {
                called.set(called.get() + 1);
                args.set_cancel(true);
            })
        });

        assert!(events.raise_shutdown_requested());
        assert_eq!(1, called.get());

        sub.dispose();
        assert!(!events.raise_shutdown_requested());
        assert_eq!(1, called.get());
    }
}
