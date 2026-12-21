//! The menus of the platform for menu flyouts and context menus (#1857), against a fake platform
//! menu.

use crate::templates::FuncDataTemplate;
use crate::test_command::TestCommand;
use crate::testing::{MockWindowImpl, MockWindowingPlatform, TestServices, UnitTestApplication, UnitTestApplicationScope};
use crate::{
    Border, Button, ContextMenu, Control, MenuFlyout, MenuItem, MenuItemToggleType, PathIcon, PlatformMenu, Separator,
    TextBlock, Window,
};
use ferroui_base::input::{ContextRequestedEventArgs, InputElement, KeyGesture};
use ferroui_base::interactivity::RoutedEventArgs;
use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::platform::{
    IPlatformMenuImpl, PlatformMenuEntry, PlatformMenuItem, PlatformMenuKind, PlatformMenuRequest,
    PlatformMenuToggleType,
};
use ferroui_base::{BoxedValue, IntoRef, Rect, Ref, Thickness};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Records what the menus ask of the platform's menu.
#[derive(Default)]
struct FakeMenu {
    shown: RefCell<Vec<PlatformMenuRequest>>,
    open: Cell<bool>,
    refuse: Cell<bool>,
}

impl FakeMenu {
    fn last(&self) -> PlatformMenuRequest {
        self.shown.borrow().last().cloned().expect("a menu was shown")
    }

    /// The user dismissed the menu.
    fn dismiss(&self) {
        self.hide();
    }
}

impl IPlatformMenuImpl for FakeMenu {
    fn show(&self, request: PlatformMenuRequest) -> bool {
        if self.refuse.get() {
            return false;
        }
        if self.open.get() {
            self.hide();
        }
        self.shown.borrow_mut().push(request);
        self.open.set(true);
        true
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

fn app() -> UnitTestApplicationScope {
    UnitTestApplication::start(TestServices::styled_window())
}

fn window_with(content: Ref<Control>, menu: &Rc<FakeMenu>) -> Ref<Window> {
    PlatformMenu::enable();
    let window_impl: Rc<MockWindowImpl> = MockWindowingPlatform::create_window_mock();
    window_impl.setup_feature::<dyn IPlatformMenuImpl>(menu.clone());
    let window = Window::with_impl(window_impl);
    window.set_content(Some(Control::boxed(content)));
    window.show();
    window
}

fn target() -> Ref<Border> {
    let border = Border::new();
    border.set_width(100.0);
    border.set_height(40.0);
    border.set_margin(Thickness::new(30.0, 20.0, 0.0, 0.0));
    border.set_horizontal_alignment(HorizontalAlignment::Left);
    border.set_vertical_alignment(VerticalAlignment::Top);
    border
}

fn text(value: &str) -> Option<BoxedValue> {
    Some(Rc::new(value.to_string()))
}

fn menu_item(header: &str) -> Ref<MenuItem> {
    let item = MenuItem::new();
    item.set_header(text(header));
    item
}

fn add(flyout: &MenuFlyout, item: impl IntoRef<Control>) {
    flyout.items().add(Some(Control::boxed(item)));
}

fn entry_item(entry: &PlatformMenuEntry) -> &PlatformMenuItem {
    match entry {
        PlatformMenuEntry::Item(item) => item,
        PlatformMenuEntry::Separator => panic!("an item, not a separator"),
    }
}

/// Counts the events of a flyout.
fn count_events(flyout: &MenuFlyout) -> (Rc<Cell<u32>>, Rc<Cell<u32>>, Rc<Cell<u32>>) {
    let (opening, opened, closed) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let count = opening.clone();
    flyout.opening(move |_| count.set(count.get() + 1)).detach();
    let count = opened.clone();
    flyout.opened(move || count.set(count.get() + 1)).detach();
    let count = closed.clone();
    flyout.closed(move || count.set(count.get() + 1)).detach();
    (opening, opened, closed)
}

#[test]
fn a_context_flyout_opens_as_the_menu_of_the_platform_with_its_items() {
    let _app = app();
    let menu = Rc::new(FakeMenu::default());
    let flyout = MenuFlyout::new();
    let save = menu_item("_Save");
    save.set_input_gesture(Some(KeyGesture::parse("Ctrl+S").unwrap()));
    add(&flyout, save);
    add(&flyout, Separator::new());
    let check = menu_item("Word wrap");
    check.set_toggle_type(MenuItemToggleType::CheckBox);
    check.set_is_checked(true);
    add(&flyout, check);
    let disabled = menu_item("Disabled");
    disabled.set_is_enabled(false);
    add(&flyout, disabled);
    let hidden = menu_item("Hidden");
    hidden.set_is_visible(false);
    add(&flyout, hidden);
    let sub = menu_item("More");
    sub.items().add(Some(Control::boxed(menu_item("Inside"))));
    add(&flyout, sub);
    let (opening, opened, _) = count_events(&flyout);
    let target = target();
    target.set_context_flyout(&flyout);
    let _window = window_with(target.clone().upcast(), &menu);

    let request = ContextRequestedEventArgs::new();
    target.raise_event(&request);

    assert!(request.handled());
    assert!(flyout.is_open());
    assert!(!flyout.popup().is_open(), "the drawn menu stays closed");
    assert_eq!((opening.get(), opened.get()), (1, 1));
    let shown = menu.last();
    assert_eq!(shown.kind, PlatformMenuKind::Pointer);
    assert_eq!(shown.items.len(), 5, "the hidden item is left out");
    let save = entry_item(&shown.items[0]);
    assert_eq!(save.text, "Save");
    assert_eq!(save.access_key, Some('S'));
    assert!(save.is_enabled);
    assert_eq!(save.keyboard_accelerator, Some(KeyGesture::parse("Ctrl+S").unwrap()));
    assert!(save.keyboard_accelerator_text.as_deref().is_some_and(|text| !text.is_empty()));
    assert!(matches!(shown.items[1], PlatformMenuEntry::Separator));
    let check = entry_item(&shown.items[2]);
    assert_eq!((check.toggle_type, check.is_checked), (PlatformMenuToggleType::CheckBox, true));
    assert!(!entry_item(&shown.items[3]).is_enabled);
    let more = entry_item(&shown.items[4]);
    assert!(more.has_sub_menu());
    assert_eq!(entry_item(&more.items[0]).text, "Inside");
}

#[test]
fn choosing_an_item_toggles_it_raises_click_and_runs_its_command() {
    let _app = app();
    let menu = Rc::new(FakeMenu::default());
    let flyout = MenuFlyout::new();
    let executed = Rc::new(Cell::new(0));
    let command = {
        let executed = executed.clone();
        TestCommand::with_can_execute_and_execute(|_| true, move |_| executed.set(executed.get() + 1))
    };
    let run = menu_item("Run");
    run.set_command(command.as_command());
    add(&flyout, run);
    let click = menu_item("Click");
    let clicks = Rc::new(Cell::new(0));
    let count = clicks.clone();
    click.click(move |_, _| count.set(count.get() + 1));
    add(&flyout, click);
    let check = menu_item("Check");
    check.set_toggle_type(MenuItemToggleType::CheckBox);
    add(&flyout, check.clone());
    let radios: Vec<_> = ["A", "B"]
        .iter()
        .map(|header| {
            let radio = menu_item(header);
            radio.set_toggle_type(MenuItemToggleType::Radio);
            add(&flyout, radio.clone());
            radio
        })
        .collect();
    radios[0].set_is_checked(true);
    let target = target();
    let _window = window_with(target.clone().upcast(), &menu);

    flyout.show_at(&target);
    let invoked = menu.last().invoked.clone();
    invoked(0);
    invoked(1);
    assert_eq!((clicks.get(), executed.get()), (1, 1));
    invoked(2);
    assert!(check.is_checked());
    invoked(2);
    assert!(!check.is_checked());
    invoked(4);
    assert!(radios[1].is_checked());
    assert!(!radios[0].is_checked(), "a radio item unchecks the others of its group");
}

#[test]
fn the_menu_closing_closes_the_flyout_and_hiding_the_flyout_closes_the_menu() {
    let _app = app();
    let menu = Rc::new(FakeMenu::default());
    let flyout = MenuFlyout::new();
    add(&flyout, menu_item("One"));
    let (_, _, closed) = count_events(&flyout);
    let target = target();
    let _window = window_with(target.clone().upcast(), &menu);

    flyout.show_at(&target);
    assert!(menu.is_open());
    menu.dismiss();
    assert!(!flyout.is_open());
    assert_eq!(closed.get(), 1);

    flyout.show_at(&target);
    assert!(flyout.is_open());
    flyout.hide();
    assert!(!menu.is_open());
    assert!(!flyout.is_open());
    assert_eq!(closed.get(), 2);

    // `IsOpen` opens it again at the last target.
    flyout.set_is_open(true);
    assert!(menu.is_open());
    assert_eq!(menu.shown.borrow().len(), 3);
}

#[test]
fn use_system_menu_false_is_inherited_and_keeps_the_drawn_menu() {
    let _app = app();
    let menu = Rc::new(FakeMenu::default());
    let flyout = MenuFlyout::new();
    add(&flyout, menu_item("One"));
    let target = target();
    let window = window_with(target.clone().upcast(), &menu);
    PlatformMenu::set_use_system_menu(&window, false);

    flyout.show_at(&target);
    assert!(flyout.is_open());
    assert!(menu.shown.borrow().is_empty());
    flyout.hide();

    // The flyout itself can ask for it again.
    PlatformMenu::set_use_system_menu(&flyout, true);
    flyout.show_at(&target);
    assert_eq!(menu.shown.borrow().len(), 1);
}

#[test]
fn templated_or_arbitrary_content_keeps_the_drawn_menu_with_one_opening() {
    let _app = app();
    let menu = Rc::new(FakeMenu::default());
    let target = target();
    let _window = window_with(target.clone().upcast(), &menu);

    // Content other than menu items: decided after `Opening`, which is not raised again.
    let flyout = MenuFlyout::new();
    add(&flyout, menu_item("One"));
    add(&flyout, Button::new());
    let (opening, opened, _) = count_events(&flyout);
    flyout.show_at(&target);
    assert!(flyout.is_open());
    assert!(menu.shown.borrow().is_empty());
    assert_eq!((opening.get(), opened.get()), (1, 1));
    flyout.hide();

    // A header that is not text.
    let flyout = MenuFlyout::new();
    let item = MenuItem::new();
    item.set_header(Some(Control::boxed(TextBlock::new())));
    add(&flyout, item);
    flyout.show_at(&target);
    assert!(flyout.is_open());
    assert!(menu.shown.borrow().is_empty());
    flyout.hide();

    // An item template.
    let flyout = MenuFlyout::new();
    add(&flyout, menu_item("One"));
    flyout.set_item_template(Some(FuncDataTemplate::new(|_| true, |_, _| None, false)));
    flyout.show_at(&target);
    assert!(flyout.is_open());
    assert!(menu.shown.borrow().is_empty());
}

#[test]
fn when_the_platform_refuses_the_flyout_is_drawn() {
    let _app = app();
    let menu = Rc::new(FakeMenu::default());
    menu.refuse.set(true);
    let flyout = MenuFlyout::new();
    add(&flyout, menu_item("One"));
    let (opening, opened, _) = count_events(&flyout);
    let target = target();
    let _window = window_with(target.clone().upcast(), &menu);

    flyout.show_at(&target);
    assert!(flyout.is_open());
    assert!(flyout.popup().is_open());
    assert_eq!((opening.get(), opened.get()), (1, 1));
}

#[test]
fn a_cancelled_opening_shows_no_menu() {
    let _app = app();
    let menu = Rc::new(FakeMenu::default());
    let flyout = MenuFlyout::new();
    add(&flyout, menu_item("One"));
    flyout.opening(|e| e.set_cancel(true)).detach();
    let target = target();
    let _window = window_with(target.clone().upcast(), &menu);

    flyout.show_at(&target);
    assert!(!flyout.is_open());
    assert!(menu.shown.borrow().is_empty());
}

#[test]
fn items_added_in_opening_are_in_the_menu() {
    let _app = app();
    let menu = Rc::new(FakeMenu::default());
    let flyout = MenuFlyout::new();
    let weak = flyout.downgrade();
    flyout
        .opening(move |_| {
            if let Some(flyout) = weak.upgrade() {
                add(&flyout, menu_item("Late"));
            }
        })
        .detach();
    let target = target();
    let _window = window_with(target.clone().upcast(), &menu);

    flyout.show_at(&target);
    assert_eq!(entry_item(&menu.last().items[0]).text, "Late");
}

#[test]
fn the_anchor_is_the_target_in_the_top_level_and_a_rectangle_moves_it() {
    let _app = app();
    let menu = Rc::new(FakeMenu::default());
    let flyout = MenuFlyout::new();
    add(&flyout, menu_item("One"));
    let target = target();
    let window = window_with(target.clone().upcast(), &menu);
    window.update_layout();

    flyout.show_at(&target);
    assert_eq!(menu.last().anchor, Rect::new(30.0, 20.0, 100.0, 40.0));
    flyout.hide();

    flyout.show_at_rect_core(&target, Rect::new(5.0, 6.0, 0.0, 0.0));
    assert_eq!(menu.last().anchor, Rect::new(35.0, 26.0, 0.0, 0.0));
}

#[test]
fn a_context_cancel_closes_the_menu() {
    let _app = app();
    let menu = Rc::new(FakeMenu::default());
    let flyout = MenuFlyout::new();
    add(&flyout, menu_item("One"));
    let target = target();
    target.set_context_flyout(&flyout);
    let _window = window_with(target.clone().upcast(), &menu);

    target.raise_event(&ContextRequestedEventArgs::new());
    assert!(menu.is_open());
    target.raise_event(&RoutedEventArgs::with_event(InputElement::context_canceled_event()));
    assert!(!menu.is_open());
    assert!(!flyout.is_open());
}

#[test]
fn an_icon_is_offered_as_a_template_image_drawn_on_request() {
    let _app = app();
    let menu = Rc::new(FakeMenu::default());
    let flyout = MenuFlyout::new();
    let item = menu_item("Icon");
    item.set_icon(Some(Control::boxed(PathIcon::new())));
    add(&flyout, item);
    let target = target();
    let _window = window_with(target.clone().upcast(), &menu);

    flyout.show_at(&target);
    let shown = menu.last();
    let icon = entry_item(&shown.items[0]).icon.clone().expect("the item has an icon");
    assert!(icon.is_template());
    assert_eq!(icon.size(), ferroui_base::Size::new(16.0, 16.0));
    // The test platform has no compositor to draw it: the request still completes, and the icon
    // is not left in the overlay layer.
    let answered = Rc::new(Cell::new(false));
    let done = answered.clone();
    icon.request_image(2.0, Box::new(move |_| done.set(true)));
    assert!(answered.get());
}

#[test]
fn a_context_menu_opens_as_the_menu_of_the_platform() {
    let _app = app();
    let menu = Rc::new(FakeMenu::default());
    let context_menu = ContextMenu::new();
    context_menu.items().add(Some(Control::boxed(menu_item("Copy"))));
    let (opened, closed) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let count = opened.clone();
    context_menu.opened(move |_, _| count.set(count.get() + 1));
    let count = closed.clone();
    context_menu.closed(move |_, _| count.set(count.get() + 1));
    let target = target();
    target.set_context_menu(&context_menu);
    let _window = window_with(target.clone().upcast(), &menu);

    let request = ContextRequestedEventArgs::new();
    target.raise_event(&request);
    assert!(request.handled());
    assert!(context_menu.is_open());
    assert_eq!(opened.get(), 1);
    assert_eq!(entry_item(&menu.last().items[0]).text, "Copy");

    menu.dismiss();
    assert!(!context_menu.is_open());
    assert_eq!(closed.get(), 1);

    target.raise_event(&ContextRequestedEventArgs::new());
    assert!(menu.is_open());
    context_menu.close();
    assert!(!menu.is_open());
    assert!(!context_menu.is_open());
    assert_eq!(closed.get(), 2);
}

#[test]
fn without_the_platform_menu_the_context_menu_is_drawn() {
    let _app = app();
    let context_menu = ContextMenu::new();
    context_menu.items().add(Some(Control::boxed(menu_item("Copy"))));
    let target = target();
    target.set_context_menu(&context_menu);
    let window = Window::with_impl(MockWindowingPlatform::create_window_mock());
    window.set_content(Some(Control::boxed(target.clone())));
    window.show();

    target.raise_event(&ContextRequestedEventArgs::new());
    assert!(context_menu.is_open());
}
