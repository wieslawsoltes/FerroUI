//! What the panels of FerroUI that make the containers of the items have for the members a class of an application may override, by the rules of
//! [`crate::members`]: each is the member of the class of FerroUI, whatever overrides it.

use crate::managed::original;
use ferroui_base::input::InputElement;
use ferroui_capi::shim;
use ferroui_capi::{FerroHandle, FerroStatus};
use ferroui_capi_base::enums::navigation_direction_from;
use ferroui_controls::{as_navigable_container, Control, Panel, VirtualizingPanel};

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
        out.set((original(&*panel).index_from_container)(&panel, &*shim::object::<Control>(container)?));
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
