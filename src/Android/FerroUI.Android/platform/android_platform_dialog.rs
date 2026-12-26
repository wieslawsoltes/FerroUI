//! The alert of Android for a text-only `ContentDialog` (#1864, docs/porting/
//! native-os-integration.md, section 3.9): an `AlertDialog` (`org.ferroui.android.FerroAlert`)
//! in the light or dark theme of the frame. The primary button is the positive button, the close
//! button the negative one (the cancel button) and the secondary button the neutral one, so the
//! dialog reads Secondary, Close, Primary from left to right. Android has no action sheet: the
//! application's sheets stay drawn. Created on first use.

use ferroui_windowing_contracts::platform::{
    IPlatformDialogImpl, PlatformAlertRequest, PlatformDialogCompletion, PlatformDialogOperation,
};
use ferroui_windowing_contracts::platform::{ContentDialogButton, ContentDialogResult};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// `DialogInterface.BUTTON_POSITIVE`.
pub(crate) const BUTTON_POSITIVE: i32 = -1;
/// `DialogInterface.BUTTON_NEGATIVE`.
pub(crate) const BUTTON_NEGATIVE: i32 = -2;
/// `DialogInterface.BUTTON_NEUTRAL`.
pub(crate) const BUTTON_NEUTRAL: i32 = -3;

/// The bits of the disabled buttons, as `FerroAlert` reads them.
const DISABLED_POSITIVE: i32 = 1;
const DISABLED_NEUTRAL: i32 = 4;

/// The alert to show.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct AlertDialogSpec {
    pub title: Option<String>,
    pub message: Option<String>,
    pub positive: Option<String>,
    pub negative: Option<String>,
    pub neutral: Option<String>,
    /// A bit for each disabled button: 1 positive, 2 negative, 4 neutral.
    pub disabled: i32,
    /// The destructive button (a `BUTTON_*`), 0 for none.
    pub destructive: i32,
    /// The button Enter presses, 0 for none. Never the cancel button.
    pub preferred: i32,
    pub dark: bool,
}

/// The button of the alert for a button of the dialog; 0 for none.
fn button_of(button: ContentDialogButton) -> i32 {
    match button {
        ContentDialogButton::Primary => BUTTON_POSITIVE,
        ContentDialogButton::Secondary => BUTTON_NEUTRAL,
        ContentDialogButton::Close => BUTTON_NEGATIVE,
        _ => 0,
    }
}

/// A text that is a button: not empty.
fn text(text: &Option<String>) -> Option<String> {
    text.as_ref().filter(|text| !text.is_empty()).cloned()
}

/// The alert of a request; `None` without a button.
pub(crate) fn alert_spec(request: &PlatformAlertRequest, dark: bool) -> Option<AlertDialogSpec> {
    let positive = text(&request.primary_button_text);
    let neutral = text(&request.secondary_button_text);
    let negative = text(&request.close_button_text);
    if positive.is_none() && neutral.is_none() && negative.is_none() {
        return None;
    }
    let mut disabled = 0;
    if positive.is_some() && !request.is_primary_button_enabled {
        disabled |= DISABLED_POSITIVE;
    }
    if neutral.is_some() && !request.is_secondary_button_enabled {
        disabled |= DISABLED_NEUTRAL;
    }
    let shown = |button: i32| match button {
        BUTTON_POSITIVE => positive.is_some(),
        BUTTON_NEUTRAL => neutral.is_some(),
        BUTTON_NEGATIVE => negative.is_some(),
        _ => false,
    };
    let destructive = Some(button_of(request.destructive_button)).filter(|button| shown(*button)).unwrap_or(0);
    // The cancel button is never the default.
    let preferred = Some(button_of(request.default_button))
        .filter(|button| *button != BUTTON_NEGATIVE && shown(*button))
        .unwrap_or(0);
    Some(AlertDialogSpec {
        title: text(&request.title),
        message: text(&request.message),
        positive,
        negative,
        neutral,
        disabled,
        destructive,
        preferred,
        dark,
    })
}

/// What `FerroAlert` reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AlertResult {
    /// A `BUTTON_*`.
    Button(i32),
    Dismissed,
}

impl AlertResult {
    /// Reads the kind and the value of a `NativeCallback.invoke` of `FerroAlert`.
    pub(crate) fn from_callback(kind: i32, value: i32) -> Option<AlertResult> {
        match kind {
            1 => Some(Self::Button(value)),
            2 => Some(Self::Dismissed),
            _ => None,
        }
    }

    /// The result of the dialog: the positive button is `Primary`, the neutral one `Secondary`;
    /// the negative button and a dismissal (the back key, a tap outside) are `None`.
    pub(crate) fn dialog_result(self) -> ContentDialogResult {
        match self {
            Self::Button(BUTTON_POSITIVE) => ContentDialogResult::Primary,
            Self::Button(BUTTON_NEUTRAL) => ContentDialogResult::Secondary,
            _ => ContentDialogResult::None,
        }
    }
}

/// The receiver of the result of a shown alert.
pub(crate) type AlertResultHandler = Rc<dyn Fn(AlertResult)>;

/// What the dialog asks of the Java side; `false` when it cannot show the alert (no window).
pub(crate) trait IAlertHost {
    fn show_alert(&self, alert: &AlertDialogSpec, on_result: AlertResultHandler) -> bool;
    /// Closes the open alert. Its result is no longer read.
    fn dismiss(&self);
}

/// The dialogs of an Android top level.
pub(crate) struct AndroidPlatformDialog {
    host: Box<dyn IAlertHost>,
    is_dark: Box<dyn Fn() -> bool>,
    pending: RefCell<Option<PlatformDialogCompletion<ContentDialogResult>>>,
    /// The number of the shown alert: a result of an earlier one is not read.
    generation: Cell<u64>,
    this: Weak<AndroidPlatformDialog>,
}

impl AndroidPlatformDialog {
    pub(crate) fn new(host: Box<dyn IAlertHost>, is_dark: Box<dyn Fn() -> bool>) -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            host,
            is_dark,
            pending: RefCell::new(None),
            generation: Cell::new(0),
            this: this.clone(),
        })
    }

    /// The result of the alert numbered `generation`.
    pub(crate) fn finish(&self, generation: u64, result: AlertResult) {
        if generation != self.generation.get() {
            return;
        }
        self.generation.set(generation + 1);
        let pending = self.pending.borrow_mut().take();
        if let Some(pending) = pending {
            pending.complete(result.dialog_result());
        }
    }
}

impl IPlatformDialogImpl for AndroidPlatformDialog {
    fn show_alert(&self, request: PlatformAlertRequest) -> Option<PlatformDialogOperation<ContentDialogResult>> {
        let spec = alert_spec(&request, (self.is_dark)())?;
        // One alert at a time: the open one closes with no choice.
        self.dismiss();
        let generation = self.generation.get() + 1;
        self.generation.set(generation);
        let this = self.this.clone();
        let handler: AlertResultHandler = Rc::new(move |result| {
            if let Some(this) = this.upgrade() {
                this.finish(generation, result);
            }
        });
        let (operation, completion) = PlatformDialogOperation::new();
        *self.pending.borrow_mut() = Some(completion);
        if self.host.show_alert(&spec, handler) {
            Some(operation)
        } else {
            // Not shown: the dialog is drawn; the operation is dropped with its completion.
            self.generation.set(generation + 1);
            drop(self.pending.borrow_mut().take());
            None
        }
    }

    fn dismiss(&self) {
        let pending = self.pending.borrow_mut().take();
        if let Some(pending) = pending {
            self.generation.set(self.generation.get() + 1);
            self.host.dismiss();
            pending.complete(ContentDialogResult::None);
        }
    }

    fn is_open(&self) -> bool {
        self.pending.borrow().is_some()
    }
}

#[cfg(target_os = "android")]
pub(crate) use imp::ViewAlertHost;

#[cfg(target_os = "android")]
mod imp {
    use super::{AlertDialogSpec, AlertResult, AlertResultHandler, IAlertHost};
    use crate::interop::java::{call_static_boolean, call_static_void, JavaClass, JavaObject, JavaValue};
    use crate::interop::java_callback::JavaCallback;
    use std::cell::RefCell;

    const FERRO_ALERT: &str = "org/ferroui/android/FerroAlert";

    fn string(text: &Option<String>) -> JavaValue<'_> {
        match text {
            Some(text) => JavaValue::String(text),
            None => JavaValue::Object(None),
        }
    }

    /// The `FerroAlert` of a `FerroView`.
    pub(crate) struct ViewAlertHost {
        view: JavaObject,
        /// The callback of the shown alert, kept until the next one.
        callback: RefCell<Option<JavaCallback>>,
    }

    impl ViewAlertHost {
        pub(crate) fn new(view: JavaObject) -> Self {
            Self { view, callback: RefCell::new(None) }
        }
    }

    impl IAlertHost for ViewAlertHost {
        fn show_alert(&self, alert: &AlertDialogSpec, on_result: AlertResultHandler) -> bool {
            let callback = JavaCallback::new(move |args| {
                if let Some(result) = AlertResult::from_callback(args.kind, args.value) {
                    on_result(result);
                }
                true
            });
            let handle = callback.handle();
            let previous = self.callback.borrow_mut().replace(callback);
            drop(previous);
            call_static_boolean(
                &JavaClass::find(FERRO_ALERT),
                "show",
                "(Landroid/view/View;JLjava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;\
                 Ljava/lang/String;IIIZ)Z",
                &[
                    JavaValue::Object(Some(&self.view)),
                    JavaValue::Long(handle),
                    string(&alert.title),
                    string(&alert.message),
                    string(&alert.positive),
                    string(&alert.negative),
                    string(&alert.neutral),
                    JavaValue::Int(alert.disabled),
                    JavaValue::Int(alert.destructive),
                    JavaValue::Int(alert.preferred),
                    JavaValue::Boolean(alert.dark),
                ],
            )
        }

        fn dismiss(&self) {
            call_static_void(&JavaClass::find(FERRO_ALERT), "dismiss", "()V", &[]);
        }
    }
}

#[cfg(test)]
mod tests {
    // Not from the reference, which has no dialogs of the platform.
    use super::*;
    use std::future::Future;
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};

    #[derive(Default)]
    struct HostState {
        shown: RefCell<Vec<AlertDialogSpec>>,
        handler: RefCell<Option<AlertResultHandler>>,
        dismissed: Cell<u32>,
        refuse: Cell<bool>,
    }

    struct Host(Rc<HostState>);

    impl IAlertHost for Host {
        fn show_alert(&self, alert: &AlertDialogSpec, on_result: AlertResultHandler) -> bool {
            self.0.shown.borrow_mut().push(alert.clone());
            *self.0.handler.borrow_mut() = Some(on_result);
            !self.0.refuse.get()
        }
        fn dismiss(&self) {
            self.0.dismissed.set(self.0.dismissed.get() + 1);
        }
    }

    impl HostState {
        fn report(&self, result: AlertResult) {
            let handler = self.handler.borrow().clone().expect("an alert was shown");
            handler(result);
        }
    }

    fn dialog(dark: bool) -> (Rc<AndroidPlatformDialog>, Rc<HostState>) {
        let state = Rc::new(HostState::default());
        (AndroidPlatformDialog::new(Box::new(Host(state.clone())), Box::new(move || dark)), state)
    }

    fn request() -> PlatformAlertRequest {
        PlatformAlertRequest {
            title: Some("Delete the file?".into()),
            message: Some("It cannot be restored.".into()),
            primary_button_text: Some("Delete".into()),
            secondary_button_text: Some("Archive".into()),
            close_button_text: Some("Cancel".into()),
            is_primary_button_enabled: true,
            is_secondary_button_enabled: true,
            default_button: ContentDialogButton::Primary,
            destructive_button: ContentDialogButton::Primary,
        }
    }

    /// The result of an operation that has completed.
    fn result<T>(operation: PlatformDialogOperation<T>) -> Option<T> {
        let mut operation = pin!(operation);
        match operation.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(value) => Some(value),
            Poll::Pending => None,
        }
    }

    #[test]
    fn primary_is_positive_close_is_negative_and_secondary_is_neutral() {
        assert_eq!(
            alert_spec(&request(), true),
            Some(AlertDialogSpec {
                title: Some("Delete the file?".into()),
                message: Some("It cannot be restored.".into()),
                positive: Some("Delete".into()),
                negative: Some("Cancel".into()),
                neutral: Some("Archive".into()),
                disabled: 0,
                destructive: BUTTON_POSITIVE,
                preferred: BUTTON_POSITIVE,
                dark: true,
            })
        );
    }

    #[test]
    fn missing_buttons_disabled_buttons_and_the_cancel_button_as_default() {
        let mut request = request();
        request.secondary_button_text = Some(String::new());
        request.is_primary_button_enabled = false;
        request.is_secondary_button_enabled = false;
        request.default_button = ContentDialogButton::Close;
        request.destructive_button = ContentDialogButton::Secondary;
        let spec = alert_spec(&request, false).unwrap();
        assert_eq!(spec.neutral, None);
        // The secondary button is not shown, so it is neither disabled nor destructive.
        assert_eq!(spec.disabled, DISABLED_POSITIVE);
        assert_eq!(spec.destructive, 0);
        // The cancel button is never the default.
        assert_eq!(spec.preferred, 0);

        let none = PlatformAlertRequest { title: Some("Nothing to press".into()), ..PlatformAlertRequest::default() };
        assert_eq!(alert_spec(&none, false), None);
    }

    #[test]
    fn the_button_pressed_is_the_result() {
        for (result, expected) in [
            (AlertResult::Button(BUTTON_POSITIVE), ContentDialogResult::Primary),
            (AlertResult::Button(BUTTON_NEUTRAL), ContentDialogResult::Secondary),
            (AlertResult::Button(BUTTON_NEGATIVE), ContentDialogResult::None),
            (AlertResult::Dismissed, ContentDialogResult::None),
        ] {
            let (dialog, state) = dialog(false);
            let operation = dialog.show_alert(request()).expect("shown");
            assert!(dialog.is_open());
            state.report(result);
            // The dismissal that follows a button is not read.
            state.report(AlertResult::Dismissed);
            assert!(!dialog.is_open());
            assert_eq!(super::tests::result(operation), Some(expected), "{result:?}");
        }
    }

    #[test]
    fn dismiss_and_a_new_alert_close_the_open_one_with_no_choice() {
        let (dialog, state) = dialog(false);
        let first = dialog.show_alert(request()).unwrap();
        let first_handler = state.handler.borrow().clone().unwrap();
        let second = dialog.show_alert(request()).unwrap();
        assert_eq!(result(first), Some(ContentDialogResult::None));
        assert_eq!(state.dismissed.get(), 1);

        // A late button of the first alert reaches nothing.
        first_handler(AlertResult::Button(BUTTON_POSITIVE));
        assert!(dialog.is_open());

        dialog.dismiss();
        assert_eq!(result(second), Some(ContentDialogResult::None));
        assert!(!dialog.is_open());
        dialog.dismiss();
        assert_eq!(state.dismissed.get(), 2);
    }

    #[test]
    fn an_alert_the_view_cannot_show_is_drawn() {
        let (dialog, state) = dialog(false);
        state.refuse.set(true);
        assert!(dialog.show_alert(request()).is_none());
        assert!(!dialog.is_open());
        assert!(dialog.use_system_dialog_by_default());
        let sheet = ferroui_windowing_contracts::platform::PlatformActionSheetRequest::default();
        assert!(dialog.show_action_sheet(sheet).is_none());
    }

    #[test]
    fn the_results_of_the_java_side_are_read() {
        assert_eq!(AlertResult::from_callback(1, -1), Some(AlertResult::Button(BUTTON_POSITIVE)));
        assert_eq!(AlertResult::from_callback(2, 0), Some(AlertResult::Dismissed));
        assert_eq!(AlertResult::from_callback(0, 0), None);
    }
}
