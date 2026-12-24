use crate::reactive::Subscription;
use std::rc::Rc;

/// Something that tells when it has been closed.
pub trait ICloseable {
    /// Raised when the object has been closed. Dropping or disposing the
    /// returned guard unsubscribes; [`Subscription::detach`] keeps the handler
    /// for the life of the object (#1911).
    fn closed(&self, handler: Rc<dyn Fn()>) -> Subscription;
}
