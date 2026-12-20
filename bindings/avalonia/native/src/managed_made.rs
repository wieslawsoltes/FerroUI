//! What FerroUI makes for a control of .NET: the elements it puts into the parts of a template itself, as the days of a
//! calendar, and the values a template reads from it.

use crate::managed::{callbacks, peer_data, status_of};
use ferroui_base::{FerroObject, Ref, StyledElement, Visual};
use ferroui_capi::{handle_of, object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_OK, FERRO_TYPE_MISMATCH};
use ferroui_controls::primitives::{CalendarButton, CalendarDayButton};
use ferroui_controls::{ContentControl, Control, GridLength, GridUnitType, ListBoxItem, Panel, PipsPager, ProgressBar, SplitView, ToolTip};
use std::ffi::c_void;
use std::rc::Rc;

const CHILDREN: i32 = 0;
const SETTINGS: i32 = 1;
const CONTENT: i32 = 2;
const TOOL_TIP: i32 = 3;
const VISUALS: i32 = 5;
pub(crate) const SCREENS: i32 = 6;

/// Tells .NET that what it was made changed.
pub(crate) fn tell(object: &FerroObject, what: i32) {
    if let Some((data, calls)) = peer_data(object).zip(callbacks()) {
        // SAFETY: .NET gave the function and the data for this object.
        unsafe { (calls.made)(data, what) };
    }
}

/// The class .NET has for an element FerroUI makes: 1 a day, 2 a month or a year of a calendar, 3 an item of a list, 0 another one.
fn class_of(object: &FerroObject) -> i32 {
    if object.is::<CalendarDayButton>() {
        1
    } else if object.is::<CalendarButton>() {
        2
    } else if object.is::<ListBoxItem>() {
        3
    } else {
        0
    }
}

/// Writes the children of a panel as handles, each with one more reference, and their classes (1 a day, 2 a month or a year of a
/// calendar, 3 an item of a list, 0 another one). Returns how many there are; without room for them nothing is written. UI thread
/// only.
///
/// # Safety
/// `handles` and `classes` have room for `capacity` values.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_made_children(panel: FerroHandle, handles: *mut FerroHandle, classes: *mut i32, capacity: i32) -> i32 {
    let Some(panel) = object_of(panel).and_then(|object| object.cast::<Panel>()) else {
        return 0;
    };
    let children = panel.children();
    let count = children.count();
    if usize::try_from(capacity).is_ok_and(|capacity| capacity >= count) && !handles.is_null() && !classes.is_null() {
        for index in 0..count {
            let child: Ref<FerroObject> = children.get(index).upcast();
            let class = class_of(&child);
            // SAFETY: the caller's.
            unsafe {
                *handles.add(index) = handle_of(child).unwrap_or_default();
                *classes.add(index) = class;
            }
        }
    }
    count as i32
}

/// Writes what an element shows as handles, each with one more reference, and returns how many there are; without room for them
/// nothing is written. UI thread only.
///
/// # Safety
/// `handles` has room for `capacity` values.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_visual_children(visual: FerroHandle, handles: *mut FerroHandle, capacity: i32) -> i32 {
    let Some(visual) = object_of(visual).and_then(|object| object.cast::<Visual>()) else {
        return 0;
    };
    let Some(children) = visual.visual_children_snapshot() else {
        return 0;
    };
    if usize::try_from(capacity).is_ok_and(|capacity| capacity >= children.len()) && !handles.is_null() {
        for (at, child) in children.iter().enumerate() {
            // SAFETY: the caller's.
            unsafe { handles.add(at).write(handle_of(child.clone().upcast()).unwrap_or_default()) };
        }
    }
    children.len() as i32
}

/// The .NET object of the control an element is in the template of, 0 where it has none. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_template_owner(element: FerroHandle) -> isize {
    let owner = object_of(element).and_then(|object| object.downcast_ref::<StyledElement>()?.templated_parent());
    owner.and_then(|owner| peer_data(&owner)).map_or(0, |data| data as isize)
}

/// Has FerroUI tell .NET when an element shows others (`made`, 5). Once for an element; UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_watch_visuals(visual: FerroHandle) -> FerroStatus {
    let Some(object) = object_of(visual) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(visual) = object.downcast_ref::<Visual>() else {
        return FERRO_TYPE_MISMATCH;
    };
    let weak = object.downgrade();
    status_of(|| {
        visual.visual_children().add_collection_changed(Rc::new(move |_| if let Some(object) = weak.upgrade() { tell(&object, VISUALS) }));
    })
}

/// Has FerroUI tell .NET when the children of a panel change (`made`, 0). Once for a panel; UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_watch_children(panel: FerroHandle) -> FerroStatus {
    let Some(object) = object_of(panel) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(panel) = object.downcast_ref::<Panel>() else {
        return FERRO_TYPE_MISMATCH;
    };
    let weak = object.downgrade();
    status_of(|| {
        panel.children().add_collection_changed(Rc::new(move |_| if let Some(object) = weak.upgrade() { tell(&object, CHILDREN) }));
    })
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

/// Gives the names of the classes an element has in FerroUI to `write`, one on each line. UI thread only.
///
/// # Safety
/// `write` takes `state`.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_classes(element: FerroHandle, write: unsafe extern "C" fn(*mut c_void, *const u8, i64), state: *mut c_void) -> FerroStatus {
    let Some(element) = object_of(element).and_then(|object| object.cast::<StyledElement>()) else {
        return FERRO_BAD_HANDLE;
    };
    let names = element.classes().snapshot().join("\n");
    // SAFETY: the caller's; the names live through the call.
    unsafe { write(state, names.as_ptr(), names.len() as i64) };
    FERRO_OK
}

/// Has FerroUI tell .NET when the tool tip of a control opens (`made`, 3). Once; UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_watch_tool_tips() -> FerroStatus {
    status_of(|| {
        ToolTip::is_open_property()
            .changed()
            .subscribe(|e| {
                if e.sender().downcast_ref::<Control>().is_some_and(ToolTip::get_is_open) {
                    tell(e.sender(), TOOL_TIP);
                }
            })
            .detach();
    })
}

/// The tool tip of a control that FerroUI made when it opened: its handle, or `0`. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_tool_tip(control: FerroHandle) -> FerroHandle {
    object_of(control)
        .and_then(|object| object.cast::<Control>())
        .and_then(|control| control.get_value(ToolTip::tool_tip_property()))
        .and_then(|tip| handle_of(tip.upcast()))
        .unwrap_or_default()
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
