//! A value that is an object of .NET: its place there.
//!
//! The object stays in .NET, in the list of the one that gave it (`FerroHeld.cs`), where the collector sees it:
//! a handle of it in FerroUI would keep objects that know each other for ever. FerroUI has the number of the
//! place and counts its copies. When the last one goes, the number comes into a list that .NET reads in memory
//! ([`Freed`]): so the place is used as long as FerroUI has the value anywhere, below an animation or in an event,
//! and nobody guesses.

use ferroui_base::BoxedValue;
use std::cell::{Cell, OnceCell};
use std::mem::offset_of;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicU32, Ordering};

/// The weak handle of an object of .NET, which a function of .NET gets as the object (`answers` in `bridge.json`).
pub type ObjectData = *mut std::ffi::c_void;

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
    /// 1 as soon as something came with the object (`native`).
    extras: Cell<u32>,
    /// The color (ARGB) the property of FerroUI beside the one of .NET gets for the object, with [`IS_COLOR`], or where its text is, with [`IS_TEXT`]
    /// (`changes::text`): .NET wrote it with the object and noted the change (`changes.rs`). 0 where that property has its value. With [`IS_EQUAL`] it is the serial of
    /// the first object .NET found this one equal to, or 0 for none.
    beside: Cell<u64>,
    /// What the object is for FerroUI, where a style gives it for both.
    native: OnceCell<BoxedValue>,
}

/// The marks of a color and of a text that are not given yet.
const IS_COLOR: u64 = 1 << 32;
const IS_TEXT: u64 = 1 << 33;
/// The mark of a serial there.
const IS_EQUAL: u64 = 1 << 63;

/// What .NET wrote beside an object for the property of FerroUI.
pub enum Beside {
    Color(u32),
    Text(String),
}

/// An object of .NET, or none.
#[derive(Debug, Default)]
#[repr(transparent)]
pub struct ManagedObject(Option<NonNull<Place>>);

// In a slot: a pointer, null for none.
const _: () = assert!(size_of::<ManagedObject>() == size_of::<usize>() && offset_of!(Place, form) == 0 && offset_of!(Place, count) == 16 && offset_of!(Place, extras) == 20 && offset_of!(Place, beside) == 24);

// SAFETY: a clone adds one to a count, and two are compared by the two numbers of the object. Neither calls anything of .NET.
ferroui_base::styled_value!(unsafe stated_with_comparison ManagedObject);

impl ManagedObject {
    pub fn new(form: Form) -> Self {
        if form.number == 0 {
            return Self(None);
        }
        let place = Place { form: Cell::new(form), count: Cell::new(1), extras: Cell::new(0), beside: Cell::new(0), native: OnceCell::new() };
        Self(Some(NonNull::from(Box::leak(Box::new(place)))))
    }

    /// The object with what .NET wrote beside it for the property of FerroUI, which gets it later ([`take_beside`](Self::take_beside)).
    pub(crate) fn waiting(form: Form, beside: u64) -> Self {
        let object = Self::new(form);
        if let Some(place) = object.place() {
            place.beside.set(beside);
        }
        object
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

    /// What the object is for FerroUI, when that came with it.
    pub fn native(&self) -> Option<BoxedValue> {
        self.place()?.native.get().cloned()
    }

    /// Takes what .NET wrote beside the object for the property of FerroUI, if that has not got it yet.
    pub fn take_beside(&self) -> Option<Beside> {
        let beside = &self.place()?.beside;
        // The serial of an object it equals stays: it says for as long as the object lives which others are the same value.
        if beside.get() & IS_EQUAL != 0 {
            return None;
        }
        match beside.replace(0) {
            beside if beside & IS_COLOR != 0 => Some(Beside::Color(beside as u32)),
            beside if beside & IS_TEXT != 0 => crate::changes::text(beside).map(Beside::Text),
            _ => None,
        }
    }

    /// .NET found this object equal to `other`, or to the default where that is none: it takes the place of that without a change. FerroUI calls nothing of .NET to
    /// compare two objects.
    pub(crate) fn is_equal_to(&self, other: &Self) {
        if let Some(place) = self.place() {
            place.beside.set(IS_EQUAL | other.serial());
        }
    }

    /// A copyable equality key for comparing two objects without cloning or dropping [`ManagedObject`].
    #[inline]
    pub(crate) fn identity_key(&self) -> (Form, u64, bool) {
        match self.place() {
            Some(place) => {
                let beside = place.beside.get();
                let is_marked = beside & IS_EQUAL != 0;
                let form = place.form.get();
                let serial = if is_marked { beside & !IS_EQUAL } else { form.serial };
                (form, serial, is_marked)
            }
            None => (Form::default(), 0, false),
        }
    }

    /// Whether two keys from [`identity_key`](Self::identity_key) represent equal [`ManagedObject`]s.
    #[inline]
    pub(crate) fn same_key(a: (Form, u64, bool), b: (Form, u64, bool)) -> bool {
        a.0 == b.0 || (a.2 || b.2) && a.1 == b.1
    }

    /// The serial that equal objects have in common, 0 for none.
    fn serial(&self) -> u64 {
        self.place().map_or(0, Place::serial)
    }

    /// Where the form is, for .NET to put another object there: the store of the value this is a copy of has the only other one, and nothing came
    /// with the object. Null where not. It is good until FerroUI does something else.
    pub(crate) fn only_place(self) -> *mut Form {
        match self.place() {
            Some(place) if place.count.get() == 2 && place.extras.get() == 0 => place.form.as_ptr(),
            _ => std::ptr::null_mut(),
        }
    }

    /// The weak handle of the holder.
    pub fn holder(&self) -> usize {
        self.form().holder() as usize
    }

    fn place(&self) -> Option<&Place> {
        // SAFETY: the place lives as long as a copy does.
        self.0.map(|place| unsafe { &*place.as_ptr() })
    }
}

impl Place {
    /// The serial that equal objects have in common.
    fn serial(&self) -> u64 {
        match self.beside.get() {
            beside if beside & IS_EQUAL != 0 => beside & !IS_EQUAL,
            _ => self.form.get().serial,
        }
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
        let is_marked = |one: &Self| one.place().is_some_and(|place| place.beside.get() & IS_EQUAL != 0);
        self.0 == other.0 || self.form() == other.form() || (is_marked(self) || is_marked(other)) && self.serial() == other.serial()
    }
}

/// The objects FerroUI has no copy of any more. .NET reads them, empties their places and sets the count to 0. UI thread
/// only.
#[repr(C)]
pub struct Freed {
    pub forms: Cell<*mut Form>,
    pub count: Cell<u32>,
    pub room: Cell<u32>,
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

/// Whether .NET has not read of all the objects FerroUI has let go.
pub(crate) fn is_waiting() -> bool {
    WAITING.load(Ordering::Relaxed) != 0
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

    /// What .NET finds equal is one value for FerroUI, whichever it was compared with, and an object .NET puts into a place is a new one.
    #[test]
    fn an_equal_object_is_the_same_value() {
        let object = |serial| ManagedObject::new(Form { number: 1 << PLACE_BITS | serial, serial });
        let [first, second, third, other] = [1, 2, 3, 4].map(object);
        assert!(first != second && ManagedObject::default() != first);
        second.is_equal_to(&first);
        third.is_equal_to(&second);
        assert!(first == second && third == first && second == third && other != third && first != ManagedObject::default());
        ManagedObject::default().is_equal_to(&first);
        other.is_equal_to(&ManagedObject::default());
        assert!(other != first && ManagedObject::default() == ManagedObject::default());
        assert!(third.take_beside().is_none() && third == first, "nothing waits beside it");
        // As `FerroHeld.Replace` does it.
        second.place().unwrap().form.set(Form { number: 1 << PLACE_BITS | 2, serial: 5 });
        second.place().unwrap().beside.set(0);
        assert!(second != first && second != third && third == first);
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

    /// `WaitingTexts.lean`: what FerroUI reads beside an object is the text .NET wrote last to it, or nothing.
    #[test]
    fn a_text_beside_an_object_is_never_that_of_another() {
        let objects: Vec<_> = (0..8).map(|number| ManagedObject::new(Form { number: 1 << PLACE_BITS | (40 + number), serial: 1 })).collect();
        let mut written: [Option<String>; 8] = Default::default();
        let (mut random, mut taken, mut late) = (0x9e37_79b9_7f4a_7c15u64, 0, 0);
        for step in 0..4000 {
            random ^= random << 13;
            random ^= random >> 7;
            random ^= random << 17;
            let which = (random >> 8) as usize % objects.len();
            match random % 8 {
                0 => {
                    // FerroUI takes what is noted: of some objects something else gives the value now, so nobody reads what is beside them.
                    for (at, object) in objects.iter().enumerate().filter(|(at, _)| random >> (16 + at) & 1 != 0) {
                        let text = object.take_beside().map(|beside| match beside {
                            Beside::Text(text) => text,
                            Beside::Color(_) => panic!("a text"),
                        });
                        assert_eq!(text, written[at].take(), "step {step}");
                        taken += 1;
                    }
                    crate::changes::take();
                    late += written.iter_mut().filter_map(Option::take).count();
                }
                _ => {
                    let text = format!("{which} \u{1f33f} {step}");
                    let units: Vec<u16> = text.encode_utf16().collect();
                    // SAFETY: the texts are taken before there is no room for another.
                    objects[which].place().unwrap().beside.set(unsafe { crate::shared::changes::text(&units) });
                    written[which] = Some(text);
                }
            }
        }
        assert!(taken > 100 && late > 100);
    }

    #[test]
    fn the_color_beside_an_object_is_taken_once() {
        let object = ManagedObject::new(Form { number: 1 << PLACE_BITS | 1, serial: 1 });
        assert!(object.take_beside().is_none() && ManagedObject::default().take_beside().is_none());
        // Transparent black is a color too.
        for color in [0xff00_8000, 0] {
            object.place().unwrap().beside.set(IS_COLOR | u64::from(color));
            assert!(matches!(object.clone().take_beside(), Some(Beside::Color(taken)) if taken == color) && object.take_beside().is_none());
        }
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
