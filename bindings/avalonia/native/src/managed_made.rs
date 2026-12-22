//! What FerroUI makes for a control of .NET: the parts of a template, and the pages of a pager.

use crate::managed::{callbacks, peer_data, status_of};
use ferroui_base::{FerroObject, Ref, Visual};
use ferroui_capi::{handle_of, object_of, FerroHandle, FerroStatus, FERRO_TYPE_MISMATCH};
use ferroui_controls::PipsPagerTemplateSettings;
use std::rc::Rc;

const PIPS: i32 = 1;
pub(crate) const SCREENS: i32 = 6;

/// Tells .NET that what it was made changed.
pub(crate) fn tell(object: &FerroObject, what: i32) {
    if let Some((data, calls)) = peer_data(object).zip(callbacks()) {
        // SAFETY: .NET gave the function and the data for this object.
        unsafe { (calls.made)(data, what) };
    }
}

/// Writes the numbers of the pages the template of a `PipsPager` shows, from its settings, and returns how many there are; without room
/// for them nothing is written. UI thread only.
///
/// # Safety
/// `settings` is the address of the settings, and `pips` has room for `capacity` numbers.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_pips(settings: *const FerroObject, pips: *mut i32, capacity: i32) -> i32 {
    // SAFETY: the caller's.
    let Some(settings) = (unsafe { &*settings }).downcast_ref::<PipsPagerTemplateSettings>() else { return 0 };
    let pages = settings.pips().snapshot();
    if usize::try_from(capacity).is_ok_and(|capacity| capacity >= pages.len()) && !pips.is_null() {
        // SAFETY: the caller's.
        unsafe { std::ptr::copy_nonoverlapping(pages.as_ptr(), pips, pages.len()) };
    }
    pages.len() as i32
}

/// Has FerroUI tell .NET when these pages change (`made`, 1). Once for the settings of a pager; UI thread only.
///
/// # Safety
/// `settings` is the address of the settings.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_watch_pips(settings: *const FerroObject) -> FerroStatus {
    // SAFETY: the caller's.
    let object = unsafe { &*settings };
    let Some(settings) = object.downcast_ref::<PipsPagerTemplateSettings>() else { return FERRO_TYPE_MISMATCH };
    let weak = object.downgrade();
    status_of(|| {
        settings.pips().add_collection_changed(Rc::new(move |_| {
            if let Some(object) = weak.upgrade() {
                tell(&object, PIPS);
            }
        }));
    })
}

/// The element named `name` (UTF-8) in the template of a control, where the template is one of FerroUI: its handle, or `0`. UI
/// thread only.
///
/// # Safety
/// `name` has `length` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_part(control: FerroHandle, name: *const u8, length: i64) -> FerroHandle {
    let (Some(object), Ok(length)) = (object_of(control), usize::try_from(length)) else {
        return 0;
    };
    // SAFETY: the caller's.
    let Ok(name) = std::str::from_utf8(unsafe { std::slice::from_raw_parts(name, length) }) else {
        return 0;
    };
    let Some(control) = object.cast::<Visual>() else {
        return 0;
    };
    let owner: Ref<FerroObject> = control.clone().upcast();
    let mut open = control.visual_children().snapshot().to_vec();
    while let Some(visual) = open.pop() {
        if visual.name().is_some_and(|known| known == name) && visual.templated_parent().is_some_and(|parent| parent == owner) {
            return handle_of(visual.upcast()).unwrap_or_default();
        }
        open.extend(visual.visual_children().snapshot().iter().cloned());
    }
    0
}
