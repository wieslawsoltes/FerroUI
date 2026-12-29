use super::IClipboardImpl;
use ferroui_platform_core::Subscription;
use std::rc::Rc;

/// Represents a clipboard implementation that notifies changes of the content of the system
/// clipboard, made by this application or by another one.
///
/// This is an implementation detail of the platform backends. A platform observes the clipboard
/// only while a subscription is alive, so an application that does not ask pays nothing. A
/// platform that counts the changes instead gives [`IClipboardImpl::change_count`]. A platform
/// that observes no other application reports the changes it makes itself, with
/// [`OwnClipboardChanges`](super::OwnClipboardChanges), and says so in
/// [`reports_other_applications`](Self::reports_other_applications).
pub trait IClipboardChangeImpl: IClipboardImpl {
    /// Calls `handler` on the UI thread after each change of the content of the clipboard, until
    /// the subscription is dropped.
    fn subscribe_content_changed(&self, handler: Rc<dyn Fn()>) -> Subscription;

    /// Whether the changes other applications make are reported too, not only those of this
    /// clipboard (`ClipboardExtensions::is_content_changed_supported`).
    fn reports_other_applications(&self) -> bool {
        true
    }
}
