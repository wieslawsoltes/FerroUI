//! The view of an application in an element of a web page for .NET, by the rules of [`crate::members`]: `AvaloniaView` there, [`FerroView`] here.
//!
//! An object of the page does not cross the C ABI, as each runtime in the page has values of its own: .NET names an element by its ID, or by the
//! number under which it keeps the element at the page ([`view_in`]).

use ferroui_browser::interop::{dom_helper, JsObject};
use ferroui_browser::BrowserWindowingPlatform;
use ferroui_platform_integration::browser::FerroView;
use ferroui_capi::shim::{self, Outcome};
use ferroui_capi::{FerroHandle, FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE};
use ferroui_capi_base::opaque;
use ferroui_controls::Control;
use std::ffi::c_char;

/// The global object of the page, which is there once the application is set up.
fn page() -> Outcome<JsObject> {
    let global = BrowserWindowingPlatform::global_this();
    if global.is_undefined() {
        return Err(shim::fault(FERRO_INVALID_STATE, "Browser backend wasn't initialized. GlobalThis is null."));
    }
    Ok(global)
}

/// Shows a view in the element .NET keeps at the page under a number. UI thread only.
///
/// # Safety
/// `out` can be written.
pub(crate) unsafe fn view_in(element: isize, out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        page()?;
        let Some(host) = dom_helper::object_of_host(element) else {
            return Err(shim::fault(FERRO_INVALID_ARGUMENT, "The element of the view is not at the page."));
        };
        out.set(opaque::insert_rc(FerroView::with_host(host)));
        Ok(())
    })
}

/// Shows a view in the element with an ID. The caller owns the view. UI thread only.
///
/// # Safety
/// `div_id` has `div_id_length` bytes of UTF-8, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_ferro_view_new(div_id: *const c_char, div_id_length: i64, out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for both.
        let (div_id, out) = unsafe { (shim::text(div_id, div_id_length)?, shim::out(out)?) };
        let Some(host) = dom_helper::get_element_by_id(div_id, &page()?) else {
            return Err(shim::failed_as(FERRO_INVALID_ARGUMENT, &format_args!("Element with id '{div_id}' was not found in the html document.")));
        };
        out.set(opaque::insert_rc(FerroView::with_host(host)));
        Ok(())
    })
}

/// The content of a view, 0 for none. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_ferro_view_content(this: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        out.set(shim::optional_handle(opaque::get_rc::<FerroView>(this)?.content().as_ref())?);
        Ok(())
    })
}

/// Shows a control in a view, or nothing for 0. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_ferro_view_set_content(this: FerroHandle, value: FerroHandle) -> FerroStatus {
    shim::run(|| {
        opaque::get_rc::<FerroView>(this)?.set_content(shim::optional_object::<Control>(value)?);
        Ok(())
    })
}

/// The window of a view, the root of its content. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_ferro_view_top_level(this: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        out.set(shim::handle(&opaque::get_rc::<FerroView>(this)?.top_level())?);
        Ok(())
    })
}
