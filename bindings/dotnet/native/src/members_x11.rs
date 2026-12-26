//! Controls of an application in a window of another program for .NET, by the rules of [`crate::members`]: `XEmbedPlug`. All of that is for the
//! UI thread, on the X11 platform (`use_x11`, or `InitializeX11Platform` of .NET). And the thread of GTK, for what an application does there.

use crate::members_composition::{Completed, Told};
use ferroui_base::threading::Dispatcher;
use ferroui_base::{FerroLocator, LocatorExtensions, Ref};
use ferroui_capi::shim::{self, Outcome};
use ferroui_capi::{FerroHandle, FerroReleaseFn, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE};
use ferroui_capi_base::{opaque, FerroBaseColor, FerroBasePixelSize};
use ferroui_controls::embedding::EmbeddableControlRoot;
use ferroui_x11::interop::GtkInteropHelper;
use ferroui_x11::xlib::XID;
use ferroui_platform_integration::x11::XEmbedPlug;
use ferroui_x11::FerroX11Platform;
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};

/// The plug of a handle, with the root of its controls.
fn plug(this: FerroHandle) -> Outcome<(Rc<XEmbedPlug>, Ref<EmbeddableControlRoot>)> {
    let plug = opaque::get_rc::<XEmbedPlug>(this)?;
    let root = plug.try_root().ok_or_else(|| shim::fault(FERRO_BAD_HANDLE, "Cannot access a disposed object: XEmbedPlug"))?;
    Ok((plug, root))
}

/// Makes a plug.
///
/// # Safety
/// `out` can be written.
unsafe fn made(out: *mut FerroHandle, plug: impl FnOnce() -> Outcome<XEmbedPlug>) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        if FerroLocator::current().get_service::<FerroX11Platform>().is_none() {
            return Err(shim::fault(FERRO_INVALID_STATE, "The X11 platform is not registered"));
        }
        out.set(opaque::insert_rc(Rc::new(plug()?)));
        Ok(())
    })
}

/// Reads something of a plug.
///
/// # Safety
/// `out` can be written.
unsafe fn read<R>(this: FerroHandle, out: *mut R, value: impl FnOnce(&XEmbedPlug) -> R) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        out.set(value(&plug(this)?.0));
        Ok(())
    })
}

/// A plug nobody has embedded yet: the other program takes it by its window ([`ferro_avalonia_x_embed_plug_handle`]). The caller owns it.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_x_embed_plug_create(out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { made(out, || Ok(XEmbedPlug::create())) }
}

/// A plug in a window of the other program. The caller owns it.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_x_embed_plug_create_in(embedder_xid: isize, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe {
        made(out, || {
            if embedder_xid == 0 {
                return Err(shim::fault(FERRO_INVALID_ARGUMENT, "Value does not fall within the expected range."));
            }
            Ok(XEmbedPlug::create_in(embedder_xid as XID))
        })
    }
}

/// The root of the controls of a plug.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_x_embed_plug_root(this: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        out.set(shim::handle(&plug(this)?.1)?);
        Ok(())
    })
}

/// The window of a plug on the server.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_x_embed_plug_handle(this: FerroHandle, out: *mut isize) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { read(this, out, |plug| plug.handle() as isize) }
}

/// The color behind the controls of a plug.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_x_embed_plug_background_color(this: FerroHandle, out: *mut FerroBaseColor) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { read(this, out, |plug| FerroBaseColor::from_rust(&plug.background_color())) }
}

/// Gives a plug the color behind its controls.
#[no_mangle]
pub extern "C" fn ferro_avalonia_x_embed_plug_set_background_color(this: FerroHandle, value: FerroBaseColor) -> FerroStatus {
    shim::run(|| {
        plug(this)?.0.set_background_color(value.into_rust()?);
        Ok(())
    })
}

/// How many pixels a unit of the controls of a plug has.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_x_embed_plug_scale_factor(this: FerroHandle, out: *mut f64) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { read(this, out, XEmbedPlug::scale_factor) }
}

/// Says how many pixels a unit of the controls of a plug has.
#[no_mangle]
pub extern "C" fn ferro_avalonia_x_embed_plug_set_scale_factor(this: FerroHandle, value: f64) -> FerroStatus {
    shim::run(|| {
        plug(this)?.0.set_scale_factor(value);
        Ok(())
    })
}

/// Lays a plug out for a size in pixels and draws it before this returns: for each size while the user changes that of the window around it.
#[no_mangle]
pub extern "C" fn ferro_avalonia_x_embed_plug_process_interactive_resize(this: FerroHandle, size: FerroBasePixelSize) -> FerroStatus {
    shim::run(|| {
        plug(this)?.0.process_interactive_resize(size.into_rust()?);
        Ok(())
    })
}

/// Ends the window of a plug. Again it does nothing.
#[no_mangle]
pub extern "C" fn ferro_avalonia_x_embed_plug_dispose(this: FerroHandle) -> FerroStatus {
    shim::run(|| {
        opaque::get_rc::<XEmbedPlug>(this)?.dispose();
        Ok(())
    })
}

/// Starts GTK where nobody has, and calls on its thread: what the function does there it may do with GTK. Where GTK cannot be started it calls on
/// another thread, with the failure. Any thread.
///
/// # Safety
/// `completed` can be called with the data on any thread, once, and `completed_release` takes them.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_gtk_interop_helper_run_on_glib_thread(completed: Completed, completed_data: *mut c_void, completed_release: FerroReleaseFn) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let told = Told(unsafe { shim::callback(completed, completed_data, completed_release) }?);
        // Whoever comes first tells: the thread of GTK, or the task that hears that there is none.
        let told = Arc::new(Mutex::new(Some(told)));
        let take = |told: &Mutex<Option<Told>>| told.lock().unwrap_or_else(PoisonError::into_inner).take();
        let there = told.clone();
        let call = GtkInteropHelper::run_on_glib_thread(move || take(&there).map(|told| told.tell(Ok(0))));
        drop(Dispatcher::background_executor().spawn(async move {
            if let (Err(error), Some(told)) = (call.await, take(&told)) {
                told.tell(Err(shim::failed_as(FERRO_INVALID_STATE, &error)));
            }
        }));
        Ok(())
    })
}
