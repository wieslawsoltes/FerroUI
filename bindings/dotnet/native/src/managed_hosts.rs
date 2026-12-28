//! The handles of native controls. A host of them (`NativeControlHost`) that is a class of .NET makes and destroys the control there: what an application
//! made is an object of .NET, which FerroUI has as a handle of its own and gives back as that object. A handle of the platform is one of FerroUI, which .NET
//! asks through its number.
//!
//! In the room of a call a handle is the form of the object of .NET, the number of the handle of FerroUI, and what is said of it below.

use crate::managed_input::Laid;
use crate::managed_object::{Form, ManagedObject};
use ferroui_base::platform::{INativeControlHostDestroyableControlHandle, IPlatformHandle};
use ferroui_capi::shim;
use ferroui_capi::FerroHandle;
use ferroui_capi_base::opaque;
use std::any::Any;
use std::ffi::c_char;
use std::rc::Rc;

/// Destroys the native control of a handle an application made.
type DestroyFn = unsafe extern "C" fn(*const Form);

/// From FerroUI: a handle that only says which control it is.
const PLAIN: f64 = 0.0;
/// From FerroUI: a handle whose control can be destroyed.
const DESTROYABLE: f64 = -1.0;
/// From .NET: a handle of FerroUI, whose number stays with .NET.
const KNOWN: f64 = 1.0;
/// From .NET: one that was made for the call ([`ferro_avalonia_hosted_handle`]), whose number ends with it.
const MADE: f64 = 2.0;

/// A handle an application made.
struct ManagedHandle {
    object: ManagedObject,
    handle: isize,
    descriptor: Option<String>,
    destroy: Option<DestroyFn>,
}

impl IPlatformHandle for ManagedHandle {
    fn handle(&self) -> isize {
        self.handle
    }

    fn handle_descriptor(&self) -> Option<&str> {
        self.descriptor.as_deref()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_native_control_host_destroyable_control_handle(&self) -> Option<&dyn INativeControlHostDestroyableControlHandle> {
        self.destroy.is_some().then_some(self)
    }
}

impl INativeControlHostDestroyableControlHandle for ManagedHandle {
    fn destroy(&self) {
        if let Some(destroy) = self.destroy {
            // SAFETY: .NET gave the function, and the form lives through the call.
            unsafe { destroy(&self.object.form()) };
        }
    }
}

/// A handle an application made, `object`, with what it is, as `NSView`, and whether its control can be destroyed: its number for the call it is given
/// to. UI thread only.
///
/// # Safety
/// `descriptor` is null with a length of 0, or a text of that length, and `destroy` stays callable.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_hosted_handle(
    object: Form,
    handle: isize,
    descriptor: *const c_char,
    descriptor_length: i64,
    destroy: DestroyFn,
    can_destroy: bool,
) -> FerroHandle {
    // SAFETY: the caller's.
    let descriptor = if descriptor.is_null() { None } else { unsafe { shim::text(descriptor, descriptor_length) }.ok().map(str::to_owned) };
    opaque::insert_rc_dyn::<dyn IPlatformHandle>(Rc::new(ManagedHandle {
        object: ManagedObject::new(object),
        handle,
        descriptor,
        destroy: can_destroy.then_some(destroy),
    }))
}

impl Laid for Rc<dyn IPlatformHandle> {
    const NUMBERS: usize = 4;

    fn lay(self, room: &mut [f64]) {
        let numbers = if let Some(own) = self.as_any().downcast_ref::<ManagedHandle>() {
            let form = own.object.form();
            [f64::from_bits(form.number), f64::from_bits(form.serial), 0.0, PLAIN]
        } else {
            let what = if self.as_native_control_host_destroyable_control_handle().is_some() { DESTROYABLE } else { PLAIN };
            [0.0, 0.0, f64::from_bits(opaque::insert_rc_dyn(self)), what]
        };
        room[..Self::NUMBERS].copy_from_slice(&numbers);
    }

    /// None where an application gave none: what is there then is what it was given.
    fn taken(room: &[f64]) -> Option<Self> {
        let number: FerroHandle = room[2].to_bits();
        let handle = [KNOWN, MADE].contains(&room[3]).then(|| opaque::get_rc_dyn(number).ok()).flatten();
        if room[3] == MADE {
            opaque::ferro_opaque_release(number);
        }
        handle
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::managed_input::ROOM;
    use crate::managed_object::PLACE_BITS;
    use ferroui_base::platform::PlatformHandle;
    use std::cell::Cell;

    thread_local! {
        static DESTROYED: Cell<u64> = const { Cell::new(0) };
    }

    unsafe extern "C" fn destroy(form: *const Form) {
        // SAFETY: it lives through the call.
        DESTROYED.set(unsafe { (*form).serial });
    }

    fn laid(handle: Rc<dyn IPlatformHandle>) -> [f64; ROOM] {
        let mut room = [f64::NAN; ROOM];
        handle.lay(&mut room);
        room
    }

    /// What an application made comes back as its object, and its control is destroyed there where it can be.
    #[test]
    fn a_handle_of_an_application_is_its_object() {
        let form = Form { number: 5 << PLACE_BITS | 1, serial: 9 };
        let text = "NSView";
        for can_destroy in [true, false] {
            // SAFETY: the text lives through the call.
            let number = unsafe { ferro_avalonia_hosted_handle(form, 77, text.as_ptr().cast(), text.len() as i64, destroy, can_destroy) };
            let handle = Rc::<dyn IPlatformHandle>::taken(&[0.0, 0.0, f64::from_bits(number), MADE]).unwrap();
            assert_eq!((handle.handle(), handle.handle_descriptor()), (77, Some(text)));
            assert!(opaque::get_rc_dyn::<dyn IPlatformHandle>(number).is_err(), "its number ends with the call");
            DESTROYED.set(0);
            if let Some(handle) = handle.as_native_control_host_destroyable_control_handle() {
                handle.destroy();
            }
            assert_eq!(DESTROYED.get(), if can_destroy { 9 } else { 0 });
            assert_eq!(laid(handle).map(f64::to_bits)[..4], [form.number, form.serial, 0, 0]);
        }
    }

    /// A handle of FerroUI is the same one when it comes back, and no answer is none, not what was given.
    #[test]
    fn a_handle_of_ferroui_comes_back() {
        let handle: Rc<dyn IPlatformHandle> = Rc::new(PlatformHandle::new(3, None));
        let mut room = laid(handle.clone());
        assert_eq!((room[0], room[1], room[3]), (0.0, 0.0, PLAIN));
        assert!(Rc::<dyn IPlatformHandle>::taken(&room).is_none());
        room[3] = KNOWN;
        assert!(Rc::ptr_eq(&Rc::<dyn IPlatformHandle>::taken(&room).unwrap(), &handle));
        assert!(Rc::<dyn IPlatformHandle>::taken(&room).is_some(), "its number stays with .NET");
        assert_eq!(opaque::ferro_opaque_release(room[2].to_bits()), ferroui_capi::FERRO_OK);
    }
}
