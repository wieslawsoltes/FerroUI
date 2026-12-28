//! Selecting by an event: whether an event is one that selects, whether it selects a range or adds to what is selected, and the selecting itself
//! are decided by FerroUI. .NET asks with the arguments of an event of the route or with those an application made; a class of an application that
//! overrides one of the members is asked by the slots here. The members of other controls that take an event go the same way, by their numbers.

use crate::managed::{address_of, callbacks, original, original_table, peer_data, status_of};
use crate::managed_events::{InputEvent, HANDLER};
use crate::managed_input::{args_of, ask};
use crate::members_menus::by_event;
use ferroui_base::input::{InputElement, KeyEventArgs, PointerEventArgs};
use ferroui_base::interactivity::IRoutedEventArgs;
use ferroui_base::{FerroObject, ObjectType, Ref, Upcast, Visual};
use ferroui_capi::{handle_of, object_of, FerroHandle};
use ferroui_controls::primitives::{ItemSelectionEventTriggers, SelectingItemsControl};
use ferroui_controls::{Control, ItemsControl, TreeView};
use std::ffi::c_void;

/// Selects a container if the event is one that does.
const BY_EVENT_SELECTS: i32 = 0;
/// Whether an event is one that selects.
const BY_EVENT_TRIGGERS: i32 = 1;
/// Whether an event selects a range.
const BY_EVENT_RANGE: i32 = 2;
/// Whether an event adds to what is selected.
const BY_EVENT_TOGGLE: i32 = 3;
/// Runs one of `members` that takes the event (`routed` in `bridge.json`): this, and the number of the member.
const BY_EVENT_MEMBER: i32 = 16;
/// Runs `base.On…(e)` of the input events (`FerroInput`) with an event an application made: this, and the number of the event.
const BY_EVENT_INPUT: i32 = 32768;

/// Asks the class of .NET an object is of. `None`: there is no object of it.
fn asked(this: &FerroObject, what: i32, of: &Visual, args: &dyn IRoutedEventArgs) -> Option<bool> {
    let (data, calls) = (peer_data(this)?, callbacks()?);
    // SAFETY: .NET gave the function and the data; the element and the event live through the call.
    ask(args, |event| unsafe { (calls.by_event)(data, what, address_of(of.upcast()) as *const c_void, event) })
}

/// Has the member of the .NET class that overrides one of `members` take an event. False: there is no object of it.
pub(crate) fn told(this: &Visual, member: i32, args: &dyn IRoutedEventArgs) -> bool {
    told_of(this, this, member, args)
}

/// [`told`] for a member of an object the element has (`handlers`), with the element that heard the event.
pub(crate) fn told_of(this: &Visual, of: &Visual, member: i32, args: &dyn IRoutedEventArgs) -> bool {
    asked(this.upcast(), BY_EVENT_MEMBER + member, of, args).is_some()
}

/// Tells .NET an event of an object that has the arguments of a routed one, by its number in `members`.
pub(crate) fn signal<E: IRoutedEventArgs>(object: &Ref<FerroObject>, member: i32) -> impl Fn(&E) + 'static {
    let weak = object.downgrade();
    move |args| {
        if let Some(object) = weak.upgrade().and_then(|object| object.cast::<Visual>()) {
            told(&object, member, args);
        }
    }
}

/// The slots of a class that has the members, and what the class of FerroUI does itself.
macro_rules! members_of {
    ($module:ident, $class:ty) => {
        pub(crate) mod $module {
            use super::*;

            fn triggers(this: &$class, of: &Visual, args: &PointerEventArgs) -> bool {
                asked(this.upcast(), BY_EVENT_TRIGGERS, of, args).unwrap_or_else(|| (original_table(this).should_trigger_selection)(this, of, args))
            }

            fn triggers_key(this: &$class, of: &Visual, args: &KeyEventArgs) -> bool {
                asked(this.upcast(), BY_EVENT_TRIGGERS, of, args).unwrap_or_else(|| (original_table(this).should_trigger_selection_key)(this, of, args))
            }

            fn selects(this: &$class, of: &Ref<Control>, args: &dyn IRoutedEventArgs) -> bool {
                asked(this.upcast(), BY_EVENT_SELECTS, of, args).unwrap_or_else(|| (original_table(this).update_selection_from_event)(this, of, args))
            }

            pub(crate) fn patch(table: &mut <$class as ObjectType>::VTable) {
                table.should_trigger_selection = triggers;
                table.should_trigger_selection_key = triggers_key;
                table.update_selection_from_event = selects;
            }

            pub(super) fn base(this: &$class, selects: bool, of: &Ref<Visual>, args: &dyn IRoutedEventArgs) -> bool {
                let table = original(this);
                if selects {
                    return of.cast::<Control>().is_some_and(|container| (table.update_selection_from_event)(this, &container, args));
                }
                match (args.downcast_ref::<PointerEventArgs>(), args.downcast_ref::<KeyEventArgs>()) {
                    (Some(pointer), _) => (table.should_trigger_selection)(this, of, pointer),
                    (_, Some(key)) => (table.should_trigger_selection_key)(this, of, key),
                    _ => false,
                }
            }
        }
    };
}

members_of!(selecting, SelectingItemsControl);
members_of!(tree, TreeView);

/// What FerroUI decides, or does, by an event (`BY_EVENT_…`): `base.` of the members a control has for it, those of the class that has the rules where
/// `control` is 0, and for a container its owner's, with what an application overrides. For a member of a handler (`HANDLER_…`) `control` is that of the
/// handler, and `of` the element that heard the event, or 0. Whether the event is handled is written back. `root` is an element of the tree the position of
/// an event an application made is one of the root of. UI thread only.
///
/// # Safety
/// `event` points to an event whose text lives through the call.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_by_event(control: FerroHandle, of: FerroHandle, event: *mut InputEvent, root: FerroHandle, what: i32) -> bool {
    let element = |handle| object_of(handle).and_then(|object| object.cast::<Visual>());
    let mut result = false;
    if (BY_EVENT_MEMBER + HANDLER..BY_EVENT_INPUT).contains(&what) {
        // SAFETY: the caller's.
        let event = unsafe { &mut *event };
        let sender = element(of);
        if let Some(at) = sender.clone().or_else(|| element(event.source as FerroHandle)) {
            // SAFETY: the caller's.
            status_of(|| result = unsafe { args_of(event, &at, root, |args| by_event(control, what - BY_EVENT_MEMBER, sender.as_deref(), args)) }.unwrap_or(false));
        }
        return result;
    }
    let Some(of) = element(of) else { return false };
    let decide = |args: &dyn IRoutedEventArgs| {
        let control = object_of(control);
        if what >= BY_EVENT_INPUT {
            let input = control.as_ref().and_then(|control| control.downcast_ref::<InputElement>());
            return input.map(|input| crate::managed_events::call_original(input, args, what - BY_EVENT_INPUT)).is_some();
        }
        if what >= BY_EVENT_MEMBER {
            return control.is_some_and(|control| crate::managed_events::call_member_by(&control, what - BY_EVENT_MEMBER, args));
        }
        if let Some(control) = control.as_ref().and_then(|control| control.downcast_ref::<SelectingItemsControl>()) {
            return selecting::base(control, what == BY_EVENT_SELECTS, &of, args);
        }
        if let Some(control) = control.as_ref().and_then(|control| control.downcast_ref::<TreeView>()) {
            return tree::base(control, what == BY_EVENT_SELECTS, &of, args);
        }
        match what {
            BY_EVENT_SELECTS => of.cast::<Control>().is_some_and(|container| {
                let owner = ItemsControl::items_control_from_item_container(&container).and_then(|owner| owner.cast::<SelectingItemsControl>());
                owner.is_some_and(|owner| owner.update_selection_from_event(&container, args))
            }),
            BY_EVENT_RANGE => ItemSelectionEventTriggers::has_range_selection_modifier(&of, args),
            BY_EVENT_TOGGLE => ItemSelectionEventTriggers::has_toggle_selection_modifier(&of, args),
            _ => match (args.downcast_ref::<PointerEventArgs>(), args.downcast_ref::<KeyEventArgs>()) {
                (Some(pointer), _) => ItemSelectionEventTriggers::should_trigger_selection(&of, pointer),
                (_, Some(key)) => ItemSelectionEventTriggers::should_trigger_selection_key(&of, key),
                _ => false,
            },
        }
    };
    // SAFETY: the caller's.
    status_of(|| result = unsafe { args_of(&mut *event, &of, root, decide) }.unwrap_or(false));
    result
}

/// The container of a selecting control an element is in, or is: its handle, or 0. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_container_of(control: FerroHandle, element: FerroHandle) -> FerroHandle {
    let mut container = None;
    status_of(|| {
        let element = object_of(element).and_then(|element| element.cast::<Visual>());
        let control = object_of(control).and_then(|control| control.cast::<SelectingItemsControl>());
        container = control.and_then(|control| control.get_container_from_event_source(element.as_ref())).and_then(|container| handle_of(container.upcast()));
    });
    container.unwrap_or_default()
}
