//! The floating text toolbar of Android as the text menu of the platform (#1793, docs/porting/
//! native-text-services.md): `View.startActionMode(Callback2, ActionMode.TYPE_FLOATING)` on the
//! FerroUI view, anchored to the selection, with the system's Cut, Copy, Paste and Select All and
//! the `PROCESS_TEXT` actions of other applications (`org.ferroui.android.FerroTextMenu`).
//! FerroUI keeps drawing the text, the selection and the handles.
//!
//! For an editable target the `PROCESS_TEXT` actions are started for a result (#1808): the text an
//! activity returns (`EXTRA_PROCESS_TEXT`) replaces the selection the toolbar was shown for, as in
//! a `TextView`. A read-only target keeps the read-only start.

use crate::platform::platform_support::get_next_request_code;
use ferroui_windowing_contracts::platform::{ITextMenuImpl, TextMenuCommand, TextMenuCommands, TextMenuRequest};
use ferroui_geometry::Rect;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The items of the toolbar, as the Java side numbers them.
pub(crate) const ITEM_CUT: i32 = 1;
pub(crate) const ITEM_COPY: i32 = 2;
pub(crate) const ITEM_PASTE: i32 = 3;
pub(crate) const ITEM_SELECT_ALL: i32 = 4;

/// The items of a request, as the Java side reads them (one bit per item).
fn items(commands: TextMenuCommands) -> i32 {
    let mut items = 0;
    for (command, item) in [
        (TextMenuCommands::CUT, ITEM_CUT),
        (TextMenuCommands::COPY, ITEM_COPY),
        (TextMenuCommands::PASTE, ITEM_PASTE),
        (TextMenuCommands::SELECT_ALL, ITEM_SELECT_ALL),
    ] {
        if commands.contains(command) {
            items |= 1 << item;
        }
    }
    items
}

/// What the text menu asks of the Java view. The anchor is in device-independent pixels of the
/// view; the Java side scales it by the density of the display.
pub(crate) trait ITextMenuView {
    /// Starts the floating action mode, or refreshes the one that is open; `false` when the
    /// system does not start one (no window, an old system).
    fn show_text_menu(&self, anchor: Rect, items: i32, selected_text: Option<&str>) -> bool;
    fn update_text_menu(&self, anchor: Rect);
    fn hide_text_menu(&self);
}

/// A text action of another application that was started for a result (#1808).
struct PendingProcessText {
    request_code: i32,
    /// The commands of the request the toolbar was shown for: it outlives the toolbar, which
    /// ends when the action is started.
    invoked: Rc<dyn Fn(TextMenuCommand)>,
    /// Stops listening for the results of the activity.
    release: Option<Box<dyn FnOnce()>>,
}

impl PendingProcessText {
    fn release(&mut self) {
        if let Some(release) = self.release.take() {
            release();
        }
    }
}

/// The text menu of the platform of an Android top level.
pub(crate) struct AndroidTextMenu {
    view: Box<dyn ITextMenuView>,
    request: RefCell<Option<TextMenuRequest>>,
    /// Set while the toolbar is shown by the system, until `onDestroyActionMode`.
    open: Cell<bool>,
    /// The text action of another application whose result is awaited (#1808); one at a time.
    pending: RefCell<Option<PendingProcessText>>,
}

impl AndroidTextMenu {
    pub(crate) fn new(view: Box<dyn ITextMenuView>) -> Self {
        Self { view, request: RefCell::new(None), open: Cell::new(false), pending: RefCell::new(None) }
    }

    /// A text action of another application is about to start (from
    /// `FerroTextMenu.onActionItemClicked`, before the toolbar ends). For an editable target with
    /// selected text the answer is the request code to start the activity for a result with, and
    /// `subscribe` is called with it to listen for the results of the activity (it gives what
    /// stops listening); otherwise `0`, and the activity is started read-only.
    pub(crate) fn begin_process_text(&self, subscribe: impl FnOnce(i32) -> Box<dyn FnOnce()>) -> i32 {
        let invoked = match self.request.borrow().as_ref() {
            Some(request) if !request.is_read_only && request.selected_text.is_some() => request.invoked.clone(),
            _ => return 0,
        };
        // An earlier action that never answered (its start failed) is given up.
        let earlier = self.pending.borrow_mut().take();
        if let Some(mut earlier) = earlier {
            earlier.release();
        }
        let request_code = get_next_request_code();
        let release = subscribe(request_code);
        *self.pending.borrow_mut() = Some(PendingProcessText { request_code, invoked, release: Some(release) });
        request_code
    }

    /// The result of an activity the FerroUI activity started: for the pending text action, its
    /// text (`None` when it was canceled or returned none) replaces the selection the toolbar was
    /// shown for. Returns whether the result was the pending action's.
    pub(crate) fn process_text_result(&self, request_code: i32, text: Option<String>) -> bool {
        let pending = self.pending.borrow_mut().take_if(|pending| pending.request_code == request_code);
        let Some(mut pending) = pending else {
            return false;
        };
        pending.release();
        if let Some(text) = text {
            (pending.invoked)(TextMenuCommand::Replace(text));
        }
        true
    }

    /// An item of the toolbar was clicked (from `FerroTextMenu.onActionItemClicked`).
    pub(crate) fn item_clicked(&self, item: i32) {
        let command = match item {
            ITEM_CUT => TextMenuCommand::Cut,
            ITEM_COPY => TextMenuCommand::Copy,
            ITEM_PASTE => TextMenuCommand::Paste,
            ITEM_SELECT_ALL => TextMenuCommand::SelectAll,
            _ => return,
        };
        let invoked = self.request.borrow().as_ref().map(|request| request.invoked.clone());
        if let Some(invoked) = invoked {
            invoked(command);
        }
    }

    /// The system ended the action mode (from `FerroTextMenu.onDestroyActionMode`).
    pub(crate) fn closed(&self) {
        self.open.set(false);
        let request = self.request.borrow_mut().take();
        if let Some(request) = request {
            (request.closed)();
        }
    }
}

impl ITextMenuImpl for AndroidTextMenu {
    fn show(&self, request: TextMenuRequest) -> bool {
        let items = items(request.commands);
        if items == 0 && request.selected_text.is_none() {
            return false;
        }
        // A new request replaces the open one: the old one is told it closed.
        let previous = self.request.borrow_mut().take();
        if let Some(previous) = previous {
            (previous.closed)();
        }
        let shown = self.view.show_text_menu(request.anchor, items, request.selected_text.as_deref());
        if shown {
            *self.request.borrow_mut() = Some(request);
            self.open.set(true);
        }
        shown
    }

    fn update_anchor(&self, anchor: Rect) {
        if self.open.get() {
            self.view.update_text_menu(anchor);
        }
    }

    fn hide(&self) {
        if self.open.get() {
            // The system ends the action mode and calls `closed`.
            self.view.hide_text_menu();
        }
        if self.open.replace(false) {
            self.closed();
        }
    }

    fn is_open(&self) -> bool {
        self.open.get()
    }
}

#[cfg(target_os = "android")]
pub(crate) use imp::{begin_process_text, ViewTextMenu};

#[cfg(target_os = "android")]
mod imp {
    use super::{AndroidTextMenu, ITextMenuView};
    use crate::ferro_activity::FerroActivity;
    use crate::i_activity_result_handler::{ActivityResultHandler, Intent, RESULT_OK};
    use crate::interop::java::{call_boolean, call_object, call_void, string_of, JavaObject, JavaValue};
    use crate::platform::platform_support::add_activity_result;
    use ferroui_geometry::Rect;
    use std::rc::Rc;

    /// `Intent.EXTRA_PROCESS_TEXT`.
    const EXTRA_PROCESS_TEXT: &str = "android.intent.extra.PROCESS_TEXT";

    /// A text action of another application is about to start from the toolbar of `menu` in
    /// `context` (#1808): the request code to start it for a result with, listening for the
    /// results of the FerroUI activity `context` is until the result arrives; `0` when the target
    /// is read-only or `context` is not a FerroUI activity (the action is then started read-only).
    pub(crate) fn begin_process_text(menu: &Rc<AndroidTextMenu>, context: &JavaObject) -> i32 {
        let Some(activity) = FerroActivity::from_java(context) else {
            return 0;
        };
        let weak_menu = Rc::downgrade(menu);
        menu.begin_process_text(move |request_code| {
            let handler: ActivityResultHandler = Rc::new(move |code: i32, result_code: i32, data: Option<&Intent>| {
                if code != request_code {
                    return;
                }
                let text = if result_code == RESULT_OK { data.and_then(process_text_of) } else { None };
                if let Some(menu) = weak_menu.upgrade() {
                    menu.process_text_result(code, text);
                }
            });
            let subscription = add_activity_result(&*activity, handler);
            // The activity keeps the handler, so the handler does not keep the activity.
            let activity = Rc::downgrade(&activity);
            Box::new(move || {
                if let Some(activity) = activity.upgrade() {
                    subscription.remove(&*activity);
                }
            }) as Box<dyn FnOnce()>
        })
    }

    /// The text of the result of a text action (`EXTRA_PROCESS_TEXT`, a `CharSequence`).
    fn process_text_of(intent: &Intent) -> Option<String> {
        let text = call_object(
            intent,
            "getCharSequenceExtra",
            "(Ljava/lang/String;)Ljava/lang/CharSequence;",
            &[JavaValue::String(EXTRA_PROCESS_TEXT)],
        )?;
        let text = call_object(&text, "toString", "()Ljava/lang/String;", &[])?;
        Some(string_of(&text))
    }

    /// The text menu of a `FerroView`: `showTextMenu`, `updateTextMenu`, `hideTextMenu`.
    pub(crate) struct ViewTextMenu {
        view: JavaObject,
    }

    impl ViewTextMenu {
        pub(crate) fn new(view: JavaObject) -> Self {
            Self { view }
        }
    }

    impl ITextMenuView for ViewTextMenu {
        fn show_text_menu(&self, anchor: Rect, items: i32, selected_text: Option<&str>) -> bool {
            call_boolean(
                &self.view,
                "showTextMenu",
                "(FFFFILjava/lang/String;)Z",
                &[
                    JavaValue::Float(anchor.x as f32),
                    JavaValue::Float(anchor.y as f32),
                    JavaValue::Float(anchor.right() as f32),
                    JavaValue::Float(anchor.bottom() as f32),
                    JavaValue::Int(items),
                    match selected_text {
                        Some(text) => JavaValue::String(text),
                        None => JavaValue::Object(None),
                    },
                ],
            )
        }

        fn update_text_menu(&self, anchor: Rect) {
            call_void(
                &self.view,
                "updateTextMenu",
                "(FFFF)V",
                &[
                    JavaValue::Float(anchor.x as f32),
                    JavaValue::Float(anchor.y as f32),
                    JavaValue::Float(anchor.right() as f32),
                    JavaValue::Float(anchor.bottom() as f32),
                ],
            );
        }

        fn hide_text_menu(&self) {
            call_void(&self.view, "hideTextMenu", "()V", &[]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_windowing_contracts::platform::TextMenuKind;
    use std::rc::Rc;

    struct View(Rc<RefCell<Vec<String>>>, bool);

    impl ITextMenuView for View {
        fn show_text_menu(&self, anchor: Rect, items: i32, selected_text: Option<&str>) -> bool {
            self.0.borrow_mut().push(format!("show {},{} {items:b} {selected_text:?}", anchor.x, anchor.y));
            self.1
        }
        fn update_text_menu(&self, anchor: Rect) {
            self.0.borrow_mut().push(format!("update {},{}", anchor.x, anchor.y));
        }
        fn hide_text_menu(&self) {
            self.0.borrow_mut().push("hide".into());
        }
    }

    fn request(log: &Rc<RefCell<Vec<String>>>, commands: TextMenuCommands, text: Option<&str>) -> TextMenuRequest {
        editable_request(log, commands, text, false)
    }

    fn editable_request(
        log: &Rc<RefCell<Vec<String>>>,
        commands: TextMenuCommands,
        text: Option<&str>,
        is_read_only: bool,
    ) -> TextMenuRequest {
        let invoked_log = log.clone();
        let closed_log = log.clone();
        TextMenuRequest {
            anchor: Rect::new(10.0, 20.0, 30.0, 16.0),
            kind: TextMenuKind::Touch,
            commands,
            selected_text: text.map(str::to_owned),
            is_read_only,
            invoked: Rc::new(move |command| invoked_log.borrow_mut().push(format!("invoked {command:?}"))),
            closed: Rc::new(move || closed_log.borrow_mut().push("closed".into())),
        }
    }

    #[test]
    fn the_items_of_the_request_reach_the_view_and_its_clicks_run_the_commands() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let menu = AndroidTextMenu::new(Box::new(View(log.clone(), true)));
        let commands = TextMenuCommands::CUT | TextMenuCommands::COPY | TextMenuCommands::SELECT_ALL;
        assert!(menu.show(request(&log, commands, Some("word"))));
        assert!(menu.is_open());
        menu.item_clicked(ITEM_COPY);
        menu.item_clicked(99);
        menu.update_anchor(Rect::new(5.0, 6.0, 1.0, 1.0));
        assert_eq!(
            *log.borrow(),
            ["show 10,20 10110 Some(\"word\")", "invoked Copy", "update 5,6"]
        );
    }

    #[test]
    fn hiding_ends_the_action_mode_once_and_reports_the_close() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let menu = AndroidTextMenu::new(Box::new(View(log.clone(), true)));
        assert!(menu.show(request(&log, TextMenuCommands::PASTE, None)));
        menu.hide();
        // The system's own end of the mode after `finish` changes nothing more.
        menu.closed();
        assert!(!menu.is_open());
        assert_eq!(*log.borrow(), ["show 10,20 1000 None", "hide", "closed"]);
    }

    #[test]
    fn a_new_request_replaces_the_open_one_and_a_refused_one_is_not_kept() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let menu = AndroidTextMenu::new(Box::new(View(log.clone(), true)));
        assert!(menu.show(request(&log, TextMenuCommands::PASTE, None)));
        assert!(menu.show(request(&log, TextMenuCommands::COPY, Some("a"))));
        assert_eq!(log.borrow()[1], "closed");

        let refused = AndroidTextMenu::new(Box::new(View(log.clone(), false)));
        assert!(!refused.show(request(&log, TextMenuCommands::COPY, None)));
        assert!(!refused.is_open());
        // Nothing to show at all.
        assert!(!menu.show(request(&log, TextMenuCommands::UNDO, None)));
    }

    /// Listens for the results as the Android side does: records the request code and the release.
    fn subscribe(log: &Rc<RefCell<Vec<String>>>) -> impl FnOnce(i32) -> Box<dyn FnOnce()> {
        let log = log.clone();
        move |_request_code| {
            log.borrow_mut().push("subscribed".into());
            Box::new(move || log.borrow_mut().push("released".into())) as Box<dyn FnOnce()>
        }
    }

    #[test]
    fn the_text_an_action_returns_replaces_the_selection_of_an_editable_target_after_the_toolbar_ended() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let menu = AndroidTextMenu::new(Box::new(View(log.clone(), true)));
        assert!(menu.show(request(&log, TextMenuCommands::COPY, Some("helo"))));
        let request_code = menu.begin_process_text(subscribe(&log));
        assert_ne!(request_code, 0);
        // The toolbar ends when the activity starts; the result arrives later.
        menu.hide();
        // The result of another request of the activity is not the action's.
        assert!(!menu.process_text_result(request_code + 1, Some("other".into())));
        assert!(menu.process_text_result(request_code, Some("hello".into())));
        // It is taken once.
        assert!(!menu.process_text_result(request_code, Some("hello".into())));
        assert_eq!(
            log.borrow()[1..],
            ["subscribed", "hide", "closed", "released", "invoked Replace(\"hello\")"]
        );
    }

    #[test]
    fn a_canceled_action_changes_nothing_and_stops_listening() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let menu = AndroidTextMenu::new(Box::new(View(log.clone(), true)));
        assert!(menu.show(request(&log, TextMenuCommands::COPY, Some("word"))));
        let request_code = menu.begin_process_text(subscribe(&log));
        assert!(menu.process_text_result(request_code, None));
        assert_eq!(log.borrow()[1..], ["subscribed", "released"]);
    }

    #[test]
    fn a_read_only_target_or_one_without_text_starts_the_action_read_only() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let menu = AndroidTextMenu::new(Box::new(View(log.clone(), true)));
        assert!(menu.show(editable_request(&log, TextMenuCommands::COPY, Some("word"), true)));
        assert_eq!(menu.begin_process_text(subscribe(&log)), 0);
        assert!(menu.show(request(&log, TextMenuCommands::PASTE, None)));
        assert_eq!(menu.begin_process_text(subscribe(&log)), 0);
        // No toolbar at all.
        let closed = AndroidTextMenu::new(Box::new(View(log.clone(), true)));
        assert_eq!(closed.begin_process_text(subscribe(&log)), 0);
        assert!(!log.borrow().iter().any(|entry| entry == "subscribed"));
    }

    #[test]
    fn a_new_action_gives_up_the_one_that_never_answered() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let menu = AndroidTextMenu::new(Box::new(View(log.clone(), true)));
        assert!(menu.show(request(&log, TextMenuCommands::COPY, Some("word"))));
        let first = menu.begin_process_text(subscribe(&log));
        let second = menu.begin_process_text(subscribe(&log));
        assert_ne!(first, second);
        assert!(!menu.process_text_result(first, Some("late".into())));
        assert!(menu.process_text_result(second, Some("words".into())));
        assert_eq!(
            log.borrow()[1..],
            ["subscribed", "released", "subscribed", "released", "invoked Replace(\"words\")"]
        );
    }
}
