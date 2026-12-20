//! What the platform says of itself, for .NET.

use crate::managed_media::guarded;
use ferroui_base::input::PointerType;
use ferroui_base::platform::IPlatformSettings;
use ferroui_base::reactive::IDisposable;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::{FerroLocator, LocatorExtensions, PixelPoint, Upcast, Visual};
use ferroui_controls::{TopLevel, Window};
use ferroui_capi::{object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT, FERRO_INVALID_VALUE, FERRO_NOT_SUPPORTED, FERRO_OK};
use std::cell::RefCell;
use std::ffi::c_void;
use std::fmt::Write;
use std::rc::Rc;

/// The settings of the platform: sizes for touch and for other pointers, times in milliseconds, colors as ARGB.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FerroPlatformSettings {
    pub touch_tap_width: f64,
    pub touch_tap_height: f64,
    pub tap_width: f64,
    pub tap_height: f64,
    pub touch_double_tap_width: f64,
    pub touch_double_tap_height: f64,
    pub double_tap_width: f64,
    pub double_tap_height: f64,
    pub touch_double_tap_time: f64,
    pub double_tap_time: f64,
    pub hold_time: f64,
    pub is_dark: i32,
    pub is_high_contrast: i32,
    pub accent1: u32,
    pub accent2: u32,
    pub accent3: u32,
    pub command_modifiers: i32,
    pub selection_modifiers: i32,
    pub word_modifiers: i32,
}

ferroui_base::ferro_thread_local! {
    static WATCH: RefCell<Option<Rc<dyn IDisposable>>> = const { RefCell::new(None) };
}

/// Writes the settings of the platform, and gives its language and its key gestures to `write`: a line `name=gesture,gesture`
/// for each, the language first. UI thread only.
///
/// # Safety
/// `settings` is writable; `write` takes `state`.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_platform_settings(
    settings: *mut FerroPlatformSettings,
    write: unsafe extern "C" fn(*mut c_void, *const u8, i64),
    state: *mut c_void,
) -> FerroStatus {
    let Some(platform) = FerroLocator::current().get_service::<dyn IPlatformSettings>().filter(|_| !settings.is_null()) else {
        return FERRO_NOT_SUPPORTED;
    };
    let read = guarded(None, || {
        let (touch, mouse) = (PointerType::Touch, PointerType::Mouse);
        let (tap, touch_tap) = (platform.get_tap_size(mouse), platform.get_tap_size(touch));
        let (double, touch_double) = (platform.get_double_tap_size(mouse), platform.get_double_tap_size(touch));
        let milliseconds = |time: std::time::Duration| time.as_secs_f64() * 1000.0;
        let colors = platform.get_color_values();
        let keys = platform.hotkey_configuration();
        let mut text = platform.preferred_application_language();
        macro_rules! gestures {
            ($($name:literal $field:ident),+ $(,)?) => {
                $(
                    let all: Vec<String> = keys.$field.iter().map(ToString::to_string).collect();
                    let _ = write!(text, "\n{}={}", $name, all.join(","));
                )+
            };
        }
        gestures!(
            "Copy" copy, "Cut" cut, "Paste" paste, "Undo" undo, "Redo" redo, "SelectAll" select_all,
            "MoveCursorToTheStartOfLine" move_cursor_to_the_start_of_line, "MoveCursorToTheEndOfLine" move_cursor_to_the_end_of_line,
            "MoveCursorToTheStartOfDocument" move_cursor_to_the_start_of_document, "MoveCursorToTheEndOfDocument" move_cursor_to_the_end_of_document,
            "MoveCursorToTheStartOfLineWithSelection" move_cursor_to_the_start_of_line_with_selection,
            "MoveCursorToTheEndOfLineWithSelection" move_cursor_to_the_end_of_line_with_selection,
            "MoveCursorToTheStartOfDocumentWithSelection" move_cursor_to_the_start_of_document_with_selection,
            "MoveCursorToTheEndOfDocumentWithSelection" move_cursor_to_the_end_of_document_with_selection,
            "OpenContextMenu" open_context_menu, "Back" back, "PageUp" page_up, "PageDown" page_down, "PageLeft" page_left, "PageRight" page_right,
        );
        let settings = FerroPlatformSettings {
            touch_tap_width: touch_tap.width,
            touch_tap_height: touch_tap.height,
            tap_width: tap.width,
            tap_height: tap.height,
            touch_double_tap_width: touch_double.width,
            touch_double_tap_height: touch_double.height,
            double_tap_width: double.width,
            double_tap_height: double.height,
            touch_double_tap_time: milliseconds(platform.get_double_tap_time(touch)),
            double_tap_time: milliseconds(platform.get_double_tap_time(mouse)),
            hold_time: milliseconds(platform.hold_wait_duration()),
            is_dark: colors.theme_variant() as i32,
            is_high_contrast: colors.contrast_preference() as i32,
            accent1: colors.accent_color1().to_uint32(),
            accent2: colors.accent_color2().to_uint32(),
            accent3: colors.accent_color3().to_uint32(),
            command_modifiers: keys.command_modifiers.bits(),
            selection_modifiers: keys.selection_modifiers.bits(),
            word_modifiers: keys.whole_word_text_action_modifiers.bits(),
        };
        Some((settings, text))
    });
    let Some((values, text)) = read else {
        return FERRO_INVALID_VALUE;
    };
    // SAFETY: as the caller says; the text lives through the call.
    unsafe {
        settings.write(values);
        write(state, text.as_ptr(), text.len() as i64);
    }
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
