//! The name of the application (the area `app-name`, docs/c-abi.md, sections 5 and 17.1):
//! [`ferro_app_set_name`] keeps the name and installs the hook that gives it to the application
//! [`ferro_app_run`](crate::ferro_app_run) or [`ferro_app_init_hosted`](crate::ferro_app_init_hosted)
//! sets up. They only look at the slot of the hook ([`name_application`]), so the code that names the
//! application is linked where `ferro_app_set_name` is.

use crate::error::{status, Error};
use crate::thread;
use crate::{FerroStatus, FERRO_INVALID_ARGUMENT};
use std::ffi::c_char;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::Mutex;
#[cfg(doc)]
use crate::ferro_app_run;

/// The name [`ferro_app_set_name`] gives the application [`ferro_app_run`] sets up.
static NAME: Mutex<Option<String>> = Mutex::new(None);

/// What gives the application of a builder the name of [`ferro_app_set_name`] ([`name_builder`]):
/// empty until the name is set, so [`ferro_app_run`] and
/// [`ferro_app_init_hosted`](crate::ferro_app_init_hosted) only look at it, and the code that
/// names the application is linked where `ferro_app_set_name` is (docs/c-abi.md, section 17.2).
static NAMING: AtomicPtr<()> = AtomicPtr::new(std::ptr::null_mut());

/// Names the application: the name the system shows for it (on macOS the application menu, its
/// About, Hide and Quit items, and the process name), instead of "FerroUI Application". `name` is
/// UTF-8 of `length` bytes, as [`ferro_set_str`](crate::ferro_set_str) takes text, and holds more
/// than white space ([`FERRO_INVALID_ARGUMENT`]). Called before [`ferro_app_run`] or
/// [`ferro_app_init_hosted`](crate::ferro_app_init_hosted), the name is given to the application
/// they set up (the process name and the default application menu of macOS are made with it);
/// called on the UI thread of an application that is set up, it renames it at once (what the
/// system made with the earlier name stays). A call on another thread while one of them sets the
/// application up can come too late for that setup: the name is then given by the next call on
/// the UI thread. Any thread.
///
/// # Safety
/// `name` points to `length` bytes, as for [`ferro_set_str`](crate::ferro_set_str).
#[no_mangle]
pub unsafe extern "C" fn ferro_app_set_name(name: *const c_char, length: i64) -> FerroStatus {
    status(|| {
        // SAFETY: the caller passes a string as `ferro_set_str` documents.
        let name = unsafe { crate::strings::borrowed(name, length) }?;
        if name.trim().is_empty() {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, "the name is empty"));
        }
        let mut held = NAME.lock().map_err(|_| Error::new(crate::FERRO_ERROR, "the name is poisoned"))?;
        *held = Some(name.to_owned());
        drop(held);
        NAMING.store(name_builder as fn(&ferroui_controls::AppBuilder) as *mut (), Ordering::Release);
        // An application that is set up already is renamed on its UI thread.
        if thread::check().is_ok() {
            if let Some(app) = ferroui_controls::Application::current() {
                app.set_name(Some(name.to_owned()));
            }
        }
        Ok(())
    })
}

/// Has `builder` give its application the name of [`ferro_app_set_name`] once it is set up, if the
/// name was set: what [`ferro_app_run`] and [`ferro_app_init_hosted`](crate::ferro_app_init_hosted)
/// call before the setup.
#[cfg_attr(not(all(any(feature = "desktop", feature = "desktop-quartz"), not(target_os = "android"))), allow(dead_code))]
#[inline]
pub(crate) fn name_application(builder: &ferroui_controls::AppBuilder) {
    // Through `black_box`: the optimizer would otherwise see that the one value ever stored is
    // `name_builder` and call it directly, which would link it into every application.
    let naming = std::hint::black_box(&NAMING).load(Ordering::Acquire);
    if !naming.is_null() {
        // SAFETY: only `ferro_app_set_name` stores, and it stores `name_builder`.
        let naming = unsafe { std::mem::transmute::<*mut (), fn(&ferroui_controls::AppBuilder)>(naming) };
        naming(builder);
    }
}

/// The hook of [`name_application`]: [`apply_name`] after the setup of the application of `builder`.
fn name_builder(builder: &ferroui_controls::AppBuilder) {
    let _ = builder.after_application_setup(apply_name);
}

/// Gives the application a builder set up the name of [`ferro_app_set_name`], if one was set: the
/// hook of `after_application_setup` of [`ferro_app_run`] and of
/// [`ferro_app_init_hosted`](crate::ferro_app_init_hosted).
fn apply_name(builder: &ferroui_controls::AppBuilder) {
    let name = NAME.lock().ok().and_then(|name| name.clone());
    if let (Some(app), Some(name)) = (builder.instance(), name) {
        app.set_name(Some(name));
    }
}

