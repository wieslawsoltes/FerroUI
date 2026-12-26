//! The values of the input elements and of `<select>`, and the requests of the pickers against a
//! recorder of the element bridge.

use super::*;
use crate::browser_element_bridge::{
    BrowserViewBox, DomEventKind, IElementBridgePage, RunStatus, UserGesture, UserGestureKind, UserGestureScope,
};
use ferroui_windowing_contracts::platform::PlatformPickerItem;
use ferroui_platform_core::threading::Dispatcher;
use ferroui_platform_core::utilities::CultureInfo;

// --- values -------------------------------------------------------------------------------

#[test]
fn dates_are_written_and_read_as_html_dates() {
    assert_eq!(format_date(DateTime::new(2026, 12, 7)), "2026-12-07");
    assert_eq!(format_date(DateTime::new(987, 1, 31)), "0987-01-31");
    assert_eq!(parse_date("2026-12-24"), Some(DateTime::new(2026, 12, 24)));
    assert_eq!(parse_date("2026-02-30"), None);
    assert_eq!(parse_date(""), None);
    assert_eq!(parse_date("24.12.2026"), None);
}

#[test]
fn times_are_written_and_read_in_whole_minutes() {
    assert_eq!(format_time(SignedDuration::from_hms(9, 5, 0)), "09:05");
    assert_eq!(format_time(SignedDuration::from_hms(23, 59, 59)), "23:59");
    assert_eq!(parse_time("18:30"), Some(SignedDuration::from_hms(18, 30, 0)));
    assert_eq!(parse_time("07:45:12"), Some(SignedDuration::from_hms(7, 45, 0)));
    assert_eq!(parse_time("24:00"), None);
    assert_eq!(parse_time(""), None);
}

#[test]
fn colors_keep_their_alpha_which_the_input_has_not() {
    assert_eq!(format_color(Color::from_argb(0x80, 0x12, 0xAB, 0xFF)), "#12abff");
    assert_eq!(parse_color("#12abff", 0x80), Some(Color::from_argb(0x80, 0x12, 0xAB, 0xFF)));
    assert_eq!(parse_color("#12ABFF", 0xFF), Some(Color::from_argb(0xFF, 0x12, 0xAB, 0xFF)));
    assert_eq!(parse_color("12abff", 0xFF), None);
    assert_eq!(parse_color("#12ab", 0xFF), None);
}

#[test]
fn a_select_lists_the_enabled_items_by_their_index() {
    let request = item_request(Box::new(|_| {}));
    assert_eq!(
        select_options(&request),
        [("0".to_string(), "Small".to_string()), ("2".to_string(), "Large".to_string())]
    );
    let enabled = [true, false, true];
    assert_eq!(parse_item("2", &enabled), Some(2));
    assert_eq!(parse_item("1", &enabled), None);
    assert_eq!(parse_item("7", &enabled), None);
    assert_eq!(parse_item("", &enabled), None);
}

// --- requests -----------------------------------------------------------------------------

#[derive(Default)]
struct Recorder {
    calls: RefCell<Vec<String>>,
}

struct BridgePage(Rc<Recorder>);

impl IElementBridgePage for BridgePage {
    fn create_element(&self, id: u32, tag: &str) {
        self.0.calls.borrow_mut().push(format!("create {id} {tag}"));
    }

    fn set_attribute(&self, id: u32, name: &str, value: Option<&str>) {
        self.0.calls.borrow_mut().push(format!("attribute {id} {name}={}", value.unwrap_or("<none>")));
    }

    fn set_value(&self, id: u32, value: &str) {
        self.0.calls.borrow_mut().push(format!("value {id} {value}"));
    }

    fn set_select_options(&self, id: u32, options: &[(String, String)]) {
        let options: Vec<String> = options.iter().map(|(value, label)| format!("{value}:{label}")).collect();
        self.0.calls.borrow_mut().push(format!("options {id} {}", options.join(",")));
    }

    fn measure(&self) -> Option<BrowserViewBox> {
        BrowserViewBox::from_values(&[0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0])
    }

    fn set_bounds(&self, id: u32, bounds: Option<Rect>) {
        let bounds = bounds.map_or("hidden".to_string(), |b| format!("{} {} {} {}", b.x, b.y, b.width, b.height));
        self.0.calls.borrow_mut().push(format!("bounds {id} {bounds}"));
    }

    fn set_active(&self, id: u32, active: bool) {
        self.0.calls.borrow_mut().push(format!("active {id} {active}"));
    }

    fn set_request(&self, _id: u32, _request: u32, _action: i32) {}

    fn run(&self, id: u32, action: BrowserElementAction) -> RunStatus {
        self.0.calls.borrow_mut().push(format!("run {id} {action:?}"));
        RunStatus::Ran
    }

    fn release_focus(&self, _id: u32) {}

    fn user_activation(&self) -> Option<bool> {
        None
    }

    fn reset(&self, id: u32) {
        self.0.calls.borrow_mut().push(format!("reset {id}"));
    }

    fn dispose(&self) {}
}

struct View {
    bridge: Rc<BrowserElementBridge>,
    coarse: bool,
    asked: Rc<Cell<u32>>,
}

impl IPickerView for View {
    fn element_bridge(&self) -> Option<Rc<BrowserElementBridge>> {
        Some(self.bridge.clone())
    }

    fn view_size(&self) -> Size {
        Size::new(400.0, 800.0)
    }

    fn is_coarse_pointer(&self) -> bool {
        self.asked.set(self.asked.get() + 1);
        self.coarse
    }
}

struct Fixture {
    recorder: Rc<Recorder>,
    bridge: Rc<BrowserElementBridge>,
    picker: Rc<BrowserPlatformPicker>,
    asked: Rc<Cell<u32>>,
    _scope: ferroui_platform_core::threading::UnitTestDispatcherScope,
}

impl Fixture {
    fn new(coarse: bool) -> Self {
        let scope = Dispatcher::unit_test_scope();
        let recorder = Rc::new(Recorder::default());
        let bridge = BrowserElementBridge::with_page(1, Rc::new(BridgePage(recorder.clone())));
        let asked = Rc::new(Cell::new(0));
        let picker =
            BrowserPlatformPicker::with_view(Box::new(View { bridge: bridge.clone(), coarse, asked: asked.clone() }));
        Self { recorder, bridge, picker, asked, _scope: scope }
    }

    fn calls(&self) -> Vec<String> {
        self.recorder.calls.take()
    }
}

/// Runs `work` in the release of a touch, which gives the page an activation.
fn in_tap<T>(work: impl FnOnce() -> T) -> T {
    let _gesture = UserGestureScope::enter(UserGesture::new(UserGestureKind::PointerUp, "touch", None));
    work()
}

fn sink<T: 'static>() -> (Rc<RefCell<Vec<Option<T>>>>, Box<dyn FnOnce(Option<T>)>) {
    let values = Rc::new(RefCell::new(Vec::new()));
    let sink = values.clone();
    (values, Box::new(move |value| sink.borrow_mut().push(value)))
}

fn run_jobs() {
    Dispatcher::ui_thread().run_jobs(None);
}

fn item_request(completed: Box<dyn FnOnce(Option<usize>)>) -> ItemPickRequest {
    ItemPickRequest {
        anchor: Rect::new(10.0, 20.0, 120.0, 32.0),
        title: Some("Size".to_string()),
        items: vec![
            PlatformPickerItem { text: "Small".to_string(), is_enabled: true },
            PlatformPickerItem { text: "Medium".to_string(), is_enabled: false },
            PlatformPickerItem { text: "Large".to_string(), is_enabled: true },
        ],
        selected_index: Some(2),
        completed,
    }
}

#[test]
fn the_pickers_are_the_default_on_a_coarse_pointer_only_and_there_is_no_font_picker() {
    let phone = Fixture::new(true);
    for kind in [PlatformPickerKind::Date, PlatformPickerKind::Time, PlatformPickerKind::Color, PlatformPickerKind::Item]
    {
        assert!(phone.picker.is_supported(kind) && phone.picker.is_default(kind), "{kind:?}");
    }
    assert!(!phone.picker.is_supported(PlatformPickerKind::Font));
    assert!(!phone.picker.is_default(PlatformPickerKind::Font));
    assert_eq!(phone.asked.get(), 1, "the pointer is asked once");

    let desktop = Fixture::new(false);
    assert!(desktop.picker.is_supported(PlatformPickerKind::Date));
    assert!(!desktop.picker.is_default(PlatformPickerKind::Date));
}

#[test]
fn a_date_picker_opens_over_its_control_and_completes_with_the_changed_date() {
    let fixture = Fixture::new(true);
    let (values, completed) = sink::<DateTime>();
    let shown = in_tap(|| {
        fixture.picker.pick_date(DatePickRequest {
            anchor: Rect::new(10.0, 20.0, 120.0, 32.0),
            date: DateTime::new(2026, 12, 7),
            min_date: Some(DateTime::new(2026, 1, 1)),
            max_date: None,
            first_day_of_week: None,
            calendar_identifier: "GregorianCalendar".to_string(),
            culture: CultureInfo::invariant_culture(),
            completed,
        })
    });
    assert!(shown && fixture.picker.is_open());
    assert_eq!(
        fixture.calls(),
        [
            "create 1 input",
            "attribute 1 type=date",
            "attribute 1 min=2026-01-01",
            "value 1 2026-12-07",
            "bounds 1 10 20 120 32",
            "run 1 ShowPicker",
        ]
    );

    fixture.bridge.on_dom_event(1, 1, DomEventKind::Input, Some("2026-12-23".to_string()));
    fixture.bridge.on_dom_event(1, 1, DomEventKind::Change, Some("2026-12-24".to_string()));
    run_jobs();
    assert_eq!(*values.borrow(), [Some(DateTime::new(2026, 12, 24))]);
    assert!(!fixture.picker.is_open());
    assert!(fixture.calls().contains(&"reset 1".to_string()), "the element goes back to the bridge");
}

#[test]
fn a_dismissed_or_replaced_picker_completes_with_nothing() {
    let fixture = Fixture::new(true);
    let (first, completed) = sink::<usize>();
    assert!(in_tap(|| fixture.picker.pick_item(item_request(completed))));
    let calls = fixture.calls();
    assert!(calls.contains(&"create 1 select".to_string()));
    assert!(calls.contains(&"attribute 1 aria-label=Size".to_string()));
    assert!(calls.contains(&"options 1 0:Small,2:Large".to_string()));
    assert!(calls.contains(&"value 1 2".to_string()));

    // A second picker dismisses the first.
    let (second, completed) = sink::<Color>();
    assert!(in_tap(|| fixture.picker.pick_color(ColorPickRequest {
        anchor: Rect::new(0.0, 0.0, 40.0, 40.0),
        color: Color::from_argb(0x40, 1, 2, 3),
        is_alpha_enabled: true,
        completed,
    })));
    run_jobs();
    assert_eq!(*first.borrow(), [None]);
    assert!(fixture.calls().contains(&"value 2 #010203".to_string()));

    // A press elsewhere in the view dismisses the second.
    fixture.bridge.on_view_pointer_down();
    run_jobs();
    assert_eq!(*second.borrow(), [None]);
    assert!(!fixture.picker.is_open());

    // And `dismiss` closes a third.
    let (third, completed) = sink::<SignedDuration>();
    assert!(in_tap(|| fixture.picker.pick_time(TimePickRequest {
        anchor: Rect::new(0.0, 0.0, 40.0, 40.0),
        time: SignedDuration::from_hms(8, 15, 0),
        is_24_hour_clock: true,
        minute_increment: 15,
        culture: CultureInfo::invariant_culture(),
        completed,
    })));
    assert!(fixture.calls().contains(&"attribute 2 step=900".to_string()));
    fixture.picker.dismiss();
    run_jobs();
    assert_eq!(*third.borrow(), [None]);
}

#[test]
fn a_picked_color_keeps_the_alpha_and_a_disabled_item_is_never_picked() {
    let fixture = Fixture::new(true);
    let (colors, completed) = sink::<Color>();
    assert!(in_tap(|| fixture.picker.pick_color(ColorPickRequest {
        anchor: Rect::new(0.0, 0.0, 40.0, 40.0),
        color: Color::from_argb(0x40, 1, 2, 3),
        is_alpha_enabled: true,
        completed,
    })));
    fixture.bridge.on_dom_event(1, 1, DomEventKind::Change, Some("#ff8000".to_string()));
    run_jobs();
    assert_eq!(*colors.borrow(), [Some(Color::from_argb(0x40, 0xFF, 0x80, 0x00))]);

    let (items, completed) = sink::<usize>();
    assert!(in_tap(|| fixture.picker.pick_item(item_request(completed))));
    fixture.bridge.on_dom_event(2, 2, DomEventKind::Change, Some("1".to_string()));
    run_jobs();
    assert_eq!(*items.borrow(), [None]);
}
