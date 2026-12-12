//! Gamepad and remote directional navigation stays inside the topmost open modal surface: a
//! content dialog, an open menu or menu flyout, an open drop-down (#2037). Keyboard navigation is
//! unchanged.
//!
//! Each window has a button on each side of the control that opens the surface, so a search that
//! is not kept inside the surface finds a target behind it in every direction.

use crate::presenters::{ContentPresenter, ItemsPresenter};
use crate::primitives::Popup;
use crate::templates::{FuncControlTemplate, FuncTemplateNameScopeExtensions, IControlTemplate};
use crate::testing::{add_template_theme, TestServices, UnitTestApplication, UnitTestApplicationScope};
use crate::{
    Application, Button, Canvas, ComboBox, ComboBoxItem, ContentControl, ContentDialog, Control, Menu, MenuFlyout,
    MenuItem, Panel, StackPanel, Window,
};
use ferroui_base::data::{BindingMode, TemplateBinding};
use ferroui_base::input::navigation::{XYFocus, XYFocusNavigationModes};
use ferroui_base::input::{FocusManager, InputElement, Key, KeyDeviceType, KeyEventArgs};
use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::{IntoRef, Ref};
use std::rc::Rc;

const DIRECTIONS: [Key; 4] = [Key::Left, Key::Right, Key::Up, Key::Down];

fn el(control: &(impl IntoRef<InputElement> + Clone)) -> Ref<InputElement> {
    control.clone().into_ref()
}

/// A window that moves the keyboard focus, with the templates of the combo box and of the
/// content dialog of these tests.
fn start() -> UnitTestApplicationScope {
    let focusable = TestServices::focusable_window();
    let services = TestServices {
        keyboard_device: focusable.keyboard_device,
        keyboard_navigation: focusable.keyboard_navigation,
        input_manager: focusable.input_manager,
        ..TestServices::styled_window()
    };
    let app = UnitTestApplication::start(services);
    let styles = Application::current().expect("the application is running").styles();
    add_template_theme::<ComboBox>(&styles, combo_box_template());
    add_template_theme::<ComboBoxItem>(&styles, content_template());
    add_template_theme::<ContentDialog>(&styles, content_template());
    app
}

/// A content presenter that shows the content of the control.
fn content_template() -> Rc<dyn IControlTemplate> {
    FuncControlTemplate::for_type::<ContentControl>(|_, scope| {
        let presenter = ContentPresenter::new();
        presenter.set_name(Some("PART_ContentPresenter".to_string()));
        presenter.bind_binding(
            ContentPresenter::content_property().as_property(),
            &TemplateBinding::new(ContentControl::content_property().as_property()),
        );
        presenter.register_in_name_scope(&**scope).upcast()
    })
}

/// The drop-down of the themes: a light-dismiss popup with the items.
fn combo_box_template() -> Rc<dyn IControlTemplate> {
    FuncControlTemplate::for_type::<ComboBox>(|_, scope| {
        let items_presenter = ItemsPresenter::new();
        items_presenter.set_name(Some("PART_ItemsPresenter".to_string()));

        let popup = Popup::new();
        popup.set_name(Some("PART_Popup".to_string()));
        popup.set_is_light_dismiss_enabled(true);
        popup.bind_binding(
            Popup::is_open_property().as_property(),
            &TemplateBinding::new(ComboBox::is_drop_down_open_property().as_property()).with_mode(BindingMode::TwoWay),
        );
        popup.set_child(items_presenter.register_in_name_scope(&**scope));

        let panel = Panel::new();
        panel.children().add(popup.register_in_name_scope(&**scope));
        panel.upcast()
    })
}

fn sized<T: IntoRef<Control> + Clone>(control: T, width: f64, height: f64) -> T {
    let as_control: Ref<Control> = control.clone().into_ref();
    as_control.set_width(width);
    as_control.set_height(height);
    control
}

fn button() -> Ref<Button> {
    sized(Button::new(), 40.0, 30.0)
}

fn place(canvas: &Canvas, control: &(impl IntoRef<Control> + Clone), left: f64, top: f64) {
    let control: Ref<Control> = control.clone().into_ref();
    Canvas::set_left(&control, left);
    Canvas::set_top(&control, top);
    canvas.children().add(control);
}

/// A 400 by 400 window with `owner` in its centre and a button on each side of it.
fn window_around(owner: &(impl IntoRef<Control> + Clone)) -> (Ref<Window>, Vec<Ref<InputElement>>) {
    let canvas = Canvas::new();
    let around = [(0.0, 185.0), (360.0, 185.0), (180.0, 0.0), (180.0, 370.0)].map(|(left, top)| {
        let button = button();
        place(&canvas, &button, left, top);
        el(&button)
    });
    place(&canvas, owner, 150.0, 185.0);
    let window = Window::new();
    window.set_width(400.0);
    window.set_height(400.0);
    window.set_content(Some(Control::boxed(&canvas)));
    window.show();
    window.update_layout();
    (window, around.to_vec())
}

fn settle(window: &Window) {
    Dispatcher::ui_thread().run_jobs(Some(DispatcherPriority::LOADED));
    window.update_layout();
}

fn focused(window: &Window) -> Option<Ref<InputElement>> {
    FocusManager::get_focus_manager(window).and_then(|manager| manager.get_focused_element())
}

/// Raises a key press of `device` on `target`, as the input of a window does.
fn press(target: &(impl IntoRef<InputElement> + Clone), key: Key, device: KeyDeviceType) {
    let target = el(target);
    let mut args = KeyEventArgs::new();
    args.set_routed_event(Some(InputElement::key_down_event()));
    args.key = key;
    args.key_device_type = device;
    args.set_source(&target);
    target.raise_event(&args);
}

/// Presses every direction three times on the gamepad from the focused element: the focus must
/// stay among `inside`.
fn assert_gamepad_stays_inside(window: &Window, inside: &[Ref<InputElement>]) {
    for key in DIRECTIONS {
        for _ in 0..3 {
            let current = focused(window).expect("an element has focus");
            press(&current, key, KeyDeviceType::Gamepad);
            let now = focused(window).expect("an element has focus");
            assert!(inside.iter().any(|element| element.ptr_eq(&now)), "{key:?} moved the focus out of the surface");
        }
    }
}

/// Two buttons, one above the other, in the centre of the dialog.
fn dialog_with_buttons() -> (Ref<ContentDialog>, Ref<Button>, Ref<Button>) {
    let (first, second) = (sized(Button::new(), 100.0, 30.0), sized(Button::new(), 100.0, 30.0));
    let content = StackPanel::new();
    content.set_horizontal_alignment(HorizontalAlignment::Center);
    content.set_vertical_alignment(VerticalAlignment::Center);
    content.children().add(&first);
    content.children().add(&second);
    let dialog = ContentDialog::new();
    dialog.set_content(Some(Control::boxed(&content)));
    (dialog, first, second)
}

#[test]
fn gamepad_navigation_stays_inside_an_open_content_dialog() {
    let _app = start();
    let owner = sized(Button::new(), 100.0, 30.0);
    let (window, around) = window_around(&owner);
    assert!(owner.focus());
    let (dialog, first, second) = dialog_with_buttons();
    let _operation = dialog.show_async(&window).unwrap();
    settle(&window);
    assert!(first.focus());

    assert_gamepad_stays_inside(&window, &[el(&first), el(&second)]);

    // Inside the dialog the gamepad still moves the focus.
    assert!(first.focus());
    press(&first, Key::Down, KeyDeviceType::Gamepad);
    assert_eq!(focused(&window), Some(el(&second)));
    press(&second, Key::Up, KeyDeviceType::Remote);
    assert_eq!(focused(&window), Some(el(&first)), "a remote is kept inside as a gamepad is");

    // Closing gives the focus back to its owner, and the window is reached again.
    dialog.hide();
    assert_eq!(focused(&window), Some(el(&owner)));
    press(&owner, Key::Left, KeyDeviceType::Gamepad);
    assert_eq!(focused(&window), Some(around[0].clone()));
    window.close();
}

#[test]
fn keyboard_navigation_in_an_open_content_dialog_is_unchanged() {
    let _app = start();
    let owner = sized(Button::new(), 100.0, 30.0);
    let (window, around) = window_around(&owner);
    let (dialog, first, _second) = dialog_with_buttons();
    let _operation = dialog.show_async(&window).unwrap();
    settle(&window);
    assert!(first.focus());

    // Directional navigation of the keyboard is off by default, so arrow keys do not move it.
    for key in DIRECTIONS {
        press(&first, key, KeyDeviceType::Keyboard);
        assert_eq!(focused(&window), Some(el(&first)), "{key:?}");
    }

    // Where an application turns it on, the keyboard searches as before: the scoping is for the
    // gamepad and the remote only.
    XYFocus::set_navigation_modes(&window, XYFocusNavigationModes::ENABLED);
    press(&first, Key::Left, KeyDeviceType::Keyboard);
    assert_eq!(focused(&window), Some(around[0].clone()));
    dialog.hide();
    window.close();
}

#[test]
fn gamepad_navigation_stays_inside_an_open_drop_down() {
    let _app = start();
    let combo_box = sized(ComboBox::new(), 100.0, 30.0);
    let items: Vec<Ref<ComboBoxItem>> = (0..3).map(|_| sized(ComboBoxItem::new(), 100.0, 24.0)).collect();
    for item in &items {
        combo_box.items().add(Some(Control::boxed(item)));
    }
    let (window, around) = window_around(&combo_box);
    combo_box.set_is_drop_down_open(true);
    settle(&window);
    assert!(items[0].focus());

    let inside: Vec<Ref<InputElement>> = items.iter().map(el).collect();
    assert_gamepad_stays_inside(&window, &inside);

    // A closed drop-down no longer keeps the focus.
    combo_box.set_is_drop_down_open(false);
    settle(&window);
    assert!(combo_box.focus());
    press(&combo_box, Key::Left, KeyDeviceType::Gamepad);
    assert_eq!(focused(&window), Some(around[0].clone()));
    window.close();
}

fn menu_items(count: usize) -> Vec<Ref<MenuItem>> {
    (0..count).map(|_| sized(MenuItem::new(), 100.0, 24.0)).collect()
}

#[test]
fn gamepad_navigation_stays_inside_an_open_menu() {
    let _app = start();
    let file = sized(MenuItem::new(), 60.0, 24.0);
    let items = menu_items(3);
    for item in &items {
        file.items().add(Some(Control::boxed(item)));
    }
    let menu = Menu::new();
    menu.items().add(Some(Control::boxed(&file)));
    let (window, _around) = window_around(&menu);
    file.set_is_sub_menu_open(true);
    settle(&window);
    assert!(items[0].focus());

    // Left and Right in a submenu of the menu bar move to the neighbouring menu bar item, as with
    // the keyboard (here the only one, which wraps to itself): the menu bar is part of the open
    // menu, the window behind it is not.
    let mut inside: Vec<Ref<InputElement>> = items.iter().map(el).collect();
    inside.push(el(&file));
    assert_gamepad_stays_inside(&window, &inside);

    // Down past the last item wraps inside the submenu instead of leaving it.
    assert!(items[2].focus());
    press(&items[2], Key::Down, KeyDeviceType::Gamepad);
    assert_eq!(focused(&window), Some(el(&items[0])));
    file.set_is_sub_menu_open(false);
    window.close();
}

#[test]
fn gamepad_navigation_stays_inside_an_open_menu_flyout() {
    let _app = start();
    let owner = sized(Button::new(), 100.0, 30.0);
    let items = menu_items(3);
    let flyout = MenuFlyout::new();
    for item in &items {
        flyout.items().add(Some(Control::boxed(item)));
    }
    owner.set_flyout(&flyout);
    let (window, around) = window_around(&owner);
    flyout.show_at(&owner);
    settle(&window);
    assert!(items[0].focus());

    let inside: Vec<Ref<InputElement>> = items.iter().map(el).collect();
    assert_gamepad_stays_inside(&window, &inside);

    // A hidden flyout no longer keeps the focus.
    flyout.hide();
    settle(&window);
    assert!(owner.focus());
    press(&owner, Key::Left, KeyDeviceType::Gamepad);
    assert_eq!(focused(&window), Some(around[0].clone()));
    window.close();
}
