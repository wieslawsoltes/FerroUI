//! The alert of macOS for a text-only `ContentDialog` (#1864, docs/porting/
//! native-os-integration.md, section 3.9): an `NSAlert` with the application's icon, shown as a
//! sheet on the window of the top level, through the native top level (`IFrnAlerts`,
//! FrnAlerts.mm). macOS has no action sheet; `show_action_sheet` answers `None` and the
//! application shows its own menu.
//!
//! The buttons follow the layout of the alerts of macOS, right to left: the default button, the
//! close button (Cancel, pressed by Escape), then the other button. Apple's guidance keeps Cancel
//! from being the default, so a `DefaultButton` of `Close` makes no button the default, as `None`
//! does; then no button answers Return.

use crate::frn_string::to_c_string;
use crate::interop::*;
use ferroui_windowing_contracts::platform::{
    IPlatformDialogImpl, PlatformAlertRequest, PlatformDialogCompletion, PlatformDialogOperation,
};
use ferroui_windowing_contracts::{ContentDialogButton, ContentDialogResult};
use ferroui_microcom::ComPtr;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// A button of the native alert, in the order the alert adds them (right to left).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AlertButton {
    /// What the dialog gives when the button is pressed.
    pub(crate) result: ContentDialogResult,
    pub(crate) text: String,
    /// `FrnAlertButtonFlags`.
    pub(crate) flags: i32,
}

/// The buttons of the alert of `request`, right to left; a button without a text is not shown.
pub(crate) fn alert_buttons(request: &PlatformAlertRequest) -> Vec<AlertButton> {
    let text = |text: &Option<String>| text.as_deref().filter(|text| !text.is_empty()).map(str::to_owned);
    let primary = text(&request.primary_button_text);
    let secondary = text(&request.secondary_button_text);
    let close = text(&request.close_button_text);

    let enabled = FrnAlertButtonFlags::FrnAlertButtonFlagsEnabled.0;
    let button = |which: ContentDialogButton, text: String, is_enabled: bool| {
        let mut flags = if is_enabled { enabled } else { 0 };
        if which == request.destructive_button {
            flags |= FrnAlertButtonFlags::FrnAlertButtonFlagsDestructive.0;
        }
        let result = match which {
            ContentDialogButton::Primary => ContentDialogResult::Primary,
            ContentDialogButton::Secondary => ContentDialogResult::Secondary,
            _ => ContentDialogResult::None,
        };
        AlertButton { result, text, flags }
    };
    let primary = primary.map(|text| button(ContentDialogButton::Primary, text, request.is_primary_button_enabled));
    let secondary =
        secondary.map(|text| button(ContentDialogButton::Secondary, text, request.is_secondary_button_enabled));
    let close = close.map(|text| {
        let mut close = button(ContentDialogButton::Close, text, true);
        close.flags |= FrnAlertButtonFlags::FrnAlertButtonFlagsCancel.0;
        close
    });

    // The default button, when it is shown and can be pressed.
    let default_is_secondary = match request.default_button {
        ContentDialogButton::Primary => primary.as_ref().filter(|b| b.flags & enabled != 0).map(|_| false),
        ContentDialogButton::Secondary => secondary.as_ref().filter(|b| b.flags & enabled != 0).map(|_| true),
        _ => None,
    };
    let (mut first, other) = match default_is_secondary {
        Some(true) => (secondary, primary),
        _ => (primary, secondary),
    };
    if default_is_secondary.is_some() {
        if let Some(first) = first.as_mut() {
            first.flags |= FrnAlertButtonFlags::FrnAlertButtonFlagsDefault.0;
        }
    }
    [first, close, other].into_iter().flatten().collect()
}

/// What the alerts ask of the native top level.
pub(crate) trait INativeAlerts {
    /// Builds and shows the alert of `generation` as a sheet; `false` without a window.
    fn show(&self, title: Option<&str>, message: Option<&str>, buttons: &[AlertButton], generation: u64) -> bool;
    /// Ends the sheet without its `Closed`.
    fn dismiss(&self);
}

/// The open alert: what it completes and the results of its buttons.
struct OpenAlert {
    completion: PlatformDialogCompletion<ContentDialogResult>,
    results: Vec<ContentDialogResult>,
}

/// The dialogs of the platform of a macOS top level.
pub(crate) struct MacPlatformDialogs {
    native: Box<dyn INativeAlerts>,
    open: RefCell<Option<OpenAlert>>,
    /// The number of the last alert shown: the events of an older one are dropped.
    generation: Cell<u64>,
}

impl MacPlatformDialogs {
    pub(crate) fn new(native: impl FnOnce(Weak<MacPlatformDialogs>) -> Box<dyn INativeAlerts>) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self { native: native(weak.clone()), open: RefCell::new(None), generation: Cell::new(0) })
    }

    /// The dialogs over the native alerts of a top level.
    pub(crate) fn for_native(native: ComPtr<IFrnAlerts>) -> Rc<Self> {
        Self::new(|dialogs| Box::new(NativeAlerts { native, dialogs }))
    }

    /// The alert of `generation` closed by the button at `index`, or without one.
    pub(crate) fn closed(&self, generation: u64, index: i32) {
        if generation != self.generation.get() {
            return;
        }
        let open = self.open.borrow_mut().take();
        if let Some(open) = open {
            let result = usize::try_from(index)
                .ok()
                .and_then(|index| open.results.get(index).copied())
                .unwrap_or(ContentDialogResult::None);
            open.completion.complete(result);
        }
    }
}

impl IPlatformDialogImpl for MacPlatformDialogs {
    fn show_alert(&self, request: PlatformAlertRequest) -> Option<PlatformDialogOperation<ContentDialogResult>> {
        let buttons = alert_buttons(&request);
        if buttons.is_empty() {
            return None;
        }
        // One alert at a time: an open one closes without a choice.
        self.dismiss();
        let generation = self.generation.get() + 1;
        self.generation.set(generation);
        if !self.native.show(request.title.as_deref(), request.message.as_deref(), &buttons, generation) {
            return None;
        }
        let (operation, completion) = PlatformDialogOperation::new();
        let results = buttons.iter().map(|button| button.result).collect();
        *self.open.borrow_mut() = Some(OpenAlert { completion, results });
        Some(operation)
    }

    fn dismiss(&self) {
        let open = self.open.borrow_mut().take();
        if let Some(open) = open {
            self.generation.set(self.generation.get() + 1);
            self.native.dismiss();
            open.completion.complete(ContentDialogResult::None);
        }
    }

    fn is_open(&self) -> bool {
        self.open.borrow().is_some()
    }
}

/// The native alerts of a top level (`IFrnAlerts`).
struct NativeAlerts {
    native: ComPtr<IFrnAlerts>,
    dialogs: Weak<MacPlatformDialogs>,
}

impl INativeAlerts for NativeAlerts {
    fn show(&self, title: Option<&str>, message: Option<&str>, buttons: &[AlertButton], generation: u64) -> bool {
        let title = title.map(to_c_string);
        let message = message.map(to_c_string);
        if self.native.begin_alert(title.as_deref(), message.as_deref()).is_err() {
            return false;
        }
        for button in buttons {
            let text = to_c_string(&button.text);
            if self.native.add_alert_button(Some(text.as_c_str()), button.flags).is_err() {
                return false;
            }
        }
        let events = IFrnAlertEvents::from_impl(AlertEvents { dialogs: self.dialogs.clone(), generation });
        self.native.show_alert(Some(&events)).is_ok()
    }

    fn dismiss(&self) {
        self.native.dismiss_alert();
    }
}

/// Receives the close of one alert.
struct AlertEvents {
    dialogs: Weak<MacPlatformDialogs>,
    generation: u64,
}

impl IFrnAlertEventsImpl for AlertEvents {
    fn closed(&self, index: i32) {
        crate::callback_base::guard((), || {
            if let Some(dialogs) = self.dialogs.upgrade() {
                dialogs.closed(self.generation, index);
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::Future;
    use std::sync::Arc;
    use std::task::{Context, Poll, Wake, Waker};

    const DEFAULT: i32 = 1;
    const CANCEL: i32 = 2;
    const DESTRUCTIVE: i32 = 4;
    const ENABLED: i32 = 8;

    fn request(primary: &str, secondary: &str, close: &str) -> PlatformAlertRequest {
        let text = |text: &str| (!text.is_empty()).then(|| text.to_owned());
        PlatformAlertRequest {
            title: Some("Save changes?".into()),
            message: Some("Your changes will be lost.".into()),
            primary_button_text: text(primary),
            secondary_button_text: text(secondary),
            close_button_text: text(close),
            is_primary_button_enabled: true,
            is_secondary_button_enabled: true,
            default_button: ContentDialogButton::None,
            destructive_button: ContentDialogButton::None,
        }
    }

    fn layout(request: &PlatformAlertRequest) -> Vec<(String, i32)> {
        alert_buttons(request).into_iter().map(|button| (button.text, button.flags)).collect()
    }

    #[test]
    fn the_flags_are_the_ones_of_the_native_alert() {
        assert_eq!(FrnAlertButtonFlags::FrnAlertButtonFlagsDefault.0, DEFAULT);
        assert_eq!(FrnAlertButtonFlags::FrnAlertButtonFlagsCancel.0, CANCEL);
        assert_eq!(FrnAlertButtonFlags::FrnAlertButtonFlagsDestructive.0, DESTRUCTIVE);
        assert_eq!(FrnAlertButtonFlags::FrnAlertButtonFlagsEnabled.0, ENABLED);
    }

    #[test]
    fn the_default_button_is_on_the_right_then_cancel_then_the_other() {
        let mut save = request("Save", "Don't Save", "Cancel");
        save.default_button = ContentDialogButton::Primary;
        save.destructive_button = ContentDialogButton::Secondary;
        assert_eq!(
            layout(&save),
            [
                ("Save".into(), ENABLED | DEFAULT),
                ("Cancel".into(), ENABLED | CANCEL),
                ("Don't Save".into(), ENABLED | DESTRUCTIVE),
            ]
        );
        let results: Vec<_> = alert_buttons(&save).iter().map(|b| b.result).collect();
        assert_eq!(results, [ContentDialogResult::Primary, ContentDialogResult::None, ContentDialogResult::Secondary]);

        save.default_button = ContentDialogButton::Secondary;
        assert_eq!(
            layout(&save),
            [
                ("Don't Save".into(), ENABLED | DESTRUCTIVE | DEFAULT),
                ("Cancel".into(), ENABLED | CANCEL),
                ("Save".into(), ENABLED),
            ]
        );
    }

    #[test]
    fn cancel_is_never_the_default_and_a_disabled_button_is_not_either() {
        let mut ok = request("Delete", "", "Cancel");
        ok.default_button = ContentDialogButton::Close;
        assert_eq!(layout(&ok), [("Delete".into(), ENABLED), ("Cancel".into(), ENABLED | CANCEL)]);
        ok.default_button = ContentDialogButton::Primary;
        ok.is_primary_button_enabled = false;
        assert_eq!(layout(&ok), [("Delete".into(), 0), ("Cancel".into(), ENABLED | CANCEL)]);
        // Only a close button, and no button at all.
        assert_eq!(layout(&request("", "", "OK")), [("OK".into(), ENABLED | CANCEL)]);
        assert!(alert_buttons(&request("", "", "")).is_empty());
    }

    type Log = Rc<RefCell<Vec<String>>>;

    struct Native(Log, bool);

    impl INativeAlerts for Native {
        fn show(&self, title: Option<&str>, _message: Option<&str>, buttons: &[AlertButton], generation: u64) -> bool {
            let texts: Vec<_> = buttons.iter().map(|button| button.text.as_str()).collect();
            self.0.borrow_mut().push(format!("show {title:?} {texts:?} #{generation}"));
            self.1
        }
        fn dismiss(&self) {
            self.0.borrow_mut().push("dismiss".into());
        }
    }

    fn dialogs(log: &Log, shows: bool) -> Rc<MacPlatformDialogs> {
        let log = log.clone();
        MacPlatformDialogs::new(move |_| Box::new(Native(log, shows)))
    }

    struct NoWake;

    impl Wake for NoWake {
        fn wake(self: Arc<Self>) {}
    }

    /// The result of a completed operation, polled by hand.
    fn result(operation: PlatformDialogOperation<ContentDialogResult>) -> Rc<Cell<Option<ContentDialogResult>>> {
        let result = Rc::new(Cell::new(None));
        let waker = Waker::from(Arc::new(NoWake));
        let mut context = Context::from_waker(&waker);
        let mut operation = Box::pin(operation);
        if let Poll::Ready(value) = operation.as_mut().poll(&mut context) {
            result.set(Some(value));
        }
        result
    }

    #[test]
    fn the_button_pressed_completes_the_dialog() {
        let log = Log::default();
        let target = dialogs(&log, true);
        let mut save = request("Save", "Don't Save", "Cancel");
        save.default_button = ContentDialogButton::Primary;
        let operation = target.show_alert(save).expect("shown");
        assert!(target.is_open());
        // "Don't Save", the third button from the right.
        target.closed(1, 2);
        assert!(!target.is_open());
        assert!(operation.is_completed());
        assert_eq!(result(operation).get(), Some(ContentDialogResult::Secondary));

        // Closed without a button, and an index out of range: no choice.
        let operation = target.show_alert(request("OK", "", "")).expect("shown");
        target.closed(2, -1);
        assert_eq!(result(operation).get(), Some(ContentDialogResult::None));
        let operation = target.show_alert(request("OK", "", "")).expect("shown");
        target.closed(3, 7);
        assert_eq!(result(operation).get(), Some(ContentDialogResult::None));
    }

    #[test]
    fn dismiss_and_a_new_alert_close_the_open_one_without_a_choice() {
        let log = Log::default();
        let target = dialogs(&log, true);
        let first = target.show_alert(request("A", "", "")).expect("shown");
        let second = target.show_alert(request("B", "", "")).expect("shown");
        assert!(first.is_completed());
        assert_eq!(result(first).get(), Some(ContentDialogResult::None));
        // The first one's late close changes nothing.
        target.closed(1, 0);
        assert!(target.is_open());
        target.dismiss();
        target.dismiss();
        assert_eq!(result(second).get(), Some(ContentDialogResult::None));
        assert_eq!(
            *log.borrow(),
            ["show Some(\"Save changes?\") [\"A\"] #1", "dismiss", "show Some(\"Save changes?\") [\"B\"] #3", "dismiss"]
        );

        // No window, or no button: the dialog is drawn.
        assert!(dialogs(&log, false).show_alert(request("A", "", "")).is_none());
        assert!(target.show_alert(request("", "", "")).is_none());
        assert!(target.show_action_sheet(Default::default()).is_none());
    }
}
