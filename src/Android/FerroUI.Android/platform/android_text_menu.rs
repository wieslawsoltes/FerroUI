//! The floating text toolbar of Android as the text menu of the platform (#1793, docs/porting/
//! native-text-services.md): `View.startActionMode(Callback2, ActionMode.TYPE_FLOATING)` on the
//! FerroUI view, anchored to the selection, with the system's Cut, Copy, Paste and Select All and
//! the `PROCESS_TEXT` actions of other applications (`org.ferroui.android.FerroTextMenu`).
//! FerroUI keeps drawing the text, the selection and the handles.

use ferroui_base::platform::{ITextMenuImpl, TextMenuCommand, TextMenuCommands, TextMenuRequest};
use ferroui_base::Rect;
use std::cell::{Cell, RefCell};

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

/// The text menu of the platform of an Android top level.
pub(crate) struct AndroidTextMenu {
    view: Box<dyn ITextMenuView>,
    request: RefCell<Option<TextMenuRequest>>,
    /// Set while the toolbar is shown by the system, until `onDestroyActionMode`.
    open: Cell<bool>,
}

impl AndroidTextMenu {
    pub(crate) fn new(view: Box<dyn ITextMenuView>) -> Self {
        Self { view, request: RefCell::new(None), open: Cell::new(false) }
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
pub(crate) use imp::ViewTextMenu;

#[cfg(target_os = "android")]
mod imp {
    use super::ITextMenuView;
    use crate::interop::java::{call_boolean, call_void, JavaObject, JavaValue};
    use ferroui_base::Rect;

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
    use ferroui_base::platform::TextMenuKind;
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
        let invoked_log = log.clone();
        let closed_log = log.clone();
        TextMenuRequest {
            anchor: Rect::new(10.0, 20.0, 30.0, 16.0),
            kind: TextMenuKind::Touch,
            commands,
            selected_text: text.map(str::to_owned),
            is_read_only: false,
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
}
