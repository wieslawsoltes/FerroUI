//! Panels of an application that make the containers of the items themselves: FerroUI asks one for its containers by the numbers of the members in
//! `asked` of `bridge.json`. What its own panels have for these members is in [`crate::members_items`].

use crate::managed_calls::{HOOK_ITEMS, HOOK_VIRTUALIZING};
use crate::managed::{control_of, managed_of, original_table};
use ferroui_base::input::{InputElement, InputElementImpl, NavigationDirection};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::{FerroObjectImpl, ObjectType, Ref, StyledElementImpl, Upcast, VisualImpl};
use ferroui_capi::{handle_of, object_of, FerroHandle};
use ferroui_controls::{Control, ControlImpl, ItemsChangedEventArgs, ItemsSourceView, PanelImpl, VirtualizingPanel, VirtualizingPanelImpl};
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
        ferroui_base::instantiate!(Self { base: VirtualizingPanel::construct() })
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

/// Has .NET hear which control a panel is for, and a class of an application answer for its panels.
///
/// # Safety
/// `table` is the table of a virtualizing panel.
pub(crate) unsafe fn patch(table: *mut u8, hooks: u32) {
    // SAFETY: the caller's.
    let table = unsafe { &mut *(table as *mut <VirtualizingPanel as ObjectType>::VTable) };
    if hooks & HOOK_ITEMS != 0 {
        table.on_items_control_changed = crate::managed::panel_hosted_slot;
    }
    if hooks & HOOK_VIRTUALIZING == 0 {
        return;
    }
    table.scroll_into_view = scroll_into_view;
    table.container_from_index = container_from_index;
    table.index_from_container = index_from_container;
    table.get_realized_containers = realized_containers;
    table.get_control_in_direction = control_in_direction;
    table.on_items_changed = items_changed;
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
