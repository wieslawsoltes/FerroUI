//! What the platform says of itself, for .NET.

use crate::managed_media::guarded;
use ferroui_base::input::PointerType;
use ferroui_base::platform::IPlatformSettings;
use ferroui_base::reactive::IDisposable;
use ferroui_base::threading::{Dispatcher, DispatcherFrame, DispatcherPriority};
use ferroui_base::{FerroLocator, LocatorExtensions, Visual};
use ferroui_controls::TopLevel;
use ferroui_capi::{object_of, FerroHandle, FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_INVALID_VALUE, FERRO_NOT_SUPPORTED, FERRO_OK};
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

ferroui_base::ferro_thread_local! {
    /// The loops .NET runs inside the one of the platform, by their numbers.
    static FRAMES: RefCell<Vec<(i64, std::sync::Arc<DispatcherFrame>)>> = const { RefCell::new(Vec::new()) };
}

/// Runs the events and the work of the platform until [`ferro_avalonia_end_frame`] is called with the same `number`, as for a dialog
/// its caller waits for. [`FERRO_NOT_SUPPORTED`] where the platform has no loops inside its own. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_push_frame(number: i64) -> FerroStatus {
    let dispatcher = Dispatcher::ui_thread();
    if !dispatcher.supports_run_loops() {
        return FERRO_NOT_SUPPORTED;
    }
    let frame = DispatcherFrame::new();
    FRAMES.with(|frames| frames.borrow_mut().push((number, frame.clone())));
    let status = ferroui_capi::call(|| dispatcher.push_frame(&frame));
    FRAMES.with(|frames| frames.borrow_mut().retain(|(known, _)| *known != number));
    status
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

/// Runs the jobs of FerroUI and of .NET down to a priority. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_run_jobs_to(priority: i32) -> FerroStatus {
    let Ok(least) = DispatcherPriority::try_from(priority) else {
        return FERRO_INVALID_ARGUMENT;
    };
    ferroui_capi::call(|| Dispatcher::ui_thread().run_jobs(Some(least)))
}

/// Ends a loop [`ferro_avalonia_push_frame`] runs. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_end_frame(number: i64) {
    let frame = FRAMES.with(|frames| frames.borrow().iter().find(|(known, _)| *known == number).map(|(_, frame)| frame.clone()));
    if let Some(frame) = frame {
        frame.set_continue(false);
    }
}
