//! The objects of .NET that FerroUI has an object for, in the two lists the collector of .NET is asked about: those any collection may take, and those
//! only a full one takes. None of them has a finalizer: the runtime takes its long way to make an object with one, and the collector keeps it for one
//! collection more.
//!
//! After a collection .NET looks over one list ([`ferro_avalonia_elements_look`]), says of each element what it found, and what FerroUI has for those
//! that are gone goes back with one call ([`ferro_avalonia_elements_looked`]). This is also where it is decided when the collector is asked to come:
//! it sees only the small object of .NET in front of an element, and would let many wait that nobody shows any more. The same holds for those that are
//! made and let go of at once ([`note_made`]): their memory should still be near the processor when the next ones are made in it.
//!
//! The objects that own a handle of something else have their places in `managed_owned`. The same look goes over them, before it comes to the elements.

use crate::managed::Made;
use crate::managed_owned::look;
use crate::managed_released::{put_down, Released};
use crate::records::{Record, IS_DUE, LEFT, MOST};
use ferroui_base::FerroObject;
use ferroui_capi::FerroHandle;
use std::ffi::c_void;
use std::sync::atomic::{AtomicI32, AtomicI64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// What a look says of an element, in the lowest bits of the address of its record: nothing for one that stays.
pub(crate) const GROWN: usize = 1;
pub(crate) const GONE: usize = 2;

/// What an element takes in FerroUI, about, and how many may wait at least.
const ELEMENT_SIZE: i64 = 4096;
pub(crate) const LEAST: i32 = 4096;

/// How many bytes new objects may take in FerroUI until the collector is asked for those nobody has any more: about what is near a processor. The
/// collector itself comes as often for objects that are all in .NET.
const NEWEST: i64 = 16 << 20;
/// Where most of the new ones stay a collection is for little, and there may be twice as many until the next, but no more than this.
const MOST_NEW: i64 = NEWEST << 4;
/// The bytes and the number of those that were made since the last look, and how many bytes there may be.
static MADE_BYTES: AtomicI64 = AtomicI64::new(0);
static MADE: AtomicI32 = AtomicI32::new(0);
static ROOM: AtomicI64 = AtomicI64::new(NEWEST);

/// What an object has beside its own memory, about: its record, its place in the table of handles and in the lists, its weak handle.
const BESIDE: usize = 256;

/// So many objects were made for .NET, of so many bytes each. UI thread only.
pub(crate) fn note_made(count: usize, size: usize) {
    MADE.fetch_add(count as i32, Ordering::Relaxed);
    let bytes = (count * (size + BESIDE)) as i64;
    if MADE_BYTES.fetch_add(bytes, Ordering::Relaxed) + bytes >= ROOM.load(Ordering::Relaxed) && IS_DUE.load(Ordering::Relaxed) == 0 {
        IS_DUE.store(1, Ordering::Release);
    }
}

/// A look at the newest found so many gone: it begins anew. Where most of them are gone the next look comes soon again, whoever had this one come.
fn note_look(gone: usize) {
    let made = i64::from(MADE.swap(0, Ordering::Relaxed));
    MADE_BYTES.store(0, Ordering::Relaxed);
    let was_asked = IS_DUE.swap(0, Ordering::AcqRel) != 0;
    if made > 0 && gone as i64 >= made / 4 {
        ROOM.store(NEWEST, Ordering::Relaxed);
    } else if was_asked {
        ROOM.store((ROOM.load(Ordering::Relaxed) * 2).min(MOST_NEW), Ordering::Relaxed);
    }
}

struct Elements {
    young: Vec<Released>,
    old: Vec<Released>,
    /// Those .NET looks at now, on the one thread of its finalizers.
    seen: Vec<Released>,
    /// How many were in no tree after the last full collection, as somebody holds them.
    held: i32,
    /// .NET has got the elements of this look, which ends with the next call.
    are_given: bool,
    /// The collections of more than the newest objects by the last look.
    collections: i32,
    is_full_asked: bool,
}

static ELEMENTS: Mutex<Elements> = Mutex::new(Elements { young: Vec::new(), old: Vec::new(), seen: Vec::new(), held: 0, are_given: false, collections: 0, is_full_asked: false });

fn elements() -> MutexGuard<'static, Elements> {
    ELEMENTS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// .NET has an object for one of FerroUI without a record from now on: its handle, and the weak handle of its object. The address of the one of FerroUI,
/// which it has as long as the handle is held. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_elements_add(handle: FerroHandle, peer: isize) -> *const FerroObject {
    elements().young.push(Released { handle, peer, record: std::ptr::null() });
    ferroui_capi::object_of(handle).map_or(std::ptr::null(), |object| &*object as *const FerroObject)
}

/// As [`ferro_avalonia_elements_add`], for objects [`ferro_avalonia_make`](crate::managed::ferro_avalonia_make) made without a weak handle, whose records
/// have those .NET made for them by now: the others are in the list since they were made. Any thread. And on the UI thread for those .NET took
/// ([`ferro_avalonia_take`](crate::managed_trees::ferro_avalonia_take)), whose objects are there already, but for one that was added by who asked for it
/// while those before it were made.
///
/// # Safety
/// `made` has `count` of them.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_elements_made(made: *const Made, count: i32, is_there: bool) {
    // SAFETY: the caller's.
    let made = if count > 0 { unsafe { std::slice::from_raw_parts(made, count as usize) } } else { &[] };
    if is_there {
        let mut connected = Vec::new();
        elements().young.extend(made.iter().filter_map(|one| {
            // SAFETY: a record lives as long as the process.
            let record = unsafe { &*one.record };
            if record.end_due()? {
                connected.push(one.object);
            }
            Some(Released { handle: one.handle, peer: record.data.get() as isize, record: std::ptr::null() })
        }));
        // SAFETY: its handle keeps it. Outside the list: this calls .NET.
        connected.into_iter().for_each(|object| crate::managed::connect(&unsafe { &*object }.to_ref()));
    } else {
        add_made(made);
    }
}

/// .NET has objects for these from now on, whose records have their weak handles. They come later: the class in the record of one is 0 until it is there.
pub(crate) fn add_made(made: &[Made]) {
    if !made.is_empty() {
        // SAFETY: a record lives as long as the process.
        elements().young.extend(made.iter().map(|one| Released { handle: one.handle, peer: unsafe { (*one.record).data.get() } as isize, record: one.record }));
    }
}

/// Nobody in FerroUI knows an object of .NET that is no element by this weak handle any more, but others may have the object: another one gets the handle
/// after a look found it gone, so that whoever finds an object by a handle finds the one it was given for. Any thread.
pub(crate) fn let_go(weak: *mut c_void) {
    if !weak.is_null() {
        elements().young.push(Released { handle: 0, peer: weak as isize, record: std::ptr::null() });
    }
}

/// The next ones a collection may have taken, of which `count` says how many, 0 at the end: .NET looks at each and adds to the address of its record 1 for one
/// only a full collection takes from now on, and 2 for one whose object is gone. First come the places of [`look`], some at a time, and then all elements,
/// which stay there until [`ferro_avalonia_elements_looked`]. On the thread of the finalizers.
///
/// # Safety
/// `count` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_elements_look(is_full: bool, count: *mut i32) -> *mut Released {
    let are_given = std::mem::take(&mut elements().are_given);
    let mut next: *mut [Released] = &mut [];
    if !are_given {
        next = look(is_full);
        if next.is_empty() {
            next = elements().look(is_full);
        }
    }
    // SAFETY: the caller's.
    unsafe { count.write(next.len() as i32) };
    next.cast()
}

/// .NET has looked at the elements it was given: what FerroUI has for those that are gone goes back. Whether .NET asks for a full collection now, which
/// runs beside the program. `memory` is what the collector looks after, and `collections` how many there were of more than the newest objects.
/// On the thread of the finalizers.
#[no_mangle]
pub extern "C" fn ferro_avalonia_elements_looked(is_full: bool, memory: i64, collections: i32) -> bool {
    let (mut kept, mut grown, mut gone) = (std::mem::take(&mut elements().seen), Vec::new(), Vec::new());
    kept.retain(|one| {
        let look = one.record.addr() & (GROWN | GONE);
        let one = Released { record: one.record.map_addr(|record| record & !(GROWN | GONE)), ..*one };
        match look {
            GROWN => grown.push(one),
            GONE => {
                // FerroUI may put the element into a tree meanwhile, or let go of it: who takes the mark away counts it.
                // SAFETY: a record lives as long as the process.
                if let Some(record) = unsafe { one.record.as_ref() } {
                    Record::unleave(record);
                }
                gone.push(one);
            }
            _ => {}
        }
        look == 0
    });
    let mut elements = elements();
    let Elements { young, old, seen, .. } = &mut *elements;
    let list = if is_full { &mut *old } else { young };
    // What came meanwhile.
    kept.append(list);
    *seen = std::mem::replace(list, kept);
    old.append(&mut grown);
    let count = (elements.young.len() + elements.old.len()) as i32;
    let asks = elements.weigh(is_full, count, memory, collections);
    drop(elements);
    if !is_full {
        note_look(gone.len());
    }
    put_down(&gone);
    asks
}

impl Elements {
    fn look(&mut self, is_full: bool) -> *mut [Released] {
        let Self { young, old, seen, are_given, .. } = self;
        let list = if is_full { old } else { young };
        // Nothing is left of the look before, unless that did not end.
        list.append(seen);
        std::mem::swap(list, seen);
        *are_given = !seen.is_empty();
        &raw mut seen[..]
    }

    /// After a look, with the count of all: the collector is asked where those that left their trees take a third of the memory it looks after, and are an
    /// eighth of all there are. A collection looks at every object, so more of them may wait where there are more. The pressure of memory the runtime has
    /// for this does not say when it comes: it leaves five times as long as the last full collection took between two, in which tens of thousands leave.
    /// Those that wait after a collection that looked at their generation have been there for long or are held, which a full one finds out.
    fn weigh(&mut self, is_full: bool, count: i32, memory: i64, collections: i32) -> bool {
        let left = LEFT.load(Ordering::Relaxed);
        let room = (memory / 3 / ELEMENT_SIZE).clamp(LEAST.max(count / 8).into(), (i32::MAX / 2).into()) as i32;
        let is_done = std::mem::replace(&mut self.collections, collections) != collections;
        let asks = !is_full && is_done && !self.is_full_asked && left - self.held >= room;
        if is_full {
            (self.held, self.is_full_asked) = (left, false);
        }
        self.is_full_asked |= asks;
        MOST.store(if self.is_full_asked { left } else { left.min(self.held) } + room, Ordering::Relaxed);
        asks
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::managed::ferro_avalonia_make;
    use crate::managed::tests::{class, make};
    use crate::managed_released::{ferro_avalonia_release_now, ferro_avalonia_unused_weak, reuse};
    use crate::records::{alive, record_of};
    use ferroui_capi::FERRO_OK;

    /// The look of .NET over the elements: `found` says what it finds of each. The handles of those in the list.
    pub(crate) fn look(is_full: bool, found: &dyn Fn(&Released) -> usize) -> Vec<FerroHandle> {
        let seen = elements().look(is_full);
        // SAFETY: the list has so many, until the look ends.
        let seen = unsafe { &mut *seen };
        for one in seen.iter_mut() {
            let found = found(one);
            one.record = one.record.map_addr(|record| record | found);
        }
        let seen = seen.iter().map(|one| one.handle).collect::<Vec<_>>();
        elements().are_given = false;
        assert!(!ferro_avalonia_elements_looked(is_full, i64::MAX, 0));
        seen
    }

    /// The next objects are made without a weak handle.
    fn use_all_weak_handles() {
        while !ferro_avalonia_unused_weak().is_null() {}
    }

    /// A weak handle whose object somebody may have is another's after a look that found the object gone. Called by the test of what needs the UI thread.
    pub(crate) fn a_weak_handle_is_free_once_its_object_is_gone() {
        // None of another test has this one.
        let weak = 0x7_7770 as *mut c_void;
        let of_template = |weak| assert_eq!(ferroui_capi_base::ferro_opaque_release(crate::managed::ferro_avalonia_template(weak)), FERRO_OK);
        let ways: [&dyn Fn(*mut c_void); 2] = [&|weak| drop(crate::managed_input::WeakObject(weak)), &of_template];
        for let_go in ways {
            use_all_weak_handles();
            let_go(weak);
            let_go(std::ptr::null_mut());
            look(false, &|_| 0);
            ferro_avalonia_release_now();
            assert!(ferro_avalonia_unused_weak().is_null(), "its object lives");
            look(false, &|one| if one.peer == weak as isize { GONE } else { 0 });
            ferro_avalonia_release_now();
            assert_eq!((ferro_avalonia_unused_weak(), ferro_avalonia_unused_weak()), (weak, std::ptr::null_mut()));
        }
    }

    /// The collector is asked once for so many bytes of new objects, and later where most of them stay. Called by the test of what needs the UI thread.
    pub(crate) fn the_collector_is_asked_for_many_new_ones() {
        let is_due = || IS_DUE.load(Ordering::Relaxed);
        // As many as are made until the collector is asked, of which so many are gone at the look after that.
        let made_until_asked = |gone: usize| {
            let made = (1..).find(|_| {
                note_made(1, 1024 * 1024 - BESIDE);
                is_due() == 1
            });
            // .NET asks, and more are made meanwhile: it is not to ask again.
            IS_DUE.store(2, Ordering::Relaxed);
            note_made(1000, 1024 * 1024);
            assert_eq!(is_due(), 2);
            MADE.store(100, Ordering::Relaxed);
            note_look(gone);
            assert_eq!(is_due(), 0);
            made.unwrap()
        };
        note_look(0);
        ROOM.store(NEWEST, Ordering::Relaxed);
        let some = (NEWEST >> 20) as i32;
        assert_eq!([24, 24, 25, 0, 0, 0, 0, 0, 100, 0].map(made_until_asked), [1, 2, 4, 1, 2, 4, 8, 16, 16, 1].map(|times| times * some));
        // A collection nobody asked for says nothing about how many stay.
        MADE.store(100, Ordering::Relaxed);
        note_look(0);
        assert_eq!(made_until_asked(100), 2 * some);
        // One that finds most of them gone does, also where nobody asked for it: what was there is no measure for what comes.
        assert_eq!(made_until_asked(0), some);
        MADE.store(100, Ordering::Relaxed);
        note_look(25);
        assert_eq!(made_until_asked(100), some);
        // Any object that is made counts.
        let before = MADE.load(Ordering::Relaxed);
        let made = make(class("Border", 0));
        assert!(MADE.load(Ordering::Relaxed) > before && MADE_BYTES.load(Ordering::Relaxed) > BESIDE as i64);
        made.release();
    }

    /// `FinalizerOwner.lean`: each element is given back once, by the look after its object is gone. Called by the test of what needs the UI thread.
    pub(crate) fn an_element_is_in_one_list_until_its_object_is_gone() {
        let border = class("Border", 0);
        use_all_weak_handles();
        let others = (look(false, &|_| 0).len(), look(true, &|_| 0).len());
        let made: Vec<_> = (0..6).map(|_| make(border)).collect();
        let handles: Vec<FerroHandle> = made.iter().map(|one| ferroui_capi::known_handle(&one.object).unwrap()).collect();
        let all: Vec<Made> = made.iter().zip(&handles).map(|(one, handle)| Made { object: one.at(), record: record_of(&one.object).unwrap(), handle: *handle }).collect();
        // SAFETY: as many as there are.
        unsafe { ferro_avalonia_elements_made(all.as_ptr(), 4, false) };
        let which = |one: &Released| handles.iter().position(|handle| *handle == one.handle);
        // The second is one of the old from now on, and the third is gone. The last two come during the look.
        let seen = look(false, &|one| {
            if which(one) == Some(0) {
                // SAFETY: as above.
                unsafe { ferro_avalonia_elements_made(all[4..].as_ptr(), 2, false) };
            }
            [0, GROWN, GONE, 0].get(which(one).unwrap_or(0)).copied().unwrap_or(0)
        });
        assert_eq!(seen.len(), others.0 + 4);
        ferro_avalonia_release_now();
        assert!(record_of(&made[2].object).is_none() && made.iter().filter(|one| record_of(&one.object).is_some()).count() == 5);
        assert_eq!(look(true, &|one| if which(one).is_some() { GONE } else { 0 }).len(), others.1 + 1);
        ferro_avalonia_release_now();
        assert!(record_of(&made[1].object).is_none());
        assert_eq!(look(true, &|_| 0).len(), others.1);
        assert_eq!(look(false, &|one| if which(one).is_some() { GONE } else { 0 }).len(), others.0 + 4);
        ferro_avalonia_release_now();
        assert!(made.iter().all(|one| record_of(&one.object).is_none()) && look(false, &|_| 0).len() == others.0);
        those_with_a_weak_handle_are_in_it_at_once(border);
    }

    /// Of objects made together the first ones have the weak handles nobody uses, and are in the list with no other call. .NET adds the rest. Each is in it once.
    fn those_with_a_weak_handle_are_in_it_at_once(border: *const ferroui_base::TypeInfo) {
        const UNUSED: usize = 3;
        use_all_weak_handles();
        let (others, records) = (look(false, &|_| 0), alive());
        let new = || look(false, &|_| 0).into_iter().filter(|handle| !others.contains(handle)).collect::<Vec<_>>();
        (1..=UNUSED).for_each(|weak| reuse((weak * 8) as *mut c_void));
        let mut made = Vec::<Made>::with_capacity(8);
        // SAFETY: there is room for so many, and all are written.
        unsafe {
            assert_eq!(ferro_avalonia_make(border, 8, made.as_mut_ptr()), 8);
            made.set_len(8);
        }
        let handles: Vec<FerroHandle> = made.iter().map(Made::handle).collect();
        assert_eq!(new(), handles[..UNUSED]);
        made.iter().enumerate().skip(UNUSED).for_each(|(place, one)| one.take(((place + 1) * 8) as *mut c_void));
        // SAFETY: as many as there are.
        unsafe { ferro_avalonia_elements_made(made[UNUSED..].as_ptr(), (made.len() - UNUSED) as i32, false) };
        assert_eq!(new(), handles);
        look(false, &|one| if handles.contains(&one.handle) { GONE } else { 0 });
        ferro_avalonia_release_now();
        assert!(new().is_empty() && alive() == records, "each is given back once");
    }
}
