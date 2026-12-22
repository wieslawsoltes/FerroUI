//! Lists of elements a control holds, as the commands of a command bar: .NET changes the ones an application fills, and reads the
//! ones FerroUI fills.

use crate::managed::{callbacks, peer_data, status_of};
use ferroui_base::{FerroObject, ObjectType, Ref, Upcast};
use ferroui_capi::{handle_of, object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT, FERRO_TYPE_MISMATCH};
use ferroui_controls::{CommandBar, CommandBarButton, CommandBarSeparator, CommandBarToggleButton, ICommandBarElement, ItemsControl, NavigationPage, TopLevel};
use std::cell::Cell;
use std::rc::Rc;

/// `made`: a list FerroUI fills changed.
const ELEMENTS: i32 = 4;

/// A control of an application that is a command of its own kind.
struct OwnCommand {
    object: Ref<FerroObject>,
    is_compact: Cell<bool>,
    is_in_overflow: Cell<bool>,
}

impl ICommandBarElement for OwnCommand {
    fn is_compact(&self) -> bool {
        self.is_compact.get()
    }

    fn set_is_compact(&self, value: bool) {
        self.is_compact.set(value);
    }

    fn is_in_overflow(&self) -> bool {
        self.is_in_overflow.get()
    }

    fn set_is_in_overflow(&self, value: bool) {
        self.is_in_overflow.set(value);
    }

    fn as_object(&self) -> Option<&FerroObject> {
        Some(&self.object)
    }
}

fn command_of(object: Ref<FerroObject>) -> Rc<dyn ICommandBarElement> {
    if let Some(button) = object.downcast_ref::<CommandBarButton>() {
        button.as_command_bar_element()
    } else if let Some(button) = object.downcast_ref::<CommandBarToggleButton>() {
        button.as_command_bar_element()
    } else if let Some(separator) = object.downcast_ref::<CommandBarSeparator>() {
        separator.as_command_bar_element()
    } else {
        Rc::new(OwnCommand { object, is_compact: Cell::new(false), is_in_overflow: Cell::new(false) })
    }
}

/// The elements of a list of a control, by its number, as [`ferro_avalonia_elements`] has them.
fn elements_of(object: &FerroObject, list: i32) -> Vec<Ref<FerroObject>> {
    fn all<T: ObjectType + Upcast<FerroObject>>(found: Option<impl IntoIterator<Item = Ref<T>>>) -> Vec<Ref<FerroObject>> {
        found.into_iter().flatten().map(|element| element.upcast()).collect()
    }
    let commands = |bar: &CommandBar| if list == 2 { bar.visible_primary_commands() } else { bar.overflow_items() };
    match list {
        2 | 3 => {
            let shown = object.downcast_ref::<CommandBar>().map(|bar| commands(bar).to_vec()).unwrap_or_default();
            shown.iter().filter_map(|command| Some(command.as_object()?.to_ref())).collect()
        }
        4 => all(object.downcast_ref::<ItemsControl>().map(ItemsControl::get_realized_containers)),
        5 => all(object.downcast_ref::<TopLevel>().map(|top| top.opened_popups())),
        6 => all(object.downcast_ref::<NavigationPage>().map(|page| page.navigation_stack().to_vec())),
        7 => all(object.downcast_ref::<NavigationPage>().map(|page| page.modal_stack().to_vec())),
        _ => Vec::new(),
    }
}

/// Takes `removed` elements at `index` out of a list of a control, and puts `count` others there. The lists by number: 0 the
/// commands of a command bar, 1 its secondary commands. UI thread only.
///
/// # Safety
/// `elements` holds `count` handles.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_change_elements(
    control: FerroHandle,
    list: i32,
    index: i32,
    removed: i32,
    elements: *const FerroHandle,
    count: i32,
) -> FerroStatus {
    let Some(object) = object_of(control) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(bar) = object.downcast_ref::<CommandBar>() else {
        return FERRO_TYPE_MISMATCH;
    };
    let (Ok(index), Ok(removed), Ok(count)) = (usize::try_from(index), usize::try_from(removed), usize::try_from(count)) else {
        return FERRO_INVALID_ARGUMENT;
    };
    let handles = match count {
        0 => &[],
        // SAFETY: the caller's.
        _ => unsafe { std::slice::from_raw_parts(elements, count) },
    };
    let commands: Option<Vec<_>> = handles.iter().map(|handle| object_of(*handle).map(command_of)).collect();
    let Some(commands) = commands else {
        return FERRO_BAD_HANDLE;
    };
    status_of(|| {
        let list = if list == 0 { bar.primary_commands() } else { bar.secondary_commands() };
        let index = index.min(list.count());
        let removed = removed.min(list.count() - index);
        if removed > 0 {
            list.remove_range(index, removed);
        }
        if !commands.is_empty() {
            list.insert_range(index, commands);
        }
    })
}

/// Writes the elements of a list FerroUI fills as handles, each with one more reference, and returns how many there are; without
/// room for them nothing is written. The lists by number: 2 the commands a command bar shows, 3 the ones in its overflow, 4 the
/// containers an items control shows items in, 5 the popups open in a window, 6 the pages of a navigation page and
/// 7 those over all. UI thread only.
///
/// # Safety
/// `elements` has room for `capacity` handles.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_elements(control: FerroHandle, list: i32, elements: *mut FerroHandle, capacity: i32) -> i32 {
    let Some(object) = object_of(control) else {
        return 0;
    };
    let found = elements_of(&object, list);
    if usize::try_from(capacity).is_ok_and(|capacity| capacity >= found.len()) && !elements.is_null() {
        for (index, element) in found.iter().enumerate() {
            // SAFETY: the caller's.
            unsafe { *elements.add(index) = handle_of(element.clone()).unwrap_or_default() };
        }
    }
    found.len() as i32
}

/// Has FerroUI tell .NET when a list it fills changes (`made`, 4). Once for a control; UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_watch_elements(control: FerroHandle) -> FerroStatus {
    let Some(object) = object_of(control) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(bar) = object.downcast_ref::<CommandBar>() else {
        return FERRO_TYPE_MISMATCH;
    };
    status_of(|| {
        for list in [bar.visible_primary_commands(), bar.overflow_items()] {
            let weak = object.downgrade();
            list.add_collection_changed(Rc::new(move |_| {
                let Some((object, calls)) = weak.upgrade().zip(callbacks()) else {
                    return;
                };
                if let Some(data) = peer_data(&object) {
                    // SAFETY: .NET gave the function and the data for this object.
                    unsafe { (calls.made)(data, ELEMENTS) };
                }
            }));
        }
    })
}
