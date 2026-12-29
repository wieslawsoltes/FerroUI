use super::ShutdownRequestedEventArgs;
use ferroui_platform_core::IDisposable;
use std::rc::Rc;

/// The application lifetime events of the platform.
pub trait IPlatformLifetimeEventsImpl {
    /// Raised by the platform when a shutdown is requested.
    ///
    /// Disposing the returned value removes the handler.
    fn shutdown_requested(&self, handler: Rc<dyn Fn(&ShutdownRequestedEventArgs)>) -> Rc<dyn IDisposable>;
}
