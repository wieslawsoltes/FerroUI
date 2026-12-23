//! The pickers of the platform for the picker controls (#1852), against a fake platform.

use crate::calendar::CalendarIdentifiers;
use crate::test_support::boxed_str;
use crate::testing::{MockWindowImpl, MockWindowingPlatform};
use crate::text_box_tests::{show_in_window, test_scope};
use crate::{
    CalendarDatePicker, ComboBox, Control, ControlImpl, DatePicker, DropDownButton, Flyout, MenuFlyout, MenuItem,
    MenuItemToggleType, PlatformPicker, Separator, SplitButton, StackPanel, TimePicker, Window,
};
use ferroui_base::animation::SignedDuration;
use ferroui_base::input::{InputElement, InputElementImpl, Key, KeyEventArgs, KeyModifiers};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{ILayoutManager, LayoutableImpl};
use ferroui_base::media::Color;
use ferroui_base::platform::{
    ColorPickRequest, DatePickRequest, IPlatformPickerImpl, ItemPickRequest, PlatformPickerItem, PlatformPickerKind,
    TimePickRequest,
};
use ferroui_base::utilities::{DateTime, DateTimeOffset, DayOfWeek};
use ferroui_base::{instantiate, FerroObjectImpl, IntoRef, Ref, StyledElementImpl, VisualImpl};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// What a control asked of the fake pickers.
enum Asked {
    Date(DatePickRequest),
    Time(TimePickRequest),
    Color(ColorPickRequest),
    Item(ItemPickRequest),
}

/// Pickers of a platform that records what it is asked to show.
struct FakePickers {
    asked: RefCell<Vec<Asked>>,
    /// Whether the controls use the pickers without `UseSystemPicker`.
    is_default: Cell<bool>,
    /// Whether the pickers refuse to show (busy).
    refuse: Cell<bool>,
}

impl FakePickers {
    fn new(is_default: bool) -> Rc<Self> {
        Rc::new(Self { asked: RefCell::new(Vec::new()), is_default: Cell::new(is_default), refuse: Cell::new(false) })
    }

    fn count(&self) -> usize {
        self.asked.borrow().len()
    }

    fn take(&self) -> Asked {
        self.asked.borrow_mut().pop().expect("a picker was asked for")
    }

    fn take_date(&self) -> DatePickRequest {
        match self.take() {
            Asked::Date(request) => request,
            _ => panic!("not a date picker"),
        }
    }

    fn take_time(&self) -> TimePickRequest {
        match self.take() {
            Asked::Time(request) => request,
            _ => panic!("not a time picker"),
        }
    }

    fn take_color(&self) -> ColorPickRequest {
        match self.take() {
            Asked::Color(request) => request,
            _ => panic!("not a color picker"),
        }
    }

    fn take_item(&self) -> ItemPickRequest {
        match self.take() {
            Asked::Item(request) => request,
            _ => panic!("not an item picker"),
        }
    }

    fn ask(&self, asked: Asked) -> bool {
        if self.refuse.get() {
            return false;
        }
        self.asked.borrow_mut().push(asked);
        true
    }
}

impl IPlatformPickerImpl for FakePickers {
    fn is_supported(&self, kind: PlatformPickerKind) -> bool {
        kind != PlatformPickerKind::Font
    }

    fn is_default(&self, _kind: PlatformPickerKind) -> bool {
        self.is_default.get()
    }

    fn pick_date(&self, request: DatePickRequest) -> bool {
        self.ask(Asked::Date(request))
    }

    fn pick_time(&self, request: TimePickRequest) -> bool {
        self.ask(Asked::Time(request))
    }

    fn pick_color(&self, request: ColorPickRequest) -> bool {
        self.ask(Asked::Color(request))
    }

    fn pick_item(&self, request: ItemPickRequest) -> bool {
        self.ask(Asked::Item(request))
    }

    fn dismiss(&self) {}

    fn is_open(&self) -> bool {
        false
    }
}

fn window_with_pickers(content: impl IntoRef<Control>, pickers: &Rc<FakePickers>) -> Ref<Window> {
    let window_impl: Rc<MockWindowImpl> = MockWindowingPlatform::create_window_mock();
    window_impl.setup_feature::<dyn IPlatformPickerImpl>(pickers.clone());
    let window = show_in_window(content, window_impl);
    window.layout_manager().execute_initial_layout_pass();
    window
}

fn offset_date(year: i32, month: i32, day: i32, hour: i32, minute: i32) -> DateTimeOffset {
    DateTimeOffset::new(year, month, day, hour, minute, 0, SignedDuration::from_hours(1.0))
}

fn key_down(target: &Control, key: Key) {
    let mut args = KeyEventArgs::new();
    args.set_routed_event(Some(InputElement::key_down_event()));
    args.key = key;
    args.key_modifiers = KeyModifiers::NONE;
    target.raise_event(&args);
}

// --- the choice -----------------------------------------------------------------------------------

#[test]
fn use_system_picker_is_unset_by_default_and_inherited() {
    let _scope = test_scope();
    let pickers = FakePickers::new(true);
    let picker = DatePicker::new();
    let window = window_with_pickers(picker.clone(), &pickers);

    assert_eq!(PlatformPicker::get_use_system_picker(&picker), None);
    PlatformPicker::set_use_system_picker(&window, Some(false));
    assert_eq!(PlatformPicker::get_use_system_picker(&picker), Some(false));
}

#[test]
fn without_the_choice_the_platform_decides() {
    let _scope = test_scope();
    let pickers = FakePickers::new(false);
    let picker = DatePicker::new();
    let window = window_with_pickers(picker.clone(), &pickers);

    assert!(PlatformPicker::get_system_picker(&picker, PlatformPickerKind::Date).is_none());
    assert!(!picker.try_show_platform_picker());

    PlatformPicker::set_use_system_picker(&window, Some(true));
    assert!(picker.try_show_platform_picker());
    assert_eq!(pickers.count(), 1);
}

#[test]
fn use_system_picker_false_keeps_the_drawn_flyouts() {
    let _scope = test_scope();
    let pickers = FakePickers::new(true);
    let picker = DatePicker::new();
    PlatformPicker::set_use_system_picker(&picker, Some(false));
    let _window = window_with_pickers(picker.clone(), &pickers);

    assert!(!picker.try_show_platform_picker());
    assert_eq!(pickers.count(), 0);
}

#[test]
fn a_kind_the_platform_lacks_is_never_used() {
    let _scope = test_scope();
    let pickers = FakePickers::new(true);
    let picker = DatePicker::new();
    PlatformPicker::set_use_system_picker(&picker, Some(true));
    let _window = window_with_pickers(picker.clone(), &pickers);

    assert!(PlatformPicker::get_system_picker(&picker, PlatformPickerKind::Font).is_none());
    assert!(PlatformPicker::get_system_picker(&picker, PlatformPickerKind::Date).is_some());
}

#[test]
fn without_pickers_of_the_platform_nothing_is_used() {
    let _scope = test_scope();
    let picker = DatePicker::new();
    PlatformPicker::set_use_system_picker(&picker, Some(true));
    let _window = show_in_window(picker.clone(), MockWindowingPlatform::create_window_mock());

    assert!(PlatformPicker::platform_pickers(&picker).is_none());
    assert!(!picker.try_show_platform_picker());
}

// --- DatePicker -----------------------------------------------------------------------------------

#[test]
fn a_date_picker_asks_for_a_date_in_its_years_and_keeps_the_time_of_its_value() {
    let _scope = test_scope();
    let pickers = FakePickers::new(true);
    let picker = DatePicker::new();
    picker.set_min_year(offset_date(2000, 6, 1, 0, 0));
    picker.set_max_year(offset_date(2030, 6, 1, 0, 0));
    picker.set_selected_date(Some(offset_date(2024, 3, 5, 10, 30)));
    let _window = window_with_pickers(picker.clone(), &pickers);

    assert!(picker.try_show_platform_picker());
    let request = pickers.take_date();
    assert_eq!(request.date, DateTime::new(2024, 3, 5));
    assert_eq!(request.min_date, Some(DateTime::new(2000, 1, 1)));
    assert_eq!(request.max_date, Some(DateTime::new(2030, 12, 31)));
    assert_eq!(request.calendar_identifier, CalendarIdentifiers::GREGORIAN);

    (request.completed)(Some(DateTime::new(2025, 1, 2)));
    assert_eq!(picker.selected_date(), Some(offset_date(2025, 1, 2, 10, 30)));
}

#[test]
fn a_dismissed_date_picker_keeps_the_date() {
    let _scope = test_scope();
    let pickers = FakePickers::new(true);
    let picker = DatePicker::new();
    picker.set_selected_date(Some(offset_date(2024, 3, 5, 10, 30)));
    let _window = window_with_pickers(picker.clone(), &pickers);

    assert!(picker.try_show_platform_picker());
    (pickers.take_date().completed)(None);
    assert_eq!(picker.selected_date(), Some(offset_date(2024, 3, 5, 10, 30)));
}

#[test]
fn a_date_picker_without_a_day_stays_drawn() {
    let _scope = test_scope();
    let pickers = FakePickers::new(true);
    let picker = DatePicker::new();
    picker.set_day_visible(false);
    let _window = window_with_pickers(picker.clone(), &pickers);

    assert!(!picker.try_show_platform_picker());
    assert_eq!(pickers.count(), 0);
}

#[test]
fn a_busy_platform_leaves_the_drawn_flyout() {
    let _scope = test_scope();
    let pickers = FakePickers::new(true);
    pickers.refuse.set(true);
    let picker = DatePicker::new();
    let _window = window_with_pickers(picker.clone(), &pickers);

    assert!(!picker.try_show_platform_picker());
}

// --- TimePicker -----------------------------------------------------------------------------------

#[test]
fn a_time_picker_asks_for_a_time_with_its_clock_and_minute_increment() {
    let _scope = test_scope();
    let pickers = FakePickers::new(true);
    let picker = TimePicker::new();
    picker.set_clock_identifier("24HourClock");
    picker.set_minute_increment(15);
    picker.set_selected_time(Some(SignedDuration::from_minutes(9.0 * 60.0 + 45.0)));
    let _window = window_with_pickers(picker.clone(), &pickers);

    assert!(picker.try_show_platform_picker());
    let request = pickers.take_time();
    assert_eq!(request.time, SignedDuration::from_minutes(9.0 * 60.0 + 45.0));
    assert!(request.is_24_hour_clock);
    assert_eq!(request.minute_increment, 15);

    (request.completed)(Some(SignedDuration::from_minutes(13.0 * 60.0 + 15.0)));
    assert_eq!(picker.selected_time(), Some(SignedDuration::from_minutes(13.0 * 60.0 + 15.0)));
}

#[test]
fn a_time_picker_with_seconds_stays_drawn() {
    let _scope = test_scope();
    let pickers = FakePickers::new(true);
    let picker = TimePicker::new();
    picker.set_use_seconds(true);
    let _window = window_with_pickers(picker.clone(), &pickers);

    assert!(!picker.try_show_platform_picker());
    assert_eq!(pickers.count(), 0);
}

// --- CalendarDatePicker ---------------------------------------------------------------------------

#[test]
fn a_calendar_date_picker_asks_for_a_date_in_its_range_and_raises_its_events() {
    let _scope = test_scope();
    let pickers = FakePickers::new(true);
    let picker = CalendarDatePicker::new();
    picker.set_display_date_start(Some(DateTime::new(2024, 1, 1)));
    picker.set_display_date_end(Some(DateTime::new(2024, 12, 31)));
    picker.set_first_day_of_week(DayOfWeek::Monday);
    picker.set_selected_date(Some(DateTime::new(2024, 5, 6)));
    let _window = window_with_pickers(picker.clone(), &pickers);
    let opened = Rc::new(Cell::new(0));
    let closed = Rc::new(Cell::new(0));
    let _opened = picker.calendar_opened({
        let opened = opened.clone();
        move || opened.set(opened.get() + 1)
    });
    let _closed = picker.calendar_closed({
        let closed = closed.clone();
        move || closed.set(closed.get() + 1)
    });

    assert!(picker.try_show_platform_picker());
    assert_eq!((opened.get(), closed.get()), (1, 0));
    assert!(!picker.is_drop_down_open());
    let request = pickers.take_date();
    assert_eq!(request.date, DateTime::new(2024, 5, 6));
    assert_eq!(request.min_date, Some(DateTime::new(2024, 1, 1)));
    assert_eq!(request.max_date, Some(DateTime::new(2024, 12, 31)));
    assert_eq!(request.first_day_of_week, Some(DayOfWeek::Monday));

    (request.completed)(Some(DateTime::new(2024, 7, 8)));
    assert_eq!(picker.selected_date(), Some(DateTime::new(2024, 7, 8)));
    assert_eq!((opened.get(), closed.get()), (1, 1));
}

// --- ComboBox -------------------------------------------------------------------------------------

fn combo_box(items: &[&str]) -> Ref<ComboBox> {
    let target = ComboBox::new();
    for item in items {
        target.items().add(boxed_str(item));
    }
    target
}

#[test]
fn a_combo_box_asks_for_an_item_on_enter_and_selects_the_picked_one() {
    let _scope = test_scope();
    let pickers = FakePickers::new(true);
    let target = combo_box(&["Red", "Green", "Blue"]);
    target.set_selected_index(1);
    target.set_placeholder_text(Some("Color".to_string()));
    let _window = window_with_pickers(target.clone(), &pickers);
    let opened = Rc::new(Cell::new(0));
    let closed = Rc::new(Cell::new(0));
    let _opened = target.drop_down_opened({
        let opened = opened.clone();
        move || opened.set(opened.get() + 1)
    });
    let _closed = target.drop_down_closed({
        let closed = closed.clone();
        move || closed.set(closed.get() + 1)
    });

    key_down(&target, Key::Enter);

    assert!(!target.is_drop_down_open());
    assert_eq!((opened.get(), closed.get()), (1, 0));
    let request = pickers.take_item();
    let texts: Vec<_> = request.items.iter().map(|item| item.text.as_str()).collect();
    assert_eq!(texts, ["Red", "Green", "Blue"]);
    assert!(request.items.iter().all(|item| item.is_enabled));
    assert_eq!(request.selected_index, Some(1));
    assert_eq!(request.title.as_deref(), Some("Color"));

    (request.completed)(Some(2));
    assert_eq!(target.selected_index(), 2);
    assert_eq!((opened.get(), closed.get()), (1, 1));
}

#[test]
fn a_combo_box_opens_its_popup_when_the_platform_refuses() {
    let _scope = test_scope();
    let pickers = FakePickers::new(true);
    pickers.refuse.set(true);
    let target = combo_box(&["Red", "Green"]);
    let _window = window_with_pickers(target.clone(), &pickers);

    key_down(&target, Key::F4);

    assert!(target.is_drop_down_open());
}

#[test]
fn an_editable_combo_box_stays_drawn() {
    let _scope = test_scope();
    let pickers = FakePickers::new(true);
    let target = combo_box(&["Red", "Green"]);
    target.set_is_editable(true);
    let _window = window_with_pickers(target.clone(), &pickers);

    key_down(&target, Key::F4);

    assert_eq!(pickers.count(), 0);
    assert!(target.is_drop_down_open());
}

#[test]
fn a_combo_box_of_controls_stays_drawn() {
    let _scope = test_scope();
    let pickers = FakePickers::new(true);
    let target = ComboBox::new();
    target.items().add(Some(Control::boxed(StackPanel::new())));
    let _window = window_with_pickers(target.clone(), &pickers);

    key_down(&target, Key::F4);

    assert_eq!(pickers.count(), 0);
    assert!(target.is_drop_down_open());
}

// --- DropDownButton and SplitButton with a menu of radio items ------------------------------------

fn radio_item(header: &str, is_checked: bool) -> Ref<MenuItem> {
    let item = MenuItem::new();
    item.set_header(boxed_str(header));
    item.set_toggle_type(MenuItemToggleType::Radio);
    item.set_is_checked(is_checked);
    item
}

#[test]
fn a_drop_down_button_with_radio_items_asks_for_an_item_and_clicks_the_picked_one() {
    let _scope = test_scope();
    let pickers = FakePickers::new(true);
    let small = radio_item("Small", false);
    let medium = radio_item("Medium", true);
    let large = radio_item("Large", false);
    large.set_is_enabled(false);
    let menu = MenuFlyout::new();
    menu.items().add(Some(Control::boxed(small.clone())));
    menu.items().add(Some(Control::boxed(Separator::new())));
    menu.items().add(Some(Control::boxed(medium.clone())));
    menu.items().add(Some(Control::boxed(large.clone())));
    let button = DropDownButton::new();
    button.set_flyout(&menu);
    let _window = window_with_pickers(button.clone(), &pickers);
    let clicked = Rc::new(Cell::new(0));
    let _token = small.click({
        let clicked = clicked.clone();
        move |_, _| clicked.set(clicked.get() + 1)
    });

    button.perform_click();

    assert!(!menu.is_open());
    let request = pickers.take_item();
    assert_eq!(
        request.items,
        [
            PlatformPickerItem { text: "Small".into(), is_enabled: true },
            PlatformPickerItem { text: "Medium".into(), is_enabled: true },
            PlatformPickerItem { text: "Large".into(), is_enabled: false },
        ]
    );
    assert_eq!(request.selected_index, Some(1));

    (request.completed)(Some(0));
    assert!(small.is_checked());
    assert!(!medium.is_checked());
    assert_eq!(clicked.get(), 1);
}

#[test]
fn a_menu_with_other_items_stays_drawn() {
    let _scope = test_scope();
    let pickers = FakePickers::new(true);
    let plain = MenuItem::new();
    plain.set_header(boxed_str("Plain"));
    let menu = MenuFlyout::new();
    menu.items().add(Some(Control::boxed(radio_item("Radio", true))));
    menu.items().add(Some(Control::boxed(plain)));
    let button = DropDownButton::new();
    button.set_flyout(&menu);
    let _window = window_with_pickers(button.clone(), &pickers);

    button.perform_click();

    assert_eq!(pickers.count(), 0);
    assert!(menu.is_open());
}

#[test]
fn a_split_button_with_radio_items_asks_for_an_item() {
    let _scope = test_scope();
    let pickers = FakePickers::new(true);
    let menu = MenuFlyout::new();
    menu.items().add(Some(Control::boxed(radio_item("One", true))));
    menu.items().add(Some(Control::boxed(radio_item("Two", false))));
    let button = SplitButton::new();
    button.set_flyout(&menu);
    let _window = window_with_pickers(button.clone(), &pickers);

    button.open_flyout();

    assert!(!menu.is_open());
    assert_eq!(pickers.take_item().items.len(), 2);
}

// --- a drawn picker in a flyout -------------------------------------------------------------------

/// A drawn color picker of a test, registered as the content of a flyout.
#[repr(C)]
struct TestColorView {
    base: Control,
    color: Cell<Color>,
}
ferroui_base::ferro_class!(TestColorView: Control);
ferroui_base::ferro_impl_classes!(TestColorView:
    FerroObjectImpl, StyledElementImpl, VisualImpl, LayoutableImpl, InteractiveImpl, InputElementImpl, ControlImpl
);

impl TestColorView {
    fn create(color: Color) -> Ref<Self> {
        PlatformPicker::register_flyout_content::<TestColorView>(PlatformPickerKind::Color, |view, host, pickers| {
            let weak = view.to_ref().downgrade();
            pickers.pick_color(ColorPickRequest {
                anchor: PlatformPicker::anchor(host),
                color: view.color.get(),
                is_alpha_enabled: true,
                completed: Box::new(move |color| {
                    if let (Some(view), Some(color)) = (weak.upgrade(), color) {
                        view.color.set(color);
                    }
                }),
            })
        });
        instantiate(TestColorView { base: Control::construct(), color: Cell::new(color) })
    }
}

#[test]
fn a_registered_picker_in_a_flyout_asks_the_platform_for_its_value() {
    let _scope = test_scope();
    let pickers = FakePickers::new(true);
    let view = TestColorView::create(Color::from_rgb(1, 2, 3));
    let flyout = Flyout::new();
    flyout.set_content(Some(Control::boxed(view.clone())));
    let button = DropDownButton::new();
    button.set_flyout(&flyout);
    let _window = window_with_pickers(button.clone(), &pickers);

    button.perform_click();

    assert!(!flyout.is_open());
    let request = pickers.take_color();
    assert_eq!(request.color, Color::from_rgb(1, 2, 3));
    (request.completed)(Some(Color::from_rgb(4, 5, 6)));
    assert_eq!(view.color.get(), Color::from_rgb(4, 5, 6));
}

#[test]
fn other_flyout_content_stays_drawn() {
    let _scope = test_scope();
    let pickers = FakePickers::new(true);
    let flyout = Flyout::new();
    flyout.set_content(Some(Control::boxed(StackPanel::new())));
    let button = DropDownButton::new();
    button.set_flyout(&flyout);
    let _window = window_with_pickers(button.clone(), &pickers);

    button.perform_click();

    assert_eq!(pickers.count(), 0);
    assert!(flyout.is_open());
}

#[test]
fn the_anchor_is_the_control_in_the_top_level() {
    let _scope = test_scope();
    let pickers = FakePickers::new(true);
    let target = combo_box(&["One"]);
    target.set_width(120.0);
    target.set_height(30.0);
    let _window = window_with_pickers(target.clone(), &pickers);

    key_down(&target, Key::Enter);

    let anchor = pickers.take_item().anchor;
    assert_eq!((anchor.width, anchor.height), (120.0, 30.0));
}
