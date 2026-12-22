//! Members that are given an object of any class, by the rules of [`crate::members`]: it comes as a resource does ([`ValueForm`]), and is kept as long as
//! FerroUI has it. What .NET has beside an object comes with it, under the name it has there.

use crate::managed::template_numbered;
use crate::managed_resources::{managed_object, value_of, ValueForm};
use crate::managed_styles::are_equal;
use crate::members_controls::Handler;
use ferroui_base::{FerroObject, Ref};
use ferroui_capi::shim::{self, FerroReleaseFn, Outcome};
use ferroui_capi::{FerroHandle, FerroStatus};
use ferroui_capi_controls::enums;
use ferroui_controls::notifications::WindowNotificationManager;
use ferroui_controls::templates::IDataTemplate;
use ferroui_controls::{language_binding, ComboBox, Control, PreviewTarget, TopLevel};
use std::ffi::{c_char, c_void};
use std::rc::Rc;
use std::time::Duration;

/// A function of an application that need not be there. It lives until FerroUI lets go of it.
///
/// # Safety
/// `release` may be called with `data` once, on the UI thread.
unsafe fn optional_function(handler: Handler, data: *mut c_void, release: FerroReleaseFn) -> Outcome<Option<Rc<dyn Fn()>>> {
    if handler.is_none() {
        return Ok(None);
    }
    // SAFETY: the caller's.
    let function = unsafe { shim::callback(handler, data, release) }?;
    // SAFETY: the function takes the data it came with.
    Ok(Some(Rc::new(move || unsafe { function.function()(function.user_data()) })))
}

/// Installs a manager of notifications in a window, 0 for none. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_window_notification_manager_install(object: FerroHandle, host: FerroHandle) -> FerroStatus {
    shim::run(|| {
        let manager = shim::object::<WindowNotificationManager>(object)?;
        if let Some(host) = shim::optional_object::<TopLevel>(host)? {
            language_binding::install_notifications(&manager, &host);
        }
        Ok(())
    })
}

/// Shows a notification: what it says, its kind, how many microseconds it stays (five seconds without a number, and until it is closed with 0), what runs
/// when it is clicked and when it is closed, and its classes, each with a zero after it. UI thread only.
///
/// # Safety
/// `content` is one value, `classes` is a text of `classes_length` bytes where there is one, and each function is released once, on the UI thread.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_window_notification_manager_show(
    object: FerroHandle,
    content: *const ValueForm,
    type_: i32,
    has_expiration: bool,
    expiration: i64,
    on_click: Handler,
    on_click_data: *mut c_void,
    on_click_release: FerroReleaseFn,
    on_close: Handler,
    on_close_data: *mut c_void,
    on_close_release: FerroReleaseFn,
    has_classes: bool,
    classes: *const c_char,
    classes_length: i64,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for both: each is taken before anything else can fail.
        let (on_click, on_close) = unsafe { (optional_function(on_click, on_click_data, on_click_release)?, optional_function(on_close, on_close_data, on_close_release)?) };
        // SAFETY: the caller's.
        let (content, classes) = unsafe { (value_of(shim::value(content)?), if has_classes { Some(shim::text(classes, classes_length)?) } else { None }) };
        let (manager, type_) = (shim::object::<WindowNotificationManager>(object)?, enums::notification_type_from(type_)?);
        let expiration = has_expiration.then(|| Duration::from_micros(expiration.max(0).unsigned_abs()));
        let classes = classes.map(|classes| classes.split_terminator('\0').collect::<Vec<_>>());
        manager.show_with(content.unwrap_or_else(|| Rc::new(String::new())), type_, expiration, on_click, on_close, classes.as_deref());
        Ok(())
    })
}

/// Closes the notifications that say what is given, or what .NET finds equal to it. UI thread only.
///
/// # Safety
/// `content` is one value.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_window_notification_manager_close(object: FerroHandle, content: *const ValueForm) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let Some(content) = (unsafe { value_of(shim::value(content)?) }) else { return Ok(()) };
        let given = managed_object(&*content);
        for card in language_binding::notifications(&*shim::object::<WindowNotificationManager>(object)?) {
            let is_it = card.content().is_some_and(|shown| *shown == *content || given.as_ref().zip(managed_object(&*shown)).is_some_and(|(given, shown)| are_equal(&shown, given)));
            if is_it {
                card.close();
            }
        }
        Ok(())
    })
}

/// Has a combo box show an object in its box, as a class derived from it may. UI thread only.
///
/// # Safety
/// `value` is one value.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_combo_box_set_selection_box_item(object: FerroHandle, value: *const ValueForm) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let value = unsafe { value_of(shim::value(value)?) };
        shim::object::<ComboBox>(object)?.set_selection_box_item(value);
        Ok(())
    })
}

/// The control the previewer shows for an object, which comes as what it is of the three: an object of FerroUI, a style, or a data template by its handle;
/// 0 for the others. With it comes the control it is previewed with, and the data context of a data template. UI thread only.
///
/// # Safety
/// `data_context` is one value, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_design_create_preview_with_control(
    avalonia_object: FerroHandle,
    i_style: FerroHandle,
    i_data_template: i64,
    preview_with: FerroHandle,
    data_context: *const ValueForm,
    out: *mut FerroHandle,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for both.
        let (out, data_context) = unsafe { (shim::out(out)?, value_of(shim::value(data_context)?)) };
        let (object, style): (Option<Ref<FerroObject>>, Option<Ref<FerroObject>>) = (shim::optional_object(avalonia_object)?, shim::optional_object(i_style)?);
        let target = match (style.or(object), template_numbered(i_data_template)) {
            (Some(object), _) => PreviewTarget::Object(object),
            (None, Some(template)) => PreviewTarget::DataTemplate(template as Rc<dyn IDataTemplate>),
            (None, None) => PreviewTarget::Other,
        };
        let shown = language_binding::preview(&target, shim::optional_object::<Control>(preview_with)?, data_context);
        out.set(shown.map_or(Ok(0), |shown| shim::handle(&shown))?);
        Ok(())
    })
}
