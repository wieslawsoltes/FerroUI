//! The gesture recognizers of .NET: a class of an application that derives from `GestureRecognizer` is one of FerroUI, whose four
//! members call .NET. FerroUI has the collections and gives the pointers to the recognizer that captured them.

use crate::managed::{callbacks, original, original_table, peer_data, status_of};
use crate::managed_events::{self as events, InputEvent};
use crate::managed_input::{active_args, deliver, empty_event, pointer_for, pointer_with, read_pointer};
use ferroui_base::input::gesture_recognizers::{GestureRecognizer, GestureRecognizerImpl};
use ferroui_base::input::{IPointer, Pointer, PointerEventArgs, PointerPressedEventArgs, PointerReleasedEventArgs};
use ferroui_base::interactivity::IRoutedEventArgs;
use ferroui_base::{FerroObjectImpl, ObjectType, Ref, StyledElementImpl, Upcast};
use ferroui_capi::{handle_of, object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_TYPE_MISMATCH};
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
        ferroui_base::instantiate(Self { base: GestureRecognizer::construct() })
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
    let mut event = InputEvent { kind: events::POINTER_CAPTURE_LOST, phase: 3, ..empty_event() };
    read_pointer(&mut event, pointer);
    // SAFETY: .NET gave the function and the data; the event lives through the call.
    unsafe { (calls.input)(data, &mut event) };
}

pub(crate) fn patch(table: &mut GestureTable) {
    table.pointer_pressed = pressed_slot;
    table.pointer_moved = moved_slot;
    table.pointer_released = released_slot;
    table.pointer_capture_lost = capture_lost_slot;
}

/// `base.` of an override: the member of the FerroUI class, for the event .NET was called with, and for a lost capture the pointer.
/// UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_recognizer_base(recognizer: FerroHandle, kind: i32, sequence: i64, pointer: i32) -> FerroStatus {
    let Some(object) = object_of(recognizer) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(this) = object.downcast_ref::<GestureRecognizer>() else {
        return FERRO_TYPE_MISMATCH;
    };
    let table = original(this);
    status_of(|| {
        if kind == events::POINTER_CAPTURE_LOST {
            if let Some(pointer) = pointer_with(pointer) {
                (table.pointer_capture_lost)(this, &pointer);
            }
            return;
        }
        active_args(sequence, |args| {
            if let Some(pressed) = args.downcast_ref::<PointerPressedEventArgs>() {
                (table.pointer_pressed)(this, pressed);
            } else if let Some(released) = args.downcast_ref::<PointerReleasedEventArgs>() {
                (table.pointer_released)(this, released);
            } else if let Some(moved) = args.downcast_ref::<PointerEventArgs>() {
                (table.pointer_moved)(this, moved);
            }
        });
    })
}

/// Captures a pointer to a recognizer. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_recognizer_capture(recognizer: FerroHandle, pointer: i32, kind: i32, is_primary: bool) -> FerroStatus {
    let Some(object) = object_of(recognizer) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(recognizer) = object.downcast_ref::<GestureRecognizer>() else {
        return FERRO_TYPE_MISMATCH;
    };
    let pointer = pointer_for(&InputEvent { pointer, pointer_type: kind, is_primary: i32::from(is_primary), ..empty_event() });
    status_of(|| recognizer.capture(&pointer))
}

/// The recognizer that captured a pointer, `0` for none. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_pointer_recognizer(pointer: i32) -> FerroHandle {
    let recognizer = pointer_with(pointer).and_then(|pointer| pointer.as_any().downcast_ref::<Pointer>()?.captured_gesture_recognizer());
    recognizer.and_then(|recognizer| handle_of(recognizer.upcast())).unwrap_or(0)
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
