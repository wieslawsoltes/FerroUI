use super::{
    ClipboardContentOptions, ClipboardError, ClipboardHistoryItemsResult, ClipboardHistoryItemsResultStatus, IClipboard,
    IClipboardImpl,
};
use crate::input::{IAsyncDataTransfer, LocalBoxFuture};
use crate::reactive::{Disposable, Subscription};
use crate::threading::{DispatcherPriority, DispatcherTimer};
use crate::utilities::HandlerList;
use std::any::Any;
use std::cell::{Cell, OnceCell, RefCell};
use std::future::Future;
use std::rc::{Rc, Weak};
use std::time::Duration;

/// An operation of the clipboard that changes its content.
type Operation = LocalBoxFuture<Result<(), ClipboardError>>;

/// Implementation of [`IClipboard`] on top of a platform clipboard.
pub struct Clipboard {
    this: Weak<Clipboard>,
    clipboard_impl: Rc<dyn IClipboardImpl>,
    last_data_transfer: RefCell<Option<Rc<dyn IAsyncDataTransfer>>>,
    /// Wraps an operation of this clipboard to report the change it makes, while the application
    /// listens and the platform reports none.
    report_own: Cell<Option<fn(&Clipboard, Operation) -> Operation>>,
    /// The [`ContentChanges`] of `content_changed`, made by the first listener.
    changes: OnceCell<Rc<dyn Any>>,
}

// Not upstream: what only an application that listens to `content_changed` runs is reached
// through `report_own`, a stored function, and `changes`, an erased value, so that an application
// that does not listen carries none of its code, not even the code that drops it (the clipboard is
// made at start-up; docs/binary-size.md, section 10, rule 10).

/// The listeners of `content_changed` and how the changes reach them.
struct ContentChanges {
    handlers: HandlerList<dyn Fn()>,
    /// The platform's notifications, or the timer that compares its change count, while there is
    /// a handler.
    platform: RefCell<Option<Subscription>>,
}

/// How often a counted change is looked for while the application listens.
const CHANGE_POLL_INTERVAL: Duration = Duration::from_millis(500);

impl Clipboard {
    /// Creates the clipboard for a platform implementation.
    pub fn new(clipboard_impl: Rc<dyn IClipboardImpl>) -> Rc<Clipboard> {
        Rc::new_cyclic(|this| Clipboard {
            this: this.clone(),
            clipboard_impl,
            last_data_transfer: RefCell::new(None),
            report_own: Cell::new(None),
            changes: OnceCell::new(),
        })
    }

    fn take_last_data_transfer(&self) -> Option<Rc<dyn IAsyncDataTransfer>> {
        self.last_data_transfer.borrow_mut().take()
    }

    /// `operation`, reporting the change it makes when the application listens and the platform
    /// does not report it. Out of line: one copy for the operations that change the content.
    #[inline(never)]
    fn report_own_change(&self, operation: Operation) -> Operation {
        match self.report_own.get() {
            Some(report_own) => report_own(self, operation),
            None => operation,
        }
    }

    /// The listeners of `content_changed`, made with the first.
    fn changes(&self) -> Rc<ContentChanges> {
        let changes = self.changes.get_or_init(|| {
            Rc::new(ContentChanges { handlers: HandlerList::new(), platform: RefCell::new(None) }) as Rc<dyn Any>
        });
        changes.clone().downcast().unwrap_or_else(|_| unreachable!("the listeners of content_changed"))
    }

    fn raise_content_changed(&self) {
        let handlers = self.changes().handlers.snapshot();
        for (_, handler) in handlers.iter() {
            handler();
        }
    }

    /// What `ClipboardExtensions::content_changed` does for this clipboard.
    pub(super) fn add_content_changed(&self, handler: Rc<dyn Fn()>) -> Subscription {
        let changes = self.changes();
        let token = changes.handlers.add(handler);
        if changes.handlers.len() == 1 {
            let platform = self.observe_platform();
            self.report_own.set(platform.is_none().then_some(Self::with_change_report as _));
            changes.platform.replace(platform);
        }
        let this = self.this.clone();
        Subscription::new(Disposable::create(move || {
            let Some(this) = this.upgrade() else { return };
            let changes = this.changes();
            changes.handlers.remove(token);
            if changes.handlers.is_empty() {
                this.report_own.set(None);
                // The platform stops observing the clipboard.
                let platform = changes.platform.take();
                drop(platform);
            }
        }))
    }

    /// What `ClipboardExtensions::is_content_changed_supported` says for this clipboard.
    pub(super) fn reports_content_changes(&self) -> bool {
        self.clipboard_impl.as_clipboard_change_impl().is_some() || self.clipboard_impl.change_count().is_some()
    }

    /// Starts observing the changes the platform reports, `None` when it reports none.
    fn observe_platform(&self) -> Option<Subscription> {
        let this = self.this.clone();
        if let Some(platform) = self.clipboard_impl.as_clipboard_change_impl() {
            return Some(platform.subscribe_content_changed(Rc::new(move || {
                if let Some(this) = this.upgrade() {
                    this.raise_content_changed();
                }
            })));
        }
        // A platform that counts the changes and posts no notification: the count is compared
        // while the application listens, and only then.
        let last = Cell::new(self.clipboard_impl.change_count()?);
        Some(DispatcherTimer::run(
            move || {
                let Some(this) = this.upgrade() else { return false };
                if let Some(count) = this.clipboard_impl.change_count() {
                    if count != last.replace(count) {
                        this.raise_content_changed();
                    }
                }
                true
            },
            CHANGE_POLL_INTERVAL,
            DispatcherPriority::BACKGROUND,
        ))
    }

    /// `operation`, raising `content_changed` once it succeeded.
    fn with_change_report(&self, operation: Operation) -> Operation {
        Box::pin(ReportOwnChange { operation, this: self.this.clone() })
    }
}

impl Clipboard {
    /// What `ClipboardExtensions::is_history_enabled` says for this clipboard.
    pub(super) fn history_enabled(&self) -> bool {
        self.clipboard_impl.as_clipboard_history_impl().is_some_and(|history| history.is_history_enabled())
    }

    /// What `ClipboardExtensions::is_roaming_enabled` says for this clipboard.
    pub(super) fn roaming_enabled(&self) -> bool {
        self.clipboard_impl.as_clipboard_history_impl().is_some_and(|history| history.is_roaming_enabled())
    }

    /// What `ClipboardExtensions::set_data_with_options_async` does for this clipboard.
    pub(super) fn set_data_with_options(
        &self,
        data_transfer: Option<Rc<dyn IAsyncDataTransfer>>,
        options: ClipboardContentOptions,
    ) -> Operation {
        let (Some(data_transfer), Some(history)) = (data_transfer.clone(), self.clipboard_impl.as_clipboard_history_impl())
        else {
            return self.set_data_async(data_transfer);
        };
        if self.clipboard_impl.as_owned_clipboard_impl().is_some() {
            drop(self.last_data_transfer.replace(Some(data_transfer.clone())));
        }
        self.report_own_change(history.set_data_with_options_async(data_transfer, options))
    }

    /// What `ClipboardExtensions::get_history_items_async` does for this clipboard.
    pub(super) fn history_items(&self) -> LocalBoxFuture<Result<ClipboardHistoryItemsResult, ClipboardError>> {
        match self.clipboard_impl.as_clipboard_history_impl() {
            Some(history) => history.get_history_items_async(),
            None => no_history(),
        }
    }
}

/// The answer of a clipboard without history.
pub(super) fn no_history() -> LocalBoxFuture<Result<ClipboardHistoryItemsResult, ClipboardError>> {
    Box::pin(std::future::ready(Ok(ClipboardHistoryItemsResult::empty(ClipboardHistoryItemsResultStatus::NotSupported))))
}

/// An operation of the clipboard that reports the change it made when it succeeds.
struct ReportOwnChange {
    operation: Operation,
    this: Weak<Clipboard>,
}

impl Future for ReportOwnChange {
    type Output = Result<(), ClipboardError>;

    fn poll(mut self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> std::task::Poll<Self::Output> {
        let result = std::task::ready!(self.operation.as_mut().poll(cx));
        if let (true, Some(this)) = (result.is_ok(), self.this.upgrade()) {
            this.raise_content_changed();
        }
        std::task::Poll::Ready(result)
    }
}

impl IClipboard for Clipboard {
    fn clear_async(&self) -> LocalBoxFuture<Result<(), ClipboardError>> {
        if let Some(last_data_transfer) = self.take_last_data_transfer() {
            last_data_transfer.dispose();
        }

        self.report_own_change(self.clipboard_impl.clear_async())
    }

    fn set_data_async(
        &self,
        data_transfer: Option<Rc<dyn IAsyncDataTransfer>>,
    ) -> LocalBoxFuture<Result<(), ClipboardError>> {
        let Some(data_transfer) = data_transfer else {
            return self.clear_async();
        };

        if self.clipboard_impl.as_owned_clipboard_impl().is_some() {
            let old = self.last_data_transfer.replace(Some(data_transfer.clone()));
            drop(old);
        }

        self.report_own_change(self.clipboard_impl.set_data_async(data_transfer))
    }

    fn flush_async(&self) -> LocalBoxFuture<Result<(), ClipboardError>> {
        match self.clipboard_impl.as_flushable_clipboard_impl() {
            Some(flushable) => flushable.flush_async(),
            None => Box::pin(std::future::ready(Ok(()))),
        }
    }

    fn try_get_data_async(&self) -> LocalBoxFuture<Result<Option<Rc<dyn IAsyncDataTransfer>>, ClipboardError>> {
        self.clipboard_impl.try_get_data_async()
    }

    fn try_get_in_process_data_async(
        &self,
    ) -> LocalBoxFuture<Result<Option<Rc<dyn IAsyncDataTransfer>>, ClipboardError>> {
        if self.last_data_transfer.borrow().is_none() {
            return Box::pin(std::future::ready(Ok(None)));
        }

        let Some(owned_clipboard_impl) = self.clipboard_impl.as_owned_clipboard_impl() else {
            return Box::pin(std::future::ready(Ok(None)));
        };

        let is_current_owner = owned_clipboard_impl.is_current_owner_async();
        let this = self.this.clone();

        Box::pin(async move {
            // A failed ownership query leaves the kept data transfer in place.
            let is_current_owner = is_current_owner.await?;
            let Some(this) = this.upgrade() else {
                return Ok(None);
            };

            if !is_current_owner {
                drop(this.take_last_data_transfer());
            }

            let result = this.last_data_transfer.borrow().clone();
            Ok(result)
        })
    }

    fn as_clipboard(&self) -> Option<&Clipboard> {
        Some(self)
    }
}
