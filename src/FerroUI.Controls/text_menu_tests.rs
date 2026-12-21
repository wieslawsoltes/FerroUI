//! The text menu of the platform for a text box (#1792), against a fake platform menu.

use crate::testing::{MockWindowImpl, MockWindowingPlatform};
use crate::text_box_tests::{create_template, show_in_window, test_scope};
use crate::{Control, MenuFlyout, TextBox, TextMenu, Window};
use ferroui_base::input::{ContextRequestedEventArgs, InputElement};
use ferroui_base::interactivity::RoutedEventArgs;
use ferroui_base::platform::{ITextMenuImpl, TextMenuCommand, TextMenuCommands, TextMenuKind, TextMenuRequest};
use ferroui_base::{Rect, Ref};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Records what the control asks of the platform's menu.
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
            // A new menu replaces the open one.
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

fn window_with_menu(content: &Ref<TextBox>, menu: &Rc<FakeMenu>) -> Ref<Window> {
    let window_impl: Rc<MockWindowImpl> = MockWindowingPlatform::create_window_mock();
    window_impl.setup_feature::<dyn ITextMenuImpl>(menu.clone());
    show_in_window(content.clone(), window_impl)
}

fn text_box(text: &str) -> Ref<TextBox> {
    let text_box = TextBox::new();
    text_box.set_template(create_template());
    text_box.set_text(Some(text));
    text_box
}

fn touch(text_box: &TextBox) -> bool {
    text_box.try_show_system_text_menu(TextMenuKind::Touch, Rect::new(10.0, 0.0, 20.0, 16.0))
}

#[test]
fn a_selection_in_an_editable_box_offers_the_editing_commands_and_its_text() {
    let _scope = test_scope();
    let menu = Rc::new(FakeMenu::default());
    let target = text_box("hello world");
    let _window = window_with_menu(&target, &menu);
    target.set_selection_start(0);
    target.set_selection_end(5);

    assert!(touch(&target));
    let request = menu.last();
    assert_eq!(request.kind, TextMenuKind::Touch);
    assert!(request.commands.contains(TextMenuCommands::CUT | TextMenuCommands::COPY));
    assert!(request.commands.contains(TextMenuCommands::SELECT_ALL | TextMenuCommands::DELETE));
    assert_eq!(request.selected_text.as_deref(), Some("hello"));
    assert!(!request.is_read_only);
    assert!(target.is_system_text_menu_open());
}

#[test]
fn a_password_box_gives_no_text_and_no_cut_or_copy() {
    let _scope = test_scope();
    let menu = Rc::new(FakeMenu::default());
    let target = text_box("secret");
    target.set_password_char('*');
    let _window = window_with_menu(&target, &menu);
    target.set_selection_start(0);
    target.set_selection_end(6);

    assert!(touch(&target));
    let request = menu.last();
    assert!(!request.commands.contains(TextMenuCommands::CUT));
    assert!(!request.commands.contains(TextMenuCommands::COPY));
    assert_eq!(request.selected_text, None);
}

#[test]
fn a_read_only_box_offers_copy_and_select_all_only() {
    let _scope = test_scope();
    let menu = Rc::new(FakeMenu::default());
    let target = text_box("read only");
    target.set_is_read_only(true);
    let _window = window_with_menu(&target, &menu);
    target.set_selection_start(0);
    target.set_selection_end(4);

    assert!(touch(&target));
    let request = menu.last();
    assert!(request.is_read_only);
    assert!(request.commands.contains(TextMenuCommands::COPY | TextMenuCommands::SELECT_ALL));
    assert!(!request.commands.contains(TextMenuCommands::CUT));
    assert!(!request.commands.contains(TextMenuCommands::PASTE));
    assert!(!request.commands.contains(TextMenuCommands::DELETE));
}

#[test]
fn the_commands_of_the_menu_run_on_the_text_box() {
    let _scope = test_scope();
    let menu = Rc::new(FakeMenu::default());
    let target = text_box("hello world");
    let _window = window_with_menu(&target, &menu);
    target.set_selection_start(6);
    target.set_selection_end(11);
    assert!(touch(&target));
    let invoked = menu.last().invoked.clone();

    invoked(TextMenuCommand::Replace("there".into()));
    assert_eq!(target.text().as_deref(), Some("hello there"));

    invoked(TextMenuCommand::SelectAll);
    assert_eq!((target.selection_start(), target.selection_end()), (0, 11));

    invoked(TextMenuCommand::Delete);
    assert_eq!(target.text().as_deref().unwrap_or_default(), "");

    invoked(TextMenuCommand::Undo);
    assert_eq!(target.text().as_deref(), Some("hello there"));
}

#[test]
fn a_later_replacement_replaces_the_selection_the_menu_was_shown_for_while_its_text_is_the_same() {
    let _scope = test_scope();
    let menu = Rc::new(FakeMenu::default());
    let target = text_box("hello wrold");
    let _window = window_with_menu(&target, &menu);
    target.set_selection_start(6);
    target.set_selection_end(11);
    assert!(touch(&target));
    let invoked = menu.last().invoked.clone();

    // The selection was cleared meanwhile (the other application had the focus).
    target.set_selection_start(0);
    target.set_selection_end(0);
    invoked(TextMenuCommand::Replace("world".into()));
    assert_eq!(target.text().as_deref(), Some("hello world"));

    // The text there changed: nothing is replaced and the selection stays.
    target.set_selection_start(6);
    target.set_selection_end(11);
    assert!(touch(&target));
    let invoked = menu.last().invoked.clone();
    target.set_text(Some("hello there"));
    target.set_selection_start(1);
    target.set_selection_end(2);
    invoked(TextMenuCommand::Replace("again".into()));
    assert_eq!(target.text().as_deref(), Some("hello there"));
    assert_eq!((target.selection_start(), target.selection_end()), (1, 2));
}

#[test]
fn use_system_menu_false_is_inherited_and_keeps_the_menus_of_the_framework() {
    let _scope = test_scope();
    let menu = Rc::new(FakeMenu::default());
    let target = text_box("text");
    let window = window_with_menu(&target, &menu);
    TextMenu::set_use_system_menu(&window, false);
    target.set_selection_start(0);
    target.set_selection_end(4);

    assert!(!touch(&target));
    assert!(menu.shown.borrow().is_empty());

    // The control itself can ask for it again.
    TextMenu::set_use_system_menu(&target, true);
    assert!(touch(&target));
}

#[test]
fn a_context_flyout_set_on_the_control_wins() {
    let _scope = test_scope();
    let menu = Rc::new(FakeMenu::default());
    let target = text_box("text");
    target.set_context_flyout(Some(MenuFlyout::new().upcast()));
    let _window = window_with_menu(&target, &menu);

    assert!(!touch(&target));
    assert!(menu.shown.borrow().is_empty());
}

#[test]
fn without_the_platform_menu_or_when_it_refuses_the_caller_shows_its_own() {
    let _scope = test_scope();
    let target = text_box("text");
    let _window = show_in_window(target.clone(), MockWindowingPlatform::create_window_mock());
    assert!(!touch(&target));

    let menu = Rc::new(FakeMenu::default());
    menu.refuse.set(true);
    let other = text_box("text");
    let _other_window = window_with_menu(&other, &menu);
    assert!(!touch(&other));
    assert!(!other.is_system_text_menu_open());
}

#[test]
fn a_context_request_opens_the_menu_at_the_caret_and_a_cancel_closes_it() {
    let _scope = test_scope();
    let menu = Rc::new(FakeMenu::default());
    let target = text_box("text");
    // The handler of context requests is installed with a context flyout; one from a style is
    // not the application's own, so the platform's menu still wins.
    target.set_value_with_priority(
        Control::context_flyout_property(),
        Some(MenuFlyout::new().upcast()),
        ferroui_base::data::BindingPriority::Style,
    );
    let _window = window_with_menu(&target, &menu);

    let request = ContextRequestedEventArgs::new();
    target.raise_event(&request);
    assert!(request.handled());
    assert_eq!(menu.last().kind, TextMenuKind::Context);
    assert!(target.is_system_text_menu_open());

    target.raise_event(&RoutedEventArgs::with_event(InputElement::context_canceled_event()));
    assert!(!menu.is_open());
    assert!(!target.is_system_text_menu_open());

    // A new request replaces the open menu.
    target.raise_event(&ContextRequestedEventArgs::new());
    target.raise_event(&ContextRequestedEventArgs::new());
    assert_eq!(menu.shown.borrow().len(), 3);
    assert!(menu.is_open());
}

#[test]
fn the_anchor_is_in_the_coordinates_of_the_top_level_and_moves_with_the_selection() {
    let _scope = test_scope();
    let menu = Rc::new(FakeMenu::default());
    let target = text_box("hello world");
    target.set_margin(ferroui_base::Thickness::new(30.0, 40.0, 0.0, 0.0));
    target.set_horizontal_alignment(ferroui_base::layout::HorizontalAlignment::Left);
    target.set_vertical_alignment(ferroui_base::layout::VerticalAlignment::Top);
    let window = window_with_menu(&target, &menu);
    window.update_layout();

    assert!(touch(&target));
    let anchor = menu.last().anchor;
    assert_eq!((anchor.x, anchor.y), (40.0, 40.0));

    target.update_system_text_menu_anchor(Rect::new(0.0, 0.0, 5.0, 16.0));
    assert_eq!(menu.anchors.borrow().last().map(|rect| (rect.x, rect.y)), Some((30.0, 40.0)));
}

fn window_with_control(content: Ref<Control>, menu: &Rc<FakeMenu>) -> Ref<Window> {
    let window_impl: Rc<MockWindowImpl> = MockWindowingPlatform::create_window_mock();
    window_impl.setup_feature::<dyn ITextMenuImpl>(menu.clone());
    show_in_window(content, window_impl)
}

/// #1800: a selectable text block offers Copy and Select All, and the text of its selection.
#[test]
fn a_selectable_text_block_offers_copy_and_select_all() {
    let _scope = test_scope();
    let menu = Rc::new(FakeMenu::default());
    let block = crate::SelectableTextBlock::new();
    block.set_text(Some("hello world"));
    let _window = window_with_control(block.clone().upcast(), &menu);
    block.set_selection_start(0);
    block.set_selection_end(5);

    let request = ContextRequestedEventArgs::new();
    block.raise_event(&request);
    assert!(request.handled(), "the request is taken whatever menu the theme gives");
    let shown = menu.last();
    assert!(shown.commands.contains(TextMenuCommands::COPY | TextMenuCommands::SELECT_ALL));
    assert!(!shown.commands.contains(TextMenuCommands::CUT));
    assert!(shown.is_read_only);
    assert_eq!(shown.selected_text.as_deref(), Some("hello"));

    (shown.invoked)(TextMenuCommand::SelectAll);
    assert_eq!((block.selection_start(), block.selection_end()), (0, 11));
    block.raise_event(&RoutedEventArgs::with_event(InputElement::context_canceled_event()));
    assert!(!menu.is_open());
}

/// #1800: a rich edit box offers its editing commands through the same handler.
#[test]
fn a_rich_edit_box_offers_its_editing_commands() {
    let _scope = test_scope();
    let menu = Rc::new(FakeMenu::default());
    let editor = crate::RichEditBox::new();
    editor.set_template(Some(crate::rich_edit_box_tests::rich_edit_box_template()));
    let _window = window_with_control(editor.clone().upcast(), &menu);
    editor.set_text("hello world").unwrap();
    editor.select(0, 5);

    assert!(crate::TextMenu::try_show_for_context_request(&editor, &ContextRequestedEventArgs::new()));
    let shown = menu.last();
    assert!(shown.commands.contains(TextMenuCommands::CUT | TextMenuCommands::COPY | TextMenuCommands::PASTE));
    assert_eq!(shown.selected_text.as_deref(), Some("hello"));
    (shown.invoked)(TextMenuCommand::Replace("howdy".into()));
    assert_eq!(editor.text(), "howdy world");
}
