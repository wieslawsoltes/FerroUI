//! A value that is an object of .NET: its place there.
//!
//! The object stays in .NET, in the list of the one that gave it (`FerroHeld.cs`), where the collector sees it:
//! a handle of it in FerroUI would keep objects that know each other for ever. FerroUI has the number of the
//! place and counts its copies. When the last one goes, the number comes into a list that .NET reads in memory
//! ([`Freed`]): so the place is used as long as FerroUI has the value anywhere, below an animation or in an event,
//! and nobody guesses.

use ferroui_base::BoxedValue;
use std::cell::{Cell, OnceCell};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicU32, Ordering};

/// What both sides know of an object: the number is the weak GC handle of its holder, shifted by [`PLACE_BITS`], and the
/// place in the list of the holder. The serial tells it from what has the same place later. Number 0 is no object.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Form {
    pub number: u64,
    pub serial: u64,
}

/// The bits of the place. An address of a program has no more than 48.
pub const PLACE_BITS: u32 = 16;

/// .NET reads the form where a slot of a property points to it. Where the slot has the only copy and nothing came with the object
/// (`count` is 1 and `extras` 0), .NET puts another object into the place: the number stays, and the serial is another one.
#[repr(C)]
struct Place {
    form: Cell<Form>,
    count: Cell<u32>,
    /// 1 as soon as something came with the object (`native`, `text`).
    extras: Cell<u32>,
    /// What the object is for FerroUI, where a style gives it for both.
    native: OnceCell<BoxedValue>,
    /// The text the object is, on its way from a binding to the property of FerroUI beside the one that gets the object.
    text: Cell<Option<String>>,
}

/// An object of .NET, or none.
#[derive(Debug, Default)]
#[repr(transparent)]
pub struct ManagedObject(Option<NonNull<Place>>);

// In a slot: a pointer, null for none.
const _: () = assert!(size_of::<ManagedObject>() == 8 && std::mem::offset_of!(Place, form) == 0 && std::mem::offset_of!(Place, count) == 16 && std::mem::offset_of!(Place, extras) == 20);

ferroui_base::styled_value!(ManagedObject);

impl ManagedObject {
    pub fn new(form: Form) -> Self {
        if form.number == 0 {
            return Self(None);
        }
        Self(Some(NonNull::from(Box::leak(Box::new(Place { form: Cell::new(form), count: Cell::new(1), extras: Cell::new(0), native: OnceCell::new(), text: Cell::new(None) })))))
    }

    pub fn form(&self) -> Form {
        self.place().map_or(Form::default(), |place| place.form.get())
    }

    /// The object with what it is for FerroUI.
    pub fn with_native(form: Form, native: BoxedValue) -> Self {
        let object = Self::new(form);
        object.set_native(native);
        object
    }

    /// Notes what the object is for FerroUI, unless that is known.
    pub fn set_native(&self, native: BoxedValue) {
        if let Some(place) = self.place() {
            place.extras.set(1);
            let _ = place.native.set(native);
        }
    }

    /// The object with the text it is, which [`crate::store::tell`] gives the property of FerroUI beside the one that gets the object.
    pub fn with_text(form: Form, text: String) -> Self {
        let object = Self::new(form);
        if let Some(place) = object.place() {
            place.extras.set(1);
            place.text.set(Some(text));
        }
        object
    }

    /// The text, for the one who gives it on: nobody else needs it.
    pub fn take_text(&self) -> Option<String> {
        self.place()?.text.take()
    }

    /// Whether the text is on its way.
    pub fn has_text(&self) -> bool {
        self.place().is_some_and(|place| {
            let text = place.text.take();
            let has = text.is_some();
            place.text.set(text);
            has
        })
    }

    /// What the object is for FerroUI, when that came with it.
    pub fn native(&self) -> Option<BoxedValue> {
        self.place()?.native.get().cloned()
    }

    /// The weak handle of the holder.
    pub fn holder(&self) -> usize {
        (self.form().number >> PLACE_BITS) as usize
    }

    fn place(&self) -> Option<&Place> {
        // SAFETY: the place lives as long as a copy does.
        self.0.map(|place| unsafe { &*place.as_ptr() })
    }
}

impl Clone for ManagedObject {
    fn clone(&self) -> Self {
        if let Some(place) = self.place() {
            place.count.set(place.count.get() + 1);
        }
        Self(self.0)
    }
}

impl Drop for ManagedObject {
    fn drop(&mut self) {
        let Some(place) = self.place() else { return };
        let left = place.count.get() - 1;
        place.count.set(left);
        if left == 0 {
            let form = place.form.get();
            // SAFETY: this was the last copy, and `new` made the box.
            drop(unsafe { Box::from_raw(self.0.take().expect("a place").as_ptr()) });
            free(form);
        }
    }
}

impl PartialEq for ManagedObject {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0 || self.form() == other.form()
    }
}

/// The objects FerroUI has no copy of any more. .NET reads them, empties their places and sets the count to 0. UI thread
/// only.
#[repr(C)]
pub struct Freed {
    forms: Cell<*mut Form>,
    count: Cell<u32>,
    room: Cell<u32>,
}

ferroui_base::ferro_thread_local! {
    static FREED: &'static Freed = &*Box::leak(Box::new(Freed { forms: Cell::new(std::ptr::null_mut()), count: Cell::new(0), room: Cell::new(0) }));
}

/// How many forms wait in the lists of all threads, for a look of .NET that finds none most of the time.
static WAITING: AtomicU32 = AtomicU32::new(0);

/// Where the number of the objects FerroUI has let go is, those of all threads. .NET takes those off it that it has read.
#[no_mangle]
pub extern "C" fn ferro_avalonia_freed_count() -> *const AtomicU32 {
    &WAITING
}

fn free(form: Form) {
    // At the end of the thread nobody reads the list.
    let _ = FREED.try_with(|freed| {
        WAITING.fetch_add(1, Ordering::Relaxed);
        let (count, room) = (freed.count.get(), freed.room.get());
        if count == room {
            let more = (room * 2).max(256);
            let mut forms = Vec::with_capacity(more as usize);
            if !freed.forms.get().is_null() {
                // SAFETY: `forms` is the memory of a vector with room for `room` forms, of which `count` are written.
                forms.extend(unsafe { Vec::from_raw_parts(freed.forms.get(), count as usize, room as usize) });
            }
            let mut forms = std::mem::ManuallyDrop::new(forms);
            freed.forms.set(forms.as_mut_ptr());
            freed.room.set(more);
        }
        // SAFETY: there is room for one more.
        unsafe { freed.forms.get().add(count as usize).write(form) };
        freed.count.set(count + 1);
    });
}

/// The list of the objects FerroUI has let go. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_freed() -> *const Freed {
    FREED.with(|freed| *freed as *const Freed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count() -> u32 {
        FREED.with(|freed| freed.count.get())
    }

    #[test]
    fn the_last_copy_frees_the_place() {
        let form = Form { number: 0x7fff_ffff_fff8 << PLACE_BITS | 513, serial: 7 };
        let before = count();
        let object = ManagedObject::new(form);
        let copy = object.clone();
        assert_eq!((copy.holder(), copy.form()), (0x7fff_ffff_fff8, form));
        drop(object);
        assert_eq!(count(), before);
        drop(copy);
        assert_eq!(count(), before + 1);
        // SAFETY: the list has the form just written.
        assert_eq!(FREED.with(|freed| unsafe { freed.forms.get().add(before as usize).read() }), form);
        drop(ManagedObject::default());
        assert_eq!(count(), before + 1);
    }

    #[test]
    fn the_list_grows() {
        let before = count();
        for serial in 0..1000 {
            drop(ManagedObject::new(Form { number: 1, serial }));
        }
        assert_eq!(count(), before + 1000);
        // SAFETY: as above.
        assert_eq!(FREED.with(|freed| unsafe { freed.forms.get().add(before as usize + 999).read() }).serial, 999);
    }
}
