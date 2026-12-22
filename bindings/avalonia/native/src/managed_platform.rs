//! What the platform says of itself, for .NET.

use crate::managed_media::{give, guarded};
use ferroui_base::input::platform::PlatformHotkeyConfiguration;
use ferroui_base::input::{KeyModifiers, PointerType};
use ferroui_base::platform::{DefaultPlatformSettings, IPlatformSettings};
use ferroui_base::reactive::IDisposable;
use ferroui_base::{FerroLocator, LocatorExtensions, Size, Upcast};
use ferroui_controls::platform::Screen;
use ferroui_controls::TopLevel;
use ferroui_capi::{object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_VALUE, FERRO_OK};
use ferroui_capi_base::FerroSlice;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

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

/// The one window of an application that is shown in a frame buffer, with the input `input` is the handle of (`members_framebuffer.rs`). The
/// window is laid out and drawn from now on. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_linux_framebuffer_top_level(input: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    #[cfg(all(target_os = "linux", feature = "linuxfb"))]
    // SAFETY: the caller's.
    return unsafe { crate::members_framebuffer::top_level(input, out) };
    #[cfg(not(all(target_os = "linux", feature = "linuxfb")))]
    {
        let _ = (input, out);
        crate::managed::not_supported("this library was built without the frame buffer of Linux")
    }
}

/// The view of an application in an element of the page (`members_browser.rs`), which .NET keeps at the page under the number `element`
/// (`ferroui_browser::interop::dom_helper::object_of_host`). The caller owns the view. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_browser_view(element: isize, out: *mut FerroHandle) -> FerroStatus {
    #[cfg(all(target_arch = "wasm32", feature = "browser"))]
    // SAFETY: the caller's.
    return unsafe { crate::members_browser::view_in(element, out) };
    #[cfg(not(all(target_arch = "wasm32", feature = "browser")))]
    {
        let _ = (element, out);
        crate::managed::not_supported("this library was built without the browser")
    }
}

/// The theme, the contrast and the three accent colors (kind 30 of [`crate::described`]).
pub const FERRO_PLATFORM_COLORS: i32 = 0;
/// How far a pointer may move in a tap (kind 31).
pub const FERRO_PLATFORM_TAP_SIZE: i32 = 1;
/// How far apart the taps of a double tap may be (kind 31).
pub const FERRO_PLATFORM_DOUBLE_TAP_SIZE: i32 = 2;
/// How long after a tap another one makes a double tap (kind 32).
pub const FERRO_PLATFORM_DOUBLE_TAP_TIME: i32 = 3;
/// How long a pointer is held for a press that is long (kind 32).
pub const FERRO_PLATFORM_HOLD_TIME: i32 = 4;

/// A setting of the platform (`FERRO_PLATFORM_*`) as numbers of [`crate::described`], for the kind of pointer `pointer` (0 a mouse, 1 a finger,
/// 2 a pen) where it differs by it. Any thread. The list is the caller's (`ferro_slice_release`).
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_platform_setting(setting: i32, pointer: i32, out: *mut FerroSlice) -> FerroStatus {
    let pointer = match pointer {
        1 => PointerType::Touch,
        2 => PointerType::Pen,
        _ => PointerType::Mouse,
    };
    let size = |size: Size| vec![31.0, size.width, size.height];
    let time = |time: Duration| vec![32.0, time.as_secs_f64() * 1000.0];
    let numbers = guarded(None, || {
        let settings = settings();
        Some(match setting {
            FERRO_PLATFORM_COLORS => {
                let colors = settings.get_color_values();
                let accents = [colors.accent_color1(), colors.accent_color2(), colors.accent_color3()].map(|color| f64::from(color.to_uint32()));
                [[30.0, f64::from(colors.theme_variant() as i32), f64::from(colors.contrast_preference() as i32)], accents].concat()
            }
            FERRO_PLATFORM_TAP_SIZE => size(settings.get_tap_size(pointer)),
            FERRO_PLATFORM_DOUBLE_TAP_SIZE => size(settings.get_double_tap_size(pointer)),
            FERRO_PLATFORM_DOUBLE_TAP_TIME => time(settings.get_double_tap_time(pointer)),
            FERRO_PLATFORM_HOLD_TIME => time(settings.hold_wait_duration()),
            _ => return None,
        })
    });
    let Some(numbers) = numbers else {
        return FERRO_INVALID_VALUE;
    };
    // SAFETY: the caller's.
    unsafe { give(numbers, out) }
}

/// The language of the user as text, whose bytes are the caller's (`ferro_slice_release`).
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_platform_language(out: *mut FerroSlice) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { give(guarded(String::new(), || settings().preferred_application_language()).into_bytes(), out) }
}

/// Key gestures as numbers: the modifiers of commands, of whole words and of a selection, then each list of gestures as their number and the
/// key and the modifiers of each, in the order of the fields. `which` says of whom: the platform (0), those of Apple (1), those nobody
/// changed (2), or those the modifiers `command`, `selection` and `words` make (3). The list is the caller's (`ferro_slice_release`).
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_hotkeys(which: i32, command: i32, selection: i32, words: i32, out: *mut FerroSlice) -> FerroStatus {
    let numbers = guarded(Vec::new(), || {
        let modifiers = KeyModifiers::from_bits_truncate;
        let keys = match which {
            0 => hotkeys(),
            1 => Rc::new(PlatformHotkeyConfiguration::apple()),
            2 => Rc::default(),
            _ => Rc::new(PlatformHotkeyConfiguration::with_modifiers(modifiers(command), modifiers(selection), modifiers(words))),
        };
        // Every field is named, so that a new one does not compile until it has its place here.
        macro_rules! numbers {
            ($($modifiers:ident)+; $($gestures:ident)+) => {{
                let PlatformHotkeyConfiguration { $($modifiers,)+ $($gestures,)+ } = &*keys;
                let mut numbers = vec![$($modifiers.bits()),+];
                for gestures in [$($gestures),+] {
                    numbers.push(gestures.len() as i32);
                    numbers.extend(gestures.iter().flat_map(|gesture| [gesture.key() as i32, gesture.key_modifiers().bits()]));
                }
                numbers
            }};
        }
        numbers!(
            command_modifiers whole_word_text_action_modifiers selection_modifiers;
            copy cut paste undo redo select_all
            move_cursor_to_the_start_of_line move_cursor_to_the_end_of_line
            move_cursor_to_the_start_of_document move_cursor_to_the_end_of_document
            move_cursor_to_the_start_of_line_with_selection move_cursor_to_the_end_of_line_with_selection
            move_cursor_to_the_start_of_document_with_selection move_cursor_to_the_end_of_document_with_selection
            open_context_menu back page_up page_down page_right page_left
        )
    });
    // SAFETY: the caller's.
    unsafe { give(numbers, out) }
}

/// Calls `changed` when the platform has other colors. UI thread only.
///
/// # Safety
/// `changed` can be called until the application ends.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_platform_watch(changed: unsafe extern "C" fn()) -> FerroStatus {
    let Some(platform) = FerroLocator::current().get_service::<dyn IPlatformSettings>() else {
        return crate::managed::not_supported("the platform tells no settings");
    };
    guarded(FERRO_INVALID_VALUE, || {
        // SAFETY: as the caller says.
        let watch = platform.color_values_changed(Rc::new(move |_| unsafe { changed() }));
        WATCH.with(|known| known.borrow_mut().replace(watch));
        FERRO_OK
    })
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

/// The screens a window may be on, as [`FerroScreenRow`]s: the caller gives them back. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_screens(window: FerroHandle, out: *mut FerroSlice) -> FerroStatus {
    let screens = object_of(window).and_then(|object| object.cast::<TopLevel>()).and_then(|top| top.screens());
    let row = |screen: &Rc<Screen>| {
        let (bounds, working) = (screen.bounds(), screen.working_area());
        FerroScreenRow {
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
        }
    };
    // SAFETY: the caller's.
    unsafe { give(screens.map(|screens| screens.all().iter().map(row).collect()).unwrap_or_default(), out) }
}

/// The place of the screen a window is on among those of [`ferro_avalonia_screens`], or -1. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_screen_of(window: FerroHandle) -> i32 {
    let Some(top) = object_of(window).and_then(|object| object.cast::<TopLevel>()) else { return -1 };
    let place = top.screens().and_then(|screens| {
        let shown = screens.screen_from_top_level(&top)?;
        screens.all().iter().position(|screen| Rc::ptr_eq(screen, &shown))
    });
    place.map_or(-1, |place| place as i32)
}
