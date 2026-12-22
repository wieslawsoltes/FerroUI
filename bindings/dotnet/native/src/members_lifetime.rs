//! The lifetime of a desktop application, by the rules of [`crate::members`]: what the C ABI has no function for yet. The main loop is that of the
//! dispatcher .NET has for the thread, whose platform may be one of .NET ([`crate::managed_jobs`]).
//!
//! An event with arguments has one function ([`Said`]): what it says is a number and a text, and what a handler answers is a number.

use crate::managed_jobs::MAIN_LOOP;
use ferroui_base::reactive::Subscription;
use ferroui_capi::shim::{self, FerroReleaseFn};
use ferroui_capi::{FerroHandle, FerroStatus, FERRO_OK};
use ferroui_capi_base::opaque;
use ferroui_controls::application_lifetimes::{ClassicDesktopStyleApplicationLifetime, ISetupApplicationLifetime};
use ferroui_controls::{language_binding, AppBuilder};
use std::ffi::{c_char, c_void};
use std::sync::atomic::{AtomicBool, Ordering};

/// A function that hears an event with arguments: it gets its data, a number and a text, and gives a number.
pub type Said = Option<unsafe extern "C" fn(*mut c_void, i64, *const u8, i64) -> i64>;

/// Has `handler` hear an event of an opaque object, for as long as there is the subscription in `out`. `subscribe` gets what tells it.
///
/// # Safety
/// `release` may be called with `data` once, on the UI thread, and `out` can be written.
pub(crate) unsafe fn hear_said<T: 'static>(
    object: FerroHandle,
    (handler, data, release): (Said, *mut c_void, FerroReleaseFn),
    out: *mut FerroHandle,
    subscribe: impl FnOnce(&T, Box<dyn Fn(i64, &str) -> i64>) -> Subscription,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for both.
        let (handler, out) = unsafe { (shim::callback(handler, data, release)?, shim::out(out)?) };
        let object = opaque::get_rc::<T>(object)?;
        // SAFETY: the function takes the data it came with, and the text lives through the call.
        let tell = move |number: i64, text: &str| unsafe { handler.function()(handler.user_data(), number, text.as_ptr(), text.len() as i64) };
        out.set(opaque::insert::<Subscription>(subscribe(&object, Box::new(tell))));
        Ok(())
    })
}

/// Texts as one, with a zero after each.
pub(crate) fn ended<T: AsRef<str>>(texts: &[T]) -> String {
    texts.iter().flat_map(|text| [text.as_ref(), "\0"]).collect()
}

/// The texts of one with a zero after each.
///
/// # Safety
/// `texts` has `length` bytes.
pub(crate) unsafe fn split(texts: *const c_char, length: i64) -> shim::Outcome<Vec<String>> {
    // SAFETY: the caller's.
    Ok(unsafe { shim::text(texts, length) }?.split_terminator('\0').map(str::to_owned).collect())
}

/// Makes a lifetime whose main loop is that of the dispatcher of .NET.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_classic_desktop_style_application_lifetime_new(out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        let lifetime = ClassicDesktopStyleApplicationLifetime::new();
        language_binding::host_main_loop(&lifetime, MAIN_LOOP);
        out.set(opaque::insert_rc(lifetime));
        Ok(())
    })
}

/// The arguments of the application, each with a zero after it, where it has some.
///
/// # Safety
/// `buffer` has room for `capacity` bytes, and `length` and `present` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_classic_desktop_style_application_lifetime_args(
    object: FerroHandle,
    buffer: *mut c_char,
    capacity: i64,
    length: *mut i64,
    present: *mut bool,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let (text, present) = unsafe { (shim::text_out(buffer, capacity, length)?, shim::out(present)?) };
        let args = opaque::get_rc::<ClassicDesktopStyleApplicationLifetime>(object)?.args();
        present.set(args.is_some());
        text.set(&ended(&args.unwrap_or_default()))?;
        Ok(())
    })
}

/// Sets the arguments of the application, each with a zero after it, or none.
///
/// # Safety
/// `value` has `value_length` bytes where there are some.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_classic_desktop_style_application_lifetime_set_args(
    object: FerroHandle,
    has_value: bool,
    value: *const c_char,
    value_length: i64,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let args = if has_value { Some(unsafe { split(value, value_length) }?) } else { None };
        opaque::get_rc::<ClassicDesktopStyleApplicationLifetime>(object)?.set_args(args);
        Ok(())
    })
}

/// Starts the application with its arguments, each with a zero after it, and gives the exit code when its main loop is over. UI thread only.
///
/// # Safety
/// `args` has `args_length` bytes, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_classic_desktop_style_application_lifetime_start_core(
    object: FerroHandle,
    args: *const c_char,
    args_length: i64,
    out: *mut i32,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let (args, out) = unsafe { (split(args, args_length)?, shim::out(out)?) };
        out.set(opaque::get_rc::<ClassicDesktopStyleApplicationLifetime>(object)?.start(&args));
        Ok(())
    })
}

/// Has the lifetime hear of the windows, before there is a platform. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_classic_desktop_style_application_lifetime_i_setup_application_lifetime_before_app_init(object: FerroHandle) -> FerroStatus {
    shim::run(|| {
        opaque::get_rc::<ClassicDesktopStyleApplicationLifetime>(object)?.before_app_init();
        Ok(())
    })
}

/// Has the lifetime hear of a shutdown the platform of FerroUI asks for. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_classic_desktop_style_application_lifetime_after_app_init(object: FerroHandle) -> FerroStatus {
    shim::run(|| {
        opaque::get_rc::<ClassicDesktopStyleApplicationLifetime>(object)?.after_app_init();
        Ok(())
    })
}

/// A platform of .NET asks for a shutdown: whether somebody cancelled it. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_classic_desktop_style_application_lifetime_request_shutdown(object: FerroHandle, is_os_shutdown: bool, out: *mut bool) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        let lifetime = opaque::get_rc::<ClassicDesktopStyleApplicationLifetime>(object)?;
        out.set(language_binding::request_shutdown(&lifetime, is_os_shutdown));
        Ok(())
    })
}

/// Tells a function when the application starts: its arguments, each with a zero after it.
///
/// # Safety
/// `handler_release` may be called with `handler_data` once, on the UI thread, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_classic_desktop_style_application_lifetime_startup(
    object: FerroHandle,
    handler: Said,
    handler_data: *mut c_void,
    handler_release: FerroReleaseFn,
    out: *mut FerroHandle,
) -> FerroStatus {
    let subscribe = |lifetime: &ClassicDesktopStyleApplicationLifetime, tell: Box<dyn Fn(i64, &str) -> i64>| {
        lifetime.startup(move |e| {
            tell(0, &ended(e.args()));
        })
    };
    // SAFETY: the caller's.
    unsafe { hear_said(object, (handler, handler_data, handler_release), out, subscribe) }
}

/// Tells a function when a shutdown is asked for: 1 where the system shuts down. An answer that is not 0 cancels it.
///
/// # Safety
/// `handler_release` may be called with `handler_data` once, on the UI thread, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_classic_desktop_style_application_lifetime_shutdown_requested(
    object: FerroHandle,
    handler: Said,
    handler_data: *mut c_void,
    handler_release: FerroReleaseFn,
    out: *mut FerroHandle,
) -> FerroStatus {
    let subscribe = |lifetime: &ClassicDesktopStyleApplicationLifetime, tell: Box<dyn Fn(i64, &str) -> i64>| {
        lifetime.shutdown_requested(move |e| {
            if tell(i64::from(e.is_os_shutdown()), "") != 0 {
                e.set_cancel(true);
            }
        })
    };
    // SAFETY: the caller's.
    unsafe { hear_said(object, (handler, handler_data, handler_release), out, subscribe) }
}

/// Tells a function when the application ends: its exit code. The answer is the exit code from then on.
///
/// # Safety
/// `handler_release` may be called with `handler_data` once, on the UI thread, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_classic_desktop_style_application_lifetime_exit(
    object: FerroHandle,
    handler: Said,
    handler_data: *mut c_void,
    handler_release: FerroReleaseFn,
    out: *mut FerroHandle,
) -> FerroStatus {
    let subscribe = |lifetime: &ClassicDesktopStyleApplicationLifetime, tell: Box<dyn Fn(i64, &str) -> i64>| {
        lifetime.exit(move |e| e.set_application_exit_code(tell(i64::from(e.application_exit_code()), "") as i32))
    };
    // SAFETY: the caller's.
    unsafe { hear_said(object, (handler, handler_data, handler_release), out, subscribe) }
}

/// Whether an application was set up in this process.
static IS_SET_UP: AtomicBool = AtomicBool::new(false);

/// Begins to set up an application that has these parts, and refuses that where one is missing or it is not the first.
#[no_mangle]
pub extern "C" fn ferro_avalonia_app_builder_begin_setup(
    runtime_platform_services: bool,
    windowing_subsystem: bool,
    rendering_subsystem: bool,
    text_shaping_subsystem: bool,
    app_factory: bool,
) -> FerroStatus {
    shim::run(|| {
        let has = [runtime_platform_services, windowing_subsystem, rendering_subsystem, text_shaping_subsystem, app_factory];
        if AppBuilder::check_setup(has, IS_SET_UP.load(Ordering::Acquire)) {
            IS_SET_UP.store(true, Ordering::Release);
        }
        Ok(())
    })
}

/// Has an application be set up again in this process, for tests.
#[no_mangle]
pub extern "C" fn ferro_avalonia_app_builder_reset_setup_for_unit_tests() -> FerroStatus {
    IS_SET_UP.store(false, Ordering::Release);
    FERRO_OK
}
