//! The headless API of the C ABI end to end (docs/c-abi.md, section 37; #2042), through the
//! exported functions as a language calls them.
//!
//! The application is set up once per process (`ferro_headless_init`) and its thread is the UI
//! thread, so the scenarios run in order in one `main` (`harness = false`), each with windows of
//! its own. `cargo test -p ferroui-capi --test headless`.

use ferroui_base::input::{Key, PhysicalKey};
use ferroui_capi::*;
use std::ffi::c_char;
use std::sync::atomic::{AtomicI64, Ordering};

fn text_arg(text: &str) -> (*const c_char, i64) {
    (text.as_ptr().cast(), text.len() as i64)
}

fn type_id(name: &str) -> i64 {
    let (text, length) = text_arg(name);
    // SAFETY: a pointer and the length of a Rust string.
    let id = unsafe { ferro_type_id(text, length) };
    assert!(id > 0, "the type {name}: {}", last_error());
    id
}

fn property(name: &str) -> i64 {
    let (text, length) = text_arg(name);
    // SAFETY: a pointer and the length of a Rust string.
    let id = unsafe { ferro_property_id(text, length) };
    assert!(id > 0, "the property {name}: {}", last_error());
    id
}

fn event(name: &str) -> i64 {
    let (text, length) = text_arg(name);
    // SAFETY: a pointer and the length of a Rust string.
    let id = unsafe { ferro_event_id(text, length) };
    assert!(id > 0, "the event {name}: {}", last_error());
    id
}

fn last_error() -> String {
    // SAFETY: `ferro_last_error` returns a NUL-terminated string.
    unsafe { std::ffi::CStr::from_ptr(ferro_last_error()) }.to_string_lossy().into_owned()
}

fn create(name: &str) -> FerroHandle {
    let handle = ferro_create(type_id(name));
    assert_ne!(handle, 0, "ferro_create({name}): {}", last_error());
    handle
}

fn set_str(object: FerroHandle, name: &str, value: &str) {
    let (text, length) = text_arg(value);
    // SAFETY: a pointer and the length of a Rust string.
    let status = unsafe { ferro_set_str(object, property(name), text, length) };
    assert_eq!(status, FERRO_OK, "{name} = {value}: {}", last_error());
}

fn set_f64(object: FerroHandle, name: &str, value: f64) {
    assert_eq!(ferro_set_f64(object, property(name), value), FERRO_OK, "{name}: {}", last_error());
}

fn get_str(object: FerroHandle, name: &str) -> String {
    let mut buffer = vec![0u8; 256];
    let mut length = 0i64;
    // SAFETY: the buffer and its capacity, and a pointer to an `int64_t`.
    let status =
        unsafe { ferro_get_str(object, property(name), buffer.as_mut_ptr().cast(), buffer.len() as i64, &mut length) };
    assert_eq!(status, FERRO_OK, "{name}: {}", last_error());
    String::from_utf8(buffer[..length as usize].to_vec()).unwrap()
}

fn ok(status: FerroStatus, what: &str) {
    assert_eq!(status, FERRO_OK, "{what}: {}", last_error());
}

/// A window of `width` by `height` units with `content`, shown and rendered once.
fn window(content: FerroHandle, width: f64, height: f64) -> FerroHandle {
    let window = create("Window");
    ok(ferro_set_handle(window, property("Content"), content), "Content");
    ok(ferro_show(window), "ferro_show");
    ok(ferro_headless_resize(window, width, height, 1.0), "ferro_headless_resize");
    assert!(ferro_headless_render(window) >= 1, "the first frame: {}", last_error());
    window
}

fn lock(object: FerroHandle) -> (i64, FerroBuffer) {
    let mut buffer = FerroBuffer {
        layout: 0,
        format: 0,
        alpha: 0,
        width: 0,
        height: 0,
        stride: 0,
        data: std::ptr::null_mut(),
        length: 0,
        generation: 0,
    };
    // SAFETY: a pointer to a `FerroBuffer`.
    let lock = unsafe { ferro_buffer_lock(object, FERRO_BUFFER_READ, &mut buffer) };
    assert!(lock > 0, "ferro_buffer_lock: {}", last_error());
    (lock, buffer)
}

fn compare(actual: FerroHandle, expected: FerroHandle, tolerance: i32) -> i64 {
    // SAFETY: no diff is asked for.
    unsafe { ferro_headless_compare(actual, expected, tolerance, std::ptr::null_mut()) }
}

fn png(object: FerroHandle) -> Vec<u8> {
    let mut length = 0i64;
    // SAFETY: a NULL buffer with a capacity of 0 asks for the length.
    let status = unsafe { ferro_headless_png_encode(object, std::ptr::null_mut(), 0, &mut length) };
    assert_eq!(status, FERRO_BUFFER_TOO_SMALL, "the length of the PNG: {}", last_error());
    let mut bytes = vec![0u8; length as usize];
    // SAFETY: the buffer has `length` bytes.
    ok(
        unsafe { ferro_headless_png_encode(object, bytes.as_mut_ptr(), length, &mut length) },
        "ferro_headless_png_encode",
    );
    bytes
}

fn accessibility(window: FerroHandle) -> String {
    let mut length = 0i64;
    // SAFETY: a NULL buffer with a capacity of 0 asks for the length.
    unsafe { ferro_headless_accessibility(window, std::ptr::null_mut(), 0, &mut length) };
    let mut buffer = vec![0u8; length as usize + 1];
    // SAFETY: the buffer has `length + 1` bytes.
    ok(
        unsafe { ferro_headless_accessibility(window, buffer.as_mut_ptr().cast(), buffer.len() as i64, &mut length) },
        "ferro_headless_accessibility",
    );
    String::from_utf8(buffer[..length as usize].to_vec()).unwrap()
}

/// The clicks of the button of the input scenario.
static CLICKS: AtomicI64 = AtomicI64::new(0);

unsafe extern "C" fn clicked(_token: i64, _sender: FerroHandle, _arg: i64) -> i64 {
    CLICKS.fetch_add(1, Ordering::Relaxed);
    0
}

fn the_setup_is_once_and_checked() {
    assert_eq!(ferro_headless_init(7, 0), FERRO_INVALID_ARGUMENT);
    assert_eq!(ferro_headless_init(FERRO_THEME_LIGHT, 1 << 33), FERRO_INVALID_ARGUMENT);
    ok(ferro_headless_init(FERRO_THEME_LIGHT, 0), "ferro_headless_init");
    assert_eq!(ferro_headless_init(FERRO_THEME_LIGHT, 0), FERRO_INVALID_STATE);
    assert_eq!(ferro_headless_time(), 0.0);
}

fn a_frame_is_shared_read_only_and_numbered() {
    let text = create("TextBlock");
    set_str(text, "Text", "Frames");
    let window = window(text, 160.0, 90.0);

    let (token, buffer) = lock(window);
    assert_eq!((buffer.width, buffer.height), (160, 90));
    assert_eq!(buffer.layout, FERRO_BUFFER_LAYOUT);
    assert!(buffer.stride >= 160 * 4);
    assert!(buffer.format == FERRO_PIXEL_BGRA8888 || buffer.format == FERRO_PIXEL_RGBA8888);
    let number = buffer.generation;
    assert!(number >= 1);
    assert_eq!(ferro_buffer_generation(window), number as i64);
    ok(ferro_buffer_release(token), "ferro_buffer_release");

    // Read only.
    let mut ignored = std::mem::MaybeUninit::<FerroBuffer>::uninit();
    // SAFETY: a pointer to a `FerroBuffer`.
    assert_eq!(
        unsafe { ferro_buffer_lock(window, FERRO_BUFFER_WRITE, ignored.as_mut_ptr()) },
        FERRO_NOT_SUPPORTED as i64
    );

    // Nothing changed: the frame is the same; a change renders a new one.
    assert_eq!(ferro_headless_render(window) as u64, number);
    set_str(text, "Text", "Frames changed");
    assert!(ferro_headless_render(window) as u64 > number);
    ok(ferro_close(window), "ferro_close");
}

fn the_same_state_gives_the_same_pixels_and_png() {
    let text = create("TextBlock");
    set_str(text, "Text", "The same pixels");
    let first = window(text, 200.0, 60.0);
    let other = create("TextBlock");
    set_str(other, "Text", "The same pixels");
    let second = window(other, 200.0, 60.0);

    assert_eq!(compare(first, second, 0), 0, "two windows of the same content: {}", last_error());
    assert_eq!(png(first), png(second));

    // A PNG read back compares equal to the frame it was written from.
    let path = std::env::temp_dir().join(format!("ferroui-headless-{}.png", std::process::id()));
    let path = path.to_str().unwrap().to_string();
    let (text_ptr, length) = text_arg(&path);
    // SAFETY: a pointer and the length of a Rust string.
    ok(unsafe { ferro_headless_png_write(first, text_ptr, length) }, "ferro_headless_png_write");
    // SAFETY: as above.
    let golden = unsafe { ferro_headless_png_read(text_ptr, length) };
    assert_ne!(golden, 0, "ferro_headless_png_read: {}", last_error());
    assert_eq!(compare(first, golden, 0), 0, "the PNG read back: {}", last_error());
    let _ = std::fs::remove_file(&path);

    // A change is counted, and the diff image has the size of the frame.
    set_str(other, "Text", "Other pixels");
    ferro_headless_render(second);
    let mut diff: FerroHandle = 0;
    // SAFETY: a pointer to a `FerroHandle`.
    let count = unsafe { ferro_headless_compare(first, second, 0, &mut diff) };
    assert!(count > 0, "a change is counted: {count} {}", last_error());
    assert_ne!(diff, 0);
    let (token, buffer) = lock(diff);
    assert_eq!((buffer.width, buffer.height), (200, 60));
    ok(ferro_buffer_release(token), "release the diff");
    assert!(compare(first, second, 255) == 0, "every difference is within 255");
    assert_eq!(compare(first, golden, 300), FERRO_INVALID_ARGUMENT as i64);
    for handle in [diff, golden] {
        ferro_release(handle);
    }
    ok(ferro_close(first), "close");
    ok(ferro_close(second), "close");
}

fn assert_focused(window: FerroHandle, expected: FerroHandle, reason: &str) {
    let mut focused = 0;
    // SAFETY: a pointer to a `FerroHandle`.
    ok(unsafe { ferro_headless_focused(window, &mut focused) }, "ferro_headless_focused");
    assert_eq!(focused, expected, "{reason}");
    ferro_release(focused);
}

fn pointer_touch_keys_and_text_reach_the_controls() {
    let panel = create("StackPanel");
    let button = create("Button");
    set_str(button, "Content", "Press");
    set_f64(button, "Width", 100.0);
    set_f64(button, "Height", 32.0);
    set_str(button, "HorizontalAlignment", "Left");
    let field = create("TextBox");
    set_f64(field, "Width", 160.0);
    set_str(field, "HorizontalAlignment", "Left");
    ok(ferro_add_child(panel, button), "add the button");
    ok(ferro_add_child(panel, field), "add the text box");
    let window = window(panel, 240.0, 120.0);
    assert!(ferro_subscribe(button, event("Click"), Some(clicked), 0) > 0, "{}", last_error());

    // The button is at the top left of the stack panel, 100 by 32 units.
    ok(ferro_headless_pointer(window, FERRO_HEADLESS_MOVE, 50.0, 16.0, 0, 0), "move");
    ok(ferro_headless_pointer(window, FERRO_HEADLESS_PRESS, 50.0, 16.0, FERRO_BUTTON_LEFT, 0), "press");
    ok(ferro_headless_pointer(window, FERRO_HEADLESS_RELEASE, 50.0, 16.0, FERRO_BUTTON_LEFT, 0), "release");
    assert_eq!(CLICKS.load(Ordering::Relaxed), 1, "the mouse clicks the button");

    ok(ferro_headless_touch(window, FERRO_HEADLESS_PRESS, 7, 40.0, 10.0, 0), "touch down");
    assert_eq!(ferro_headless_touch(window, FERRO_HEADLESS_PRESS, 7, 40.0, 10.0, 0), FERRO_INVALID_STATE);
    ok(ferro_headless_touch(window, FERRO_HEADLESS_RELEASE, 7, 40.0, 10.0, 0), "touch up");
    assert_eq!(ferro_headless_touch(window, FERRO_HEADLESS_MOVE, 7, 40.0, 10.0, 0), FERRO_NOT_FOUND);
    assert_eq!(CLICKS.load(Ordering::Relaxed), 2, "a tap clicks the button");

    // The text box gets the focus from a click, and typed text.
    ok(ferro_headless_pointer(window, FERRO_HEADLESS_PRESS, 20.0, 48.0, FERRO_BUTTON_LEFT, 0), "press the text box");
    ok(ferro_headless_pointer(window, FERRO_HEADLESS_RELEASE, 20.0, 48.0, FERRO_BUTTON_LEFT, 0), "release");
    assert_focused(window, field, "the text box has the focus");
    let (text, length) = text_arg("typed");
    // SAFETY: a pointer and the length of a Rust string.
    ok(unsafe { ferro_headless_text(window, text, length) }, "ferro_headless_text");
    assert_eq!(get_str(field, "Text"), "typed");

    // Shift+Tab moves the focus back to the button; a gamepad key arrives with its device.
    let tab = i64::from(Key::Tab.value());
    let physical_tab = i64::from(PhysicalKey::Tab.value());
    ok(
        ferro_headless_key(
            window,
            FERRO_HEADLESS_PRESS,
            tab,
            physical_tab,
            FERRO_MODIFIER_SHIFT,
            FERRO_KEY_DEVICE_KEYBOARD,
        ),
        "Shift+Tab",
    );
    ok(
        ferro_headless_key(
            window,
            FERRO_HEADLESS_RELEASE,
            tab,
            physical_tab,
            FERRO_MODIFIER_SHIFT,
            FERRO_KEY_DEVICE_KEYBOARD,
        ),
        "release",
    );
    assert_focused(window, button, "Shift+Tab focuses the button");
    let down = i64::from(Key::Down.value());
    ok(ferro_headless_key(window, FERRO_HEADLESS_PRESS, down, 0, 0, FERRO_KEY_DEVICE_GAMEPAD), "gamepad down");
    ok(ferro_headless_key(window, FERRO_HEADLESS_RELEASE, down, 0, 0, FERRO_KEY_DEVICE_GAMEPAD), "gamepad up");
    assert_eq!(ferro_headless_key(window, FERRO_HEADLESS_PRESS, down, 0, 0, 9), FERRO_INVALID_ARGUMENT);
    ok(ferro_headless_wheel(window, 20.0, 48.0, 0.0, -1.0, 0), "the wheel");
    assert_eq!(ferro_headless_pointer(window, 9, 0.0, 0.0, 0, 0), FERRO_INVALID_ARGUMENT);
    assert_eq!(
        ferro_headless_pointer(window, FERRO_HEADLESS_PRESS, 0.0, 0.0, FERRO_BUTTON_LEFT, 1 << 8),
        FERRO_INVALID_ARGUMENT
    );

    ok(ferro_focus_move(window, FERRO_NAVIGATE_LAST), "focus the last tab stop");
    assert_focused(window, field, "the text box is last");
    ok(ferro_focus_move(field, FERRO_NAVIGATE_FIRST), "focus the first tab stop from inside the window");
    assert_focused(window, button, "the button is first");
    ok(ferro_set_bool(field, property("IsEnabled"), false), "disable the text box");
    ok(ferro_focus_move(window, FERRO_NAVIGATE_LAST), "focus the last enabled tab stop");
    assert_focused(window, button, "the disabled text box is skipped");
    ok(ferro_set_bool(button, property("IsEnabled"), false), "disable the button");
    assert_eq!(ferro_focus_move(window, FERRO_NAVIGATE_FIRST), FERRO_INVALID_STATE);
    assert_eq!(ferro_focus_move(window, FERRO_NAVIGATE_LAST), FERRO_INVALID_STATE);
    ok(ferro_close(window), "close");
}

fn the_clock_moves_only_when_advanced() {
    let before = ferro_headless_time();
    ok(ferro_headless_advance(0.25), "ferro_headless_advance");
    assert_eq!(ferro_headless_time(), before + 0.25);
    assert_eq!(ferro_headless_advance(-1.0), FERRO_INVALID_ARGUMENT);
    assert_eq!(ferro_headless_advance(f64::NAN), FERRO_INVALID_ARGUMENT);
}

fn an_element_is_captured_alone() {
    let panel = create("StackPanel");
    let button = create("Button");
    set_str(button, "Content", "Alone");
    set_f64(button, "Width", 90.0);
    set_f64(button, "Height", 30.0);
    ok(ferro_add_child(panel, button), "add the button");
    let window = window(panel, 200.0, 100.0);
    let bitmap = ferro_headless_capture(button, 2.0);
    assert_ne!(bitmap, 0, "ferro_headless_capture: {}", last_error());
    let (token, buffer) = lock(bitmap);
    assert_eq!((buffer.width, buffer.height), (180, 60));
    ok(ferro_buffer_release(token), "release");
    assert_eq!(ferro_headless_capture(button, 0.0), 0);
    ferro_release(bitmap);
    ok(ferro_close(window), "close");
}

fn the_accessibility_tree_is_stable_json() {
    let panel = create("StackPanel");
    let button = create("Button");
    set_str(button, "Content", "Save");
    ok(ferro_add_child(panel, button), "add the button");
    let window = window(panel, 200.0, 100.0);
    let first = accessibility(window);
    assert!(first.starts_with("{\"role\":\"Window\""), "{first}");
    assert!(first.contains("{\"role\":\"Button\",\"name\":\"Save\""), "{first}");
    assert_eq!(first, accessibility(window), "two snapshots of the same state are the same");
    let mut small = [0u8; 4];
    let mut length = 0i64;
    // SAFETY: the buffer has 4 bytes.
    let status = unsafe { ferro_headless_accessibility(window, small.as_mut_ptr().cast(), 4, &mut length) };
    assert_eq!(status, FERRO_BUFFER_TOO_SMALL);
    assert_eq!(length as usize, first.len());
    ok(ferro_close(window), "close");
}

/// The directory of the golden images and snapshots (`samples/CApi/goldens`), or
/// `FERROUI_GOLDENS_DIR`.
fn goldens_dir() -> std::path::PathBuf {
    match std::env::var_os("FERROUI_GOLDENS_DIR") {
        Some(dir) => dir.into(),
        None => std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples/CApi/goldens"),
    }
}

/// Where a failed comparison writes what it rendered and the image of the differences
/// (`FERROUI_HEADLESS_OUT`, for the artefacts of continuous integration).
fn out_dir() -> std::path::PathBuf {
    let dir: std::path::PathBuf = match std::env::var_os("FERROUI_HEADLESS_OUT") {
        Some(dir) => dir.into(),
        None => std::env::temp_dir().join("ferroui-headless"),
    };
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_png(object: FerroHandle, path: &std::path::Path) {
    let path = path.to_str().unwrap();
    let (text, length) = text_arg(path);
    // SAFETY: a pointer and the length of a Rust string.
    ok(unsafe { ferro_headless_png_write(object, text, length) }, path);
}

/// Compares the frame of `window` and its accessibility tree with the goldens `name.png` and
/// `name.access.json`, exactly; with `FERROUI_UPDATE_GOLDENS=1` writes them instead.
fn check_golden(window: FerroHandle, name: &str) -> bool {
    let dir = goldens_dir();
    let image = dir.join(format!("{name}.png"));
    let snapshot = dir.join(format!("{name}.access.json"));
    let tree = accessibility(window);
    if std::env::var_os("FERROUI_UPDATE_GOLDENS").is_some_and(|value| value == "1") {
        std::fs::create_dir_all(&dir).unwrap();
        write_png(window, &image);
        std::fs::write(&snapshot, format!("{tree}\n")).unwrap();
        println!("golden {name}: written to {}", dir.display());
        return true;
    }
    let path = image.to_str().unwrap();
    let (text, length) = text_arg(path);
    // SAFETY: a pointer and the length of a Rust string.
    let golden = unsafe { ferro_headless_png_read(text, length) };
    assert_ne!(golden, 0, "the golden {path}: {} (FERROUI_UPDATE_GOLDENS=1 writes it)", last_error());
    let mut diff: FerroHandle = 0;
    // SAFETY: a pointer to a `FerroHandle`.
    let differing = unsafe { ferro_headless_compare(window, golden, 0, &mut diff) };
    ferro_release(golden);
    let expected_tree = std::fs::read_to_string(&snapshot).unwrap_or_default();
    let mut same = true;
    if differing != 0 {
        let out = out_dir();
        write_png(window, &out.join(format!("{name}.actual.png")));
        if diff != 0 {
            write_png(diff, &out.join(format!("{name}.diff.png")));
        }
        eprintln!("golden {name}: {differing} pixels differ ({}); written to {}", last_error(), out.display());
        same = false;
    }
    if diff != 0 {
        ferro_release(diff);
    }
    if expected_tree.trim_end() != tree {
        let out = out_dir();
        std::fs::write(out.join(format!("{name}.access.actual.json")), format!("{tree}\n")).unwrap();
        eprintln!("golden {name}: the accessibility tree differs; written to {}", out.display());
        same = false;
    }
    same
}

/// The scene `form` (also built by `samples/CApi/headless_test.c`, the C++ and the Python
/// samples, call for call): a title, a button, a check box and a text box in a stack panel.
fn form_scene() -> FerroHandle {
    let panel = create("StackPanel");
    set_str(panel, "Margin", "16");
    set_f64(panel, "Spacing", 8.0);
    let title = create("TextBlock");
    set_str(title, "Text", "Headless golden");
    set_f64(title, "FontSize", 20.0);
    ok(ferro_add_child(panel, title), "add the title");
    let button = create("Button");
    set_str(button, "Content", "OK");
    set_str(button, "HorizontalAlignment", "Left");
    ok(ferro_add_child(panel, button), "add the button");
    let check = create("CheckBox");
    set_str(check, "Content", "Option");
    ok(ferro_set_bool(check, property("IsChecked"), true), "IsChecked");
    ok(ferro_add_child(panel, check), "add the check box");
    let field = create("TextBox");
    set_str(field, "Text", "deterministic");
    set_f64(field, "Width", 200.0);
    set_str(field, "HorizontalAlignment", "Left");
    ok(ferro_add_child(panel, field), "add the text box");
    window(panel, 320.0, 200.0)
}

/// The scene `shapes`: a rounded border with a border brush and an ellipse with a stroke.
fn shapes_scene() -> FerroHandle {
    let panel = create("StackPanel");
    set_str(panel, "Orientation", "Horizontal");
    set_str(panel, "Margin", "20");
    set_f64(panel, "Spacing", 12.0);
    let border = create("Border");
    set_f64(border, "Width", 120.0);
    set_f64(border, "Height", 80.0);
    set_str(border, "CornerRadius", "12");
    set_str(border, "Background", "#3366CC");
    set_str(border, "BorderBrush", "#112244");
    set_str(border, "BorderThickness", "2");
    ok(ferro_add_child(panel, border), "add the border");
    let ellipse = create("Ellipse");
    set_f64(ellipse, "Width", 60.0);
    set_f64(ellipse, "Height", 60.0);
    set_str(ellipse, "Fill", "#E04040");
    set_str(ellipse, "Stroke", "#202020");
    set_f64(ellipse, "StrokeThickness", 3.0);
    ok(ferro_add_child(panel, ellipse), "add the ellipse");
    window(panel, 240.0, 120.0)
}

/// The golden scenes, before any other scenario moves the clock: the same pixels and trees on
/// every machine (the workflow runs this on macOS, Linux and Windows).
fn the_golden_scenes_match() {
    let mut matched = true;
    for (name, scene) in [("form", form_scene as fn() -> FerroHandle), ("shapes", shapes_scene)] {
        let window = scene();
        matched &= check_golden(window, name);
        ok(ferro_close(window), "close");
    }
    assert!(matched, "a golden scene differs (see above)");
}

/// `ferro_window_compare_frame` (#2368): compares a window's rendered frame directly against a
/// decoded reference image, returning exact counts, tight diff bounds, and an optional diff image.
fn window_compare_frame_reports_counts_bounds_and_diff_image() {
    let win = shapes_scene();
    let dir = std::env::temp_dir().join(format!("ferroui-compare-frame-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let ref_path = dir.join("shapes_ref.png");
    let ref_str = ref_path.to_str().expect("utf8 path");
    let (ptr, len) = text_arg(ref_str);
    // SAFETY: UTF-8 path and byte length.
    ok(unsafe { ferro_headless_png_write(win, ptr, len) }, "write reference png");
    // SAFETY: UTF-8 path and byte length.
    let reference = unsafe { ferro_headless_png_read(ptr, len) };
    assert!(reference != 0, "read reference png: {}", last_error());

    let mut differing = -1i64;
    let mut total = -1i64;
    let (mut bx, mut by, mut bw, mut bh) = (-1i32, -1i32, -1i32, -1i32);
    // SAFETY: valid writable pointers to scalars.
    ok(
        unsafe {
            ferro_window_compare_frame(
                win,
                reference,
                0,
                &mut differing,
                &mut total,
                &mut bx,
                &mut by,
                &mut bw,
                &mut bh,
                std::ptr::null_mut(),
            )
        },
        "compare identical frame",
    );
    assert_eq!(differing, 0, "identical frame must have 0 differing pixels");
    assert_eq!(total, 240 * 120, "total pixels must match 240x120 window");
    assert_eq!((bx, by, bw, bh), (0, 0, 0, 0));

    // Modify window content and compare again: expect non-zero diffs, tight bounds, and diff image.
    let mut content: FerroHandle = 0;
    // SAFETY: `content` is a valid writable out-parameter.
    ok(unsafe { ferro_get_handle(win, property("Content"), &mut content) }, "get content");
    assert!(content != 0);
    let new_border = create("Border");
    set_f64(new_border, "Width", 120.0);
    set_f64(new_border, "Height", 80.0);
    set_str(new_border, "Background", "#00FF00");
    ok(ferro_set_handle(win, property("Content"), new_border), "swap content");
    assert!(ferro_headless_render(win) > 0);

    let mut diff_image: FerroHandle = 0;
    // SAFETY: valid writable out-parameters.
    ok(
        unsafe {
            ferro_window_compare_frame(
                win,
                reference,
                0,
                &mut differing,
                &mut total,
                &mut bx,
                &mut by,
                &mut bw,
                &mut bh,
                &mut diff_image,
            )
        },
        "compare modified frame",
    );
    assert!(differing > 0, "modified frame must have differing pixels");
    assert_eq!(total, 240 * 120);
    assert!(bw > 0 && bh > 0, "diff bounds must be non-empty");
    assert!(diff_image != 0, "diff_image handle must be returned when requested");

    ok(ferro_release(diff_image), "release diff image");
    ok(ferro_release(new_border), "release new border");
    ok(ferro_release(content), "release old content");
    ok(ferro_release(reference), "release reference");
    ok(ferro_close(win), "close");
    let _ = std::fs::remove_dir_all(&dir);
}

fn count_magenta_pixels(window: FerroHandle) -> usize {
    ferro_headless_render(window);
    let (token, buffer) = lock(window);
    let mut count = 0usize;
    let stride = buffer.stride as usize;
    let width = buffer.width as usize;
    let height = buffer.height as usize;
    // SAFETY: `buffer.data` is valid for `height * stride` bytes while `token` is held.
    let bytes = unsafe { std::slice::from_raw_parts(buffer.data, height * stride) };
    for y in 0..height {
        let row = &bytes[y * stride..y * stride + width * 4];
        for px in row.as_chunks::<4>().0 {
            // Magenta (#FFFF00FF) has R=255, G=0, B=255 in both BGRA8888 and RGBA8888.
            if px[0] > 200 && px[1] < 60 && px[2] > 200 && px[3] > 200 {
                count += 1;
            }
        }
    }
    ok(ferro_buffer_release(token), "release frame buffer");
    count
}

fn custom_focus_adorner_paints_and_tracks_automation_focus() {
    unsafe extern "C" fn build_rounded_adorner(_user_data: *mut std::ffi::c_void, _control: FerroHandle) -> FerroHandle {
        let border = create("Border");
        set_str(border, "CornerRadius", "8");
        set_str(border, "BorderThickness", "3");
        set_str(border, "BorderBrush", "#FFFF00FF");
        ok(ferro_set_bool(border, property("IsHitTestVisible"), false), "adorner hit test");
        border
    }

    unsafe extern "C" fn custom_automation(
        _data: *mut std::ffi::c_void,
        _object: FerroHandle,
        query: i32,
        _argument: f64,
    ) -> FerroStatus {
        if query == FERRO_AUTOMATION_NAME {
            let label = "Shipping Trigger";
            let (ptr, len) = text_arg(label);
            // SAFETY: pointer and byte length of a Rust string.
            return unsafe { ferro_automation_result_text(ptr, len) };
        }
        0
    }

    let name = c"HeadlessCustomFocusControl";
    // SAFETY: NUL-terminated class name.
    let class_id = unsafe { ferro_class_register(name.as_ptr(), -1, FERRO_BASE_CONTROL) };
    assert!(class_id > 0, "register custom class: {}", last_error());
    ok(ferro_class_set_automation(class_id, FERRO_CONTROL_BUTTON, 0, Some(custom_automation)), "set automation");

    let panel = create("StackPanel");
    set_str(panel, "Margin", "16");
    set_f64(panel, "Spacing", 12.0);

    let trigger = ferro_create(class_id);
    assert!(trigger != 0, "create custom control: {}", last_error());
    set_f64(trigger, "Width", 120.0);
    set_f64(trigger, "Height", 36.0);
    ok(ferro_set_bool(trigger, property("Focusable"), true), "Focusable");
    ok(ferro_focus_set_adorner(trigger, Some(build_rounded_adorner), std::ptr::null_mut(), None), "set focus adorner");
    ok(ferro_add_child(panel, trigger), "add custom trigger");

    let other = create("Button");
    set_str(other, "Content", "Next");
    ok(ferro_add_child(panel, other), "add second button");

    let window = window(panel, 240.0, 140.0);

    // Before keyboard focus: no custom magenta focus adorner is painted.
    assert_eq!(count_magenta_pixels(window), 0, "no focus adorner before focus");

    // Move keyboard focus to the C-registered control and verify both rendered ring and automation tree.
    ok(ferro_focus_move(window, FERRO_NAVIGATE_FIRST), "focus custom control");
    assert_focused(window, trigger, "custom control received keyboard focus");
    let tree = accessibility(window);
    assert!(tree.contains("\"name\":\"Shipping Trigger\""), "custom control in automation tree: {tree}");
    let ring_pixels = count_magenta_pixels(window);
    assert!(ring_pixels > 50, "expected custom magenta focus ring pixels, got {ring_pixels}");

    // Move keyboard focus away and verify the custom adorner is removed.
    ok(ferro_focus_move(trigger, FERRO_NAVIGATE_NEXT), "move focus to next button");
    assert_focused(window, other, "next button received keyboard focus");
    assert_eq!(count_magenta_pixels(window), 0, "custom focus adorner removed after focus loss");

    for handle in [other, trigger] {
        ferro_release(handle);
    }
    ok(ferro_close(window), "close");
}

/// `#2427`: `ferro_draw_shadow` at `scale = 3.0` applies its offset in logical units (30 device px
/// for `offset_y = 10.0`), not device pixels (10 device px).
fn scaled_box_shadow_offset_uses_logical_units() {
    extern "C" fn render_shadow(_data: *mut std::ffi::c_void, _object: FerroHandle, ctx: i64) -> FerroStatus {
        ferro_draw_shadow(ctx, 50.0, 50.0, 100.0, 100.0, 8.0, 0, 0xFF00_0000, 0.0, 10.0, 4.0, 0.0, false)
    }

    let name = c"HeadlessScaledShadowControl";
    // SAFETY: NUL-terminated class name.
    let class_id = unsafe { ferro_class_register(name.as_ptr(), -1, FERRO_BASE_CONTROL) };
    assert!(class_id > 0, "register shadow class: {}", last_error());
    ok(ferro_class_on_render(class_id, Some(render_shadow)), "on_render");

    let control = ferro_create(class_id);
    assert_ne!(control, 0, "create shadow control: {}", last_error());
    set_f64(control, "Width", 200.0);
    set_f64(control, "Height", 200.0);

    let win = create("Window");
    set_str(win, "Background", "#FFFFFF");
    ok(ferro_set_handle(win, property("Content"), control), "Content");
    ok(ferro_show(win), "ferro_show");
    ok(ferro_headless_resize(win, 200.0, 200.0, 3.0), "resize at 3x");
    assert!(ferro_headless_render(win) >= 1, "render scaled shadow: {}", last_error());

    let (token, buffer) = lock(win);
    assert_eq!(buffer.width, 600);
    assert_eq!(buffer.height, 600);
    // Box bottom is at logical y = 150 -> device y = 450.
    // With logical offset_y = 10 at scale 3, the shadow reaches device y = 480 (plus blur).
    // At device (x = 300, y = 476) — 26 device px below the box — the shadow must still be dark
    // (if offset were in device pixels, y = 476 would be 16 device px past the shadow edge).
    // SAFETY: `buffer` is locked for read and (300, 476) is inside 600x600.
    let pixel = unsafe {
        let base = (buffer.data as *const u8).add(476 * buffer.stride as usize + 300 * 4);
        [*base, *base.add(1), *base.add(2), *base.add(3)]
    };
    ok(ferro_buffer_release(token), "unlock shadow buffer");
    assert!(
        pixel[0] < 128 && pixel[1] < 128 && pixel[2] < 128,
        "expected dark shadow 26 device px below box at 3x scale, got BGRA {pixel:?}"
    );

    ferro_release(control);
    ok(ferro_close(win), "close shadow window");
}

/// `#2428`: `ferro_headless_set_text` validates arguments and allows switching headless text from
/// deterministic glyph outlines to Skia's glyph masks with custom or Skia-default contrast/gamma.
fn headless_set_text_configures_contrast_gamma_and_outlines() {
    assert_eq!(ferro_headless_set_text(f64::NAN, 1.0, 0), FERRO_INVALID_ARGUMENT);
    assert_eq!(ferro_headless_set_text(1.5, 1.0, 0), FERRO_INVALID_ARGUMENT);
    assert_eq!(ferro_headless_set_text(0.5, 4.0, 0), FERRO_INVALID_ARGUMENT);
    assert_eq!(ferro_headless_set_text(0.5, 1.0, 2), FERRO_INVALID_ARGUMENT);

    let count_ink = |contrast: f64, gamma: f64, outlines: i32| -> u64 {
        ok(ferro_headless_set_text(contrast, gamma, outlines), "ferro_headless_set_text");
        let text = create("TextBlock");
        set_str(text, "Text", "The quick brown fox 12345");
        set_f64(text, "FontSize", 14.0);
        set_str(text, "Foreground", "#000000");
        set_str(text, "Margin", "8");
        let win = create("Window");
        set_str(win, "Background", "#FFFFFF");
        ok(ferro_set_handle(win, property("Content"), text), "Content");
        ok(ferro_show(win), "ferro_show");
        ok(ferro_headless_resize(win, 240.0, 48.0, 3.0), "resize 3x");
        assert!(ferro_headless_render(win) >= 1, "render text: {}", last_error());
        let (token, buffer) = lock(win);
        let mut ink = 0u64;
        // SAFETY: `buffer` is locked for read across height * stride bytes.
        unsafe {
            let base = buffer.data as *const u8;
            for y in 0..buffer.height as usize {
                let row = base.add(y * buffer.stride as usize);
                for x in 0..buffer.width as usize {
                    let r = *row.add(x * 4 + 2) as u64;
                    ink += 255 - r;
                }
            }
        }
        ok(ferro_buffer_release(token), "unlock text buffer");
        ferro_release(text);
        ok(ferro_close(win), "close text window");
        ink
    };

    let outlines_ink = count_ink(0.0, 1.0, 1);
    let skia_default_ink = count_ink(-1.0, -1.0, 0);
    let low_contrast_ink = count_ink(0.0, 1.0, 0);
    let high_contrast_ink = count_ink(1.0, 1.0, 0);
    // Restore deterministic outlines for any subsequent scenario.
    ok(ferro_headless_set_text(0.0, 1.0, 1), "restore deterministic outlines");

    assert!(outlines_ink > 0, "outline text drew no ink");
    assert!(skia_default_ink > 0, "Skia default glyph mask text drew no ink");
    assert_ne!(
        skia_default_ink, outlines_ink,
        "expected Skia default glyph masks ({skia_default_ink}) to differ from deterministic outlines ({outlines_ink})"
    );
    assert!(
        high_contrast_ink > low_contrast_ink,
        "expected contrast=1.0 glyph masks ({high_contrast_ink}) to carry more ink than contrast=0.0 ({low_contrast_ink})"
    );
}

fn main() {
    // The thread of `main` becomes the UI thread.
    the_setup_is_once_and_checked();
    the_golden_scenes_match();
    a_frame_is_shared_read_only_and_numbered();
    the_same_state_gives_the_same_pixels_and_png();
    pointer_touch_keys_and_text_reach_the_controls();
    the_clock_moves_only_when_advanced();
    an_element_is_captured_alone();
    the_accessibility_tree_is_stable_json();
    custom_focus_adorner_paints_and_tracks_automation_focus();
    window_compare_frame_reports_counts_bounds_and_diff_image();
    scaled_box_shadow_offset_uses_logical_units();
    headless_set_text_configures_contrast_gamma_and_outlines();
    println!("headless: 12 scenarios passed");
}
