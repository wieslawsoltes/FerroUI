use super::{
    ControlledApplicationLifetimeExitEventArgs, ControlledApplicationLifetimeStartupEventArgs, IApplicationLifetime,
};
use ferroui_base::reactive::Subscription;
use std::rc::Rc;

/// A lifetime whose end is controlled by the application.
pub trait IControlledApplicationLifetime: IApplicationLifetime {
    /// Raised when the application is starting. Dropping or disposing the
    /// returned guard unsubscribes; [`Subscription::detach`] keeps the handler
    /// for the life of the lifetime (#1911).
    fn startup(&self, handler: Rc<dyn Fn(&ControlledApplicationLifetimeStartupEventArgs)>) -> Subscription;

    /// Raised when the application is exiting. Dropping or disposing the
    /// returned guard unsubscribes; [`Subscription::detach`] keeps the handler
    /// for the life of the lifetime (#1911).
    fn exit(&self, handler: Rc<dyn Fn(&ControlledApplicationLifetimeExitEventArgs)>) -> Subscription;

    /// Shuts down the application and sets the exit code that is returned to
    /// the operating system.
    ///
    /// `exit_code` is an integer exit code for an application; the default
    /// exit code is 0.
    fn shutdown(&self, exit_code: i32);
}
