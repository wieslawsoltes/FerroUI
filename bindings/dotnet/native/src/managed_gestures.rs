//! The gesture recognizers of .NET: a class of an application that derives from `GestureRecognizer` is one of FerroUI, whose four
//! members call .NET. FerroUI has the collections and gives the pointers to the recognizer that captured them.

use crate::managed_calls::HOOK_GESTURES;
use crate::managed::{callbacks, original_table, peer_data};
use crate::managed_events::{self as events, InputEvent};
use crate::managed_input::{deliver, event_of_kind, read_pointer};
use ferroui_base::input::gesture_recognizers::{GestureRecognizer, GestureRecognizerImpl};
use ferroui_base::input::{IPointer, PointerEventArgs, PointerPressedEventArgs, PointerReleasedEventArgs};
use ferroui_base::interactivity::IRoutedEventArgs;
use ferroui_base::{FerroObjectImpl, ObjectType, Ref, StyledElementImpl, Upcast};
use std::rc::Rc;

pub(crate) type GestureTable = <GestureRecognizer as ObjectType>::VTable;

/// The recognizer of a class of .NET.
#[repr(C)]
pub struct ManagedRecognizer {
    base: GestureRecognizer,
}

ferroui_base::ferro_class!(ManagedRecognizer: GestureRecognizer);
ferroui_base::ferro_class_info!(ManagedRecognizer { new: ManagedRecognizer::new });
ferroui_base::ferro_impl_classes!(ManagedRecognizer: FerroObjectImpl, StyledElementImpl, GestureRecognizerImpl);

impl ManagedRecognizer {
    fn new() -> Ref<Self> {
        ferroui_base::instantiate!(Self { base: GestureRecognizer::construct() })
    }
}

/// Calls the member of the .NET class. False: there is no object.
fn told(this: &GestureRecognizer, args: &dyn IRoutedEventArgs, kind: i32) -> bool {
    let (Some(data), Some(calls)) = (peer_data(this.upcast()), callbacks()) else {
        return false;
    };
    deliver(data, &calls, args, kind);
    true
}

fn pressed_slot(this: &GestureRecognizer, e: &PointerPressedEventArgs) {
    if !told(this, e, events::POINTER_PRESSED) {
        (original_table(this).pointer_pressed)(this, e);
    }
}

fn moved_slot(this: &GestureRecognizer, e: &PointerEventArgs) {
    if !told(this, e, events::POINTER_MOVED) {
        (original_table(this).pointer_moved)(this, e);
    }
}

fn released_slot(this: &GestureRecognizer, e: &PointerReleasedEventArgs) {
    if !told(this, e, events::POINTER_RELEASED) {
        (original_table(this).pointer_released)(this, e);
    }
}

fn capture_lost_slot(this: &GestureRecognizer, pointer: &Rc<dyn IPointer>) {
    let (Some(data), Some(calls)) = (peer_data(this.upcast()), callbacks()) else {
        return (original_table(this).pointer_capture_lost)(this, pointer);
    };
    let mut event = InputEvent { phase: 3, ..event_of_kind(events::POINTER_CAPTURE_LOST) };
    read_pointer(&mut event, pointer);
    // SAFETY: .NET gave the function and the data; the event lives through the call.
    unsafe { (calls.input)(data, &mut event) };
}

/// Has .NET hear the pointers of a gesture recognizer.
///
/// # Safety
/// `table` is the table of a gesture recognizer.
pub(crate) unsafe fn patch(table: *mut u8, hooks: u32) {
    if hooks & HOOK_GESTURES == 0 {
        return;
    }
    // SAFETY: the caller's.
    let table = unsafe { &mut *(table as *mut GestureTable) };
    table.pointer_pressed = pressed_slot;
    table.pointer_moved = moved_slot;
    table.pointer_released = released_slot;
    table.pointer_capture_lost = capture_lost_slot;
}

/// Gives a recognizer an event of the pointer it captured. False: the recognizers get no such event.
pub(crate) fn give(recognizer: &GestureRecognizer, args: &dyn IRoutedEventArgs) -> bool {
    if let Some(released) = args.downcast_ref::<PointerReleasedEventArgs>() {
        recognizer.pointer_released_internal(released);
    } else if let Some(moved) = args.downcast_ref::<PointerEventArgs>() {
        recognizer.pointer_moved_internal(moved);
    } else {
        return false;
    }
    true
}
