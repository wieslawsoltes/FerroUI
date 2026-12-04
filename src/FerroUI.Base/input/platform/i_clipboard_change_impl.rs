use super::IClipboardImpl;
use crate::reactive::{Disposable, Subscription};
use std::rc::Rc;

/// Represents a clipboard implementation that reports changes of the content of the system
/// clipboard, made by this application or by another one.
///
/// This is an implementation detail of the platform backends. A platform observes the clipboard
/// only while the application listens, so an application that does not ask pays nothing. A
/// platform either counts the changes ([`change_count`](Self::change_count), compared by the
/// clipboard while the application listens) or notifies them
/// ([`subscribe_content_changed`](Self::subscribe_content_changed)).
pub trait IClipboardChangeImpl: IClipboardImpl {
    /// The number of changes of the system clipboard so far, on a platform that counts them and
    /// posts no notification (macOS and iOS); `None` on a platform that notifies.
    fn change_count(&self) -> Option<i64> {
        None
    }

    /// Calls `handler` on the UI thread after each change of the content of the clipboard, until
    /// the subscription is dropped. Not called on a platform that counts the changes.
    fn subscribe_content_changed(&self, _handler: Rc<dyn Fn()>) -> Subscription {
        Subscription::new(Disposable::empty())
    }
}
