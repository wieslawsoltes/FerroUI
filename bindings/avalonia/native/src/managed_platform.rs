//! What the platform says of itself, for .NET.

use crate::managed_media::{give, guarded};
use ferroui_base::input::platform::PlatformHotkeyConfiguration;
use ferroui_base::input::{KeyGesture, KeyModifiers, PointerType};
use ferroui_base::media::Color;
use ferroui_base::platform::{DefaultPlatformSettings, IPlatformSettings, PlatformColorValues, ThermalState};
use ferroui_base::reactive::{Disposable, IDisposable};
use ferroui_base::utilities::HandlerList;
use ferroui_base::{FerroLocator, LocatorExtensions, Size, Upcast};
use ferroui_capi::{object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_VALUE, FERRO_OK};
use ferroui_capi_base::{enums, FerroSlice};
use ferroui_controls::platform::{PlatformManager, Screen};
use ferroui_controls::{Design, TopLevel};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;
use std::time::Duration;

ferroui_base::ferro_thread_local! {
    static WATCH: RefCell<Option<[Rc<dyn IDisposable>; 2]>> = const { RefCell::new(None) };
}

/// The settings of the platform itself, which those of an application are built on.
fn platform() -> Option<Rc<dyn IPlatformSettings>> {
    let known = FerroLocator::current().get_service::<dyn IPlatformSettings>()?;
    let own = OWN.with(|own| own.borrow().clone()).filter(|own| std::ptr::addr_eq(Rc::as_ptr(own), Rc::as_ptr(&known)));
    Some(own.map_or(known, |own| own.platform.clone()))
}

/// The settings of the platform; where there is none, as on any thread but that of the user interface, those every platform has.
fn settings() -> Rc<dyn IPlatformSettings> {
    platform().unwrap_or_else(|| Rc::new(DefaultPlatformSettings::new()))
}

/// The key gestures of the platform, as the settings.
fn hotkeys() -> Rc<PlatformHotkeyConfiguration> {
    let known = PLATFORM_KEYS.with(|known| known.borrow().clone());
    known.or_else(|| platform().map(|platform| platform.hotkey_configuration())).unwrap_or_default()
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
/// The language of the user, which is a text ([`ferro_avalonia_platform_language`]).
pub const FERRO_PLATFORM_LANGUAGE: i32 = 5;
/// The key gestures ([`ferro_avalonia_hotkeys`]).
pub const FERRO_PLATFORM_HOTKEYS: i32 = 6;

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

/// Gives a macro the fields of the key gestures in the order .NET has them: first the modifiers, then the lists.
macro_rules! with_hotkey_fields {
    ($then:ident) => {
        $then!(
            command_modifiers whole_word_text_action_modifiers selection_modifiers;
            copy cut paste undo redo select_all
            move_cursor_to_the_start_of_line move_cursor_to_the_end_of_line
            move_cursor_to_the_start_of_document move_cursor_to_the_end_of_document
            move_cursor_to_the_start_of_line_with_selection move_cursor_to_the_end_of_line_with_selection
            move_cursor_to_the_start_of_document_with_selection move_cursor_to_the_end_of_document_with_selection
            open_context_menu back page_up page_down page_right page_left
        )
    };
}

/// The numbers of key gestures: the modifiers, then each list as how many it has and the key and the modifiers of each.
fn numbers_of(keys: &PlatformHotkeyConfiguration) -> Vec<i32> {
    // Every field is named, so that a new one does not compile until it has its place.
    macro_rules! numbers {
        ($($modifiers:ident)+; $($gestures:ident)+) => {{
            let PlatformHotkeyConfiguration { $($modifiers,)+ $($gestures,)+ } = keys;
            let mut numbers = vec![$($modifiers.bits()),+];
            for gestures in [$($gestures),+] {
                numbers.push(gestures.len() as i32);
                numbers.extend(gestures.iter().flat_map(|gesture| [gesture.key() as i32, gesture.key_modifiers().bits()]));
            }
            numbers
        }};
    }
    with_hotkey_fields!(numbers)
}

/// The key gestures [`numbers_of`] gives numbers for; none where a number is missing or is no key.
fn hotkeys_of(numbers: &[i32]) -> Option<PlatformHotkeyConfiguration> {
    let mut numbers = numbers.iter().copied();
    let mut next = || numbers.next();
    // The fields of a value are made in the order they are written in.
    macro_rules! read {
        ($($modifiers:ident)+; $($gestures:ident)+) => {
            PlatformHotkeyConfiguration {
                $($modifiers: KeyModifiers::from_bits_truncate(next()?),)+
                $($gestures: (0..next()?).map(|_| Some(KeyGesture::new(enums::key_from(next()?).ok()?, KeyModifiers::from_bits_truncate(next()?)))).collect::<Option<Vec<_>>>()?,)+
            }
        };
    }
    Some(with_hotkey_fields!(read))
}

/// Key gestures as [`numbers_of`] writes them. `which` says of whom: the platform (0), those of Apple (1), those nobody
/// changed (2), or those the modifiers `command`, `selection` and `words` make (3). The list is the caller's (`ferro_slice_release`).
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_hotkeys(which: i32, command: i32, selection: i32, words: i32, out: *mut FerroSlice) -> FerroStatus {
    let numbers = guarded(Vec::new(), || {
        let modifiers = KeyModifiers::from_bits_truncate;
        let keys: Rc<PlatformHotkeyConfiguration> = match which {
            0 => hotkeys(),
            1 => Rc::new(PlatformHotkeyConfiguration::apple()),
            2 => Rc::default(),
            _ => Rc::new(PlatformHotkeyConfiguration::with_modifiers(modifiers(command), modifiers(selection), modifiers(words))),
        };
        numbers_of(&keys)
    });
    // SAFETY: the caller's.
    unsafe { give(numbers, out) }
}

/// Calls `changed` when the platform has other colors (`false`) or the user another language (`true`). UI thread only.
///
/// # Safety
/// `changed` can be called until the application ends.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_platform_watch(changed: unsafe extern "C" fn(bool)) -> FerroStatus {
    let Some(platform) = platform() else {
        return crate::managed::not_supported("the platform tells no settings");
    };
    guarded(FERRO_INVALID_VALUE, || {
        // SAFETY of both: as the caller says.
        let watch = [
            platform.color_values_changed(Rc::new(move |_| unsafe { changed(false) })),
            platform.preferred_application_language_changed(Rc::new(move || unsafe { changed(true) })),
        ];
        WATCH.with(|known| known.borrow_mut().replace(watch));
        FERRO_OK
    })
}

// ---- what an application says instead ----------------------------------------------------------------------------------

/// What an application says instead of the platform. Each function writes its answer, or gives its bytes with `ferro_avalonia_asset_give`, and returns whether
/// it did: the application may have nothing of its own.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct PlatformAsks {
    /// The theme, the contrast and the three accent colors (kind 30 of [`crate::described`]).
    pub colors: unsafe extern "C" fn(*mut c_void) -> bool,
    /// How far a pointer of a kind (0 a mouse, 1 a finger, 2 a pen) may move in a tap.
    pub tap_size: unsafe extern "C" fn(i32, *mut [f64; 2]) -> bool,
    /// How far apart the taps of a double tap may be.
    pub double_tap_size: unsafe extern "C" fn(i32, *mut [f64; 2]) -> bool,
    /// How long after a tap another one makes a double tap, in ticks of 100 nanoseconds.
    pub double_tap_time: unsafe extern "C" fn(i32, *mut i64) -> bool,
    /// How long a pointer is held for a press that is long, in ticks of 100 nanoseconds.
    pub hold_time: unsafe extern "C" fn(*mut i64) -> bool,
    /// The language of the user, a text.
    pub language: unsafe extern "C" fn(*mut c_void) -> bool,
    /// The key gestures, as [`numbers_of`] writes them.
    pub hotkeys: unsafe extern "C" fn(*mut c_void) -> bool,
}

ferroui_base::ferro_thread_local! {
    static ASKS: Cell<Option<PlatformAsks>> = const { Cell::new(None) };
    /// The settings of the application, which are asked for in place of those of the platform.
    static OWN: RefCell<Option<Rc<OwnSettings>>> = const { RefCell::new(None) };
    /// The key gestures of the platform, since those of the application are asked for in place of them.
    static PLATFORM_KEYS: RefCell<Option<Rc<PlatformHotkeyConfiguration>>> = const { RefCell::new(None) };
    /// The key gestures of the application, with what they are made of.
    static OWN_KEYS: RefCell<Option<(Vec<u8>, Rc<PlatformHotkeyConfiguration>)>> = const { RefCell::new(None) };
}

/// Sets what is asked of .NET for the settings of an application. UI thread only.
///
/// # Safety
/// `calls` points to a table of functions that live as long as the process.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_platform_asks(calls: *const PlatformAsks) {
    // SAFETY: the caller's.
    ASKS.with(|asks| asks.set(Some(unsafe { *calls })));
}

/// The bytes of an answer of the application.
fn asked(of: fn(&PlatformAsks) -> unsafe extern "C" fn(*mut c_void) -> bool) -> Option<Vec<u8>> {
    let asks = ASKS.with(Cell::get)?;
    let mut said: Option<Vec<u8>> = None;
    // SAFETY: .NET gave the function, and `said` lives through the call.
    unsafe { of(&asks)((&raw mut said).cast()) };
    said
}

/// A size of the application for a kind of pointer.
fn asked_size(of: fn(&PlatformAsks) -> unsafe extern "C" fn(i32, *mut [f64; 2]) -> bool, pointer: PointerType) -> Option<Size> {
    let asks = ASKS.with(Cell::get)?;
    let mut size = [0.0; 2];
    // SAFETY: .NET gave the function, and `size` lives through the call.
    unsafe { of(&asks)(enums::pointer_type_to(pointer), &raw mut size) }.then(|| Size::new(size[0], size[1]))
}

/// A time of the application, which `ask` writes in ticks of 100 nanoseconds; none for one below 0.
fn asked_time(ask: impl FnOnce(&PlatformAsks, *mut i64) -> bool) -> Option<Duration> {
    let asks = ASKS.with(Cell::get)?;
    let mut ticks = 0;
    let ticks = ask(&asks, &raw mut ticks).then_some(ticks)?;
    u64::try_from(ticks).ok().map(|ticks| Duration::from_nanos(ticks.saturating_mul(100)))
}

/// The key gestures of the application, which can change its lists at any time: they are the same object as long as nothing of them is another.
fn asked_hotkeys() -> Option<Rc<PlatformHotkeyConfiguration>> {
    let said = asked(|asks| asks.hotkeys)?;
    OWN_KEYS.with(|known| {
        let mut known = known.borrow_mut();
        if !known.as_ref().is_some_and(|(numbers, _)| *numbers == said) {
            let numbers: Vec<i32> = said.chunks_exact(4).map(|bytes| i32::from_ne_bytes(bytes.try_into().unwrap_or_default())).collect();
            *known = hotkeys_of(&numbers).map(|keys| (said, Rc::new(keys)));
        }
        known.as_ref().map(|(_, keys)| keys.clone())
    })
}

/// The settings of an application on those of the platform, which has what .NET does not know.
struct OwnSettings {
    platform: Rc<dyn IPlatformSettings>,
    colors_changed: Rc<HandlerList<dyn Fn(&PlatformColorValues)>>,
    language_changed: Rc<HandlerList<dyn Fn()>>,
}

/// Adds a handler, which goes with what this returns.
fn heard<F: ?Sized + 'static>(handlers: &Rc<HandlerList<F>>, handler: Rc<F>) -> Rc<dyn IDisposable> {
    let (handlers, token) = (handlers.clone(), handlers.add(handler));
    Disposable::create(move || {
        handlers.remove(token);
    })
}

impl IPlatformSettings for OwnSettings {
    fn get_tap_size(&self, type_: PointerType) -> Size {
        asked_size(|asks| asks.tap_size, type_).unwrap_or_else(|| self.platform.get_tap_size(type_))
    }

    fn get_double_tap_size(&self, type_: PointerType) -> Size {
        asked_size(|asks| asks.double_tap_size, type_).unwrap_or_else(|| self.platform.get_double_tap_size(type_))
    }

    fn get_double_tap_time(&self, type_: PointerType) -> Duration {
        // SAFETY: .NET gave the function, and the place for the answer lives through the call.
        asked_time(|asks, ticks| unsafe { (asks.double_tap_time)(enums::pointer_type_to(type_), ticks) }).unwrap_or_else(|| self.platform.get_double_tap_time(type_))
    }

    fn hold_wait_duration(&self) -> Duration {
        // SAFETY: as above.
        asked_time(|asks, ticks| unsafe { (asks.hold_time)(ticks) }).unwrap_or_else(|| self.platform.hold_wait_duration())
    }

    fn hotkey_configuration(&self) -> Rc<PlatformHotkeyConfiguration> {
        asked_hotkeys().unwrap_or_else(|| self.platform.hotkey_configuration())
    }

    fn preferred_application_language(&self) -> String {
        asked(|asks| asks.language).and_then(|said| String::from_utf8(said).ok()).unwrap_or_else(|| self.platform.preferred_application_language())
    }

    fn animations_enabled(&self) -> bool {
        self.platform.animations_enabled()
    }

    fn transparency_enabled(&self) -> bool {
        self.platform.transparency_enabled()
    }

    fn accessibility_settings_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.platform.accessibility_settings_changed(handler)
    }

    fn get_color_values(&self) -> PlatformColorValues {
        let platform = self.platform.get_color_values();
        let said = asked(|asks| asks.colors).unwrap_or_default();
        let numbers: Vec<f64> = said.chunks_exact(8).map(|bytes| f64::from_ne_bytes(bytes.try_into().unwrap_or_default())).collect();
        let &[_, variant, contrast, ref accents @ ..] = numbers.as_slice() else {
            return platform;
        };
        let Ok(accents) = <[f64; 3]>::try_from(accents) else {
            return platform;
        };
        let [first, second, third] = accents.map(|color| Color::from_uint32(color as u32));
        let shades = platform.accent_shades().filter(|_| platform.accent_color1() == first);
        platform
            .with_theme_variant(enums::platform_theme_variant_from(variant as i32).unwrap_or(platform.theme_variant()))
            .with_contrast_preference(enums::color_contrast_preference_from(contrast as i32).unwrap_or(platform.contrast_preference()))
            .with_accent_color1(first)
            .with_accent_color2(second)
            .with_accent_color3(third)
            .with_accent_shades(shades)
    }

    fn color_values_changed(&self, handler: Rc<dyn Fn(&PlatformColorValues)>) -> Rc<dyn IDisposable> {
        heard(&self.colors_changed, handler)
    }

    fn preferred_application_language_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        heard(&self.language_changed, handler)
    }

    fn energy_saver_enabled(&self) -> bool {
        self.platform.energy_saver_enabled()
    }

    fn energy_saver_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.platform.energy_saver_changed(handler)
    }

    fn thermal_state(&self) -> ThermalState {
        self.platform.thermal_state()
    }

    fn thermal_state_changed(&self, handler: Rc<dyn Fn(ThermalState)>) -> Rc<dyn IDisposable> {
        self.platform.thermal_state_changed(handler)
    }
}

/// Has FerroUI ask .NET ([`PlatformAsks`]) from now on, in place of the platform there is: for the key gestures or for the settings. A platform that starts
/// later has its own again. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_platform_own(is_keys: bool) -> FerroStatus {
    crate::managed::status_of(|| {
        let platform = platform();
        if is_keys {
            let keys = platform.is_some().then(hotkeys);
            PLATFORM_KEYS.with(|known| known.borrow_mut().clone_from(&keys));
            FerroLocator::current_mutable().bind::<PlatformHotkeyConfiguration>().to_func(move || asked_hotkeys().or_else(|| keys.clone()));
        } else {
            let platform = platform.unwrap_or_else(|| Rc::new(DefaultPlatformSettings::new()));
            let own = Rc::new(OwnSettings { platform, colors_changed: Rc::new(HandlerList::new()), language_changed: Rc::new(HandlerList::new()) });
            OWN.with(|known| known.borrow_mut().replace(own.clone()));
            FerroLocator::current_mutable().bind::<dyn IPlatformSettings>().to_constant(own);
        }
    })
}

/// The settings of the application have other colors, or another language (`is_language`). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_platform_own_changed(is_language: bool) -> FerroStatus {
    let Some(own) = OWN.with(|own| own.borrow().clone()) else {
        return FERRO_OK;
    };
    crate::managed::status_of(|| {
        if is_language {
            own.language_changed.snapshot().iter().for_each(|(_, handler)| handler());
        } else {
            let colors = own.get_color_values();
            own.colors_changed.snapshot().iter().for_each(|(_, handler)| handler(&colors));
        }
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

/// Whether windows are made as those of a designer (`PlatformManager.DesignerMode`). Never fails. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_is_designer_mode() -> bool {
    PlatformManager::is_designer_mode()
}

/// Has windows made as those of a designer from now on, or not any more. Never fails. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_set_is_designer_mode(value: bool) {
    PlatformManager::set_is_designer_mode(value);
}

/// Says that the application runs in a designer (`Design.IsDesignMode`). Never fails. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_set_is_design_mode(value: bool) {
    Design::set_is_design_mode(value);
}
