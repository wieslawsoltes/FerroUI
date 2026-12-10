//! Tagged values and batches of property values (#2110): `FerroValue`, `ferro_set_values`,
//! `ferro_get_values`, the one-value forms and the values of an event.

use super::support::*;
use crate::*;
use ferroui_base::input::{InputElement, Key, KeyEventArgs, KeyModifiers, Pointer, PointerPointProperties};
use ferroui_base::input::{PointerPressedEventArgs, PointerType, PointerUpdateKind, RawInputModifiers};
use ferroui_base::interactivity::Interactive;
use ferroui_base::{Point, Visual};
use std::ffi::CStr;
use std::sync::Mutex;

fn record(object: FerroHandle, property: &str, value: FerroValue) -> FerroValueRecord {
    FerroValueRecord { object, property: property_id(property), value, status: 1, reserved: 0 }
}

fn integer(kind: i32, integer: i64) -> FerroValue {
    FerroValue { kind, reserved: 0, data: FerroValueData { integer } }
}

fn number(number: f64) -> FerroValue {
    FerroValue { kind: FERRO_VALUE_F64, reserved: 0, data: FerroValueData { number } }
}

fn text(text: &'static str) -> FerroValue {
    let text = FerroStr { data: text.as_ptr().cast(), length: text.len() as i64 };
    FerroValue { kind: FERRO_VALUE_TEXT, reserved: 0, data: FerroValueData { text } }
}

fn handle(handle: FerroHandle) -> FerroValue {
    FerroValue { kind: FERRO_VALUE_HANDLE, reserved: 0, data: FerroValueData { handle } }
}

fn thickness(left: f64, top: f64, right: f64, bottom: f64) -> FerroValue {
    let thickness = FerroThickness { left, top, right, bottom };
    FerroValue { kind: FERRO_VALUE_THICKNESS, reserved: 0, data: FerroValueData { thickness } }
}

fn kind(kind: i32) -> FerroValue {
    FerroValue { kind, ..FerroValue::NULL }
}

/// The text of a value the library wrote.
fn text_of(value: &FerroValue) -> String {
    assert_eq!(value.kind, FERRO_VALUE_TEXT);
    // SAFETY: the kind names the member; text of the library is NUL-terminated.
    let text = unsafe { value.data.text };
    let bytes = unsafe { std::slice::from_raw_parts(text.data.cast::<u8>(), text.length as usize) };
    // SAFETY: the library writes a NUL after the text.
    assert_eq!(unsafe { *text.data.add(text.length as usize) }, 0);
    String::from_utf8(bytes.to_vec()).expect("UTF-8")
}

fn set(records: &mut [FerroValueRecord]) -> i64 {
    // SAFETY: a slice of records.
    unsafe { ferro_set_values(records.as_mut_ptr(), records.len() as i64) }
}

fn get(records: &mut [FerroValueRecord]) -> i64 {
    // SAFETY: a slice of records.
    unsafe { ferro_get_values(records.as_mut_ptr(), records.len() as i64) }
}

#[test]
fn the_layout_of_a_value_is_the_documented_one() {
    assert_eq!(std::mem::size_of::<FerroValue>(), 40);
    assert_eq!(std::mem::offset_of!(FerroValue, data), 8);
    assert_eq!(std::mem::size_of::<FerroValueRecord>(), 64);
    assert_eq!(std::mem::offset_of!(FerroValueRecord, value), 16);
    assert_eq!(std::mem::offset_of!(FerroValueRecord, status), 56);
    assert_eq!(std::mem::size_of::<FerroValueData>(), 32);
}

#[test]
fn a_batch_writes_every_kind_and_reads_it_back() {
    ui(|| {
        let block = create("TextBlock");
        let panel = create("StackPanel");
        let mut records = [
            record(block, "Text", text("Batched")),
            record(block, "FontSize", number(21.0)),
            record(block, "Margin", thickness(1.0, 2.0, 3.0, 4.0)),
            record(block, "Background", integer(FERRO_VALUE_COLOR, 0xFF33_6699)),
            record(block, "IsEnabled", integer(FERRO_VALUE_BOOL, 0)),
            record(block, "Grid.Row", integer(FERRO_VALUE_I64, 3)),
            record(panel, "Orientation", integer(FERRO_VALUE_ENUM, 0)),
            record(panel, "Spacing", number(6.0)),
        ];
        assert_eq!(set(&mut records), 0, "{}", last_error());
        assert!(records.iter().all(|record| record.status == FERRO_OK));
        assert_eq!(get_str(block, "Text").as_deref(), Ok("Batched"));
        assert_eq!(get_f64(block, "FontSize"), Ok(21.0));
        assert_eq!(get_bool(block, "IsEnabled"), Ok(false));
        assert_eq!(get_i64(block, "Grid.Row"), Ok(3));
        assert_eq!(get_i64(panel, "Orientation"), Ok(0));

        // Read back in the kinds of the properties.
        let mut reads: Vec<FerroValueRecord> =
            records.iter().map(|written| FerroValueRecord { value: FerroValue::NULL, ..*written }).collect();
        assert_eq!(get(&mut reads), 0, "{}", last_error());
        assert_eq!(text_of(&reads[0].value), "Batched");
        assert_eq!(reads[1].value.kind, FERRO_VALUE_F64);
        // SAFETY (the reads of the members below): each kind is checked first.
        assert_eq!(unsafe { reads[1].value.data.number }, 21.0);
        assert_eq!(reads[2].value.kind, FERRO_VALUE_THICKNESS);
        assert_eq!(
            unsafe { reads[2].value.data.thickness },
            FerroThickness { left: 1.0, top: 2.0, right: 3.0, bottom: 4.0 }
        );
        assert_eq!(reads[3].value.kind, FERRO_VALUE_COLOR, "a solid brush reads as its colour");
        assert_eq!(unsafe { reads[3].value.data.integer }, 0xFF33_6699);
        assert_eq!(reads[4].value.kind, FERRO_VALUE_BOOL);
        assert_eq!(unsafe { reads[4].value.data.integer }, 0);
        assert_eq!(reads[5].value.kind, FERRO_VALUE_I64);
        assert_eq!(unsafe { reads[5].value.data.integer }, 3);
        assert_eq!(reads[6].value.kind, FERRO_VALUE_ENUM);
        assert_eq!(unsafe { reads[6].value.data.integer }, 0);
        assert_eq!(reads[7].value.kind, FERRO_VALUE_F64);

        // An enumeration asked for as text is the name of its member, a number as text is not.
        let mut as_text =
            [record(panel, "Orientation", kind(FERRO_VALUE_TEXT)), record(block, "FontSize", kind(FERRO_VALUE_TEXT))];
        assert_eq!(get(&mut as_text), 1);
        assert_eq!(text_of(&as_text[0].value), "Horizontal");
        assert_eq!(as_text[1].status, FERRO_TYPE_MISMATCH);
        for object in [block, panel] {
            assert_eq!(ferro_release(object), FERRO_OK);
        }
    });
}

#[test]
fn a_failed_record_does_not_stop_the_others() {
    ui(|| {
        let block = create("TextBlock");
        let released = create("TextBlock");
        assert_eq!(ferro_release(released), FERRO_OK);
        let mut records = [
            record(block, "FontSize", number(15.0)),
            record(released, "FontSize", number(15.0)),
            FerroValueRecord { property: property_id("NoSuchProperty"), ..record(block, "Text", text("x")) },
            record(block, "Grid.Row", integer(FERRO_VALUE_I64, -1)),
            record(block, "Text", integer(FERRO_VALUE_BUFFER, 0)),
            record(block, "Text", integer(99, 0)),
            record(block, "Text", text("after the failures")),
        ];
        assert_eq!(set(&mut records), 5);
        let statuses: Vec<FerroStatus> = records.iter().map(|record| record.status).collect();
        assert_eq!(
            statuses,
            [
                FERRO_OK,
                FERRO_BAD_HANDLE,
                FERRO_NOT_FOUND,
                FERRO_INVALID_VALUE,
                FERRO_TYPE_MISMATCH,
                FERRO_INVALID_ARGUMENT,
                FERRO_OK
            ]
        );
        assert_eq!(ferro_last_error_code(), FERRO_INVALID_ARGUMENT, "the last failure is the error of the thread");
        assert_eq!(get_f64(block, "FontSize"), Ok(15.0));
        assert_eq!(get_str(block, "Text").as_deref(), Ok("after the failures"));
        assert_eq!(ferro_release(block), FERRO_OK);
    });
}

#[test]
fn null_unset_and_handles_are_values_too() {
    ui(|| {
        let button = create("Button");
        let child = create("TextBlock");
        let mut records = [record(button, "Content", handle(child)), record(button, "FontSize", number(30.0))];
        assert_eq!(set(&mut records), 0, "{}", last_error());
        let mut read = [record(button, "Content", FerroValue::NULL)];
        assert_eq!(get(&mut read), 0, "{}", last_error());
        assert_eq!(read[0].value.kind, FERRO_VALUE_HANDLE);
        // SAFETY: the kind is checked.
        assert_eq!(unsafe { read[0].value.data.handle }, child, "the handle the object has, with one more reference");
        assert_eq!(ferro_release(child), FERRO_OK);
        // Null and unset.
        let mut records =
            [record(button, "Content", FerroValue::NULL), record(button, "FontSize", kind(FERRO_VALUE_UNSET))];
        assert_eq!(set(&mut records), 0, "{}", last_error());
        assert_eq!(get_handle(button, "Content"), Ok(0));
        assert_ne!(get_f64(button, "FontSize"), Ok(30.0), "the local value is cleared");
        let mut read = [record(button, "Content", FerroValue::NULL)];
        assert_eq!(get(&mut read), 0);
        assert_eq!(read[0].value.kind, FERRO_VALUE_NULL);
        assert_eq!(ferro_release(child), FERRO_OK);
        assert_eq!(ferro_release(button), FERRO_OK);
    });
}

#[test]
fn the_texts_of_a_read_stay_until_the_next_read() {
    ui(|| {
        let first = create("TextBlock");
        let second = create("TextBlock");
        assert_eq!(set_str(first, "Text", "first"), FERRO_OK);
        assert_eq!(set_str(second, "Text", "second, longer"), FERRO_OK);
        let mut reads = [record(first, "Text", FerroValue::NULL), record(second, "Text", kind(FERRO_VALUE_TEXT))];
        assert_eq!(get(&mut reads), 0);
        assert_eq!(text_of(&reads[0].value), "first");
        assert_eq!(text_of(&reads[1].value), "second, longer");
        // One value: the same rules.
        let mut value = FerroValue::NULL;
        // SAFETY: a pointer to a local.
        assert_eq!(unsafe { ferro_get_value(first, property_id("Text"), FERRO_VALUE_NULL, &mut value) }, FERRO_OK);
        assert_eq!(text_of(&value), "first");
        // SAFETY: a value with borrowed text.
        assert_eq!(unsafe { ferro_set_value(second, property_id("Text"), &text("one value")) }, FERRO_OK);
        assert_eq!(get_str(second, "Text").as_deref(), Ok("one value"));
        // SAFETY: NULL pointers are refused.
        unsafe {
            assert_eq!(ferro_set_value(second, property_id("Text"), std::ptr::null()), FERRO_NULL_POINTER);
            assert_eq!(ferro_get_value(second, property_id("Text"), 0, std::ptr::null_mut()), FERRO_NULL_POINTER);
        }
        for object in [first, second] {
            assert_eq!(ferro_release(object), FERRO_OK);
        }
    });
}

#[test]
fn the_arguments_of_a_batch_are_checked() {
    ui(|| {
        // SAFETY: NULL with a count of 0 is an empty batch; the others are refused.
        unsafe {
            assert_eq!(ferro_set_values(std::ptr::null_mut(), 0), 0);
            assert_eq!(ferro_get_values(std::ptr::null_mut(), 0), 0);
            assert_eq!(ferro_set_values(std::ptr::null_mut(), 1), i64::from(FERRO_NULL_POINTER));
            assert_eq!(ferro_get_values(std::ptr::null_mut(), -1), i64::from(FERRO_INVALID_ARGUMENT));
        }
    });
    let block = ui(|| create("TextBlock"));
    // Off the UI thread the call fails as a whole, and no record is written.
    let mut records = [record(block, "FontSize", number(12.0))];
    assert_eq!(set(&mut records), i64::from(FERRO_WRONG_THREAD));
    assert_eq!(records[0].status, 1);
    ui(move || assert_eq!(ferro_release(block), FERRO_OK));
}

/// What the handlers of the value tests saw.
static SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn seen() -> std::sync::MutexGuard<'static, Vec<String>> {
    SEEN.lock().unwrap_or_else(|error| error.into_inner())
}

fn describe(value: &FerroValue) -> String {
    // SAFETY: each kind reads its member.
    unsafe {
        match value.kind {
            FERRO_VALUE_NULL => "null".to_string(),
            FERRO_VALUE_TEXT => format!("text {}", text_of(value)),
            FERRO_VALUE_POINT => format!("point {} {}", value.data.point.x, value.data.point.y),
            FERRO_VALUE_I64 => format!("i64 {}", value.data.integer),
            FERRO_VALUE_ENUM => format!("enum {}", value.data.integer),
            FERRO_VALUE_F64 => format!("f64 {}", value.data.number),
            kind => format!("kind {kind}"),
        }
    }
}

unsafe extern "C" fn on_values(token: i64, sender: FerroHandle, args: *const FerroValue, count: i64) -> i64 {
    // SAFETY: `count` values, borrowed for the call.
    let args = unsafe { std::slice::from_raw_parts(args, count as usize) };
    let described: Vec<String> = args.iter().map(describe).collect();
    // The position of a pointer event is the one `ferro_event_x` gives relative to the sender.
    let position = if args.len() > 1 && args[1].kind == FERRO_VALUE_POINT {
        format!(" (event_x {} {})", ferro_event_x(sender), ferro_event_y(sender))
    } else {
        String::new()
    };
    seen().push(format!("{token} {} {}{position}", sender != 0, described.join(", ")));
    0
}

fn interactive(handle: FerroHandle) -> ferroui_base::Ref<Interactive> {
    object_of(handle).and_then(|object| object.cast::<Interactive>()).expect("an interactive")
}

#[test]
fn a_handler_receives_the_values_of_the_event() {
    // What the handlers saw is compared on the thread of the test, where a failure is reported.
    let seen_by_handlers = ui(|| {
        seen().clear();
        let button = create("Button");
        assert_eq!(set_str(button, "Content", "Click me"), FERRO_OK);
        let click = ferro_subscribe_values(button, event_id("Click"), property_id("Content"), Some(on_values), 7);
        assert!(click > 0, "{}", last_error());
        assert_eq!(ferro_raise(button, event_id("Click")), FERRO_OK);

        let canvas = create("Canvas");
        let press = ferro_subscribe_values(canvas, event_id("PointerPressed"), 0, Some(on_values), 8);
        assert!(press > 0, "{}", last_error());
        let root: ferroui_base::Ref<Visual> = object_of(canvas).and_then(|o| o.cast::<Visual>()).expect("a visual");
        let pointer = Pointer::new(Pointer::get_next_free_id(), PointerType::Mouse, true);
        let args = PointerPressedEventArgs::new(
            object_of(canvas).expect("the canvas"),
            pointer,
            &root,
            Point::new(30.5, 40.0),
            1,
            PointerPointProperties::new(RawInputModifiers::RIGHT_MOUSE_BUTTON, PointerUpdateKind::RightButtonPressed),
            KeyModifiers::SHIFT,
            1,
        );
        interactive(canvas).raise_event(&args);

        let text_box = create("TextBox");
        let key = ferro_subscribe_values(text_box, event_id("KeyDown"), property_id("Text"), Some(on_values), 9);
        assert!(key > 0, "{}", last_error());
        assert_eq!(set_str(text_box, "Text", "typed"), FERRO_OK);
        let mut args = KeyEventArgs::new();
        args.key = Key::Enter;
        args.set_routed_event(Some(&InputElement::key_down_event()));
        interactive(text_box).raise_event(&args);

        for subscription in [click, press, key] {
            assert_eq!(ferro_unsubscribe(subscription), FERRO_OK);
        }
        assert_eq!(ferro_subscribe_values(button, event_id("Click"), 0, None, 0), i64::from(FERRO_NULL_POINTER));
        for object in [button, canvas, text_box] {
            assert_eq!(ferro_release(object), FERRO_OK);
        }
        seen().clone()
    });
    assert_eq!(seen_by_handlers.len(), 3, "{seen_by_handlers:?}");
    assert_eq!(seen_by_handlers[0], "7 true text Click me");
    let pointer = &seen_by_handlers[1];
    assert!(pointer.starts_with("8 true null, point "), "{pointer}");
    assert!(pointer.contains(", i64 2, i64 4 (event_x "), "the button and Shift: {pointer}");
    let (point, event) = pointer.split_once(" (event_x ").expect("the position from ferro_event_x");
    let point = point.trim_start_matches("8 true null, point ").split(", ").next().expect("the point");
    assert_eq!(format!("{})", point), event, "the position is the one relative to the sender");
    assert_eq!(seen_by_handlers[2], format!("9 true text typed, enum {}, i64 0", Key::Enter as i64));
}

#[test]
fn text_of_a_value_is_nul_terminated() {
    ui(|| {
        let block = create("TextBlock");
        assert_eq!(set_str(block, "Text", "terminated"), FERRO_OK);
        let mut value = FerroValue::NULL;
        // SAFETY: a pointer to a local.
        assert_eq!(unsafe { ferro_get_value(block, property_id("Text"), FERRO_VALUE_TEXT, &mut value) }, FERRO_OK);
        // SAFETY: the kind is checked and the text is NUL-terminated.
        let text = unsafe { CStr::from_ptr(value.data.text.data) };
        assert_eq!(text.to_str(), Ok("terminated"));
        assert_eq!(ferro_release(block), FERRO_OK);
    });
}
