//! What the platform says of itself, for .NET.

use crate::managed_media::guarded;
use ferroui_base::input::platform::PlatformHotkeyConfiguration;
use ferroui_base::input::PointerType;
use ferroui_base::platform::{DefaultPlatformSettings, IPlatformSettings};
use ferroui_base::reactive::IDisposable;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::{FerroLocator, LocatorExtensions, PixelPoint, Upcast, Visual};
use ferroui_controls::{TopLevel, Window};
use ferroui_capi::{object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT, FERRO_INVALID_VALUE, FERRO_NOT_SUPPORTED, FERRO_OK};
use std::cell::RefCell;
use std::ffi::{c_char, c_void};
use std::rc::Rc;

ferroui_base::ferro_thread_local! {
    static WATCH: RefCell<Option<Rc<dyn IDisposable>>> = const { RefCell::new(None) };
}

/// The settings of the platform; where there is none, as on any thread but that of the user interface, those every platform has.
fn settings() -> Rc<dyn IPlatformSettings> {
    FerroLocator::current().get_service::<dyn IPlatformSettings>().unwrap_or_else(|| Rc::new(DefaultPlatformSettings::new()))
}

/// The key gestures of the platform, as the settings.
fn hotkeys() -> Rc<PlatformHotkeyConfiguration> {
    match FerroLocator::current().get_service::<dyn IPlatformSettings>() {
        Some(platform) => platform.hotkey_configuration(),
        None => Rc::default(),
    }
}

/// A setting of the platform as a number, for the kind of pointer `pointer` (0 a mouse, 1 a finger, 2 a pen) where it differs by it: the
/// width (0) and height (1) of a tap, those of a double tap (2, 3) and its time in milliseconds (4), how long a press is held (5),
/// whether the theme is dark (6) and the contrast high (7), the accent colors as ARGB (8 to 10), and the modifiers of commands (11), of a
/// selection (12) and of whole words (13).
#[no_mangle]
pub extern "C" fn ferro_avalonia_platform_number(setting: i32, pointer: i32) -> f64 {
    let pointer = match pointer {
        1 => PointerType::Touch,
        2 => PointerType::Pen,
        _ => PointerType::Mouse,
    };
    let milliseconds = |time: std::time::Duration| time.as_secs_f64() * 1000.0;
    guarded(0.0, || match setting {
        0 => settings().get_tap_size(pointer).width,
        1 => settings().get_tap_size(pointer).height,
        2 => settings().get_double_tap_size(pointer).width,
        3 => settings().get_double_tap_size(pointer).height,
        4 => milliseconds(settings().get_double_tap_time(pointer)),
        5 => milliseconds(settings().hold_wait_duration()),
        6 => f64::from(settings().get_color_values().theme_variant() as i32),
        7 => f64::from(settings().get_color_values().contrast_preference() as i32),
        8 => f64::from(settings().get_color_values().accent_color1().to_uint32()),
        9 => f64::from(settings().get_color_values().accent_color2().to_uint32()),
        10 => f64::from(settings().get_color_values().accent_color3().to_uint32()),
        11 => f64::from(hotkeys().command_modifiers.bits()),
        12 => f64::from(hotkeys().selection_modifiers.bits()),
        13 => f64::from(hotkeys().whole_word_text_action_modifiers.bits()),
        _ => 0.0,
    })
}

/// Gives a text of the settings of the platform to `write`: without a name the language of the user, else the key gestures of `name`,
/// `Copy`, with commas between them.
///
/// # Safety
/// `name` has `length` bytes; `write` takes `state`.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_platform_text(
    name: *const c_char,
    length: i64,
    write: unsafe extern "C" fn(*mut c_void, *const u8, i64),
    state: *mut c_void,
) -> FerroStatus {
    // SAFETY: the caller's.
    let name = unsafe { crate::managed_media::slice(name.cast::<u8>(), length) };
    macro_rules! gestures {
        ($($name:literal $field:ident),+ $(,)?) => {
            match name {
                b"" => settings().preferred_application_language(),
                $($name => hotkeys().$field.iter().map(ToString::to_string).collect::<Vec<_>>().join(","),)+
                _ => String::new(),
            }
        };
    }
    let text = guarded(None, || {
        Some(gestures!(
            b"Copy" copy, b"Cut" cut, b"Paste" paste, b"Undo" undo, b"Redo" redo, b"SelectAll" select_all,
            b"MoveCursorToTheStartOfLine" move_cursor_to_the_start_of_line, b"MoveCursorToTheEndOfLine" move_cursor_to_the_end_of_line,
            b"MoveCursorToTheStartOfDocument" move_cursor_to_the_start_of_document,
            b"MoveCursorToTheEndOfDocument" move_cursor_to_the_end_of_document,
            b"MoveCursorToTheStartOfLineWithSelection" move_cursor_to_the_start_of_line_with_selection,
            b"MoveCursorToTheEndOfLineWithSelection" move_cursor_to_the_end_of_line_with_selection,
            b"MoveCursorToTheStartOfDocumentWithSelection" move_cursor_to_the_start_of_document_with_selection,
            b"MoveCursorToTheEndOfDocumentWithSelection" move_cursor_to_the_end_of_document_with_selection,
            b"OpenContextMenu" open_context_menu, b"Back" back, b"PageUp" page_up, b"PageDown" page_down, b"PageLeft" page_left, b"PageRight" page_right,
        ))
    });
    let Some(text) = text else {
        return FERRO_INVALID_VALUE;
    };
    // SAFETY: as the caller says; the text lives through the call.
    unsafe { write(state, text.as_ptr(), text.len() as i64) };
    FERRO_OK
}

/// Calls `changed` when the platform has other colors. UI thread only.
///
/// # Safety
/// `changed` can be called until the application ends.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_platform_watch(changed: unsafe extern "C" fn()) -> FerroStatus {
    let Some(platform) = FerroLocator::current().get_service::<dyn IPlatformSettings>() else {
        return FERRO_NOT_SUPPORTED;
    };
    guarded(FERRO_INVALID_VALUE, || {
        // SAFETY: as the caller says.
        let watch = platform.color_values_changed(Rc::new(move |_| unsafe { changed() }));
        WATCH.with(|known| known.borrow_mut().replace(watch));
        FERRO_OK
    })
}

/// The window of the platform behind the window of `element`, null for none; `write` is given what it is, as `NSWindow`.
/// UI thread only.
///
/// # Safety
/// `write` takes `state`.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_platform_handle(
    element: FerroHandle,
    write: unsafe extern "C" fn(*mut c_void, *const u8, i64),
    state: *mut c_void,
) -> *mut c_void {
    let found = guarded(None, || {
        let visual = object_of(element)?.cast::<Visual>()?;
        TopLevel::get_top_level(Some(&*visual))?.try_get_platform_handle()
    });
    let Some(handle) = found else {
        return std::ptr::null_mut();
    };
    let name = handle.handle_descriptor().unwrap_or_default().to_string();
    // SAFETY: the caller's; the text lives through the call.
    unsafe { write(state, name.as_ptr(), name.len() as i64) };
    handle.handle() as *mut c_void
}

/// Gives a job of .NET its place among those of FerroUI: `run` is called with `priority` when the jobs of this priority queued
/// before are done. Any thread. Nothing is queued before there is a UI thread.
///
/// # Safety
/// `run` may be called on the UI thread at any later time.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_post_job(priority: i32, run: unsafe extern "C" fn(i32)) -> FerroStatus {
    if !crate::backend::is_running() {
        return FERRO_NOT_SUPPORTED;
    }
    let Ok(place) = DispatcherPriority::try_from(priority) else {
        return FERRO_INVALID_ARGUMENT;
    };
    // SAFETY: the caller's.
    Dispatcher::ui_thread().post(move || unsafe { run(priority) }, place);
    FERRO_OK
}

/// A screen, with all in pixels.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FerroScreenRow {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub working_x: i32,
    pub working_y: i32,
    pub working_width: i32,
    pub working_height: i32,
    pub scaling: f64,
    pub orientation: i32,
    pub is_primary: i32,
}

/// Has FerroUI tell .NET when the screens a window may be on change (`made`, 6). Once for a window; UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_watch_screens(window: FerroHandle) -> FerroStatus {
    let Some(top) = object_of(window).and_then(|object| object.cast::<TopLevel>()) else {
        return FERRO_BAD_HANDLE;
    };
    let weak = top.downgrade();
    crate::managed::status_of(|| {
        if let Some(screens) = top.screens() {
            screens
                .changed(move || {
                    if let Some(top) = weak.upgrade() {
                        crate::managed_made::tell((*top).upcast(), crate::managed_made::SCREENS);
                    }
                })
                .detach();
        }
    })
}

/// Writes the screens a window may be on, and the number of the one it is on, or -1: how many there are; without room for them nothing
/// is written. UI thread only.
///
/// # Safety
/// `rows` has room for `capacity` screens, and `current` is null or writable.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_screens(window: FerroHandle, rows: *mut FerroScreenRow, capacity: i32, current: *mut i32) -> i32 {
    let Some(top) = object_of(window).and_then(|object| object.cast::<TopLevel>()) else {
        return 0;
    };
    let Some(screens) = top.screens() else {
        return 0;
    };
    let all = screens.all();
    if usize::try_from(capacity).is_ok_and(|capacity| capacity >= all.len()) && !rows.is_null() {
        let shown = screens.screen_from_top_level(&top);
        for (at, screen) in all.iter().enumerate() {
            let (bounds, working) = (screen.bounds(), screen.working_area());
            let row = FerroScreenRow {
                x: bounds.x,
                y: bounds.y,
                width: bounds.width,
                height: bounds.height,
                working_x: working.x,
                working_y: working.y,
                working_width: working.width,
                working_height: working.height,
                scaling: screen.scaling(),
                orientation: screen.current_orientation() as i32,
                is_primary: i32::from(screen.is_primary()),
            };
            // SAFETY: the caller's.
            unsafe { rows.add(at).write(row) };
        }
        if !current.is_null() {
            let at = shown.and_then(|shown| all.iter().position(|screen| Rc::ptr_eq(screen, &shown)));
            // SAFETY: the caller's.
            unsafe { current.write(at.map_or(-1, |at| at as i32)) };
        }
    }
    all.len() as i32
}

/// Where a window is on the screens, in pixels. UI thread only.
///
/// # Safety
/// `x` and `y` are writable.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_window_place(window: FerroHandle, x: *mut i32, y: *mut i32) -> FerroStatus {
    let Some(window) = object_of(window).and_then(|object| object.cast::<Window>()) else {
        return FERRO_INVALID_ARGUMENT;
    };
    let place = window.position();
    // SAFETY: the caller's.
    unsafe {
        x.write(place.x);
        y.write(place.y);
    }
    FERRO_OK
}

/// Moves a window. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_window_move(window: FerroHandle, x: i32, y: i32) -> FerroStatus {
    let Some(window) = object_of(window).and_then(|object| object.cast::<Window>()) else {
        return FERRO_INVALID_ARGUMENT;
    };
    guarded(FERRO_INVALID_VALUE, || {
        window.set_position(PixelPoint::new(x, y));
        FERRO_OK
    })
}
