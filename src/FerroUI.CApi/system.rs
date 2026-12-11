//! Screens, windows and system information (#2076, docs/c-abi.md, section 24).
//!
//! - **Screens** of the window of an element: their bounds and working areas in physical pixels,
//!   their scaling (DPI is 96 times it), the primary one and the one a window is on, and a
//!   notification when they change.
//! - **Windows**: position, client size, activation, the window events (activated, deactivated,
//!   moved, resized, scaling, safe area), the close request that a handler can refuse, the safe area
//!   of a window on a device with insets, and the extension of the client area into the title bar.
//! - **System settings**: dark mode, high contrast, reduced motion, transparency, energy saver and
//!   the accent colour of the platform, with a notification when they change.
//!
//! The state and size of a window are properties (`WindowState`, `Width`, `Height`) that the
//! setters of section 4 write. UI thread only.

use crate::error::{guard, status, status_or_value, Error, Result};
use crate::top_level::top_level_of;
use crate::{handles, thread};
use crate::{
    FerroEventFn, FerroHandle, FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_NOT_SUPPORTED, FERRO_NULL_POINTER,
    FERRO_TYPE_MISMATCH,
};
use ferroui_base::platform::{ColorContrastPreference, IPlatformSettings, PlatformColorValues, PlatformThemeVariant};
use ferroui_base::reactive::{Disposable, IDisposable, Subscription};
use ferroui_base::{FerroLocator, FerroObject, LocatorExtensions, PixelPoint, PixelRect, Ref, Upcast};
use ferroui_controls::platform::{SafeAreaChangedArgs, Screen};
use ferroui_controls::{Screens, TopLevel, Window, WindowBase};
use std::cell::RefCell;
use std::rc::Rc;

/// [`ferro_screen_rect`]: the bounds of the screen.
pub const FERRO_SCREEN_BOUNDS: i64 = 0;
/// [`ferro_screen_rect`]: the working area of the screen (without the task bar, the dock, the menu
/// bar).
pub const FERRO_SCREEN_WORKING_AREA: i64 = 1;

/// [`ferro_window_on_event`]: the window became the active window.
pub const FERRO_WINDOW_ACTIVATED: i64 = 1;
/// The window stopped being the active window.
pub const FERRO_WINDOW_DEACTIVATED: i64 = 2;
/// The window moved ([`ferro_window_position`]).
pub const FERRO_WINDOW_MOVED: i64 = 3;
/// The window was resized ([`ferro_window_client_size`]), also by a change of its state.
pub const FERRO_WINDOW_RESIZED: i64 = 4;
/// The scaling of the window changed (it moved to a screen of another scaling).
pub const FERRO_WINDOW_SCALING: i64 = 5;
/// The safe area of the window changed ([`ferro_window_safe_area`]).
pub const FERRO_WINDOW_SAFE_AREA: i64 = 6;

/// [`ferro_system_setting`]: `1` when the platform is in dark mode.
pub const FERRO_SETTING_DARK_MODE: i64 = 1;
/// `1` when the platform asks for high contrast.
pub const FERRO_SETTING_HIGH_CONTRAST: i64 = 2;
/// `1` when the user asked for reduced motion (animations off).
pub const FERRO_SETTING_REDUCED_MOTION: i64 = 3;
/// `1` when the platform draws transparency effects.
pub const FERRO_SETTING_TRANSPARENCY: i64 = 4;
/// `1` when the energy saver is on.
pub const FERRO_SETTING_ENERGY_SAVER: i64 = 5;
/// The accent colour of the platform, `0xAARRGGBB`.
pub const FERRO_SETTING_ACCENT_COLOR: i64 = 6;

// ---- screens -----------------------------------------------------------------------------------

fn screens_of(element: FerroHandle) -> Result<Rc<Screens>> {
    thread::check()?;
    top_level_of(element)?
        .screens()
        .ok_or_else(|| Error::new(FERRO_NOT_SUPPORTED, "the platform does not tell the screens"))
}

fn screen_at(element: FerroHandle, index: i64) -> Result<Rc<Screen>> {
    let all = screens_of(element)?.all();
    usize::try_from(index).ok().and_then(|index| all.get(index).cloned()).ok_or_else(|| {
        Error::new(FERRO_INVALID_ARGUMENT, format!("there are {} screens; {index} is not one", all.len()))
    })
}

/// The number of screens, as the window of `element` sees them, or a negative status
/// ([`FERRO_NOT_SUPPORTED`] where the platform does not tell them, as on a phone). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_screen_count(element: FerroHandle) -> i64 {
    status_or_value(|| Ok(screens_of(element)?.all().len() as i64))
}

/// The index of the primary screen, or a negative status. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_screen_primary(element: FerroHandle) -> i64 {
    status_or_value(|| {
        let all = screens_of(element)?.all();
        all.iter().position(|screen| screen.is_primary()).map(|index| index as i64).ok_or_else(|| {
            Error::new(FERRO_NOT_SUPPORTED, "the platform does not tell which screen is the primary one")
        })
    })
}

/// The index of the screen the window of `element` is on (the one with most of it), or a negative
/// status. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_screen_of(element: FerroHandle) -> i64 {
    status_or_value(|| {
        let screens = screens_of(element)?;
        let top_level = top_level_of(element)?;
        let screen = screens
            .screen_from_top_level(&top_level)
            .ok_or_else(|| Error::new(FERRO_NOT_SUPPORTED, "the window is on no screen the platform tells"))?;
        let all = screens.all();
        all.iter()
            .position(|candidate| Rc::ptr_eq(candidate, &screen))
            .map(|index| index as i64)
            .ok_or_else(|| Error::new(FERRO_NOT_SUPPORTED, "the screen of the window is not one of the screens"))
    })
}

/// Writes a rectangle of the screen `index` of the window of `element` in physical pixels:
/// [`FERRO_SCREEN_BOUNDS`] or [`FERRO_SCREEN_WORKING_AREA`]. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_screen_rect(
    element: FerroHandle,
    index: i64,
    kind: i64,
    x: *mut i64,
    y: *mut i64,
    width: *mut i64,
    height: *mut i64,
) -> FerroStatus {
    status(|| {
        if x.is_null() || y.is_null() || width.is_null() || height.is_null() {
            return Err(Error::new(FERRO_NULL_POINTER, "a result pointer is NULL"));
        }
        let screen = screen_at(element, index)?;
        let rect: PixelRect = match kind {
            FERRO_SCREEN_BOUNDS => screen.bounds(),
            FERRO_SCREEN_WORKING_AREA => screen.working_area(),
            _ => return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{kind} is not a rectangle of a screen"))),
        };
        // SAFETY: the caller passes pointers to four `int64_t`.
        unsafe {
            x.write(i64::from(rect.x));
            y.write(i64::from(rect.y));
            width.write(i64::from(rect.width));
            height.write(i64::from(rect.height));
        }
        Ok(())
    })
}

/// The scaling of the screen `index` of the window of `element` (`1.0` at 96 DPI, `2.0` on a
/// display of double density); NaN on a failure, which is recorded. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_screen_scaling(element: FerroHandle, index: i64) -> f64 {
    guard(f64::NAN, || {
        screen_at(element, index).map(|screen| screen.scaling()).unwrap_or_else(|error| {
            error.record();
            f64::NAN
        })
    })
}

/// Calls `function(token, 0, 0)` on the UI thread when the screens change (one is added, removed,
/// or changes its bounds or scaling). Returns a subscription ID for
/// [`ferro_unsubscribe`](crate::ferro_unsubscribe), or a negative status. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_screens_on_changed(element: FerroHandle, function: FerroEventFn, token: i64) -> i64 {
    status_or_value(|| {
        let function = function.ok_or_else(|| Error::new(FERRO_NULL_POINTER, "the function is NULL"))?;
        let subscription = screens_of(element)?.changed(move || {
            // SAFETY: the caller gave a function of the `FerroEventFn` signature.
            unsafe { function(token, 0, 0) };
        });
        Ok(track(vec![subscription]))
    })
}

/// Tracks subscriptions under one ID of `ferro_unsubscribe`.
fn track(subscriptions: Vec<Subscription>) -> i64 {
    let held = RefCell::new(Some(subscriptions));
    crate::events::track(Disposable::create(move || drop(held.borrow_mut().take())))
}

// ---- windows -----------------------------------------------------------------------------------

fn window(handle: FerroHandle) -> Result<Ref<Window>> {
    thread::check()?;
    let object = handles::get(handle)?;
    object
        .cast::<Window>()
        .ok_or_else(|| Error::new(FERRO_TYPE_MISMATCH, format!("a {} is not a window", object.get_type().name())))
}

/// Writes the position of the window `window` (its top left corner, in physical pixels of the
/// desktop) to `*x` and `*y`. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_window_position(window: FerroHandle, x: *mut i64, y: *mut i64) -> FerroStatus {
    status(|| {
        if x.is_null() || y.is_null() {
            return Err(Error::new(FERRO_NULL_POINTER, "a result pointer is NULL"));
        }
        let position = self::window(window)?.position();
        // SAFETY: the caller passes pointers to two `int64_t`.
        unsafe {
            x.write(i64::from(position.x));
            y.write(i64::from(position.y));
        }
        Ok(())
    })
}

/// Moves the window `window` to `x`, `y` (physical pixels of the desktop). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_window_set_position(window: FerroHandle, x: i64, y: i64) -> FerroStatus {
    status(|| {
        let (Ok(x), Ok(y)) = (i32::try_from(x), i32::try_from(y)) else {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, "the position is out of range"));
        };
        self::window(window)?.set_position(PixelPoint { x, y });
        Ok(())
    })
}

/// Writes the size of the client area of the window of `element` (device-independent pixels) to
/// `*width` and `*height`, and its scaling (physical pixels per device-independent pixel) to
/// `*scaling` when it is not `NULL`. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_window_client_size(
    element: FerroHandle,
    width: *mut f64,
    height: *mut f64,
    scaling: *mut f64,
) -> FerroStatus {
    status(|| {
        if width.is_null() || height.is_null() {
            return Err(Error::new(FERRO_NULL_POINTER, "a result pointer is NULL"));
        }
        thread::check()?;
        let top_level = top_level_of(element)?;
        let size = top_level.client_size();
        // SAFETY: the caller passes pointers to two `double`, and NULL or a third.
        unsafe {
            width.write(size.width);
            height.write(size.height);
            if !scaling.is_null() {
                scaling.write(top_level.render_scaling());
            }
        }
        Ok(())
    })
}

/// Activates the window `window`: brings it to the front and gives it the keyboard focus, where the
/// platform lets an application do that. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_window_activate(window: FerroHandle) -> FerroStatus {
    status(|| {
        self::window(window)?.activate();
        Ok(())
    })
}

/// Calls `function(token, window, event)` on the UI thread for the events of the window of
/// `element`: [`FERRO_WINDOW_ACTIVATED`], [`FERRO_WINDOW_DEACTIVATED`], [`FERRO_WINDOW_MOVED`],
/// [`FERRO_WINDOW_RESIZED`], [`FERRO_WINDOW_SCALING`], [`FERRO_WINDOW_SAFE_AREA`]. The window's
/// handle is borrowed for the call. Returns a subscription ID for
/// [`ferro_unsubscribe`](crate::ferro_unsubscribe), or a negative status. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_window_on_event(element: FerroHandle, function: FerroEventFn, token: i64) -> i64 {
    status_or_value(|| {
        let function = function.ok_or_else(|| Error::new(FERRO_NULL_POINTER, "the function is NULL"))?;
        thread::check()?;
        let top_level = top_level_of(element)?;
        let notify = move |weak: &ferroui_base::WeakRef<TopLevel>, event: i64| {
            if let Some(top_level) = weak.upgrade() {
                call(function, token, (*top_level).upcast(), event);
            }
        };
        let weak = top_level.downgrade();
        let mut subscriptions = Vec::new();
        {
            let weak = weak.clone();
            subscriptions.push(top_level.scaling_changed(move || notify(&weak, FERRO_WINDOW_SCALING)));
        }
        if let Some(window) = top_level.cast::<WindowBase>() {
            let activated = weak.clone();
            subscriptions.push(window.activated(move || notify(&activated, FERRO_WINDOW_ACTIVATED)));
            let deactivated = weak.clone();
            subscriptions.push(window.deactivated(move || notify(&deactivated, FERRO_WINDOW_DEACTIVATED)));
            let moved = weak.clone();
            subscriptions.push(window.position_changed(move |_| notify(&moved, FERRO_WINDOW_MOVED)));
            let resized = weak.clone();
            subscriptions.push(window.resized(move |_| notify(&resized, FERRO_WINDOW_RESIZED)));
        }
        if let Some(insets) = top_level.insets_manager() {
            let weak = weak.clone();
            let disposable =
                insets.safe_area_changed(Rc::new(move |_: &SafeAreaChangedArgs| notify(&weak, FERRO_WINDOW_SAFE_AREA)));
            subscriptions.push(Subscription::new(disposable));
        }
        Ok(track(subscriptions))
    })
}

/// Calls a handler with the handle of `object`: the one it has, else one made for the call.
fn call(
    function: unsafe extern "C" fn(i64, FerroHandle, i64) -> i64,
    token: i64,
    object: &FerroObject,
    arg: i64,
) -> i64 {
    if let Some(handle) = handles::find(handles::address(object)) {
        // SAFETY: the caller gave a function of the `FerroEventFn` signature.
        return unsafe { function(token, handle, arg) };
    }
    let Ok(handle) = handles::insert(object.to_ref()) else { return 0 };
    // SAFETY: as above.
    let result = unsafe { function(token, handle, arg) };
    let _ = handles::release(handle);
    result
}

/// Calls `function(token, window, reason)` on the UI thread when the window `window` is asked to
/// close (by the user, by its owner, by the end of the application: `reason` is `1`, `2`, `3`, `0`
/// when the platform does not tell, plus `256` when the application itself asked); a result other
/// than `0` keeps the window open. Returns a subscription ID for
/// [`ferro_unsubscribe`](crate::ferro_unsubscribe), or a negative status. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_window_on_closing(window: FerroHandle, function: FerroEventFn, token: i64) -> i64 {
    status_or_value(|| {
        let function = function.ok_or_else(|| Error::new(FERRO_NULL_POINTER, "the function is NULL"))?;
        let window = self::window(window)?;
        let weak = window.downgrade();
        let subscription = window.closing(move |args| {
            let Some(window) = weak.upgrade() else { return };
            let reason = args.close_reason() as i64 + if args.is_programmatic() { 256 } else { 0 };
            if call(function, token, (*window).upcast(), reason) != 0 {
                args.set_cancel(true);
            }
        });
        Ok(track(vec![subscription]))
    })
}

/// Writes the safe area padding of the window of `element` (device-independent pixels the content
/// keeps clear of a notch, rounded corners, system bars) to the four pointers; zeros where the
/// platform has no insets. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_window_safe_area(
    element: FerroHandle,
    left: *mut f64,
    top: *mut f64,
    right: *mut f64,
    bottom: *mut f64,
) -> FerroStatus {
    status(|| {
        if left.is_null() || top.is_null() || right.is_null() || bottom.is_null() {
            return Err(Error::new(FERRO_NULL_POINTER, "a result pointer is NULL"));
        }
        thread::check()?;
        let padding =
            top_level_of(element)?.insets_manager().map(|insets| insets.safe_area_padding()).unwrap_or_default();
        // SAFETY: the caller passes pointers to four `double`.
        unsafe {
            left.write(padding.left);
            top.write(padding.top);
            right.write(padding.right);
            bottom.write(padding.bottom);
        }
        Ok(())
    })
}

/// Extends the client area of the window `window` into its title bar (`extend` true): the content
/// draws under the title bar, whose buttons stay, `title_bar_height` device-independent pixels high
/// (negative for the platform's height). `false` gives the title bar back. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_window_set_title_bar(window: FerroHandle, extend: bool, title_bar_height: f64) -> FerroStatus {
    status(|| {
        let window = self::window(window)?;
        if title_bar_height.is_nan() {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, "the height is NaN"));
        }
        window.set_value(Window::extend_client_area_title_bar_height_hint_property(), title_bar_height.max(-1.0));
        window.set_value(Window::extend_client_area_to_decorations_hint_property(), extend);
        Ok(())
    })
}

// ---- system settings ---------------------------------------------------------------------------

fn settings() -> Result<Rc<dyn IPlatformSettings>> {
    thread::check()?;
    FerroLocator::current()
        .get_service::<dyn IPlatformSettings>()
        .ok_or_else(|| Error::new(FERRO_NOT_SUPPORTED, "the platform has no settings (no platform is set up)"))
}

/// The system setting `setting`: [`FERRO_SETTING_DARK_MODE`], [`FERRO_SETTING_HIGH_CONTRAST`],
/// [`FERRO_SETTING_REDUCED_MOTION`], [`FERRO_SETTING_TRANSPARENCY`], [`FERRO_SETTING_ENERGY_SAVER`]
/// (each `1` or `0`) or [`FERRO_SETTING_ACCENT_COLOR`] (`0xAARRGGBB`); a negative status where no
/// platform is set up. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_system_setting(setting: i64) -> i64 {
    status_or_value(|| {
        let settings = settings()?;
        let colors = settings.get_color_values();
        Ok(match setting {
            FERRO_SETTING_DARK_MODE => i64::from(colors.theme_variant() == PlatformThemeVariant::Dark),
            FERRO_SETTING_HIGH_CONTRAST => {
                i64::from(colors.is_high_contrast() || colors.contrast_preference() == ColorContrastPreference::High)
            }
            FERRO_SETTING_REDUCED_MOTION => i64::from(!settings.animations_enabled()),
            FERRO_SETTING_TRANSPARENCY => i64::from(settings.transparency_enabled()),
            FERRO_SETTING_ENERGY_SAVER => i64::from(settings.energy_saver_enabled()),
            FERRO_SETTING_ACCENT_COLOR => i64::from(colors.accent_color1().to_uint32()),
            _ => return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{setting} is not a system setting"))),
        })
    })
}

/// Calls `function(token, 0, kind)` on the UI thread when system settings change: `kind` is `1` for
/// the colours (dark mode, high contrast, the accent colour), `2` for the accessibility settings
/// (reduced motion, transparency), `3` for the energy saver. Read the settings again with
/// [`ferro_system_setting`]. Returns a subscription ID for
/// [`ferro_unsubscribe`](crate::ferro_unsubscribe), or a negative status. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_system_on_changed(function: FerroEventFn, token: i64) -> i64 {
    status_or_value(|| {
        let function = function.ok_or_else(|| Error::new(FERRO_NULL_POINTER, "the function is NULL"))?;
        let settings = settings()?;
        let notify = move |kind: i64| {
            // SAFETY: the caller gave a function of the `FerroEventFn` signature.
            unsafe { function(token, 0, kind) };
        };
        let subscriptions: Vec<Rc<dyn IDisposable>> = vec![
            settings.color_values_changed(Rc::new(move |_: &PlatformColorValues| notify(1))),
            settings.accessibility_settings_changed(Rc::new(move || notify(2))),
            settings.energy_saver_changed(Rc::new(move || notify(3))),
        ];
        Ok(track(subscriptions.into_iter().map(Subscription::new).collect()))
    })
}
