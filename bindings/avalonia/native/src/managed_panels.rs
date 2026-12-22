//! Panels of an application that make the containers of the items themselves: FerroUI asks one for its containers by the numbers of the members in
//! `asked` of `bridge.json`, and has them in its own panels (`ferro_avalonia_panel_own`), also for a class of an application that derives from one.

use crate::managed::{control_of, managed_of, original, original_table, status_of};
use crate::managed_media::give;
use ferroui_base::input::{InputElement, InputElementImpl, NavigationDirection};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::{FerroObject, FerroObjectImpl, ObjectType, Ref, StyledElementImpl, Upcast, VisualImpl};
use ferroui_capi::{handle_of, object_of, FerroHandle, FerroStatus, FERRO_OK, FERRO_TYPE_MISMATCH};
use ferroui_capi_base::enums::navigation_direction_from;
use ferroui_capi_base::FerroSlice;
use ferroui_controls::{as_navigable_container, Control, ControlImpl, ItemsChangedEventArgs, ItemsSourceView, Panel, PanelImpl, VirtualizingPanel, VirtualizingPanelImpl};
use std::cell::RefCell;
use std::rc::Rc;

const SCROLL_INTO_VIEW: i32 = 0;
const CONTAINER_FROM_INDEX: i32 = 1;
const INDEX_FROM_CONTAINER: i32 = 2;
const CONTROL: i32 = 3;
const REALIZED_CONTAINERS: i32 = 4;
const ITEMS_CHANGED: i32 = 5;

/// What a panel of an application is made as, which has the members.
#[repr(C)]
pub struct ManagedPanel {
    base: VirtualizingPanel,
}

ferroui_base::ferro_class!(ManagedPanel: VirtualizingPanel);
ferroui_base::ferro_class_info!(ManagedPanel { new: ManagedPanel::new });
ferroui_base::ferro_impl_classes!(
    ManagedPanel: FerroObjectImpl,
    StyledElementImpl,
    VisualImpl,
    LayoutableImpl,
    InteractiveImpl,
    InputElementImpl,
    ControlImpl,
    PanelImpl,
    VirtualizingPanelImpl
);

impl ManagedPanel {
    fn new() -> Ref<Self> {
        ferroui_base::instantiate(Self { base: VirtualizingPanel::construct() })
    }
}

ferroui_base::ferro_thread_local! {
    /// The containers a panel of .NET answers with (`ferro_avalonia_panel_give`).
    static GIVEN: RefCell<Vec<Ref<Control>>> = const { RefCell::new(Vec::new()) };
}

/// Asks the panel of .NET; 0, which is none, where there is no object of it.
fn ask(this: &VirtualizingPanel, member: i32, value: i32, wrap: bool, of: Option<&Ref<Control>>) -> i64 {
    let Some((data, calls)) = managed_of(this.upcast()) else { return 0 };
    let mut values = [f64::from(value), f64::from(u8::from(wrap)), 0.0, 0.0];
    let of = of.and_then(|of| handle_of(of.clone().upcast()));
    // SAFETY: .NET gave the function and the data for this object; the values live through the call.
    let answer = unsafe { (calls.panel)(data, member, values.as_mut_ptr(), of.unwrap_or_default()) };
    if let Some(of) = of {
        ferroui_capi::ferro_release(of);
    }
    answer
}

fn scroll_into_view(this: &VirtualizingPanel, index: i32) -> Option<Ref<Control>> {
    control_of(ask(this, SCROLL_INTO_VIEW, index, false, None) as FerroHandle)
}

fn container_from_index(this: &VirtualizingPanel, index: i32) -> Option<Ref<Control>> {
    control_of(ask(this, CONTAINER_FROM_INDEX, index, false, None) as FerroHandle)
}

/// The index is one more than it is, as 0 is none.
fn index_from_container(this: &VirtualizingPanel, container: &Ref<Control>) -> i32 {
    ask(this, INDEX_FROM_CONTAINER, 0, false, Some(container)) as i32 - 1
}

fn realized_containers(this: &VirtualizingPanel) -> Option<Vec<Ref<Control>>> {
    let is_there = ask(this, REALIZED_CONTAINERS, 0, false, None) != 0;
    is_there.then(|| GIVEN.with(RefCell::take))
}

fn control_in_direction(this: &VirtualizingPanel, direction: NavigationDirection, from: Option<&Ref<InputElement>>, wrap: bool) -> Option<Ref<InputElement>> {
    let from = from.and_then(|from| from.cast::<Control>());
    object_of(ask(this, CONTROL, direction as i32, wrap, from.as_ref()) as FerroHandle)?.cast::<InputElement>()
}

fn items_changed(this: &VirtualizingPanel, items: &Rc<ItemsSourceView>, e: &ItemsChangedEventArgs<'_>) {
    (original_table(this).on_items_changed)(this, items, e);
    ask(this, ITEMS_CHANGED, 0, false, None);
}

/// Has a class of an application answer for its panels.
pub(crate) fn patch(table: &mut <VirtualizingPanel as ObjectType>::VTable) {
    table.scroll_into_view = scroll_into_view;
    table.container_from_index = container_from_index;
    table.index_from_container = index_from_container;
    table.get_realized_containers = realized_containers;
    table.get_control_in_direction = control_in_direction;
    table.on_items_changed = items_changed;
}

/// The next control of a panel in a direction from another one, or from none, whether the focus can go there or not: its handle, or 0. UI thread only.
///
/// # Safety
/// `panel` is the address of an object, `from` that of an object or null.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_next_control(panel: *const FerroObject, direction: i32, from: *const FerroObject, wrap: bool) -> FerroHandle {
    // SAFETY: the caller's.
    let (panel, from) = unsafe { ((*panel).to_ref().cast::<Panel>(), from.as_ref()) };
    let from = from.and_then(|from| from.to_ref().cast::<InputElement>());
    let (Some(panel), Ok(direction)) = (panel, navigation_direction_from(direction)) else { return 0 };
    let mut next = None;
    status_of(|| next = as_navigable_container(&panel).and_then(|container| container.get_control(direction, from.as_ref(), wrap)));
    next.and_then(|next| handle_of(next.upcast())).unwrap_or_default()
}

/// The containers a panel of .NET answers with. UI thread only.
///
/// # Safety
/// `containers` has `count` handles.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_panel_give(containers: *const FerroHandle, count: i32) {
    let count = if containers.is_null() { 0 } else { count.max(0) as usize };
    // SAFETY: the caller's.
    let given = (0..count).filter_map(|at| object_of(unsafe { *containers.add(at) })?.cast::<Control>()).collect();
    GIVEN.with(|room| room.replace(given));
}

/// The containers the class of FerroUI a panel is of has made: their handles, which are the caller's. UI thread only.
///
/// # Safety
/// `panel` is the address of an object, and `out` is valid for writes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_panel_containers(panel: *const FerroObject, out: *mut FerroSlice) -> FerroStatus {
    // SAFETY: the caller's.
    let Some(panel) = unsafe { &*panel }.downcast_ref::<VirtualizingPanel>() else { return FERRO_TYPE_MISMATCH };
    let mut handles = Vec::new();
    let status = status_of(|| {
        let containers = (original(panel).get_realized_containers)(panel).unwrap_or_default();
        handles = containers.into_iter().filter_map(|container| handle_of(container.upcast())).collect();
    });
    if status != FERRO_OK {
        return status;
    }
    // SAFETY: the caller's.
    unsafe { give::<FerroHandle>(handles, out) }
}

/// What the class of FerroUI a panel is of has for a member, by its number: a handle or an index. A member takes the container or the element it is
/// asked with as `of`. UI thread only.
///
/// # Safety
/// `panel` is the address of an object, `of` that of an object or null.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_panel_own(panel: *const FerroObject, member: i32, value: i32, of: *const FerroObject, wrap: bool) -> i64 {
    // SAFETY: the caller's.
    let Some(panel) = unsafe { &*panel }.downcast_ref::<VirtualizingPanel>() else { return 0 };
    let table = original(panel);
    // SAFETY: the caller's.
    let element = || unsafe { of.as_ref() }.map(FerroObject::to_ref);
    let handle = |control: Option<Ref<Control>>| control.and_then(|control| handle_of(control.upcast())).unwrap_or_default() as i64;
    let mut result = 0;
    status_of(|| {
        result = match member {
            SCROLL_INTO_VIEW => handle((table.scroll_into_view)(panel, value)),
            CONTAINER_FROM_INDEX => handle((table.container_from_index)(panel, value)),
            INDEX_FROM_CONTAINER => element().and_then(|container| container.cast::<Control>()).map_or(-1, |container| (table.index_from_container)(panel, &container).into()),
            CONTROL => {
                let from = element().and_then(|from| from.cast::<InputElement>());
                let next = navigation_direction_from(value).ok().and_then(|direction| (table.get_control_in_direction)(panel, direction, from.as_ref(), wrap));
                handle(next.and_then(|next| next.cast::<Control>()))
            }
            _ => 0,
        };
    });
    result
}
