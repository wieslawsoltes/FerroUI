//! The dialogs of the platform: the alert (`AlertDialog` on Android, `UIAlertController` on iOS,
//! `NSAlert` on macOS) and the action sheet (iOS), for a `ContentDialog` whose content is text
//! only (docs/porting/native-os-integration.md, #1863). An optional feature of the platform
//! implementation of a top level; a platform without it keeps the dialogs the framework draws.

use crate::{ContentDialogButton, ContentDialogResult};
use ferroui_base::Rect;
use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

/// What a text-only `ContentDialog` asks the alert of the platform to show.
///
/// The buttons are the dialog's: a button without a text is not shown. The close button is the
/// cancel button of the platform (`UIAlertAction.Style.cancel`, the negative button of an Android
/// alert, the button of Escape in an `NSAlert`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlatformAlertRequest {
    pub title: Option<String>,
    pub message: Option<String>,
    pub primary_button_text: Option<String>,
    pub secondary_button_text: Option<String>,
    pub close_button_text: Option<String>,
    pub is_primary_button_enabled: bool,
    pub is_secondary_button_enabled: bool,
    /// The button Return invokes and the platform emphasizes (`DefaultButton`).
    pub default_button: ContentDialogButton,
    /// The button whose action destroys data, which the platform styles as destructive
    /// (`PlatformDialog.DestructiveButton`); `None` for no such button.
    pub destructive_button: ContentDialogButton,
}

/// An item of an action sheet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlatformActionSheetItem {
    pub text: String,
    /// The item destroys data: the platform styles it as destructive.
    pub is_destructive: bool,
    pub is_enabled: bool,
}

impl PlatformActionSheetItem {
    /// An enabled item that is not destructive.
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into(), is_destructive: false, is_enabled: true }
    }
}

/// What an application asks the action sheet of the platform to show: a list of choices tied to
/// an action, from the bottom of the screen on a phone and in a popover at `anchor` on a tablet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlatformActionSheetRequest {
    pub title: Option<String>,
    pub message: Option<String>,
    pub items: Vec<PlatformActionSheetItem>,
    /// The text of the cancel item, shown apart from the items; `None` for none.
    pub cancel_text: Option<String>,
    /// The element the sheet is for, in device-independent pixels of the top level (of the
    /// element, for [`PlatformDialog::show_action_sheet`](crate::PlatformDialog::show_action_sheet)).
    pub anchor: Rect,
}

struct OperationState<T> {
    value: Option<T>,
    completed: bool,
    waker: Option<Waker>,
    continuation: Option<Box<dyn FnOnce(T)>>,
}

/// An open dialog of the platform, as a future of its result: [`ContentDialogResult`] for an
/// alert, the index of the chosen item (`None` for the cancel item or a dismissal) for an action
/// sheet. The platform completes it through its [`PlatformDialogCompletion`], on the UI thread.
pub struct PlatformDialogOperation<T> {
    state: Rc<RefCell<OperationState<T>>>,
}

/// The side of a [`PlatformDialogOperation`] that the platform keeps until its dialog closes.
/// Dropping it without [`complete`](Self::complete) completes the operation with the default
/// result (`ContentDialogResult::None`, no item), so that a dialog the platform loses never leaves
/// its caller waiting.
pub struct PlatformDialogCompletion<T: Default> {
    state: Option<Rc<RefCell<OperationState<T>>>>,
}

impl<T: Default + 'static> PlatformDialogOperation<T> {
    /// A new operation and the completion the platform keeps.
    pub fn new() -> (Self, PlatformDialogCompletion<T>) {
        let state = Rc::new(RefCell::new(OperationState { value: None, completed: false, waker: None, continuation: None }));
        (Self { state: state.clone() }, PlatformDialogCompletion { state: Some(state) })
    }

    /// Whether the dialog has closed.
    pub fn is_completed(&self) -> bool {
        self.state.borrow().completed
    }

    /// Runs `continuation` with the result when the dialog closes, at once when it has closed.
    pub(crate) fn on_completed(self, continuation: impl FnOnce(T) + 'static) {
        let value = {
            let mut state = self.state.borrow_mut();
            if !state.completed {
                state.continuation = Some(Box::new(continuation));
                return;
            }
            state.value.take()
        };
        if let Some(value) = value {
            continuation(value);
        }
    }
}

impl<T> Future for PlatformDialogOperation<T> {
    type Output = T;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<T> {
        let mut state = self.state.borrow_mut();
        match state.value.take() {
            Some(value) => Poll::Ready(value),
            None => {
                state.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}

impl<T: Default> PlatformDialogCompletion<T> {
    /// Completes the operation with the result of the dialog.
    pub fn complete(mut self, value: T) {
        self.finish(value);
    }

    fn finish(&mut self, value: T) {
        let Some(state) = self.state.take() else { return };
        let (continuation, waker, value) = {
            let mut state = state.borrow_mut();
            state.completed = true;
            match state.continuation.take() {
                Some(continuation) => (Some(continuation), None, Some(value)),
                None => {
                    state.value = Some(value);
                    (None, state.waker.take(), None)
                }
            }
        };
        // Called with no borrow held: the continuation can show another dialog.
        if let (Some(continuation), Some(value)) = (continuation, value) {
            continuation(value);
        }
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

impl<T: Default> Drop for PlatformDialogCompletion<T> {
    fn drop(&mut self) {
        self.finish(T::default());
    }
}

/// The dialogs of the platform, an optional feature of the platform implementation of a top level
/// (`try_get_feature`), created on first use. One dialog of the platform is open at a time in a
/// top level.
pub trait IPlatformDialogImpl {
    /// Whether a text-only `ContentDialog` uses the alert of the platform when
    /// `PlatformDialog.UseSystemDialog` is not set: `true` where the alert is what users expect
    /// (Android, iOS, macOS).
    fn use_system_dialog_by_default(&self) -> bool {
        true
    }

    /// Shows an alert; `None` when the platform cannot show it now, and the dialog is then drawn
    /// by the framework. The operation completes with the button chosen: `Primary`, `Secondary`,
    /// or `None` for the close button, a dismissal (the back key, a tap outside) and
    /// [`dismiss`](Self::dismiss).
    fn show_alert(&self, request: PlatformAlertRequest) -> Option<PlatformDialogOperation<ContentDialogResult>>;

    /// Shows an action sheet; `None` when the platform has none or cannot show it now. The
    /// operation completes with the index of the chosen item, `None` for the cancel item, a
    /// dismissal and [`dismiss`](Self::dismiss).
    fn show_action_sheet(&self, request: PlatformActionSheetRequest) -> Option<PlatformDialogOperation<Option<usize>>> {
        let _ = request;
        None
    }

    /// Closes the open dialog; its operation completes with no choice.
    fn dismiss(&self);

    /// Whether a dialog of the platform is open in the top level.
    fn is_open(&self) -> bool;
}
