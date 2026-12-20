//! The selection of an items control of .NET is the one of its FerroUI control: the pointer, the keys and
//! the items change it here. .NET is told the whole selection as ranges of indexes and gives one back the
//! same way; each side compares what it gets with what it has, so that a change goes over once.

use crate::managed::{callbacks, status_of};
use crate::managed_input::data_of;
use ferroui_base::input::NavigationDirection;
use ferroui_base::interactivity::{IRoutedEventArgs, Interactive, RoutingStrategies};
use ferroui_base::reactive::IDisposable;
use ferroui_base::{FerroObject, Ref, Upcast};
use ferroui_capi::{known_handle, object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT};
use ferroui_controls::primitives::SelectingItemsControl;
use ferroui_controls::selection::{ISelectionModel, SelectionModelExtensions};
use std::cell::Cell;
use std::rc::Rc;

ferroui_base::ferro_thread_local! {
    static LISTENING: Cell<bool> = const { Cell::new(false) };
}

/// Tells .NET the selections of its controls from now on.
pub(crate) fn listen(object: &FerroObject) {
    if !object.is::<SelectingItemsControl>() || LISTENING.with(|listening| listening.replace(true)) {
        return;
    }
    SelectingItemsControl::selection_changed_event()
        .add_class_handler_untyped(
            SelectingItemsControl::TYPE,
            |target: &Interactive, args: &dyn IRoutedEventArgs| {
                let object: &FerroObject = target.upcast();
                if known_handle(object).is_some() && args.as_routed_event_args().is_source(object) {
                    if let Some(control) = object.downcast_ref::<SelectingItemsControl>() {
                        report(control);
                    }
                }
            },
            RoutingStrategies::DIRECT.union(RoutingStrategies::BUBBLE),
            true,
        )
        .detach();
}

/// The selected indexes as pairs: the first and the last of each range.
fn ranges_of(selection: &Rc<dyn ISelectionModel>) -> Vec<i32> {
    let indexes = selection.selected_indexes();
    let mut ranges: Vec<i32> = Vec::new();
    for index in (0..indexes.count()).map(|i| indexes.get(i)) {
        match ranges.last_mut() {
            Some(last) if *last + 1 == index => *last = index,
            _ => ranges.extend([index, index]),
        }
    }
    ranges
}

fn report(control: &SelectingItemsControl) {
    let data = data_of(control.upcast());
    let Some(calls) = callbacks().filter(|_| !data.is_null()) else {
        return;
    };
    let selection = control.selection();
    let ranges = ranges_of(&selection);
    // SAFETY: .NET gave the function and the data; the ranges live through the call.
    unsafe {
        (calls.selection_changed)(data, ranges.as_ptr(), (ranges.len() / 2) as i32, selection.selected_index(), selection.anchor_index());
    }
}

fn control_of(handle: FerroHandle) -> Option<Ref<SelectingItemsControl>> {
    object_of(handle)?.cast::<SelectingItemsControl>()
}

/// Selects the items of `count` ranges, pairs of a first and a last index; `selected_index` is the one the
/// control gives as its selected one. UI thread only.
///
/// # Safety
/// `ranges` points to two values for each range.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_selection_set(
    control: FerroHandle,
    ranges: *const i32,
    count: i32,
    selected_index: i32,
    anchor: i32,
) -> FerroStatus {
    let Some(control) = control_of(control) else {
        return FERRO_BAD_HANDLE;
    };
    let Ok(length) = usize::try_from(count).map(|count| count * 2) else {
        return FERRO_INVALID_ARGUMENT;
    };
    // SAFETY: the caller's.
    let ranges = if length == 0 { &[] } else { unsafe { std::slice::from_raw_parts(ranges, length) } };
    status_of(|| {
        let selection = control.selection();
        if ranges_of(&selection) == ranges && selection.selected_index() == selected_index {
            if selection.anchor_index() != anchor {
                selection.set_anchor_index(anchor);
            }
            return;
        }
        let operation = SelectionModelExtensions::batch_update(&selection);
        selection.clear();
        if selected_index >= 0 {
            selection.select(selected_index);
        }
        for range in ranges.chunks_exact(2) {
            if range[0] != range[1] || range[0] != selected_index {
                selection.select_range(range[0], range[1]);
            }
        }
        selection.set_anchor_index(anchor);
        operation.dispose();
    })
}

/// Selects as the user does. `flags`: 1, select; 2, the range modifier; 4, the toggle modifier; 8, the right
/// button; 16, from the focus. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_selection_update(control: FerroHandle, index: i32, flags: i32) -> FerroStatus {
    let Some(control) = control_of(control) else {
        return FERRO_BAD_HANDLE;
    };
    let flag = |bit: i32| flags & bit != 0;
    status_of(|| control.update_selection(index, flag(1), flag(2), flag(4), flag(8), flag(16)))
}

/// Moves the selection in a `NavigationDirection`: whether it moved. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_selection_move(control: FerroHandle, direction: i32, wrap: bool, range: bool) -> bool {
    use NavigationDirection::*;
    let direction = usize::try_from(direction)
        .ok()
        .and_then(|index| [Next, Previous, First, Last, Left, Right, Up, Down, PageUp, PageDown].get(index).copied());
    let (Some(control), Some(direction)) = (control_of(control), direction) else {
        return false;
    };
    let mut moved = false;
    status_of(|| moved = control.move_selection(direction, wrap, range));
    moved
}
