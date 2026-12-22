//! What the panels of FerroUI that make the containers of the items have for the members a class of an application may override, by the rules of
//! [`crate::members`]: each is the member of the class of FerroUI, whatever overrides it.

use crate::managed::original;
use ferroui_base::collections::{NotifyCollectionChangedAction, NotifyCollectionChangedEventArgs};
use ferroui_base::input::InputElement;
use ferroui_base::reactive::{Disposable, Subscription};
use ferroui_capi::shim::{self, FerroReleaseFn};
use ferroui_capi::{FerroHandle, FerroStatus};
use ferroui_capi_base::enums::navigation_direction_from;
use ferroui_capi_base::opaque;
use ferroui_controls::primitives::SelectedDatesCollection;
use ferroui_controls::{as_navigable_container, CalendarBlackoutDatesCollection, Control, ItemsControl, Panel, VirtualizingPanel};
use std::ffi::c_void;
use std::rc::Rc;

/// Makes the container of an item and has it seen: its handle, 0 for none. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_virtualizing_panel_scroll_into_view(object: FerroHandle, index: i32, out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let (panel, out) = (shim::object::<VirtualizingPanel>(object)?, unsafe { shim::out(out) }?);
        out.set(shim::optional_handle((original(&*panel).scroll_into_view)(&panel, index).as_ref())?);
        Ok(())
    })
}

/// The container of an item, where it has one: its handle, 0 for none. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_virtualizing_panel_container_from_index(object: FerroHandle, index: i32, out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let (panel, out) = (shim::object::<VirtualizingPanel>(object)?, unsafe { shim::out(out) }?);
        out.set(shim::optional_handle((original(&*panel).container_from_index)(&panel, index).as_ref())?);
        Ok(())
    })
}

/// The index of the item a container shows, -1 for none. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_virtualizing_panel_index_from_container(object: FerroHandle, container: FerroHandle, out: *mut i32) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let (panel, out) = (shim::object::<VirtualizingPanel>(object)?, unsafe { shim::out(out) }?);
        out.set((original(&*panel).index_from_container)(&panel, &shim::object::<Control>(container)?));
        Ok(())
    })
}

/// The element the focus goes to from another one, or from none, in a direction (`NavigationDirection`): its handle, 0 for none. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_virtualizing_panel_get_control(
    object: FerroHandle,
    direction: i32,
    from: FerroHandle,
    wrap: bool,
    out: *mut FerroHandle,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let (panel, out) = (shim::object::<VirtualizingPanel>(object)?, unsafe { shim::out(out) }?);
        let from = shim::optional_object::<InputElement>(from)?;
        let next = (original(&*panel).get_control_in_direction)(&panel, navigation_direction_from(direction)?, from.as_ref(), wrap);
        out.set(shim::optional_handle(next.as_ref())?);
        Ok(())
    })
}

/// The containers of the items that have one: their handles into `buffer`, of which there are `count`. UI thread only.
///
/// # Safety
/// `buffer` has room for `capacity` handles or is null, and `count` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_virtualizing_panel_get_realized_containers(object: FerroHandle, buffer: *mut FerroHandle, capacity: i64, count: *mut i64) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let (panel, buffer) = (shim::object::<VirtualizingPanel>(object)?, unsafe { shim::slice_out(buffer, capacity, count) }?);
        let containers = (original(&*panel).get_realized_containers)(&panel).unwrap_or_default();
        buffer.copy(&containers.iter().map(shim::handle).collect::<shim::Outcome<Vec<_>>>()?)
    })
}

/// The next element of a panel in a direction (`NavigationDirection`) from another one, or from none, whether the focus can go there or not, as the
/// panel answers through its interface: its handle, 0 for none. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_panel_i_navigable_container_get_control(
    object: FerroHandle,
    direction: i32,
    from: FerroHandle,
    wrap: bool,
    out: *mut FerroHandle,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let (panel, out) = (shim::object::<Panel>(object)?, unsafe { shim::out(out) }?);
        let (direction, from) = (navigation_direction_from(direction)?, shim::optional_object::<InputElement>(from)?);
        let next = as_navigable_container(&panel).and_then(|container| container.get_control(direction, from.as_ref(), wrap));
        out.set(shim::optional_handle(next.as_ref())?);
        Ok(())
    })
}

/// The next element of a panel in a direction (`NavigationDirection`) from another one, or from none, that the focus can go to: its handle, 0 for
/// none. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_items_control_get_next_control(
    container: FerroHandle,
    direction: i32,
    from: FerroHandle,
    wrap: bool,
    out: *mut FerroHandle,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let (panel, out) = (shim::object::<Panel>(container)?, unsafe { shim::out(out) }?);
        let (direction, from) = (navigation_direction_from(direction)?, shim::optional_object::<InputElement>(from)?);
        let next = as_navigable_container(&panel).and_then(|container| ItemsControl::get_next_control(container, direction, from.as_ref(), wrap));
        out.set(shim::optional_handle(next.as_ref())?);
        Ok(())
    })
}

/// What hears a change of a collection: its data, where it is, how many went there and how many came. At -1 the whole collection is another one.
pub type Handler = Option<unsafe extern "C" fn(data: *mut c_void, at: i32, removed: i32, added: i32)>;

/// Where a collection changed, how many went there and how many came.
pub(crate) fn place_of<T>(e: &NotifyCollectionChangedEventArgs<'_, T>) -> (i32, i32, i32) {
    match e.action {
        NotifyCollectionChangedAction::Add => (e.new_starting_index, 0, e.new_items.len() as i32),
        NotifyCollectionChangedAction::Remove => (e.old_starting_index, e.old_items.len() as i32, 0),
        NotifyCollectionChangedAction::Replace => (e.new_starting_index, e.old_items.len() as i32, e.new_items.len() as i32),
        _ => (-1, 0, 0),
    }
}

/// Collections of FerroUI that check what is put into them and change by themselves: .NET has a list with the same items, which follows each.
macro_rules! followed_collections {
    ($($function:ident $collection:ty;)*) => {$(
        /// Has `handler` hear each change of the collection, for as long as there is the subscription in `out`. UI thread only.
        ///
        /// # Safety
        /// `handler_release` may be called with `handler_data` once, on the UI thread, and `out` can be written.
        #[no_mangle]
        pub unsafe extern "C" fn $function(this: FerroHandle, handler: Handler, handler_data: *mut c_void, handler_release: FerroReleaseFn, out: *mut FerroHandle) -> FerroStatus {
            shim::run(|| {
                // SAFETY: the caller's, for both.
                let (handler, out) = unsafe { (shim::callback(handler, handler_data, handler_release)?, shim::out(out)?) };
                let collection = opaque::clone_value::<$collection>(this)?;
                let token = collection.add_collection_changed(Rc::new(move |e| {
                    let (at, removed, added) = place_of(e);
                    // SAFETY: the function takes the data it came with.
                    unsafe { handler.function()(handler.user_data(), at, removed, added) };
                }));
                let heard = Disposable::create(move || {
                    collection.remove_collection_changed(token);
                });
                out.set(opaque::insert::<Subscription>(Subscription::new(heard)));
                Ok(())
            })
        }
    )*};
}

followed_collections! {
    ferro_avalonia_calendar_blackout_dates_collection_collection_changed CalendarBlackoutDatesCollection;
    ferro_avalonia_selected_dates_collection_collection_changed SelectedDatesCollection;
}
