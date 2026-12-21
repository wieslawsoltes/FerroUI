//! The placement arithmetic of the element bridge and the lifetime of its
//! requests, against a recorder of the page.

use super::*;
use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::threading::Dispatcher;
use ferroui_base::Ref;
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::testing::{TestServices, UnitTestApplication};
use ferroui_controls::{Border, Button, Control, StackPanel, Window};

// --- placement ----------------------------------------------------------------------------

fn view_box(offset: f64, scale: f64, inset: f64, units: f64, ratio: f64) -> BrowserViewBox {
    BrowserViewBox {
        offset_x: offset,
        offset_y: offset * 0.5,
        scale_x: scale,
        scale_y: scale,
        inset_left: inset,
        inset_top: inset,
        units_x: units,
        units_y: units,
        device_pixel_ratio: ratio,
    }
}

/// The view point of a point of the layer (CSS pixels): `viewPoint` of
/// `pointerPosition.ts` for the client point of that layer point.
fn view_point(view_box: &BrowserViewBox, x: f64, y: f64) -> (f64, f64) {
    // The client point is the layer's corner plus the layer's CSS pixels scaled; the canvas's
    // corner is `offset` further than the layer's.
    let client_x = x * view_box.scale_x;
    let client_y = y * view_box.scale_y;
    (
        ((client_x - view_box.offset_x) / view_box.scale_x - view_box.inset_left) * view_box.units_x,
        ((client_y - view_box.offset_y) / view_box.scale_y - view_box.inset_top) * view_box.units_y,
    )
}

fn near(actual: f64, expected: f64, tolerance: f64, what: &str) {
    assert!((actual - expected).abs() <= tolerance, "{what}: {actual}, expected {expected} within {tolerance}");
}

#[test]
fn a_plain_view_places_the_element_at_the_rectangle_of_the_control() {
    let placed = view_box(0.0, 1.0, 0.0, 1.0, 1.0).place(Rect::new(10.0, 20.0, 30.0, 40.0), Size::new(400.0, 300.0));
    assert_eq!(placed, Some(Rect::new(10.0, 20.0, 30.0, 40.0)));
}

#[test]
fn the_element_is_clipped_to_the_view_and_hidden_outside_it() {
    let plain = view_box(0.0, 1.0, 0.0, 1.0, 1.0);
    let view = Size::new(100.0, 100.0);
    assert_eq!(plain.place(Rect::new(-10.0, 90.0, 30.0, 40.0), view), Some(Rect::new(0.0, 90.0, 20.0, 10.0)));
    assert_eq!(plain.place(Rect::new(120.0, 10.0, 30.0, 40.0), view), None);
    assert_eq!(plain.place(Rect::new(10.0, 10.0, 0.0, 40.0), view), None);
    assert_eq!(plain.place(Rect::new(10.0, 10.0, 30.0, 40.0), Size::new(0.0, 0.0)), None);
}

#[test]
fn the_element_covers_the_control_at_every_offset_transform_and_ratio() {
    let rects = [
        Rect::new(0.0, 0.0, 400.0, 300.0),
        Rect::new(10.3, 20.7, 33.33, 21.1),
        Rect::new(399.0, 299.0, 1.0, 1.0),
        Rect::new(123.456, 78.9, 0.4, 0.6),
    ];
    for ratio in [1.0, 1.25, 1.5, 1.75, 2.0, 3.0] {
        for (offset, scale, inset, units) in [
            (0.0, 1.0, 0.0, 1.0),
            (10.4, 1.0, 0.0, 1.0),
            (7.5, 1.0, 3.0, 1.0),
            (5.5, 0.5, 1.0, 1.0),
            (3.25, 1.0, 6.0, 1.0016),
            (0.3, 1.5, 2.0, 0.998),
        ] {
            let view_box = view_box(offset, scale, inset, units, ratio);
            let view = Size::new(400.0, 300.0);
            for rect in rects {
                let placed = view_box.place(rect, view).expect("the rectangle is in the view");
                let (left, top) = view_point(&view_box, placed.x, placed.y);
                let (right, bottom) = view_point(&view_box, placed.right(), placed.bottom());
                // Covers the control, and is larger by less than one device pixel on each side.
                let slack_x = view_box.units_x / (ratio * view_box.scale_x) + 1e-9;
                let slack_y = view_box.units_y / (ratio * view_box.scale_y) + 1e-9;
                let what =
                    format!("{rect:?} at {ratio}x, offset {offset}, scale {scale}, inset {inset}, units {units}");
                assert!(left <= rect.x + 1e-9 && rect.x - left < slack_x, "left of {what}: {left}");
                assert!(top <= rect.y + 1e-9 && rect.y - top < slack_y, "top of {what}: {top}");
                assert!(right >= rect.right() - 1e-9 && right - rect.right() < slack_x, "right of {what}: {right}");
                assert!(
                    bottom >= rect.bottom() - 1e-9 && bottom - rect.bottom() < slack_y,
                    "bottom of {what}: {bottom}"
                );
                // The edges are on whole device pixels of the layer.
                for edge in [placed.x, placed.right()] {
                    let pixels = edge * ratio * view_box.scale_x;
                    near(pixels, pixels.round(), 1e-6, &format!("x edge of {what}"));
                }
                for edge in [placed.y, placed.bottom()] {
                    let pixels = edge * ratio * view_box.scale_y;
                    near(pixels, pixels.round(), 1e-6, &format!("y edge of {what}"));
                }
            }
        }
    }
}

#[test]
fn the_measured_box_is_read_in_the_order_of_the_page() {
    let read = BrowserViewBox::from_values(&[1.0, 2.0, 0.5, 0.25, 3.0, 4.0, 1.5, 1.25, 2.0]).unwrap();
    assert_eq!(
        read,
        BrowserViewBox {
            offset_x: 1.0,
            offset_y: 2.0,
            scale_x: 0.5,
            scale_y: 0.25,
            inset_left: 3.0,
            inset_top: 4.0,
            units_x: 1.5,
            units_y: 1.25,
            device_pixel_ratio: 2.0,
        }
    );
    // A missing layer, a hidden canvas (no scale) and broken numbers place nothing.
    assert_eq!(BrowserViewBox::from_values(&[]), None);
    assert_eq!(BrowserViewBox::from_values(&[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0]), None);
    assert_eq!(BrowserViewBox::from_values(&[f64::NAN, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0]), None);
    // A ratio the page could not tell is 1.
    let unknown = BrowserViewBox::from_values(&[0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0]).unwrap();
    assert_eq!(unknown.device_pixel_ratio, 1.0);
}

// --- gestures -----------------------------------------------------------------------------

#[test]
fn the_events_that_give_an_activation_follow_html() {
    let activates = |kind, pointer_type, key| UserGesture::new(kind, pointer_type, key).activates;
    assert!(activates(UserGestureKind::PointerDown, "mouse", None));
    assert!(!activates(UserGestureKind::PointerDown, "touch", None));
    assert!(!activates(UserGestureKind::PointerDown, "pen", None));
    for pointer_type in ["mouse", "touch", "pen"] {
        assert!(activates(UserGestureKind::PointerUp, pointer_type, None));
    }
    assert!(activates(UserGestureKind::KeyDown, "", Some("Enter")));
    assert!(activates(UserGestureKind::KeyUp, "", Some(" ")));
    assert!(!activates(UserGestureKind::KeyDown, "", Some("Escape")));
}

#[test]
fn a_gesture_scope_lasts_for_the_dispatch_and_restores_the_outer_one() {
    assert_eq!(UserGesture::current(), None);
    let outer = UserGesture::new(UserGestureKind::PointerUp, "touch", None);
    {
        let _outer = UserGestureScope::enter(outer);
        assert_eq!(UserGesture::current(), Some(outer));
        let inner = UserGesture::new(UserGestureKind::KeyDown, "", Some("Escape"));
        {
            let _inner = UserGestureScope::enter(inner);
            assert_eq!(UserGesture::current(), Some(inner));
        }
        assert_eq!(UserGesture::current(), Some(outer));
    }
    assert_eq!(UserGesture::current(), None);
}

// --- requests -----------------------------------------------------------------------------

/// Records the calls of the bridge; answers `run` with `status`.
struct RecordingPage {
    calls: RefCell<Vec<String>>,
    status: Cell<RunStatus>,
    activation: Cell<Option<bool>>,
    view_box: Cell<Option<BrowserViewBox>>,
}

impl RecordingPage {
    fn new() -> Rc<Self> {
        Rc::new(Self {
            calls: RefCell::new(Vec::new()),
            status: Cell::new(RunStatus::Ran),
            activation: Cell::new(None),
            view_box: Cell::new(Some(view_box(0.0, 1.0, 0.0, 1.0, 1.0))),
        })
    }

    fn record(&self, call: String) {
        self.calls.borrow_mut().push(call);
    }

    /// The calls since the last time, and forgets them.
    fn take(&self) -> Vec<String> {
        self.calls.take()
    }
}

impl IElementBridgePage for RecordingPage {
    fn create_element(&self, id: u32, tag: &str) {
        self.record(format!("create {id} {tag}"));
    }

    fn set_attribute(&self, id: u32, name: &str, value: Option<&str>) {
        self.record(format!("attribute {id} {name}={}", value.unwrap_or("<none>")));
    }

    fn set_value(&self, id: u32, value: &str) {
        self.record(format!("value {id} {value}"));
    }

    fn set_select_options(&self, id: u32, options: &[(String, String)]) {
        let options: Vec<String> = options.iter().map(|(value, label)| format!("{value}:{label}")).collect();
        self.record(format!("options {id} {}", options.join(",")));
    }

    fn measure(&self) -> Option<BrowserViewBox> {
        self.view_box.get()
    }

    fn set_bounds(&self, id: u32, bounds: Option<Rect>) {
        match bounds {
            Some(bounds) => {
                self.record(format!("bounds {id} {} {} {} {}", bounds.x, bounds.y, bounds.width, bounds.height))
            }
            None => self.record(format!("bounds {id} hidden")),
        }
    }

    fn set_active(&self, id: u32, active: bool) {
        self.record(format!("active {id} {active}"));
    }

    fn set_request(&self, id: u32, request: u32, action: i32) {
        self.record(format!("request {id} {request} {action}"));
    }

    fn run(&self, id: u32, action: BrowserElementAction) -> RunStatus {
        self.record(format!("run {id} {action:?}"));
        self.status.get()
    }

    fn release_focus(&self, id: u32) {
        self.record(format!("release focus {id}"));
    }

    fn user_activation(&self) -> Option<bool> {
        self.activation.get()
    }

    fn reset(&self, id: u32) {
        self.record(format!("reset {id}"));
    }

    fn dispose(&self) {
        self.record("dispose".to_string());
    }
}

struct Fixture {
    page: Rc<RecordingPage>,
    bridge: Rc<BrowserElementBridge>,
    _scope: ferroui_base::threading::UnitTestDispatcherScope,
}

impl Fixture {
    fn new() -> Self {
        let scope = Dispatcher::unit_test_scope();
        let page = RecordingPage::new();
        let bridge = BrowserElementBridge::with_page(1, page.clone());
        Self { page, bridge, _scope: scope }
    }

    fn date_input(&self, control: &Control) -> BrowserElement {
        self.bridge
            .acquire(
                control,
                &BrowserElementOptions { kind: BrowserElementKind::Input("date".to_string()), ..Default::default() },
            )
            .expect("a view that is not disposed gives elements")
    }
}

/// A handler that keeps its events.
fn recorder() -> (Rc<RefCell<Vec<BrowserElementEvent>>>, impl Fn(BrowserElementEvent) + 'static) {
    let events = Rc::new(RefCell::new(Vec::new()));
    let sink = events.clone();
    (events, move |event| sink.borrow_mut().push(event))
}

/// What the handlers were told, once the posted calls ran.
fn delivered(events: &Rc<RefCell<Vec<BrowserElementEvent>>>) -> Vec<BrowserElementEvent> {
    Dispatcher::ui_thread().run_jobs(None);
    events.take()
}

fn in_gesture<T>(kind: UserGestureKind, pointer_type: &str, work: impl FnOnce() -> T) -> T {
    let _gesture = UserGestureScope::enter(UserGesture::new(kind, pointer_type, None));
    work()
}

fn button() -> Ref<Button> {
    let button = Button::new();
    AutomationProperties::set_name(&button, Some("Date of birth"));
    button
}

#[test]
fn an_element_is_made_once_and_named_after_the_automation_peer_of_its_control() {
    let fixture = Fixture::new();
    let control = button();
    let element = fixture
        .bridge
        .acquire(
            &control,
            &BrowserElementOptions {
                kind: BrowserElementKind::Input("date".to_string()),
                attributes: vec![("min".to_string(), "2000-01-01".to_string())],
                value: Some("2026-12-07".to_string()),
                select_options: Vec::new(),
            },
        )
        .unwrap();
    assert_eq!(
        fixture.page.take(),
        [
            "create 1 input",
            "attribute 1 type=date",
            "attribute 1 min=2000-01-01",
            "value 1 2026-12-07",
            "attribute 1 aria-label=Date of birth",
        ]
    );
    assert_eq!(element.id(), 1);
    assert!(element.is_held());
}

#[test]
fn a_released_element_is_reset_and_taken_again_from_the_pool() {
    let fixture = Fixture::new();
    let control = button();
    let first = fixture.date_input(&control);
    drop(first);
    assert_eq!(fixture.page.take().last().map(String::as_str), Some("reset 1"));

    // The same tag takes the free element; another tag makes a new one.
    let again = fixture.date_input(&control);
    assert!(!fixture.page.take().iter().any(|call| call.starts_with("create")));
    let select = fixture
        .bridge
        .acquire(
            &control,
            &BrowserElementOptions {
                kind: BrowserElementKind::Select,
                select_options: vec![("a".to_string(), "Apple".to_string()), ("b".to_string(), "Berry".to_string())],
                ..Default::default()
            },
        )
        .unwrap();
    let calls = fixture.page.take();
    assert_eq!(calls[0], "create 2 select");
    assert!(calls.contains(&"options 2 a:Apple,b:Berry".to_string()));
    assert_eq!((again.id(), select.id()), (1, 2));
    assert_eq!(fixture.bridge.pool_size(), 2);
}

#[test]
fn a_picker_requested_in_an_activating_event_runs_in_it_and_ends_with_its_change() {
    let fixture = Fixture::new();
    let control = button();
    let element = fixture.date_input(&control);
    fixture.page.take();
    let (events, handler) = recorder();

    let state =
        in_gesture(UserGestureKind::PointerUp, "touch", || element.request(BrowserElementAction::ShowPicker, handler));
    assert_eq!(state, Ok(BrowserElementRequestState::Running));
    assert_eq!(fixture.page.take(), ["attribute 1 aria-label=Date of birth", "request 1 1 0", "run 1 ShowPicker"]);
    // Nothing is told before the page reports.
    assert_eq!(delivered(&events), []);

    fixture.bridge.on_dom_event(1, 1, DomEventKind::Input, Some("2026-12-24".to_string()));
    fixture.bridge.on_dom_event(1, 1, DomEventKind::Change, Some("2026-12-24".to_string()));
    assert_eq!(
        delivered(&events),
        [
            BrowserElementEvent::Input("2026-12-24".to_string()),
            BrowserElementEvent::Changed("2026-12-24".to_string()),
            BrowserElementEvent::Completed(BrowserElementCompletion::Committed),
        ]
    );
    assert_eq!(fixture.page.take(), ["request 1 0 -1"]);

    // A late event of the ended request is dropped.
    fixture.bridge.on_dom_event(1, 1, DomEventKind::Cancel, None);
    assert_eq!(delivered(&events), []);
}

#[test]
fn a_picker_requested_without_an_activation_is_armed_for_the_next_press() {
    let fixture = Fixture::new();
    let control = button();
    let element = fixture.date_input(&control);
    fixture.page.take();
    let (events, handler) = recorder();

    // A touch press gives no activation until it is released.
    let state = in_gesture(UserGestureKind::PointerDown, "touch", || {
        element.request(BrowserElementAction::ShowPicker, handler)
    });
    assert_eq!(state, Ok(BrowserElementRequestState::Armed));
    let calls = fixture.page.take();
    assert!(!calls.iter().any(|call| call.starts_with("run")), "{calls:?}");
    assert_eq!(calls.last().map(String::as_str), Some("active 1 true"));

    // The press on the element: the browser opens the picker itself.
    fixture.bridge.on_dom_event(1, 1, DomEventKind::Pressed, None);
    fixture.bridge.on_dom_event(1, 1, DomEventKind::Blur, None);
    fixture.bridge.on_dom_event(1, 1, DomEventKind::Cancel, None);
    assert_eq!(
        delivered(&events),
        [BrowserElementEvent::Pressed, BrowserElementEvent::Completed(BrowserElementCompletion::Cancelled)]
    );
    assert_eq!(fixture.page.take(), ["request 1 0 -1", "active 1 false"]);
}

#[test]
fn outside_an_event_the_page_decides_about_the_activation() {
    let fixture = Fixture::new();
    let control = button();
    let element = fixture.date_input(&control);
    assert!(!fixture.bridge.has_user_activation());
    fixture.page.activation.set(Some(true));
    assert!(fixture.bridge.has_user_activation());
    let (_events, handler) = recorder();
    assert_eq!(element.request(BrowserElementAction::ShowPicker, handler), Ok(BrowserElementRequestState::Running));

    // The page knows better than the event: a consumed activation.
    fixture.page.activation.set(Some(false));
    assert!(!in_gesture(UserGestureKind::PointerUp, "mouse", || fixture.bridge.has_user_activation()));
}

#[test]
fn a_browser_that_refuses_the_call_arms_the_element_or_rejects_the_request() {
    let fixture = Fixture::new();
    let control = button();
    let element = fixture.date_input(&control);
    for (status, expected) in [
        (RunStatus::NoActivation, Ok(BrowserElementRequestState::Armed)),
        (RunStatus::NotSupported, Ok(BrowserElementRequestState::Armed)),
        (RunStatus::Failed, Err(BrowserElementError::Rejected)),
    ] {
        fixture.page.status.set(status);
        let (events, handler) = recorder();
        let state =
            in_gesture(UserGestureKind::KeyDown, "", || element.request(BrowserElementAction::ShowPicker, handler));
        assert_eq!(state, expected, "{status:?}");
        element.cancel();
        let told = delivered(&events);
        if expected.is_ok() {
            assert_eq!(told, [BrowserElementEvent::Completed(BrowserElementCompletion::Cancelled)], "{status:?}");
        } else {
            // A request that was not made has no handler calls, and nothing is left on the element.
            assert_eq!(told, [], "{status:?}");
            assert!(fixture.page.take().ends_with(&["request 1 0 -1".to_string()]));
        }
    }

    // A button has no picker; a focus that does not move is a refusal.
    let other = fixture
        .bridge
        .acquire(&control, &BrowserElementOptions { kind: BrowserElementKind::Button, ..Default::default() })
        .unwrap();
    let (_events, handler) = recorder();
    assert_eq!(other.request(BrowserElementAction::ShowPicker, handler), Err(BrowserElementError::NotSupported));
    let (events, handler) = recorder();
    assert_eq!(element.request(BrowserElementAction::Focus, handler), Err(BrowserElementError::Rejected));
    assert_eq!(delivered(&events), []);
}

#[test]
fn a_newer_request_supersedes_the_one_before() {
    let fixture = Fixture::new();
    let control = button();
    let element = fixture.date_input(&control);
    let (first, first_handler) = recorder();
    let (second, second_handler) = recorder();
    in_gesture(UserGestureKind::PointerUp, "mouse", || {
        element.request(BrowserElementAction::ShowPicker, first_handler).unwrap();
        element.request(BrowserElementAction::ShowPicker, second_handler).unwrap();
    });
    assert_eq!(delivered(&first), [BrowserElementEvent::Completed(BrowserElementCompletion::Superseded)]);

    // The change belongs to the second request only.
    fixture.bridge.on_dom_event(1, 1, DomEventKind::Change, Some("old".to_string()));
    fixture.bridge.on_dom_event(1, 2, DomEventKind::Change, Some("new".to_string()));
    assert_eq!(delivered(&first), []);
    assert_eq!(
        delivered(&second),
        [
            BrowserElementEvent::Changed("new".to_string()),
            BrowserElementEvent::Completed(BrowserElementCompletion::Committed),
        ]
    );
}

#[test]
fn a_press_on_the_view_dismisses_the_requests_made_before_it() {
    let fixture = Fixture::new();
    let control = button();
    let element = fixture.date_input(&control);
    let (events, handler) = recorder();
    element.request(BrowserElementAction::Arm, handler).unwrap();
    fixture.page.take();

    // What the input helper does for a press on the view: the requests of the bridge end first,
    // then the framework sees the press, and a request made for it stays.
    let (later, later_handler) = recorder();
    in_gesture(UserGestureKind::PointerDown, "mouse", || {
        fixture.bridge.on_view_pointer_down();
        element.request(BrowserElementAction::ShowPicker, later_handler).unwrap();
    });
    assert_eq!(delivered(&events), [BrowserElementEvent::Completed(BrowserElementCompletion::Dismissed)]);
    assert_eq!(delivered(&later), []);
    assert!(fixture.page.take().contains(&"run 1 ShowPicker".to_string()));
}

#[test]
fn an_observed_element_reports_its_values_and_outlives_presses_on_the_view() {
    let fixture = Fixture::new();
    let control = button();
    let element = fixture
        .bridge
        .acquire(
            &control,
            &BrowserElementOptions {
                kind: BrowserElementKind::Input("password".to_string()),
                attributes: vec![("autocomplete".to_string(), "current-password".to_string())],
                ..Default::default()
            },
        )
        .unwrap();
    fixture.page.take();
    let (events, handler) = recorder();
    // Nothing runs in the page and the element takes no presses; no activation is needed.
    assert_eq!(element.request(BrowserElementAction::Observe, handler), Ok(BrowserElementRequestState::Running));
    assert_eq!(fixture.page.take(), ["attribute 1 aria-label=Date of birth", "request 1 1 4"]);

    in_gesture(UserGestureKind::PointerDown, "mouse", || fixture.bridge.on_view_pointer_down());
    fixture.bridge.on_dom_event(1, 1, DomEventKind::Blur, None);
    fixture.bridge.on_dom_event(1, 1, DomEventKind::Input, Some("filled".to_string()));
    fixture.bridge.on_dom_event(1, 1, DomEventKind::Change, Some("filled".to_string()));
    assert_eq!(
        delivered(&events),
        [BrowserElementEvent::Input("filled".to_string()), BrowserElementEvent::Changed("filled".to_string())]
    );

    element.cancel();
    assert_eq!(delivered(&events), [BrowserElementEvent::Completed(BrowserElementCompletion::Cancelled)]);
}

#[test]
fn an_element_held_without_a_control_lies_over_its_anchor_until_it_is_moved() {
    let fixture = Fixture::new();
    let element = fixture
        .bridge
        .acquire_at(
            Rect::new(10.0, 20.0, 30.0, 40.0),
            Size::new(400.0, 300.0),
            &BrowserElementOptions {
                kind: BrowserElementKind::Input("time".to_string()),
                attributes: vec![("aria-label".to_string(), "Alarm".to_string())],
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(
        fixture.page.take(),
        ["create 1 input", "attribute 1 type=time", "attribute 1 aria-label=Alarm", "bounds 1 10 20 30 40"]
    );

    // A request names nothing: there is no control.
    let (events, handler) = recorder();
    in_gesture(UserGestureKind::PointerUp, "touch", || element.request(BrowserElementAction::ShowPicker, handler))
        .unwrap();
    assert_eq!(fixture.page.take(), ["request 1 1 0", "run 1 ShowPicker"]);

    element.move_to(Rect::new(-10.0, 290.0, 30.0, 40.0), Size::new(400.0, 300.0));
    assert_eq!(fixture.page.take(), ["bounds 1 0 290 20 10"]);
    element.move_to(Rect::new(500.0, 0.0, 30.0, 40.0), Size::new(400.0, 300.0));
    assert_eq!(fixture.page.take(), ["bounds 1 hidden"]);

    drop(element);
    assert_eq!(delivered(&events), [BrowserElementEvent::Completed(BrowserElementCompletion::Released)]);
    assert_eq!(fixture.page.take().last().map(String::as_str), Some("reset 1"));
}

#[test]
fn a_focused_element_ends_when_the_focus_leaves_it_and_gives_the_focus_back() {
    let fixture = Fixture::new();
    let control = button();
    let element = fixture
        .bridge
        .acquire(
            &control,
            &BrowserElementOptions {
                kind: BrowserElementKind::Input("text".to_string()),
                attributes: vec![("autocomplete".to_string(), "username".to_string())],
                ..Default::default()
            },
        )
        .unwrap();
    let (events, handler) = recorder();
    // A focus needs no activation.
    assert_eq!(element.request(BrowserElementAction::Focus, handler), Ok(BrowserElementRequestState::Running));
    fixture.page.take();

    // Autofill fills the element: every change is told, and the request goes on.
    fixture.bridge.on_dom_event(1, 1, DomEventKind::Change, Some("ada".to_string()));
    fixture.bridge.on_dom_event(1, 1, DomEventKind::Blur, None);
    assert_eq!(
        delivered(&events),
        [
            BrowserElementEvent::Changed("ada".to_string()),
            BrowserElementEvent::Completed(BrowserElementCompletion::Dismissed),
        ]
    );
    assert_eq!(fixture.page.take(), ["request 1 0 -1", "release focus 1"]);
}

#[test]
fn dropping_the_lease_releases_the_element_and_ends_its_request() {
    let fixture = Fixture::new();
    let control = button();
    let element = fixture.date_input(&control);
    let (events, handler) = recorder();
    element.request(BrowserElementAction::Arm, handler).unwrap();
    fixture.page.take();
    drop(element);
    assert_eq!(delivered(&events), [BrowserElementEvent::Completed(BrowserElementCompletion::Released)]);
    assert_eq!(fixture.page.take(), ["request 1 0 -1", "active 1 false", "reset 1"]);
    // An event of the released element is dropped.
    fixture.bridge.on_dom_event(1, 1, DomEventKind::Change, Some("x".to_string()));
    assert_eq!(delivered(&events), []);
}

#[test]
fn a_disposed_view_releases_every_element_and_gives_no_more() {
    let fixture = Fixture::new();
    let control = button();
    let element = fixture.date_input(&control);
    let (events, handler) = recorder();
    element.request(BrowserElementAction::Arm, handler).unwrap();
    fixture.bridge.dispose();
    assert_eq!(delivered(&events), [BrowserElementEvent::Completed(BrowserElementCompletion::Released)]);
    assert_eq!(fixture.page.take().last().map(String::as_str), Some("dispose"));
    assert!(!element.is_held());
    let (_events, handler) = recorder();
    assert_eq!(element.request(BrowserElementAction::Arm, handler), Err(BrowserElementError::Released));
    assert!(fixture.bridge.acquire(&control, &BrowserElementOptions::default()).is_none());
    // The lease of a released element does nothing when dropped.
    fixture.page.take();
    drop(element);
    assert_eq!(fixture.page.take(), Vec::<String>::new());
}

#[test]
fn an_element_follows_its_control_and_is_released_when_the_control_is_detached() {
    let _app = UnitTestApplication::start(TestServices::focusable_window());
    let page = RecordingPage::new();
    let bridge = BrowserElementBridge::with_page(1, page.clone());

    let spacer = Border::new();
    spacer.set_height(30.0);
    let target = Border::new();
    target.set_width(50.0);
    target.set_height(20.0);
    target.set_horizontal_alignment(HorizontalAlignment::Left);
    let panel = StackPanel::new();
    panel.set_vertical_alignment(VerticalAlignment::Top);
    panel.children().add(spacer.clone());
    panel.children().add(target.clone());
    let window = Window::new();
    window.set_width(260.0);
    window.set_height(180.0);
    window.set_content(Some(Control::boxed(panel.clone())));
    window.show();
    window.update_layout();

    let element = bridge.acquire(&target, &BrowserElementOptions::default()).unwrap();
    assert!(page.take().contains(&"bounds 1 0 30 50 20".to_string()));

    // A layout pass that moves the control moves the element.
    spacer.set_height(40.0);
    window.update_layout();
    assert_eq!(page.take(), ["bounds 1 0 40 50 20"]);

    // A control that is not shown hides it.
    target.set_is_visible(false);
    window.update_layout();
    assert_eq!(page.take(), ["bounds 1 hidden"]);
    target.set_is_visible(true);
    window.update_layout();
    page.take();

    let (events, handler) = recorder();
    element.request(BrowserElementAction::Arm, handler).unwrap();
    assert!(panel.children().remove(&target));
    assert_eq!(delivered(&events), [BrowserElementEvent::Completed(BrowserElementCompletion::Released)]);
    assert!(page.take().contains(&"reset 1".to_string()));
    assert!(!element.is_held());
    window.close();
}
