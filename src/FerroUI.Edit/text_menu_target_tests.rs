//! The text menu of the platform for the code editor (#1812), against a fake platform menu.

use super::*;
use ferroui_base::input::{
    IPointer, KeyModifiers, MouseButton, Pointer, PointerEventArgs, PointerPointProperties,
    PointerPressedEventArgs, PointerReleasedEventArgs, PointerType, PointerUpdateKind,
    RawInputModifiers, TappedEventArgs,
};
use ferroui_base::interactivity::RoutedEventArgs;
use ferroui_base::platform::{ITextMenuImpl, TextMenuRequest};
use ferroui_base::{Point, Thickness};
use ferroui_controls::testing::{MockWindowImpl, MockWindowingPlatform};
use ferroui_controls::{Control, MenuFlyout, Window};
use std::cell::{Cell, RefCell};

/// Records what the editor asks of the platform's menu.
#[derive(Default)]
struct FakeMenu {
    shown: RefCell<Vec<TextMenuRequest>>,
    open: Cell<bool>,
    anchors: RefCell<Vec<Rect>>,
    refuse: Cell<bool>,
}

impl FakeMenu {
    fn last(&self) -> TextMenuRequest {
        self.shown.borrow().last().cloned().expect("a menu was shown")
    }
}

impl ITextMenuImpl for FakeMenu {
    fn show(&self, request: TextMenuRequest) -> bool {
        if self.refuse.get() {
            return false;
        }
        if self.open.replace(true) {
            let closed = self.shown.borrow().last().map(|request| request.closed.clone());
            if let Some(closed) = closed {
                closed();
            }
        }
        self.shown.borrow_mut().push(request);
        true
    }

    fn update_anchor(&self, anchor: Rect) {
        self.anchors.borrow_mut().push(anchor);
    }

    fn hide(&self) {
        if self.open.replace(false) {
            let closed = self.shown.borrow().last().map(|request| request.closed.clone());
            if let Some(closed) = closed {
                closed();
            }
        }
    }

    fn is_open(&self) -> bool {
        self.open.get()
    }
}

/// An editor with `text` in a window whose platform has `menu`.
fn editor_with_menu(text: &str, menu: &Rc<FakeMenu>) -> (Ref<TextEditor>, Ref<Window>) {
    let editor = TextEditor::new();
    editor.set_font_family(ferroui_base::media::FontFamily::new("Test Sans"));
    editor.set_text(text).unwrap();
    editor.set_margin(Thickness::new(30.0, 40.0, 0.0, 0.0));
    let window_impl: Rc<MockWindowImpl> = MockWindowingPlatform::create_window_mock();
    window_impl.setup_feature::<dyn ITextMenuImpl>(menu.clone());
    let window = Window::with_impl(window_impl);
    window.set_content(Some(Control::boxed(editor.clone())));
    window.show();
    window.update_layout();
    (editor, window)
}

fn context_request(editor: &TextEditor) -> ContextRequestedEventArgs {
    let request = ContextRequestedEventArgs::new();
    editor.text_area().raise_event(&request);
    request
}

#[test]
fn a_context_request_offers_the_editing_commands_and_the_selected_text() {
    let _scope = crate::tests::test_scope();
    let menu = Rc::new(FakeMenu::default());
    let (editor, _window) = editor_with_menu("hello world", &menu);
    editor.select(0, 5).unwrap();

    let request = context_request(&editor);
    assert!(request.handled());
    let shown = menu.last();
    assert_eq!(shown.kind, TextMenuKind::Context);
    assert!(shown.commands.contains(TextMenuCommands::CUT | TextMenuCommands::COPY));
    assert!(shown.commands.contains(TextMenuCommands::PASTE | TextMenuCommands::SELECT_ALL));
    assert_eq!(shown.selected_text.as_deref(), Some("hello"));
    assert!(!shown.is_read_only);
    assert!(TextMenu::is_open_for(&editor));
}

#[test]
fn the_commands_of_the_menu_run_the_editor_commands() {
    let _scope = crate::tests::test_scope();
    let menu = Rc::new(FakeMenu::default());
    let (editor, _window) = editor_with_menu("hello world", &menu);
    editor.select(6, 5).unwrap();
    context_request(&editor);
    let invoked = menu.last().invoked.clone();

    invoked(TextMenuCommand::Replace("there".into()));
    assert_eq!(editor.text(), "hello there");

    // Undo is offered once there is something to undo.
    context_request(&editor);
    assert!(menu.last().commands.contains(TextMenuCommands::UNDO));
    invoked(TextMenuCommand::Undo);
    assert_eq!(editor.text(), "hello world");
    invoked(TextMenuCommand::Redo);
    assert_eq!(editor.text(), "hello there");

    invoked(TextMenuCommand::SelectAll);
    assert_eq!(editor.selected_text().unwrap(), "hello there");
    context_request(&editor);
    assert!(!menu.last().commands.contains(TextMenuCommands::SELECT_ALL));
}

#[test]
fn a_read_only_editor_offers_copy_and_select_all_only() {
    let _scope = crate::tests::test_scope();
    let menu = Rc::new(FakeMenu::default());
    let (editor, _window) = editor_with_menu("read only", &menu);
    editor.set_is_read_only(true);
    editor.select(0, 4).unwrap();

    context_request(&editor);
    let shown = menu.last();
    assert!(shown.is_read_only);
    assert!(shown.commands.contains(TextMenuCommands::COPY | TextMenuCommands::SELECT_ALL));
    assert!(!shown.commands.contains(TextMenuCommands::CUT));
    assert!(!shown.commands.contains(TextMenuCommands::PASTE));
    (shown.invoked)(TextMenuCommand::Replace("x".into()));
    assert_eq!(editor.text(), "read only");
}

#[test]
fn without_a_selection_the_menu_has_no_text_and_opens_at_the_caret() {
    let _scope = crate::tests::test_scope();
    let menu = Rc::new(FakeMenu::default());
    let (editor, window) = editor_with_menu("hello", &menu);
    editor.set_caret_offset(2).unwrap();

    context_request(&editor);
    let shown = menu.last();
    assert_eq!(shown.selected_text, None);
    // Copy and Cut of the editor take the line of the caret without a selection.
    assert!(shown.commands.contains(TextMenuCommands::COPY));
    // In device-independent pixels of the top level: the editor's margin is included.
    let caret = editor.text_area().cursor_rectangle();
    let transform = editor.text_area().transform_to_visual(&window).unwrap();
    assert_eq!(shown.anchor, caret.transform_to_aabb(transform));
    assert!(!caret.is_empty());
    assert!(shown.anchor.x >= 30.0 && shown.anchor.y >= 40.0);
}

#[test]
fn the_secondary_button_opens_the_menu_at_the_pointer() {
    let _scope = crate::tests::test_scope();
    let menu = Rc::new(FakeMenu::default());
    let (editor, window) = editor_with_menu("hello world", &menu);
    let area = editor.text_area();
    let pointer: Rc<dyn IPointer> = Pointer::new(Pointer::get_next_free_id(), PointerType::Mouse, true);
    let local = Point::new(area.content_viewport().x + 12.0, 5.0);
    let root = area.translate_point(local, &window).unwrap();
    let released = PointerReleasedEventArgs::new(
        area.to_ref(),
        pointer,
        &window,
        root,
        0,
        PointerPointProperties::new(RawInputModifiers::NONE, PointerUpdateKind::RightButtonReleased),
        KeyModifiers::NONE,
        MouseButton::Right,
    );
    area.raise_event(&released);

    assert!(released.handled());
    let shown = menu.last();
    assert_eq!(shown.kind, TextMenuKind::Context);
    assert_eq!((shown.anchor.x, shown.anchor.y), (root.x, root.y));
}

#[test]
fn a_double_tap_selects_the_word_and_shows_the_touch_menu() {
    let _scope = crate::tests::test_scope();
    let menu = Rc::new(FakeMenu::default());
    let (editor, window) = editor_with_menu("hello world", &menu);
    let area = editor.text_area();
    let pointer: Rc<dyn IPointer> = Pointer::new(Pointer::get_next_free_id(), PointerType::Touch, true);
    let local = Point::new(area.content_viewport().x + 2.0, 5.0);
    let root = area.translate_point(local, &window).unwrap();
    let properties = PointerPointProperties::new(RawInputModifiers::LEFT_MOUSE_BUTTON, PointerUpdateKind::LeftButtonPressed);
    let pressed = PointerPressedEventArgs::new(
        area.to_ref(),
        pointer.clone(),
        &window,
        root,
        0,
        properties,
        KeyModifiers::NONE,
        2,
    );
    area.raise_event(&pressed);
    let last = PointerEventArgs::new(
        Some(ferroui_base::input::InputElement::pointer_released_event()),
        area.to_ref(),
        pointer,
        Some(&window),
        root,
        0,
        properties,
        KeyModifiers::NONE,
    );
    let tap = TappedEventArgs::new(Some(ferroui_base::input::InputElement::double_tapped_event()), &last);
    area.raise_event(&tap);

    assert!(tap.handled());
    assert_eq!(editor.selected_text().unwrap(), "hello");
    let shown = menu.last();
    assert_eq!(shown.kind, TextMenuKind::Touch);
    assert_eq!(shown.selected_text.as_deref(), Some("hello"));

    // A new press closes it.
    let pressed_again = PointerPressedEventArgs::new(
        area.to_ref(),
        Pointer::new(Pointer::get_next_free_id(), PointerType::Touch, true),
        &window,
        root,
        1,
        properties,
        KeyModifiers::NONE,
        1,
    );
    area.raise_event(&pressed_again);
    assert!(!menu.is_open());
}

#[test]
fn use_system_menu_false_and_a_local_context_flyout_keep_the_editors_own_menu() {
    let _scope = crate::tests::test_scope();
    let menu = Rc::new(FakeMenu::default());
    let (editor, window) = editor_with_menu("text", &menu);
    editor.select(0, 4).unwrap();
    TextMenu::set_use_system_menu(&window, false);
    assert!(!context_request(&editor).handled());
    assert!(menu.shown.borrow().is_empty());

    TextMenu::set_use_system_menu(&window, true);
    editor.set_context_flyout(Some(MenuFlyout::new().upcast()));
    assert!(!TextMenu::try_show_for_target_context_request(&editor, &*editor, &ContextRequestedEventArgs::new()));
    assert!(menu.shown.borrow().is_empty());
    assert!(!TextMenu::is_open_for(&editor));
}

#[test]
fn without_the_platform_menu_or_when_it_refuses_the_request_is_left_to_the_editor() {
    let _scope = crate::tests::test_scope();
    let menu = Rc::new(FakeMenu::default());
    menu.refuse.set(true);
    let (editor, _window) = editor_with_menu("text", &menu);
    assert!(!context_request(&editor).handled());
    assert!(!TextMenu::is_open_for(&editor));

    let plain = TextEditor::new();
    let plain_window = Window::with_impl(MockWindowingPlatform::create_window_mock());
    plain_window.set_content(Some(Control::boxed(plain.clone())));
    plain_window.show();
    assert!(!context_request(&plain).handled());
}

#[test]
fn a_cancel_or_a_key_closes_the_menu() {
    let _scope = crate::tests::test_scope();
    let menu = Rc::new(FakeMenu::default());
    let (editor, _window) = editor_with_menu("hello world", &menu);
    editor.select(0, 5).unwrap();

    context_request(&editor);
    assert!(menu.is_open());
    editor
        .text_area()
        .raise_event(&RoutedEventArgs::with_event(ferroui_base::input::InputElement::context_canceled_event()));
    assert!(!menu.is_open());
    assert!(!TextMenu::is_open_for(&editor));

    context_request(&editor);
    assert!(menu.is_open());
    let mut key = ferroui_base::input::KeyEventArgs::new();
    key.key = ferroui_base::input::Key::Right;
    key.set_routed_event(Some(ferroui_base::input::InputElement::key_down_event()));
    editor.text_area().raise_event(&key);
    assert!(!menu.is_open());
}
