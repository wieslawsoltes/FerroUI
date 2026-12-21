//! Complete input events (docs/c-abi.md, section 34; #2070): the fields of key, pointer, wheel and
//! text events, repeats, the text of an event, the handled flag, routes and the original source,
//! pointer capture, the input callback of a class with the composition of an input method, and
//! focus moves.

use super::support::*;
use crate::*;
use ferroui_base::input::text_input::TextInputMethodClientRequestedEventArgs;
use ferroui_base::input::{
    IPointer, InputElement, Key, KeyEventArgs, KeyModifiers, PhysicalKey, Pointer, PointerPointProperties, PointerPressedEventArgs,
    PointerType, PointerUpdateKind, PointerWheelEventArgs, RawInputModifiers, TextInputEventArgs,
};
use ferroui_base::interactivity::{IRoutedEventArgs, Interactive};
use ferroui_base::{Point, Vector, Visual};
use std::ffi::{c_void, CStr};
use std::sync::Mutex;

static SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn seen() -> std::sync::MutexGuard<'static, Vec<String>> {
    SEEN.lock().unwrap_or_else(|error| error.into_inner())
}

fn interactive(handle: FerroHandle) -> ferroui_base::Ref<Interactive> {
    object_of(handle).and_then(|object| object.cast::<Interactive>()).expect("an interactive")
}

fn text() -> String {
    let text = ferro_event_text();
    if text.is_null() {
        return format!("null {}", ferro_last_error_code());
    }
    // SAFETY: a NUL-terminated string of the library.
    unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned()
}

unsafe extern "C" fn key_down(_token: i64, _sender: FerroHandle, _arg: i64) -> i64 {
    let fields = [FERRO_EVENT_KEY, FERRO_EVENT_PHYSICAL_KEY, FERRO_EVENT_MODIFIERS, FERRO_EVENT_KEY_DEVICE, FERRO_EVENT_REPEAT];
    let values: Vec<String> = fields.iter().map(|field| ferro_event_value(*field).to_string()).collect();
    seen().push(format!("{} {}", values.join(" "), text()));
    0
}

fn key_event(key: Key, physical: PhysicalKey, down: bool) -> KeyEventArgs {
    let mut args = KeyEventArgs::new();
    args.key = key;
    args.physical_key = physical;
    args.key_modifiers = KeyModifiers::SHIFT;
    args.key_symbol = Some("A".to_owned());
    let event = if down { InputElement::key_down_event() } else { InputElement::key_up_event() };
    args.set_routed_event(Some(event));
    args
}

#[test]
fn a_key_event_has_its_codes_modifiers_device_text_and_repeats() {
    ui(|| {
        seen().clear();
        let text_box = create("TextBox");
        let subscription = ferro_subscribe(text_box, event_id("KeyDown"), Some(key_down), 0);
        assert!(subscription > 0, "{}", last_error());
        let target = interactive(text_box);
        // Held down: the second key-down without a key-up between is a repeat.
        target.raise_event(&key_event(Key::A, PhysicalKey::A, true));
        target.raise_event(&key_event(Key::A, PhysicalKey::A, true));
        target.raise_event(&key_event(Key::A, PhysicalKey::A, false));
        target.raise_event(&key_event(Key::A, PhysicalKey::A, true));
        let (key, physical) = (Key::A as i32, PhysicalKey::A as i32);
        let shift = FERRO_MODIFIER_SHIFT;
        assert_eq!(
            seen().as_slice(),
            [
                format!("{key} {physical} {shift} 0 0 A"),
                format!("{key} {physical} {shift} 0 1 A"),
                format!("{key} {physical} {shift} 0 0 A"),
            ]
        );
        target.raise_event(&key_event(Key::A, PhysicalKey::A, false));
        assert_eq!(ferro_unsubscribe(subscription), FERRO_OK);
        assert_eq!(ferro_release(text_box), FERRO_OK);
    });
}

unsafe extern "C" fn pointer_fields(_token: i64, sender: FerroHandle, _arg: i64) -> i64 {
    let fields = [
        FERRO_EVENT_POINTER_TYPE,
        FERRO_EVENT_PRIMARY,
        FERRO_EVENT_BUTTONS,
        FERRO_EVENT_CLICK_COUNT,
        FERRO_EVENT_MODIFIERS,
        FERRO_EVENT_TIMESTAMP,
        FERRO_EVENT_WHEEL_Y,
    ];
    let values: Vec<String> = fields.iter().map(|field| ferro_event_value(*field).to_string()).collect();
    let pressure = ferro_event_value(FERRO_EVENT_PRESSURE);
    let pixels = ferro_event_value(FERRO_EVENT_WHEEL_PIXELS_Y);
    let pixels_code = ferro_last_error_code();
    let captured = ferro_event_capture(sender);
    seen().push(format!("{} {} {} {pixels_code} {captured}", values.join(" "), pressure.is_finite(), pixels.is_nan()));
    0
}

fn pointer_root(handle: FerroHandle) -> ferroui_base::Ref<Visual> {
    object_of(handle).and_then(|o| o.cast::<Visual>()).expect("a visual")
}

#[test]
fn a_pointer_event_has_its_pointer_buttons_clicks_and_wheel() {
    ui(|| {
        seen().clear();
        let canvas = create("Canvas");
        let pressed = ferro_subscribe(canvas, event_id("PointerPressed"), Some(pointer_fields), 0);
        let wheel = ferro_subscribe(canvas, event_id("PointerWheelChanged"), Some(pointer_fields), 0);
        assert!(pressed > 0 && wheel > 0, "{}", last_error());
        let root = pointer_root(canvas);
        let pointer = Pointer::new(Pointer::get_next_free_id(), PointerType::Mouse, true);
        let args = PointerPressedEventArgs::new(
            object_of(canvas).expect("the canvas"),
            pointer.clone(),
            &root,
            Point::new(3.0, 4.0),
            7,
            PointerPointProperties::new(RawInputModifiers::RIGHT_MOUSE_BUTTON, PointerUpdateKind::RightButtonPressed),
            KeyModifiers::CONTROL,
            2,
        );
        interactive(canvas).raise_event(&args);
        let captured = pointer.captured().and_then(|element| handle_of(element.upcast()));
        assert_eq!(captured, Some(canvas), "the handler captured the pointer");
        // `handle_of` counted a reference.
        assert_eq!(ferro_release(canvas), FERRO_OK);
        pointer.capture(None);
        let wheel_args = PointerWheelEventArgs::new(
            object_of(canvas).expect("the canvas"),
            pointer,
            &root,
            Point::new(3.0, 4.0),
            9,
            PointerPointProperties::new(RawInputModifiers::NONE, PointerUpdateKind::Other),
            KeyModifiers::NONE,
            Vector::new(0.0, -3.0),
        );
        interactive(canvas).raise_event(&wheel_args);
        let (mouse, right, control) = (FERRO_POINTER_MOUSE, FERRO_BUTTON_RIGHT, FERRO_MODIFIER_CONTROL);
        let no_field = FERRO_NOT_SUPPORTED;
        assert_eq!(
            seen().as_slice(),
            [
                format!("{mouse} 1 {right} 2 {control} 7 NaN true true {no_field} 0"),
                format!("{mouse} 1 0 NaN 0 9 -3 true true {no_field} 0"),
            ]
        );
        assert_eq!(ferro_unsubscribe(pressed), FERRO_OK);
        assert_eq!(ferro_unsubscribe(wheel), FERRO_OK);
        assert_eq!(ferro_release(canvas), FERRO_OK);
    });
}

unsafe extern "C" fn tunnel(_token: i64, _sender: FerroHandle, _arg: i64) -> i64 {
    seen().push(format!("tunnel {}", ferro_event_value(FERRO_EVENT_ROUTE)));
    assert_eq!(ferro_event_set_handled(true), FERRO_OK);
    0
}

unsafe extern "C" fn bubble(token: i64, _sender: FerroHandle, _arg: i64) -> i64 {
    let source = ferro_event_source();
    seen().push(format!("bubble {token} {} {}", ferro_event_value(FERRO_EVENT_HANDLED), source as i64 == token));
    if source != 0 {
        assert_eq!(ferro_release(source), FERRO_OK);
    }
    0
}

#[test]
fn routes_the_handled_flag_and_the_source() {
    ui(|| {
        seen().clear();
        let panel = create("StackPanel");
        let child = create("Border");
        assert_eq!(ferro_add_child(panel, child), FERRO_OK);
        let event = event_id("PointerPressed");
        let tunnel = ferro_subscribe_routes(panel, event, FERRO_ROUTE_TUNNEL, false, Some(tunnel), 0);
        // On the child, a handler that does not see handled events; on the panel, one that does.
        let skipped = ferro_subscribe(child, event, Some(bubble), 1);
        let late = ferro_subscribe_routes(panel, event, FERRO_ROUTE_BUBBLE, true, Some(bubble), child as i64);
        assert!(tunnel > 0 && skipped > 0 && late > 0, "{}", last_error());
        assert_eq!(ferro_subscribe_routes(panel, event, 0, false, Some(bubble), 0), i64::from(FERRO_INVALID_ARGUMENT));
        let root = pointer_root(panel);
        let pointer = Pointer::new(Pointer::get_next_free_id(), PointerType::Touch, true);
        let args = PointerPressedEventArgs::new(
            object_of(child).expect("the child"),
            pointer,
            &root,
            Point::new(1.0, 1.0),
            1,
            PointerPointProperties::new(RawInputModifiers::LEFT_MOUSE_BUTTON, PointerUpdateKind::LeftButtonPressed),
            KeyModifiers::NONE,
            1,
        );
        interactive(child).raise_event(&args);
        assert_eq!(seen().as_slice(), [format!("tunnel {FERRO_ROUTE_TUNNEL}"), format!("bubble {child} 1 true")]);
        for subscription in [tunnel, skipped, late] {
            assert_eq!(ferro_unsubscribe(subscription), FERRO_OK);
        }
        assert_eq!(ferro_release(child), FERRO_OK);
        assert_eq!(ferro_release(panel), FERRO_OK);
    });
}

unsafe extern "C" fn class_input(_data: *mut c_void, _object: FerroHandle, kind: i32) -> FerroStatus {
    let caret = ferro_event_value(FERRO_EVENT_CARET);
    let detail = match kind {
        FERRO_INPUT_WHEEL => ferro_event_value(FERRO_EVENT_WHEEL_Y).to_string(),
        FERRO_INPUT_TEXT => format!("{} {}", text(), ferro_event_value(FERRO_EVENT_FROM_INPUT_METHOD)),
        FERRO_INPUT_COMPOSITION => format!("{} {caret}", text()),
        _ => String::new(),
    };
    seen().push(format!("{kind} {detail}"));
    1
}

#[test]
fn a_class_gets_wheel_text_and_composition_input() {
    ui(|| {
        seen().clear();
        let name = "CInputField";
        // SAFETY: a pointer and the length of a Rust string.
        let class = unsafe { ferro_class_register(name.as_ptr().cast(), name.len() as i64, FERRO_BASE_CONTROL) };
        assert!(class > 0, "{}", last_error());
        assert_eq!(ferro_class_on_input(class, Some(class_input)), FERRO_OK);
        assert_eq!(ferro_class_set_text_input(class, true), FERRO_OK);
        let field = ferro_create(class);
        let target = interactive(field);
        let root = pointer_root(field);
        let pointer = Pointer::new(Pointer::get_next_free_id(), PointerType::Mouse, true);
        let wheel = PointerWheelEventArgs::new(
            object_of(field).expect("the field"),
            pointer,
            &root,
            Point::new(1.0, 1.0),
            1,
            PointerPointProperties::new(RawInputModifiers::NONE, PointerUpdateKind::Other),
            KeyModifiers::NONE,
            Vector::new(0.0, 2.0),
        );
        target.raise_event(&wheel);
        assert!(wheel.as_routed_event_args().handled(), "a status of 1 handles the event");
        let mut typed = TextInputEventArgs::new();
        typed.text = Some("ż".to_owned());
        typed.set_routed_event(Some(InputElement::text_input_event()));
        target.raise_event(&typed);

        // The input method asks the focused element for its client and composes through it.
        let requested = TextInputMethodClientRequestedEventArgs::new();
        requested.set_routed_event(Some(InputElement::text_input_method_client_requested_event()));
        target.raise_event(&requested);
        let client = requested.client().expect("the class gives a client");
        assert!(client.supports_preedit());
        client.set_preedit_text_with_cursor(Some("にほ"), Some(1));
        client.set_preedit_text_with_cursor(None, None);
        assert_eq!(ferro_text_input_set_caret(field, 4.0, 0.0, 1.0, 12.0), FERRO_OK);
        assert_eq!(client.cursor_rectangle(), ferroui_base::Rect::new(4.0, 0.0, 1.0, 12.0));
        assert_eq!(
            seen().as_slice(),
            [
                format!("{FERRO_INPUT_WHEEL} 2"),
                format!("{FERRO_INPUT_TEXT} ż 0"),
                format!("{FERRO_INPUT_COMPOSITION} にほ 3"),
                format!("{FERRO_INPUT_COMPOSITION}  -1"),
            ]
        );
        let button = create("Button");
        assert_eq!(ferro_text_input_set_caret(button, 0.0, 0.0, 1.0, 1.0), FERRO_TYPE_MISMATCH);
        drop((target, root, client));
        assert_eq!(ferro_release(button), FERRO_OK);
        assert_eq!(ferro_release(field), FERRO_OK);
    });
}

#[test]
fn input_calls_are_checked() {
    ui(|| {
        assert!(ferro_event_value(FERRO_EVENT_KEY).is_nan());
        assert_eq!(ferro_last_error_code(), FERRO_INVALID_STATE);
        assert!(ferro_event_text().is_null());
        assert_eq!(ferro_event_set_handled(true), FERRO_INVALID_STATE);
        assert_eq!(ferro_event_source(), 0);
        assert_eq!(ferro_event_capture(0), FERRO_INVALID_STATE);
        let text_box = create("TextBox");
        // Not in a window: nothing to move the focus in.
        assert_eq!(ferro_focus_move(text_box, FERRO_NAVIGATE_DOWN), FERRO_INVALID_STATE);
        assert_eq!(ferro_focus_move(text_box, 42), FERRO_INVALID_ARGUMENT);
        let row = create("RowDefinition");
        assert_eq!(ferro_focus_move(row, FERRO_NAVIGATE_NEXT), FERRO_TYPE_MISMATCH);
        assert_eq!(ferro_event_capture(row), FERRO_TYPE_MISMATCH);
        assert_eq!(ferro_focus_set_adorner(row, None, std::ptr::null_mut(), None), FERRO_TYPE_MISMATCH);
        for handle in [text_box, row] {
            assert_eq!(ferro_release(handle), FERRO_OK);
        }
    });
}

#[test]
fn custom_focus_adorner_sets_suppresses_clears_and_releases_user_data() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    unsafe extern "C" fn build_adorner(user_data: *mut c_void, control: FerroHandle) -> FerroHandle {
        assert!(control != 0, "control handle passed to build_adorner");
        // SAFETY: points to an `AtomicUsize` owned by this test until `release_adorner` runs.
        let calls = unsafe { &*(user_data as *const AtomicUsize) };
        calls.fetch_add(1, Ordering::SeqCst);
        let border = create("Border");
        set_str(border, "CornerRadius", "8");
        set_str(border, "BorderThickness", "2");
        set_str(border, "BorderBrush", "#FFFF00FF");
        border
    }

    unsafe extern "C" fn release_adorner(user_data: *mut c_void) {
        // SAFETY: points to an `AtomicUsize` tracking releases.
        let released = unsafe { &*(user_data as *const AtomicUsize) };
        released.fetch_add(1, Ordering::SeqCst);
    }

    ui(|| {
        let name = c"FocusAdornerCustomControl";
        // SAFETY: NUL-terminated class name.
        let class_id = unsafe { ferro_class_register(name.as_ptr(), -1, FERRO_BASE_CONTROL) };
        assert!(class_id > 0, "{}", last_error());
        let control = ferro_create(class_id);
        assert!(control != 0, "{}", last_error());

        let build_calls = AtomicUsize::new(0);
        let releases = AtomicUsize::new(0);

        // Install a custom focus adorner callback on the C-registered control.
        assert_eq!(
            ferro_focus_set_adorner(
                control,
                Some(build_adorner),
                (&raw const build_calls).cast_mut().cast(),
                Some(release_adorner),
            ),
            FERRO_OK
        );
        let rust_control = object_of(control).and_then(|o| o.cast::<ferroui_controls::Control>()).expect("Control");
        let template = rust_control.focus_adorner().expect("custom focus adorner template installed");
        let built = template.build_typed().expect("callback builds adorner Border");
        assert_eq!(built.get_type().name(), "Border");
        assert_eq!(build_calls.load(Ordering::SeqCst), 1);
        drop(template);
        drop(built);

        // Suppressing with NULL replaces the previous template (releasing its user data) and
        // immediately releases the new NULL-callback user data.
        assert_eq!(
            ferro_focus_set_adorner(control, None, (&raw const releases).cast_mut().cast(), Some(release_adorner)),
            FERRO_OK
        );
        assert!(rust_control.focus_adorner().is_none(), "NULL suppresses the focus adorner");
        assert_eq!(releases.load(Ordering::SeqCst), 1, "NULL call releases its user_data");
        // Previous template's user_data was `build_calls`, incremented once by `release_adorner`.
        assert_eq!(build_calls.load(Ordering::SeqCst), 2, "replaced template released its user_data");

        // Error path (non-Control handle) still invokes `release(user_data)`.
        let row = create("RowDefinition");
        assert_eq!(
            ferro_focus_set_adorner(row, Some(build_adorner), (&raw const releases).cast_mut().cast(), Some(release_adorner)),
            FERRO_TYPE_MISMATCH
        );
        assert_eq!(releases.load(Ordering::SeqCst), 2, "error path releases user_data");

        // Clearing `FocusAdorner` restores default (unset) state.
        assert_eq!(ferro_clear(control, property_id("FocusAdorner")), FERRO_OK);
        assert!(!rust_control.is_set(ferroui_controls::Control::focus_adorner_property().as_property()));

        drop(rust_control);
        assert_eq!(ferro_release(row), FERRO_OK);
        assert_eq!(ferro_release(control), FERRO_OK);
    });
}
