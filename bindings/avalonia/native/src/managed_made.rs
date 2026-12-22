//! What FerroUI makes for a control of .NET: the content it gives one itself, and the values a template reads from it.

use crate::managed::{callbacks, peer_data, status_of};
use ferroui_base::{FerroObject, Visual};
use ferroui_capi::{handle_of, object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE};
use ferroui_controls::{ContentControl, GridLength, GridUnitType, PipsPager, ProgressBar, SplitView};
use std::rc::Rc;

const SETTINGS: i32 = 1;
const CONTENT: i32 = 2;
pub(crate) const SCREENS: i32 = 6;

/// Tells .NET that what it was made changed.
pub(crate) fn tell(object: &FerroObject, what: i32) {
    if let Some((data, calls)) = peer_data(object).zip(callbacks()) {
        // SAFETY: .NET gave the function and the data for this object.
        unsafe { (calls.made)(data, what) };
    }
}

fn length(length: GridLength) -> [f64; 2] {
    let unit = match length.grid_unit_type() {
        GridUnitType::Auto => 0.0,
        GridUnitType::Pixel => 1.0,
        GridUnitType::Star => 2.0,
    };
    [length.value(), unit]
}

fn settings_of(object: &FerroObject) -> Vec<f64> {
    if let Some(view) = object.downcast_ref::<SplitView>() {
        let settings = view.template_settings();
        let (column, row) = (length(settings.pane_column_grid_length()), length(settings.pane_row_grid_length()));
        return vec![settings.closed_pane_width(), settings.closed_pane_height(), column[0], column[1], row[0], row[1]];
    }
    if let Some(bar) = object.downcast_ref::<ProgressBar>() {
        let settings = bar.template_settings();
        return vec![
            settings.container_width(),
            settings.container2_width(),
            settings.container_animation_start_position(),
            settings.container_animation_end_position(),
            settings.container2_animation_start_position(),
            settings.container2_animation_end_position(),
            settings.indeterminate_starting_offset(),
            settings.indeterminate_ending_offset(),
        ];
    }
    if let Some(pager) = object.downcast_ref::<PipsPager>() {
        return pager.template_settings().pips().snapshot().iter().map(|page| f64::from(*page)).collect();
    }
    Vec::new()
}

/// Writes the values a template reads of a control (`TemplateSettings`), and returns how many there are; without room for them
/// nothing is written. Of a `SplitView`: the width and the height of the closed pane, then the length of the column and of the row of
/// the pane, each with its unit (0 automatic, 1 pixels, 2 a share). Of a `ProgressBar`: the widths of its two containers, the start
/// and the end of the animation of each, and the offsets an endless one begins and ends with. Of a `PipsPager`: the numbers of its
/// pages. UI thread only.
///
/// # Safety
/// `values` has room for `capacity` numbers.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_template_settings(control: FerroHandle, values: *mut f64, capacity: i32) -> i32 {
    let Some(object) = object_of(control) else {
        return 0;
    };
    let settings = settings_of(&object);
    if usize::try_from(capacity).is_ok_and(|capacity| capacity >= settings.len()) && !values.is_null() {
        // SAFETY: the caller's.
        unsafe { std::ptr::copy_nonoverlapping(settings.as_ptr(), values, settings.len()) };
    }
    settings.len() as i32
}

/// Has FerroUI tell .NET when the values a template reads of a control change (`made`, 1). Once for a control; UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_watch_template_settings(control: FerroHandle) -> FerroStatus {
    let Some(object) = object_of(control) else {
        return FERRO_BAD_HANDLE;
    };
    let weak = object.downgrade();
    let changed = move || {
        if let Some(object) = weak.upgrade() {
            tell(&object, SETTINGS);
        }
    };
    status_of(|| {
        if let Some(pager) = object.downcast_ref::<PipsPager>() {
            pager.template_settings().pips().add_collection_changed(Rc::new(move |_| changed()));
        } else if let Some(view) = object.downcast_ref::<SplitView>() {
            view.template_settings().property_changed(move |_| changed()).detach();
        } else if let Some(bar) = object.downcast_ref::<ProgressBar>() {
            bar.template_settings().property_changed(move |_| changed()).detach();
        }
    })
}

/// Has FerroUI tell .NET when it gives a control another content itself (`made`, 2), as the heading of a calendar. Once for a
/// control; UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_watch_content(control: FerroHandle) -> FerroStatus {
    let Some(object) = object_of(control) else {
        return FERRO_BAD_HANDLE;
    };
    status_of(|| {
        object
            .property_changed(|e| {
                if e.property() == ContentControl::content_property().as_property() {
                    tell(e.sender(), CONTENT);
                }
            })
            .detach();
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
    let mut open = control.visual_children().snapshot().to_vec();
    while let Some(visual) = open.pop() {
        if visual.name().is_some_and(|known| known == name) {
            return handle_of(visual.upcast()).unwrap_or_default();
        }
        open.extend(visual.visual_children().snapshot().iter().cloned());
    }
    0
}
