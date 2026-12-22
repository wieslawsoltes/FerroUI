//! Members of FerroUI's input the C ABI has no function for yet, by the rules of [`crate::members`]: those a pointer has from its interface, the element
//! that gets the focus, which need not be there, and what the recognizers of FerroUI do by the events of a pointer.

use crate::managed::original;
use crate::managed_gestures::GestureTable;
use crate::managed_input::{name_pointer, with_active};
use ferroui_base::input::gesture_recognizers::GestureRecognizer;
use ferroui_base::input::{FocusManager, IPointer, InputElement, KeyModifiers, Pointer, PointerEventArgs, PointerPressedEventArgs, PointerReleasedEventArgs};
use ferroui_base::interactivity::IRoutedEventArgs;
use ferroui_capi::{shim, FerroHandle, FerroStatus};
use ferroui_capi_base::{enums, opaque};
use std::rc::Rc;

/// Makes a pointer of an application, which FerroUI finds by its number from then on. UI thread only.
///
/// # Safety
/// `out` can be written; the caller releases the handle.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_pointer_new(id: i32, type_: i32, is_primary: bool, out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out)? };
        let pointer = Pointer::new(id, enums::pointer_type_from(type_)?, is_primary);
        let named: Rc<dyn IPointer> = pointer.clone();
        name_pointer(&named);
        out.set(opaque::insert_rc::<Pointer>(pointer));
        Ok(())
    })
}

/// The number of a pointer. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_pointer_id(this: FerroHandle, out: *mut i32) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        unsafe { shim::out(out)? }.set(opaque::get_rc::<Pointer>(this)?.id());
        Ok(())
    })
}

/// What a pointer is of: a member of `PointerType`. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_pointer_type(this: FerroHandle, out: *mut i32) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        unsafe { shim::out(out)? }.set(enums::pointer_type_to(opaque::get_rc::<Pointer>(this)?.type_()));
        Ok(())
    })
}

/// Whether a pointer is the first of its kind. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_pointer_is_primary(this: FerroHandle, out: *mut bool) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        unsafe { shim::out(out)? }.set(opaque::get_rc::<Pointer>(this)?.is_primary());
        Ok(())
    })
}

/// The element that captured a pointer, 0 for none. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_pointer_captured(this: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out)? };
        out.set(shim::optional_handle(opaque::get_rc::<Pointer>(this)?.captured().as_ref())?);
        Ok(())
    })
}

/// Focuses an element; without one the focus goes back to the scope around it. Whether the element has it. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_focus_manager_focus(this: FerroHandle, element: FerroHandle, method: i32, key_modifiers: i32, out: *mut bool) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out)? };
        let element = shim::optional_object::<InputElement>(element)?;
        let method = enums::navigation_method_from(method)?;
        opaque::with::<FocusManager, _>(this, |manager| {
            out.set(manager.focus(element.as_ref(), method, KeyModifiers::from_bits_truncate(key_modifiers)));
            Ok(())
        })
    })
}

/// Captures a pointer to a recognizer. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_gesture_recognizer_capture(object: FerroHandle, pointer: FerroHandle) -> FerroStatus {
    shim::run(|| {
        shim::object::<GestureRecognizer>(object)?.capture(&(opaque::get_rc::<Pointer>(pointer)? as Rc<dyn IPointer>));
        Ok(())
    })
}

/// Has the recognizer of FerroUI do `member` by the event of a pointer it is given, which is the innermost one of its kind; without one it does nothing.
fn base_of<A: IRoutedEventArgs>(object: FerroHandle, member: impl FnOnce(&GestureTable, &GestureRecognizer, &A)) -> FerroStatus {
    shim::run(|| {
        let recognizer = shim::object::<GestureRecognizer>(object)?;
        with_active(|args: &A| member(original::<GestureRecognizer>(&recognizer), &recognizer, args));
        Ok(())
    })
}

/// What a recognizer of FerroUI does by a press: `base.` of an override, while the event is given to it. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_gesture_recognizer_pointer_pressed(object: FerroHandle) -> FerroStatus {
    base_of(object, |table, this, args: &PointerPressedEventArgs| (table.pointer_pressed)(this, args))
}

/// What a recognizer of FerroUI does by a move, as [`ferro_avalonia_gesture_recognizer_pointer_pressed`]. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_gesture_recognizer_pointer_moved(object: FerroHandle) -> FerroStatus {
    base_of(object, |table, this, args: &PointerEventArgs| (table.pointer_moved)(this, args))
}

/// What a recognizer of FerroUI does by a release, as [`ferro_avalonia_gesture_recognizer_pointer_pressed`]. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_gesture_recognizer_pointer_released(object: FerroHandle) -> FerroStatus {
    base_of(object, |table, this, args: &PointerReleasedEventArgs| (table.pointer_released)(this, args))
}

/// What a recognizer of FerroUI does when it loses a pointer it captured. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_gesture_recognizer_pointer_capture_lost(object: FerroHandle, pointer: FerroHandle) -> FerroStatus {
    shim::run(|| {
        let recognizer = shim::object::<GestureRecognizer>(object)?;
        let pointer: Rc<dyn IPointer> = opaque::get_rc::<Pointer>(pointer)?;
        (original::<GestureRecognizer>(&recognizer).pointer_capture_lost)(&recognizer, &pointer);
        Ok(())
    })
}
