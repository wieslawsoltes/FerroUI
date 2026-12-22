//! Members of FerroUI's input the C ABI has no function for yet, by the rules of [`crate::members`]: those a pointer has from its interface, the element
//! that gets the focus, which need not be there, the devices, whose raw events are in [`crate::managed_raw`], what the recognizers of FerroUI do by the
//! events of a pointer, and the cursors, which a platform has to be there for.

use crate::managed::original;
use crate::managed_gestures::GestureTable;
use crate::managed_input::{name_pointer, with_active, WeakObject};
use crate::members_bitmaps::bitmap_of;
use ferroui_base::input::gesture_recognizers::GestureRecognizer;
use ferroui_base::input::{
    Cursor, DragDropDevice, FocusManager, IPointer, InputElement, KeyModifiers, KeyboardDevice, MouseDevice, ParseCursorError, Pointer,
    PointerEventArgs, PointerPressedEventArgs, PointerReleasedEventArgs, StandardCursorType,
};
use ferroui_base::interactivity::IRoutedEventArgs;
use ferroui_base::platform::ICursorFactory;
use ferroui_base::{FerroLocator, FerroObject, LocatorExtensions, Upcast};
use ferroui_capi::shim::{self, Outcome};
use ferroui_capi::{FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE};
use ferroui_capi_base::{enums, opaque, FerroBasePixelPoint};
use std::ffi::{c_char, c_void};
use std::rc::Rc;

/// Tells the object of a pointer, by its weak handle, the element that has the pointer for the platform now, null for none.
pub type CapturedFn = Option<unsafe extern "C" fn(data: *mut c_void, element: *const FerroObject)>;

/// Makes the pointer of an object of .NET, which FerroUI finds by its number from then on; `object` is the weak handle it knows the object by. `captured` is
/// told each element that gets the pointer, whoever captures it, with that handle; null for a pointer nobody asks. UI thread only.
///
/// # Safety
/// `out` can be written; the caller releases the handle.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_pointer_new(id: i32, type_: i32, is_primary: bool, captured: CapturedFn, object: *mut c_void, out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        let object = Rc::new(WeakObject(object));
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out)? };
        let type_ = enums::pointer_type_from(type_)?;
        let pointer = match captured {
            None => Pointer::new(id, type_, is_primary),
            Some(captured) => {
                let object = object.clone();
                Pointer::with_platform_capture(id, type_, is_primary, move |element| {
                    let element = element.map_or(std::ptr::null(), |element| std::ptr::from_ref::<FerroObject>((**element).upcast()));
                    // SAFETY: the function takes the handle of the object, and the element lives through the call.
                    unsafe { captured(object.0, element) }
                })
            }
        };
        let named: Rc<dyn IPointer> = pointer.clone();
        name_pointer(&named, object);
        out.set(opaque::insert_rc::<Pointer>(pointer));
        Ok(())
    })
}

/// The element an element that navigates by itself (`ICustomKeyboardNavigation`) goes to from another in a direction, by the class of FerroUI: whether it
/// answers for that, and the element, 0 for none. UI thread only.
///
/// # Safety
/// `handled` and `next` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_input_element_next_element(this: FerroHandle, element: FerroHandle, direction: i32, handled: *mut bool, next: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for both.
        let (handled, next) = unsafe { (shim::out(handled)?, shim::out(next)?) };
        let (this, element) = (shim::object::<InputElement>(this)?, shim::object::<InputElement>(element)?);
        let direction = enums::navigation_direction_from(direction)?;
        let navigates = (original(&*this).as_custom_keyboard_navigation)(&this);
        let (is_handled, found) = navigates.map_or((false, None), |navigates| navigates.get_next(&element, direction));
        handled.set(is_handled);
        next.set(shim::optional_handle(found.as_ref())?);
        Ok(())
    })
}

/// Captures a pointer to an element for `source` (`CaptureSource`); 0: releases it. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_pointer_capture(this: FerroHandle, control: FerroHandle, source: i32) -> FerroStatus {
    shim::run(|| {
        let control = shim::optional_object::<InputElement>(control)?;
        opaque::get_rc::<Pointer>(this)?.capture_with_source(control.as_ref(), enums::capture_source_from(source)?);
        Ok(())
    })
}

/// The number of a pointer. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_pointer_id(this: FerroHandle, out: *mut i32) -> FerroStatus {
    let _leaf = crate::managed::leaf();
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
    let _leaf = crate::managed::leaf();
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

/// Makes a device for a mouse, with a pointer of an application or, for 0, with one of its own. UI thread only.
///
/// # Safety
/// `out` can be written; the caller releases the handle.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_mouse_device_new(pointer: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out)? };
        let device = match opaque::optional_get_rc::<Pointer>(pointer)? {
            Some(pointer) => MouseDevice::with_pointer(pointer),
            None => MouseDevice::new(),
        };
        out.set(opaque::insert_rc::<MouseDevice>(device));
        Ok(())
    })
}

/// The device of the drags of a platform: each object of .NET has that of the thread, where the last target is.
///
/// # Safety
/// `out` can be written; the caller releases the handle.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_drag_drop_device_new(out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        unsafe { shim::out(out)? }.set(opaque::insert_rc::<DragDropDevice>(DragDropDevice::instance()));
        Ok(())
    })
}

/// Moves the focus of a keyboard to an element, 0 for none. The handlers of the change can stop it or lead it elsewhere where
/// `is_focus_change_cancellable` says so. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_keyboard_device_set_focused_element(this: FerroHandle, element: FerroHandle, method: i32, key_modifiers: i32, is_focus_change_cancellable: bool) -> FerroStatus {
    shim::run(|| {
        let element = shim::optional_object::<InputElement>(element)?;
        let (method, modifiers) = (enums::navigation_method_from(method)?, KeyModifiers::from_bits_truncate(key_modifiers));
        opaque::get_rc::<KeyboardDevice>(this)?.set_focused_element_with(element.as_ref(), method, modifiers, is_focus_change_cancellable);
        Ok(())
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

// ---- cursors ----------------------------------------------------------------------------------------------------------

/// Gives the cursor `make` makes, which it can when a platform has the cursors: before there is one nothing panics.
///
/// # Safety
/// `out` can be written.
unsafe fn cursor_made(out: *mut FerroHandle, make: impl FnOnce() -> Outcome<Rc<Cursor>>) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out)? };
        if FerroLocator::current().get_service::<dyn ICursorFactory>().is_none() {
            return Err(shim::fault(FERRO_INVALID_STATE, "Unable to locate 'Avalonia.Platform.ICursorFactory'."));
        }
        out.set(opaque::insert_rc::<Cursor>(make()?));
        Ok(())
    })
}

/// Makes a cursor every platform has. UI thread only.
///
/// # Safety
/// `out` can be written; the caller releases the handle.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_cursor_new(cursor_type: i32, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { cursor_made(out, || Ok(Cursor::new(enums::standard_cursor_type_from(cursor_type)?))) }
}

/// Makes a cursor of a bitmap of .NET, whose pixel `hot_spot` is where the pointer is. UI thread only.
///
/// # Safety
/// `out` can be written; the caller releases the handle.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_cursor_new_bitmap(cursor: FerroHandle, hot_spot: FerroBasePixelPoint, out: *mut FerroHandle) -> FerroStatus {
    let picture = || bitmap_of(cursor).ok_or_else(|| shim::fault(FERRO_BAD_HANDLE, "the bitmap of the cursor was released"));
    // SAFETY: the caller's.
    unsafe { cursor_made(out, || Ok(Cursor::from_bitmap(&picture()?, hot_spot.into_rust()?))) }
}

/// Makes the cursor a text names, or gives the number of. UI thread only.
///
/// # Safety
/// `s` has `s_length` bytes, and `out` can be written; the caller releases the handle.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_cursor_parse(s: *const c_char, s_length: i64, out: *mut FerroHandle) -> FerroStatus {
    let named = || {
        // SAFETY: the caller's.
        let s = unsafe { shim::text(s, s_length)? };
        let known = StandardCursorType::parse(s).or_else(|| enums::standard_cursor_type_from(s.trim().parse().ok()?).ok());
        known.map(Cursor::new).ok_or_else(|| shim::failed_as(FERRO_INVALID_ARGUMENT, &ParseCursorError(s.to_owned())))
    };
    // SAFETY: the caller's.
    unsafe { cursor_made(out, named) }
}
