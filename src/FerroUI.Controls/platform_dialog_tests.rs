//! The platform's alert for a text-only `ContentDialog` and the platform's action sheet (#1863),
//! against a fake platform implementation.

use crate::documents::Run;
use crate::platform::{
    IPlatformDialogImpl, PlatformActionSheetItem, PlatformActionSheetRequest, PlatformAlertRequest,
    PlatformDialogCompletion, PlatformDialogOperation,
};
use crate::primitives::OverlayLayer;
use crate::templates::{FuncControlTemplate, FuncDataTemplate};
use crate::testing::{MockWindowImpl, MockWindowingPlatform, TestServices, UnitTestApplication};
use crate::{
    Border, Button, ContentDialog, ContentDialogButton, ContentDialogError, ContentDialogResult, Control,
    PlatformDialog, TextBlock, Window,
};
use ferroui_base::input::ICommand;
use ferroui_base::reactive::{Disposable, Subscription};
use ferroui_base::{BoxedValue, Rect, Ref};
use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};

/// Records what the controls ask of the platform's dialogs; the test chooses for the user.
#[derive(Default)]
struct FakeDialogs {
    alerts: RefCell<Vec<PlatformAlertRequest>>,
    sheets: RefCell<Vec<PlatformActionSheetRequest>>,
    alert: RefCell<Option<PlatformDialogCompletion<ContentDialogResult>>>,
    sheet: RefCell<Option<PlatformDialogCompletion<Option<usize>>>>,
    refuse: Cell<bool>,
    drawn_by_default: Cell<bool>,
}

impl FakeDialogs {
    fn last_alert(&self) -> PlatformAlertRequest {
        self.alerts.borrow().last().cloned().expect("an alert was shown")
    }

    /// The user chooses `result` in the open alert.
    fn choose(&self, result: ContentDialogResult) {
        let completion = self.alert.borrow_mut().take().expect("an alert is open");
        completion.complete(result);
    }

    fn choose_item(&self, item: Option<usize>) {
        let completion = self.sheet.borrow_mut().take().expect("a sheet is open");
        completion.complete(item);
    }
}

impl IPlatformDialogImpl for FakeDialogs {
    fn use_system_dialog_by_default(&self) -> bool {
        !self.drawn_by_default.get()
    }

    fn show_alert(&self, request: PlatformAlertRequest) -> Option<PlatformDialogOperation<ContentDialogResult>> {
        if self.refuse.get() {
            return None;
        }
        self.alerts.borrow_mut().push(request);
        let (operation, completion) = PlatformDialogOperation::new();
        *self.alert.borrow_mut() = Some(completion);
        Some(operation)
    }

    fn show_action_sheet(&self, request: PlatformActionSheetRequest) -> Option<PlatformDialogOperation<Option<usize>>> {
        self.sheets.borrow_mut().push(request);
        let (operation, completion) = PlatformDialogOperation::new();
        *self.sheet.borrow_mut() = Some(completion);
        Some(operation)
    }

    fn dismiss(&self) {
        let alert = self.alert.borrow_mut().take();
        let sheet = self.sheet.borrow_mut().take();
        // Dropped completions complete with no choice.
        drop(alert);
        drop(sheet);
    }

    fn is_open(&self) -> bool {
        self.alert.borrow().is_some() || self.sheet.borrow().is_some()
    }
}

struct CountingCommand(Cell<u32>);

impl ICommand for CountingCommand {
    fn can_execute(&self, _parameter: Option<&BoxedValue>) -> bool {
        true
    }

    fn execute(&self, _parameter: Option<&BoxedValue>) {
        self.0.set(self.0.get() + 1);
    }

    fn can_execute_changed(&self, _handler: Rc<dyn Fn()>) -> Subscription {
        Subscription::new(Disposable::empty())
    }
}

fn window_with(dialogs: Option<&Rc<FakeDialogs>>) -> Ref<Window> {
    let window_impl: Rc<MockWindowImpl> = MockWindowingPlatform::create_window_mock();
    if let Some(dialogs) = dialogs {
        window_impl.setup_feature::<dyn IPlatformDialogImpl>(dialogs.clone());
    }
    let window = Window::with_impl(window_impl);
    window.set_content(Some(Control::boxed(Border::new())));
    window.show();
    window.update_layout();
    window
}

fn text(value: &str) -> Option<BoxedValue> {
    Some(Rc::new(value.to_string()))
}

/// A confirmation: a title, a message and Delete / Cancel.
fn confirmation() -> Ref<ContentDialog> {
    let dialog = ContentDialog::new();
    dialog.set_title(text("Delete the file?"));
    dialog.set_content(text("It cannot be restored."));
    dialog.set_primary_button_text(Some("Delete"));
    dialog.set_close_button_text(Some("Cancel"));
    dialog
}

fn is_drawn(window: &Window, dialog: &ContentDialog) -> bool {
    let overlay = OverlayLayer::get_overlay_layer(window).unwrap();
    overlay.children().snapshot().iter().any(|child| child.ptr_eq(&dialog.to_ref()))
}

#[test]
fn a_text_only_dialog_shows_the_platform_alert_and_gives_its_result() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let dialogs = Rc::new(FakeDialogs::default());
    let window = window_with(Some(&dialogs));
    let target = confirmation();
    target.set_default_button(ContentDialogButton::Close);
    PlatformDialog::set_destructive_button(&target, ContentDialogButton::Primary);
    let events = Rc::new(RefCell::new(Vec::new()));
    let log = events.clone();
    target.opened(move || log.borrow_mut().push("opened")).detach();
    let log = events.clone();
    target.primary_button_click(move |_| log.borrow_mut().push("primary")).detach();
    let log = events.clone();
    target.closing(move |args| {
        assert_eq!(args.result(), ContentDialogResult::Primary);
        log.borrow_mut().push("closing");
    })
    .detach();
    let log = events.clone();
    target.closed(move |_| log.borrow_mut().push("closed")).detach();
    let command = Rc::new(CountingCommand(Cell::new(0)));
    target.set_primary_button_command(Some(command.clone()));

    let operation = target.show_async(&window).unwrap();
    assert_eq!(
        dialogs.last_alert(),
        PlatformAlertRequest {
            title: Some("Delete the file?".into()),
            message: Some("It cannot be restored.".into()),
            primary_button_text: Some("Delete".into()),
            secondary_button_text: None,
            close_button_text: Some("Cancel".into()),
            is_primary_button_enabled: true,
            is_secondary_button_enabled: true,
            default_button: ContentDialogButton::Close,
            destructive_button: ContentDialogButton::Primary,
        }
    );
    assert!(target.is_open());
    assert!(!is_drawn(&window, &target), "the platform shows it, not the overlay");
    assert_eq!(*events.borrow(), ["opened"]);
    assert_eq!(target.show_async(&window).err(), Some(ContentDialogError::AlreadyOpen));
    assert_eq!(
        confirmation().show_async(&window).err(),
        Some(ContentDialogError::AnotherDialogOpen),
        "one dialog at a time, drawn or the platform's"
    );

    dialogs.choose(ContentDialogResult::Primary);
    assert_eq!(operation.result(), Some(ContentDialogResult::Primary));
    assert_eq!(*events.borrow(), ["opened", "primary", "closing", "closed"]);
    assert_eq!(command.0.get(), 1);
    assert!(!target.is_open());
    window.close();
}

#[test]
fn no_choice_is_the_close_button_and_without_one_a_dismissal() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let dialogs = Rc::new(FakeDialogs::default());
    let window = window_with(Some(&dialogs));
    let target = confirmation();
    let clicks = Rc::new(Cell::new(0));
    let count = clicks.clone();
    target.close_button_click(move |_| count.set(count.get() + 1)).detach();

    let operation = target.show_async(&window).unwrap();
    dialogs.choose(ContentDialogResult::None);
    assert_eq!(operation.result(), Some(ContentDialogResult::None));
    assert_eq!(clicks.get(), 1);

    target.set_close_button_text(None);
    target.set_secondary_button_text(Some("Keep"));
    let operation = target.show_async(&window).unwrap();
    dialogs.choose(ContentDialogResult::None);
    assert_eq!(operation.result(), Some(ContentDialogResult::None));
    assert_eq!(clicks.get(), 1, "no close button, no click");
    window.close();
}

#[test]
fn hide_dismisses_the_alert_without_a_button_click() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let dialogs = Rc::new(FakeDialogs::default());
    let window = window_with(Some(&dialogs));
    let target = confirmation();
    let clicks = Rc::new(Cell::new(0));
    let count = clicks.clone();
    target.close_button_click(move |_| count.set(count.get() + 1)).detach();
    target.closing(|args| args.set_cancel(true)).detach();

    let operation = target.show_async(&window).unwrap();
    target.hide();
    assert!(!dialogs.is_open());
    assert_eq!(operation.result(), Some(ContentDialogResult::None), "Closing cannot keep the alert open");
    assert_eq!(clicks.get(), 0);
    assert!(!target.is_open());
    window.close();
}

#[test]
fn a_cancelled_click_skips_the_command_and_closes_with_no_result() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let dialogs = Rc::new(FakeDialogs::default());
    let window = window_with(Some(&dialogs));
    let target = confirmation();
    target.primary_button_click(|args| args.set_cancel(true)).detach();
    let command = Rc::new(CountingCommand(Cell::new(0)));
    target.set_primary_button_command(Some(command.clone()));

    let operation = target.show_async(&window).unwrap();
    dialogs.choose(ContentDialogResult::Primary);
    assert_eq!(operation.result(), Some(ContentDialogResult::None));
    assert_eq!(command.0.get(), 0);
    assert!(!target.is_open());
    window.close();
}

#[test]
fn deferrals_hold_the_result_back() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let dialogs = Rc::new(FakeDialogs::default());
    let window = window_with(Some(&dialogs));
    let target = confirmation();
    let click = Rc::new(RefCell::new(None));
    let closing = Rc::new(RefCell::new(None));
    let keep = click.clone();
    target.primary_button_click(move |args| *keep.borrow_mut() = Some(args.get_deferral())).detach();
    let keep = closing.clone();
    target.closing(move |args| *keep.borrow_mut() = Some(args.get_deferral())).detach();

    let operation = target.show_async(&window).unwrap();
    dialogs.choose(ContentDialogResult::Primary);
    assert_eq!(operation.result(), None, "the click is deferred");
    assert!(target.is_open());
    click.borrow_mut().take().unwrap().complete();
    assert_eq!(operation.result(), None, "the closing is deferred");
    closing.borrow_mut().take().unwrap().complete();
    assert_eq!(operation.result(), Some(ContentDialogResult::Primary));
    assert!(!target.is_open());
    window.close();
}

#[test]
fn a_plain_text_block_is_text_only() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let dialogs = Rc::new(FakeDialogs::default());
    let window = window_with(Some(&dialogs));
    let target = confirmation();
    target.set_title(None);
    let block = TextBlock::new();
    block.set_text(Some("Saved."));
    target.set_content(Some(Control::boxed(block)));

    let operation = target.show_async(&window).unwrap();
    let request = dialogs.last_alert();
    assert_eq!(request.title, None);
    assert_eq!(request.message.as_deref(), Some("Saved."));
    dialogs.choose(ContentDialogResult::None);
    assert_eq!(operation.result(), Some(ContentDialogResult::None));
    window.close();
}

#[test]
fn any_other_dialog_is_drawn() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let dialogs = Rc::new(FakeDialogs::default());
    let window = window_with(Some(&dialogs));
    let cases: Vec<(&str, Box<dyn Fn(&ContentDialog)>)> = vec![
        ("a control as content", Box::new(|dialog| dialog.set_content(Some(Control::boxed(Button::new()))))),
        (
            "a text block with inlines",
            Box::new(|dialog| {
                let block = TextBlock::new();
                block.inlines().unwrap().add(Run::with_text(Some("rich")));
                dialog.set_content(Some(Control::boxed(block)));
            }),
        ),
        (
            "a content template",
            Box::new(|dialog| {
                dialog.set_content_template(Some(FuncDataTemplate::for_type::<String>(
                    |_, _| Some(Border::new().upcast()),
                    false,
                )))
            }),
        ),
        ("a title that is not text", Box::new(|dialog| dialog.set_title(Some(Control::boxed(Border::new()))))),
        ("full size", Box::new(|dialog| dialog.set_full_size_desired(true))),
        (
            "a template of its own",
            Box::new(|dialog| {
                dialog.set_template(Some(FuncControlTemplate::for_type::<ContentDialog>(|_, _| Border::new().upcast())))
            }),
        ),
        (
            "no button",
            Box::new(|dialog| {
                dialog.set_primary_button_text(None);
                dialog.set_close_button_text(None);
            }),
        ),
        ("UseSystemDialog false", Box::new(|dialog| PlatformDialog::set_use_system_dialog(dialog, Some(false)))),
    ];
    for (case, change) in cases {
        let target = confirmation();
        change(&target);
        let operation = target.show_async(&window).unwrap();
        assert!(dialogs.alerts.borrow().is_empty(), "{case}: no alert");
        assert!(is_drawn(&window, &target), "{case}: drawn");
        target.hide();
        assert_eq!(operation.result(), Some(ContentDialogResult::None), "{case}");
    }
    window.close();
}

#[test]
fn use_system_dialog_is_inherited_from_the_host_and_defaults_to_the_platform() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let dialogs = Rc::new(FakeDialogs::default());
    let window = window_with(Some(&dialogs));

    PlatformDialog::set_use_system_dialog(&window, Some(false));
    let target = confirmation();
    target.show_async(&window).unwrap();
    assert!(dialogs.alerts.borrow().is_empty(), "the window keeps its dialogs drawn");
    target.hide();

    PlatformDialog::set_use_system_dialog(&target, Some(true));
    target.show_async(&window).unwrap();
    assert_eq!(dialogs.alerts.borrow().len(), 1, "the dialog's own value wins");
    dialogs.choose(ContentDialogResult::None);

    PlatformDialog::set_use_system_dialog(&window, None);
    PlatformDialog::set_use_system_dialog(&target, None);
    dialogs.drawn_by_default.set(true);
    target.show_async(&window).unwrap();
    assert_eq!(dialogs.alerts.borrow().len(), 1, "the platform's choice when nothing is set");
    assert!(is_drawn(&window, &target));
    target.hide();
    window.close();
}

#[test]
fn a_platform_that_refuses_or_has_no_alerts_gets_the_drawn_dialog() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let dialogs = Rc::new(FakeDialogs::default());
    dialogs.refuse.set(true);
    let window = window_with(Some(&dialogs));
    let target = confirmation();
    target.show_async(&window).unwrap();
    assert!(is_drawn(&window, &target));
    target.hide();
    window.close();

    let window = window_with(None);
    let target = confirmation();
    target.show_async(&window).unwrap();
    assert!(is_drawn(&window, &target));
    target.hide();
    window.close();
}

#[test]
fn the_action_sheet_is_anchored_in_the_top_level_and_gives_the_chosen_item() {
    let _app = UnitTestApplication::start(TestServices::styled_window());
    let dialogs = Rc::new(FakeDialogs::default());
    let window = window_with(Some(&dialogs));
    let element = window.content().and_then(|content| Control::from_boxed(&content)).unwrap();
    let request = PlatformActionSheetRequest {
        title: Some("Photo".into()),
        message: None,
        items: vec![
            PlatformActionSheetItem::new("Share"),
            PlatformActionSheetItem { is_destructive: true, ..PlatformActionSheetItem::new("Delete") },
        ],
        cancel_text: Some("Cancel".into()),
        anchor: Rect::new(1.0, 2.0, 3.0, 4.0),
    };

    let operation = PlatformDialog::show_action_sheet(&element, request.clone()).unwrap();
    let shown = dialogs.sheets.borrow().last().cloned().unwrap();
    let origin = element.transform_to_visual(&window).unwrap();
    assert_eq!(shown.anchor, request.anchor.transform_to_aabb(origin));
    assert_eq!(shown.items, request.items);
    assert!(PlatformDialog::show_action_sheet(&element, request.clone()).is_none(), "one at a time");
    let chosen = Rc::new(Cell::new(None));
    let keep = chosen.clone();
    operation.on_completed(move |item| keep.set(Some(item)));
    dialogs.choose_item(Some(1));
    assert_eq!(chosen.get(), Some(Some(1)));

    PlatformDialog::set_use_system_dialog(&element, Some(false));
    assert!(PlatformDialog::show_action_sheet(&element, request.clone()).is_none());
    window.close();

    let window = window_with(None);
    let element = window.content().and_then(|content| Control::from_boxed(&content)).unwrap();
    assert!(PlatformDialog::show_action_sheet(&element, request).is_none(), "no platform sheet");
    window.close();
}

struct Flag(std::sync::atomic::AtomicBool);

impl Wake for Flag {
    fn wake(self: Arc<Self>) {
        self.0.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

#[test]
fn the_operation_is_a_future_and_a_lost_completion_gives_no_choice() {
    let flag = Arc::new(Flag(std::sync::atomic::AtomicBool::new(false)));
    let waker = Waker::from(flag.clone());
    let mut cx = Context::from_waker(&waker);

    let (mut operation, completion) = PlatformDialogOperation::<ContentDialogResult>::new();
    assert_eq!(Pin::new(&mut operation).poll(&mut cx), Poll::Pending);
    completion.complete(ContentDialogResult::Secondary);
    assert!(flag.0.load(std::sync::atomic::Ordering::SeqCst), "woken");
    assert!(operation.is_completed());
    assert_eq!(Pin::new(&mut operation).poll(&mut cx), Poll::Ready(ContentDialogResult::Secondary));

    let (mut operation, completion) = PlatformDialogOperation::<Option<usize>>::new();
    drop(completion);
    assert_eq!(Pin::new(&mut operation).poll(&mut cx), Poll::Ready(None));
}
