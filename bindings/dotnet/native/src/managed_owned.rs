//! The places of the handles that an object of .NET owns beside those of elements: of a bitmap, a text, a geometry or a brush that is shared.
//!
//! The object has no finalizer, for the reasons of `managed_collected`. Its place has the handle and a weak handle of the object, and the look after a
//! collection finds there that it is gone. The weak handle stays with the place and tells until the memory of the object is gone, so what a finalizer of the
//! application brings back has its handle still.
//!
//! .NET takes a place and gives it back itself, without a call ([`crate::shared::owners`]). `turn` counts both and is odd while an object has the place, so no
//! number comes twice. Whoever lets go of an object is the only one that does: of the threads that release it one gets the place, which .NET sees to, and
//! the look has it only where the number is still the one it saw when it asked for the object.
//!
//! The places lie in rooms, and a room says that it has a new one. So a look ([`look`]) goes over what has come since the one before and
//! over what is not old yet, however many others there are; the one after a full collection goes over all.
//!
//! A room belongs to the UI thread or to all others, and its places go back there whoever lets go of them: a program that makes its bitmaps on one thread and
//! disposes of them on another one uses the same places again and again.

use crate::managed_collected::{GONE, GROWN};
use crate::managed_released::{ferro_avalonia_release_later, Released};
use ferroui_capi::FerroHandle;
use std::alloc::Layout;
use std::cell::Cell;
use std::ptr::null;
use std::sync::atomic::{AtomicI64, AtomicPtr, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The bytes of a room, which starts at a multiple of them: so a place tells where its room is.
const ROOM: usize = 4096;
const PLACES: usize = (ROOM - 16) / size_of::<OwnerPlace>();

/// Where the handle of one object is. The memory of a place stays as long as the program runs, and it has one object after the other.
#[repr(C)]
pub struct OwnerPlace {
    /// The weak handle of the object, 0 until .NET has made one.
    pub weak: Cell<isize>,
    /// The handle the object owns, and in a place that is free the address of the next one.
    pub handle: Cell<FerroHandle>,
    /// How often the place was taken and given back: odd while an object has it.
    pub turn: AtomicU64,
    /// The turn whose object only a full collection takes any more. The thread of the finalizers alone reads and writes it.
    old: Cell<u64>,
}

/// What a room begins with.
#[repr(C)]
pub struct OwnerRoom {
    /// An object has come into one of the places since the last look, or is there that is not old yet.
    pub is_new: AtomicU32,
    /// 1 where the places are those of the UI thread. It is written before anybody has one of them.
    pub is_of_ui_thread: Cell<u32>,
}

/// The places that are free on one side: the address of the first, 0 for none.
struct Free(AtomicU64);

#[repr(C, align(4096))]
struct Room {
    head: OwnerRoom,
    /// The one that was made before.
    next: Cell<*const Room>,
    places: [OwnerPlace; PLACES],
}

const _: () = assert!(size_of::<Room>() == ROOM && size_of::<OwnerPlace>() == 32);

// SAFETY: the cells of a place are written by who has it, before `turn` tells the others, and what is free by the side it belongs to.
unsafe impl Sync for OwnerPlace {}
// SAFETY: `next` and `is_of_ui_thread` are written before the others know the room.
unsafe impl Sync for Room {}

/// The last room that was made.
static ROOMS: AtomicPtr<Room> = AtomicPtr::new(std::ptr::null_mut());
/// Those of its free places that the UI thread itself has given back or fetched. It alone has them.
static OF_UI_THREAD: Free = Free(AtomicU64::new(0));
/// The free places of all other threads, and behind them those of the UI thread that the look or another thread has given back.
static FREE: [Mutex<Free>; 2] = [const { Mutex::new(Free(AtomicU64::new(0))) }; 2];

/// A place whose object .NET is asked for, and the turn it was seen in.
struct Seen {
    place: &'static OwnerPlace,
    turn: u64,
}

/// How many places .NET looks at with one call, about.
const AT_ONCE: usize = 1024;

/// A look over the rooms, on the one thread of the finalizers.
struct Look {
    seen: Vec<Seen>,
    /// The same ones for .NET, which writes into them what it found.
    asked: Vec<Released>,
    /// The room that is next.
    next: *const Room,
}

// SAFETY: a room stays, and all threads may have it.
unsafe impl Send for Look {}

static LOOK: Mutex<Look> = Mutex::new(Look { seen: Vec::new(), asked: Vec::new(), next: null() });

fn locked<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

impl OwnerPlace {
    fn room(&self) -> &'static Room {
        // SAFETY: every place is in a room, which stays, and a room starts at a multiple of its size.
        unsafe { &*std::ptr::from_ref(self).cast::<u8>().map_addr(|at| at & !(ROOM - 1)).cast::<Room>() }
    }

    /// Which of [`FREE`] it goes back to.
    fn side(&self) -> usize {
        self.room().head.is_of_ui_thread.get() as usize
    }
}

impl Free {
    /// The place is free from now on, and nobody has it: the handle that was in it.
    fn put(&self, place: &OwnerPlace) -> FerroHandle {
        place.handle.replace(self.0.swap(std::ptr::from_ref(place).expose_provenance() as u64, Ordering::Relaxed))
    }

    /// Has the places of one more room for its side, if there are none: the first one.
    fn first(&self, side: usize) -> *const OwnerPlace {
        if self.0.load(Ordering::Relaxed) == 0 {
            self.fill(side);
        }
        std::ptr::with_exposed_provenance(self.0.load(Ordering::Relaxed) as usize)
    }

    fn fill(&self, side: usize) {
        let layout = Layout::new::<Room>();
        // SAFETY: a room has a size, and all of it is 0 at first.
        let room = unsafe { std::alloc::alloc_zeroed(layout) }.cast::<Room>();
        if room.is_null() {
            std::alloc::handle_alloc_error(layout);
        }
        // SAFETY: it is there, and it stays.
        let room = unsafe { &*room };
        room.head.is_of_ui_thread.set(side as u32);
        room.places.iter().rev().for_each(|place| _ = self.put(place));
        let mut last = ROOMS.load(Ordering::Relaxed);
        loop {
            room.next.set(last);
            match ROOMS.compare_exchange_weak(last, std::ptr::from_ref(room).cast_mut(), Ordering::Release, Ordering::Relaxed) {
                Ok(_) => return,
                Err(other) => last = other,
            }
        }
    }
}

/// The address of the first free place of the UI thread, 0 for none: it takes and gives them back itself.
#[no_mangle]
pub extern "C" fn ferro_avalonia_owner_free() -> *const AtomicU64 {
    &OF_UI_THREAD.0
}

/// The free places for the UI thread, which has none any more: all of its side there are, and at least one.
#[no_mangle]
pub extern "C" fn ferro_avalonia_owner_places() -> *const OwnerPlace {
    let free = locked(&FREE[1]);
    let first = free.first(1);
    free.0.store(0, Ordering::Relaxed);
    first
}

/// How many bytes of pixels the bitmaps of .NET have that its collector was not told of. Below 0 it was told of more than there are.
static UNTOLD: AtomicI64 = AtomicI64::new(0);

/// A bitmap of .NET has so many bytes of pixels from now on, or, below 0, has them no more. The collector sees the small objects in front of the bitmaps alone,
/// and would let a gigabyte of pixels wait that nobody shows any more. .NET tells it whenever it has made an object that owns something or let one go. Any thread.
pub(crate) fn has_pixels(bytes: i64) {
    UNTOLD.fetch_add(bytes, Ordering::Release);
}

/// The address of that number: who tells the collector sets it to 0 (`shared::owners::tell`).
#[no_mangle]
pub extern "C" fn ferro_avalonia_pixels_untold() -> *const AtomicI64 {
    &UNTOLD
}

/// `GC` of .NET, which `shared::owners` calls there. Here it has the pressure of the memory it was told of, for the tests.
pub(crate) mod gc {
    use std::sync::atomic::{AtomicI64, Ordering};

    pub(crate) static PRESSURE: AtomicI64 = AtomicI64::new(0);

    pub(crate) fn add_memory_pressure(bytes: i64) {
        assert!(bytes > 0, "{bytes}");
        PRESSURE.fetch_add(bytes, Ordering::Relaxed);
    }

    pub(crate) fn remove_memory_pressure(bytes: i64) {
        assert!(bytes > 0, "{bytes}");
        PRESSURE.fetch_sub(bytes, Ordering::Relaxed);
    }
}

/// A free place for an object of another thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_owner_place() -> *const OwnerPlace {
    let free = locked(&FREE[0]);
    let first = free.first(0);
    // SAFETY: it is a place, which stays, and it is free.
    free.0.store(unsafe { (*first).handle.get() }, Ordering::Relaxed);
    first
}

/// Gives a place back whose object has let go of its handle, where thread or place is not of the UI thread: the handle, which the caller releases.
///
/// # Safety
/// The place is of [`ferro_avalonia_owner_place`] or [`ferro_avalonia_owner_places`], and the caller alone has it.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_owner_give(place: *const OwnerPlace) -> FerroHandle {
    // SAFETY: the caller's.
    let place = unsafe { &*place };
    place.turn.fetch_add(1, Ordering::Release);
    locked(&FREE[place.side()]).put(place)
}

/// The next of the places a collection may have taken, none at the end: .NET looks at the weak handle of each and writes what it found in place of its record,
/// 1 for an object only a full collection takes from now on, and 2 for one that is gone. What those have owned that were gone among the ones before is released
/// first, as their finalizers would have done it. It is a few rooms at a time: a program goes on making objects while this looks, and what is gone would wait
/// for the end of it. They stay there until the next call. On the thread of the finalizers.
pub(crate) fn look(is_full: bool) -> *mut [Released] {
    let mut look = locked(&LOOK);
    // Every answer but the last one has some.
    if look.seen.is_empty() {
        look.next = ROOMS.load(Ordering::Acquire);
    } else {
        look.settle().into_iter().for_each(|handle| ferro_avalonia_release_later(handle, 0));
    }
    look.gather(is_full);
    &raw mut look.asked[..]
}

impl Look {
    fn gather(&mut self, is_full: bool) {
        // SAFETY: a room stays.
        while let Some(room) = unsafe { self.next.as_ref() }.filter(|_| self.seen.len() < AT_ONCE) {
            self.next = room.next.get();
            // First the room: what comes from now on says so again.
            let is_new = room.head.is_new.load(Ordering::Relaxed) != 0 && room.head.is_new.swap(0, Ordering::AcqRel) != 0;
            if is_new || is_full {
                for place in &room.places {
                    let turn = place.turn.load(Ordering::Acquire);
                    if turn & 1 != 0 && (is_full || place.old.get() != turn) {
                        self.seen.push(Seen { place, turn });
                        self.asked.push(Released { handle: 0, peer: place.weak.get(), record: null() });
                    }
                }
            }
        }
    }

    /// .NET has said of each what it found: the handles of those whose object is gone.
    fn settle(&mut self) -> Vec<FerroHandle> {
        let (mut released, free) = (Vec::new(), FREE.each_ref().map(locked));
        for (Seen { place, turn }, found) in self.seen.drain(..).zip(self.asked.drain(..)) {
            match found.record.addr() {
                GROWN => place.old.set(turn),
                // Its object may have let go of it meanwhile, and another one may have the place.
                GONE => {
                    if place.turn.compare_exchange(turn, turn + 1, Ordering::Acquire, Ordering::Relaxed).is_ok() {
                        released.push(free[place.side()].put(place));
                    }
                }
                _ if place.old.get() != turn => place.room().head.is_new.store(1, Ordering::Relaxed),
                _ => {}
            }
        }
        released
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::managed_collected::ferro_avalonia_elements_look;
    use crate::shared::owners;
    use ferroui_capi_base::opaque::insert_value;
    use std::cell::RefCell;
    use std::ptr::without_provenance;
    use std::sync::{Arc, Weak};

    /// The weak handles of these tests, which no other one has.
    const FIRST: isize = 0x5_5000;

    /// What an object of .NET owns, whose weak handle has a number of this test, and whether FerroUI has it still.
    struct Own {
        place: &'static OwnerPlace,
        at: u64,
        value: Weak<()>,
    }

    fn hold(place: *const OwnerPlace, number: isize) -> Own {
        let value = Arc::new(());
        let (handle, value) = (insert_value(value.clone()), Arc::downgrade(&value));
        // SAFETY: the place is free, and it stays.
        let place = unsafe { &*place };
        place.weak.set(FIRST + number);
        // SAFETY: as above.
        let at = unsafe { owners::hold(place, handle) };
        Own { place, at, value }
    }

    /// An object of the UI thread, made as .NET makes it.
    fn own(number: isize) -> Own {
        // SAFETY: this is the UI thread.
        hold(unsafe { owners::take(true) }, number)
    }

    impl Own {
        fn is_there(&self) -> bool {
            self.value.strong_count() > 0
        }

        /// As `FerroOwned.Release` does it.
        fn release(&self) {
            // SAFETY: this is the UI thread, and the object has the place.
            unsafe { owners::give(self.at, true) };
        }
    }

    /// The numbers of the objects one look asks for, which goes over the elements after them.
    fn asked_for(is_full: bool, found: &dyn Fn(isize) -> usize) -> Vec<isize> {
        let mut asked = Vec::new();
        loop {
            let mut count = 0;
            // SAFETY: there are so many, until the next call.
            let some = unsafe { std::slice::from_raw_parts_mut(ferro_avalonia_elements_look(is_full, &mut count), count as usize) };
            if some.is_empty() {
                asked.sort_unstable();
                return asked;
            }
            for one in some {
                let number = one.peer - FIRST;
                if (0..16).contains(&number) {
                    asked.push(number);
                    one.record = without_provenance(found(number));
                }
            }
        }
    }

    /// What an object owned is given back once, by itself or by the look that finds it gone. Called by the test of what needs the UI thread.
    pub(crate) fn what_an_object_owned_goes_with_it_once() {
        let own_all: [Own; 4] = std::array::from_fn(|number| own(number as isize));
        let next = RefCell::new(None);
        let asked = asked_for(false, &|number| match number {
            1 => GROWN,
            2 => GONE,
            // It lets go of its handle while it is looked at, and another object gets the place at once.
            3 if next.borrow().is_none() => {
                own_all[3].release();
                assert!(!own_all[3].is_there());
                *next.borrow_mut() = Some(own(4));
                GONE
            }
            _ => 0,
        });
        let next = next.into_inner().unwrap();
        assert_eq!(asked, [0, 1, 2, 3]);
        assert!(std::ptr::eq(next.place, own_all[3].place) && next.is_there(), "the place is another object's by now");
        assert_eq!(own_all.each_ref().map(Own::is_there), [true, true, false, false]);

        // The one that is old waits for a full collection. Where a look did not end, the next one goes on, and the others are asked for again after it.
        let mut count = 0;
        // SAFETY: there is room for the count.
        unsafe { ferro_avalonia_elements_look(false, &mut count) };
        assert!(count >= 2);
        assert_eq!(asked_for(false, &|_| 0), []);
        assert_eq!(asked_for(false, &|_| 0), [0, 4]);
        assert_eq!(asked_for(true, &|number| if number == 1 { GONE } else { 0 }), [0, 1, 4]);
        assert!(!own_all[1].is_there() && own_all[0].is_there() && next.is_there());
        assert_eq!(asked_for(false, &|_| GROWN), [0, 4]);
        assert_eq!(asked_for(false, &|_| 0), [], "nobody is new");
        own_all[0].release();
        next.release();
        assert!(!own_all[0].is_there() && !next.is_there());
        assert_eq!(asked_for(true, &|_| 0), []);
    }

    /// Objects of a thread that is not the one of the interface: the look gives back what they owned while the thread goes on, and it has the places
    /// again. Called by the test of what needs the UI thread.
    pub(crate) fn another_thread_has_the_places_again() {
        let made = |count: usize| {
            std::thread::spawn(move || (0..count).map(|number| hold(unsafe { owners::take(false) }, number as isize % 16)).collect::<Vec<_>>()).join().unwrap()
        };
        let places = |all: &[Own]| {
            let mut places: Vec<usize> = all.iter().map(|one| std::ptr::from_ref(one.place).addr()).collect();
            places.sort_unstable();
            places
        };
        // More than .NET looks at with one call. What is gone among those it looked at is given back before it looks at the others.
        let first = made(2 * AT_ONCE);
        let asked = Cell::new(0);
        let all = asked_for(false, &|_| {
            if asked.replace(asked.get() + 1) == AT_ONCE + PLACES {
                assert!(first.iter().filter(|one| !one.is_there()).count() >= AT_ONCE);
            }
            GONE
        });
        assert_eq!(all.len(), first.len());
        assert!(!first.iter().any(Own::is_there));
        let second = made(first.len());
        assert_eq!(places(&second), places(&first), "no new room");
        // Released by the UI thread, which leaves the places to the others.
        second.iter().for_each(Own::release);
        assert!(!second.iter().any(Own::is_there));
        let third = made(first.len());
        assert_eq!(places(&third), places(&first), "no new room");
        // And by one that is neither.
        let third = std::thread::spawn(move || {
            for one in &third {
                // SAFETY: nobody else has the place.
                unsafe { owners::give(one.at, false) };
            }
            third
        })
        .join()
        .unwrap();
        assert!(!third.iter().any(Own::is_there));
        assert_eq!(asked_for(true, &|_| GONE), []);
        let fourth = made(first.len());
        assert_eq!(places(&fourth), places(&first), "no new room");
        fourth.iter().for_each(Own::release);
    }
}
