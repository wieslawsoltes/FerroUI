use super::ClipboardError;
use crate::input::LocalBoxFuture;
use ferroui_platform_core::{Disposable, Subscription};
use std::cell::RefCell;
use std::rc::Rc;

/// The changes of the content that a platform clipboard makes itself, for a platform that observes
/// no other application (Android, the headless platform): its
/// [`IClipboardChangeImpl`](super::IClipboardChangeImpl) subscribes with
/// [`subscribe`](Self::subscribe), wraps the operations that change the content in
/// [`report`](Self::report), and returns `false` from
/// [`reports_other_applications`](super::IClipboardChangeImpl::reports_other_applications).
///
/// Not upstream: the clipboard of the framework reported its own changes on such a platform; the
/// platform does it, so that the clipboard of every other platform carries none of this code
/// (docs/binary-size.md, section 10, rule 10).
#[derive(Default)]
pub struct OwnClipboardChanges {
    handler: Rc<RefCell<Option<Rc<dyn Fn()>>>>,
}

impl OwnClipboardChanges {
    /// Calls `handler` after each change this clipboard makes, until the subscription is dropped.
    pub fn subscribe(&self, handler: Rc<dyn Fn()>) -> Subscription {
        self.handler.replace(Some(handler));
        let slot = self.handler.clone();
        Subscription::new(Disposable::create(move || {
            let handler = slot.take();
            drop(handler);
        }))
    }

    /// `operation`, reporting the change once it succeeded when the application listens.
    pub fn report(
        &self,
        operation: LocalBoxFuture<Result<(), ClipboardError>>,
    ) -> LocalBoxFuture<Result<(), ClipboardError>> {
        if self.handler.borrow().is_none() {
            return operation;
        }
        let slot = self.handler.clone();
        Box::pin(async move {
            let result = operation.await;
            if result.is_ok() {
                let handler = slot.borrow().clone();
                if let Some(handler) = handler {
                    handler();
                }
            }
            result
        })
    }
}
