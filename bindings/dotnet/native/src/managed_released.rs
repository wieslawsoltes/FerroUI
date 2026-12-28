//! The handles the objects of .NET had, until FerroUI takes them back, and the weak handles .NET knows its objects by, until other objects
//! need them.
//!
//! The objects of .NET go on the thread of the finalizers, and what FerroUI has for them belongs to the UI thread. The first only puts the
//! handles down here: the lock is held for as long as it takes to put them down or to exchange the lists, never while something is released.
//! The UI thread takes them back when it makes objects or runs jobs the next time ([`if_waiting`]), and with a job of its own at the latest.
//!
//! After a collection there may be tens of thousands. The UI thread takes them back in parts: [`SOME`] at a time where it is asked for something
//! else, so that no frame waits for all of them, and the rest when it has nothing else to do, or when it needs their memory for new objects
//! ([`for_making`]): then as few at a time as are near the processor at once, so that the new ones are made in memory that is, and those that go
//! next are brought near meanwhile. The last ones come first: their memory was used last.
//!
//! .NET never gives a weak handle back to its runtime, which promises nothing for one that was freed. So a number FerroUI still has stands
//! for nothing, or for another object, whose serials are other ones (`managed_object`). It saves making a handle for each element, too.

use crate::managed::{callbacks, forget, leaf, Made};
use crate::records::Record;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_capi::{call, ferro_is_ui_thread, ferro_post, FerroHandle, FERRO_OK, RELEASED_AT_ONCE};
use ferroui_capi_base::opaque::is_opaque;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

/// A handle of .NET, the weak handle of the object it belongs to, 0 for none, and the record of that, null where there is none: a list of them is
/// what .NET looks through after a collection (`managed_collected`).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Released {
    pub handle: FerroHandle,
    pub peer: isize,
    pub record: *const Record,
}

impl Released {
    const NONE: Self = Self { handle: 0, peer: 0, record: std::ptr::null() };
}

// SAFETY: the record is not looked at here.
unsafe impl Send for Released {}

static RELEASED: Mutex<Vec<Released>> = Mutex::new(Vec::new());
static IS_WAITING: AtomicBool = AtomicBool::new(false);
/// A job that takes them back waits for its turn.
static IS_POSTED: AtomicBool = AtomicBool::new(false);

/// How many are taken back at a time where the UI thread was asked for something else: a tenth of a millisecond.
const SOME: usize = 2048;

ferroui_base::ferro_thread_local! {
    /// The weak handles nobody has any more.
    static UNUSED: RefCell<Vec<*mut c_void>> = const { RefCell::new(Vec::new()) };
    /// Those the UI thread has begun to take back.
    static REST: RefCell<Vec<Released>> = const { RefCell::new(Vec::new()) };
    static HAS_REST: Cell<bool> = const { Cell::new(false) };
    /// The memory of the next ones is fetched already.
    static IS_FETCHED: Cell<bool> = const { Cell::new(false) };
    /// A job that goes on with the rest waits for its turn.
    static GOES_ON: Cell<bool> = const { Cell::new(false) };
}

/// Releases a handle on the UI thread, now where this is it. `peer` is the weak handle FerroUI knows the object of .NET by, 0 for none: another
/// object gets it once FerroUI has forgotten this one. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_release_later(handle: FerroHandle, peer: isize) {
    if handle == 0 {
        return;
    }
    if is_opaque(handle) {
        // It goes back to its thread by itself, after what was recorded with it here is drawn.
        crate::immediate_drawing::settle();
        crate::ring::settle();
        ferroui_capi_base::ferro_opaque_release(handle);
        return;
    }
    let one = [Released { handle, peer, ..Released::NONE }];
    if ferro_is_ui_thread() {
        settle();
        give_back(&one, &[]);
    } else {
        put_down(&one);
    }
}

/// Puts down handles for the UI thread, which releases each as [`ferro_avalonia_release_later`]: all that went with a collection. Any thread.
pub(crate) fn put_down(some: &[Released]) {
    {
        let mut released = RELEASED.lock().unwrap_or_else(PoisonError::into_inner);
        released.extend_from_slice(some);
        IS_WAITING.store(true, Ordering::Release);
    }
    if !ferro_is_ui_thread() && !IS_POSTED.swap(true, Ordering::AcqRel) && ferro_post(Some(turn), 0) != FERRO_OK {
        // There is no UI thread yet.
        IS_POSTED.store(false, Ordering::Release);
    }
}

unsafe extern "C" fn turn(_: i64) -> i64 {
    // One that comes from now on is posted for again.
    IS_POSTED.store(false, Ordering::Release);
    if_waiting();
    0
}

/// Takes the handles that wait back now, all of them. Nothing happens on another thread than the UI thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_release_now() {
    if ferro_is_ui_thread() {
        take_back(usize::MAX);
    }
}

/// Whether handles wait for the UI thread. Any thread.
#[inline]
pub(crate) fn is_waiting() -> bool {
    IS_WAITING.load(Ordering::Acquire)
}

/// Takes back some of what waits, and has a job go on with the rest: for what the UI thread calls anyway. It costs one look where nothing does.
#[inline]
pub(crate) fn if_waiting() {
    if is_waiting() || HAS_REST.with(Cell::get) {
        take_back(SOME);
    }
}

/// Before an object is made in a block of `size` bytes: a few go where some have just come, or no block of this size waits (`pool.rs`), so that it is made
/// where another one was.
#[inline]
pub(crate) fn for_making(size: usize) {
    if is_waiting() || HAS_REST.with(Cell::get) && !crate::pool::has(size) {
        take_back(RELEASED_AT_ONCE);
    }
}

/// What was recorded and what was written may still name the handles that go now.
fn settle() {
    crate::ring::settle();
    call(crate::changes::take);
}

/// Takes back at most so many, the last ones first. UI thread only.
#[cold]
fn take_back(most: usize) {
    let mut left = most;
    while left > 0 {
        if is_waiting() {
            IS_FETCHED.with(|is| is.set(false));
            settle();
            let new = {
                let mut released = RELEASED.lock().unwrap_or_else(PoisonError::into_inner);
                IS_WAITING.store(false, Ordering::Release);
                std::mem::take(&mut *released)
            };
            REST.with(|rest| {
                let mut rest = rest.borrow_mut();
                if rest.is_empty() { *rest = new } else { rest.extend(new) }
            });
            HAS_REST.with(|has| has.set(true));
        }
        let (mut some, mut next) = ([Released::NONE; RELEASED_AT_ONCE], [Released::NONE; RELEASED_AT_ONCE]);
        let (count, after) = REST.with(|rest| {
            let mut rest = rest.borrow_mut();
            let from = rest.len() - rest.len().min(left).min(some.len());
            let count = rest.len() - from;
            some[..count].copy_from_slice(&rest[from..]);
            rest.truncate(from);
            let after = from.min(next.len());
            next[..after].copy_from_slice(&rest[from - after..]);
            if from == 0 {
                *rest = Vec::new();
                HAS_REST.with(|has| has.set(false));
            }
            (count, after)
        });
        if count == 0 {
            break;
        }
        if !IS_FETCHED.with(|is| is.replace(true)) {
            fetch(&some[..count]);
        }
        left -= count;
        give_back(&some[..count], &next[..after]);
    }
    if HAS_REST.with(Cell::get) && !GOES_ON.with(|goes_on| goes_on.replace(true)) {
        let go_on = || {
            GOES_ON.with(|goes_on| goes_on.set(false));
            if_waiting();
        };
        Dispatcher::ui_thread().post(go_on, DispatcherPriority::BACKGROUND);
    }
}

/// The handles of objects among some, no more than [`RELEASED_AT_ONCE`], and how many they are.
fn objects(some: &[Released]) -> ([FerroHandle; RELEASED_AT_ONCE], usize) {
    let (mut objects, mut count) = ([0; RELEASED_AT_ONCE], 0);
    for one in some.iter().filter(|one| !is_opaque(one.handle)) {
        objects[count] = one.handle;
        count += 1;
    }
    (objects, count)
}

/// Has the memory of some objects fetched, before the first of them are released: that of all others comes while those before them go.
fn fetch(some: &[Released]) {
    let (own, count) = objects(some);
    ferroui_capi::fetch_all(&own[..count]);
}

/// Releases a few handles, and keeps the weak handles for the next objects of .NET. `next` are those that go after them.
fn give_back(some: &[Released], next: &[Released]) {
    release_some(some, next);
    if crate::managed_object::is_waiting() {
        if let Some(calls) = callbacks() {
            // SAFETY: .NET gave the function; it is of no object.
            unsafe { (calls.let_go)(std::ptr::null_mut()) };
        }
    }
    UNUSED.with(|unused| unused.borrow_mut().extend(some.iter().filter(|one| one.peer != 0).map(|one| one.peer as *mut c_void)));
}

/// Releases a few handles, no more than [`RELEASED_AT_ONCE`]: the objects .NET had for them are forgotten, then the handles go, and what nobody else
/// holds is dropped, while the memory of the `next` ones is fetched. How many were valid.
fn release_some(some: &[Released], next: &[Released]) -> usize {
    let ((own, count), (after, coming)) = (objects(some), objects(next));
    let others = some.iter().filter(|one| is_opaque(one.handle) && ferroui_capi_base::ferro_opaque_release(one.handle) == FERRO_OK).count();
    call(|| forget(some.iter().filter(|one| !is_opaque(one.handle)).map(|one| (one.handle, one.peer))));
    others + ferroui_capi::release_all(&own[..count], &after[..coming])
}

/// Releases handles with the weak handles of the objects of .NET they belonged to, as far as there are any: how many were valid. UI thread only.
pub(crate) fn release(handles: &[FerroHandle], peers: &[*mut c_void]) -> usize {
    let some_from = |from: usize| {
        let mut some = [Released::NONE; RELEASED_AT_ONCE];
        let count = handles.len().saturating_sub(from).min(some.len());
        for (one, place) in some[..count].iter_mut().zip(from..) {
            *one = Released { handle: handles[place], peer: peers.get(place).map_or(0, |peer| *peer as isize), ..Released::NONE };
        }
        (some, count)
    };
    let (mut released, mut from) = (0, 0);
    let (mut some, mut count) = some_from(from);
    fetch(&some[..count]);
    while count > 0 {
        from += count;
        let (next, after) = some_from(from);
        released += release_some(&some[..count], &next[..after]);
        (some, count) = (next, after);
    }
    released
}

/// The next object of .NET gets this weak handle. UI thread only.
#[cfg(test)]
pub(crate) fn reuse(weak: *mut c_void) {
    // At the end of the thread no object comes any more.
    let _ = UNUSED.try_with(|unused| unused.borrow_mut().push(weak));
}

/// A weak handle for the next object of .NET, null where there is none: .NET makes one then. None on another thread than the UI thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_unused_weak() -> *mut c_void {
    let _leaf = leaf();
    UNUSED.with(|unused| unused.borrow_mut().pop()).unwrap_or(std::ptr::null_mut())
}

/// Gives the records of objects that were made now weak handles nobody uses, the first ones where there are too few. How many got one. UI thread only.
pub(crate) fn give_unused(made: &[Made]) -> usize {
    UNUSED.with(|unused| {
        let mut unused = unused.borrow_mut();
        let count = made.len().min(unused.len());
        for one in made {
            // SAFETY: a record lives as long as the process.
            unsafe { &*one.record }.data.set(unused.pop().unwrap_or(std::ptr::null_mut()));
        }
        count
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::managed::tests::{class, make, Element};
    use crate::records::record_of;

    /// Called by the test of what needs the UI thread.
    pub(crate) fn what_another_thread_releases_goes_with_the_next_call() {
        let class = class("Border", 0);
        let release_elsewhere = |element: &Element| {
            let (handle, peer) = (ferroui_capi::known_handle(&element.object).unwrap(), element.data as isize);
            std::thread::spawn(move || ferro_avalonia_release_later(handle, peer)).join().unwrap();
            assert!(is_waiting() && record_of(&element.object).is_some(), "it waits for the UI thread");
        };
        let element = make(class);
        release_elsewhere(&element);
        let next = make(class);
        assert!(!is_waiting() && record_of(&element.object).is_none(), "making an object takes it back");
        release_elsewhere(&next);
        ferro_avalonia_release_now();
        assert!(!is_waiting() && record_of(&next.object).is_none());
        assert_eq!(ferro_avalonia_unused_weak() as usize, next.data, "another object gets the weak handle");
        // Of many only a few go when an object is made, and as many again when no memory of its size waits any more.
        let alive = crate::records::alive();
        let many: Vec<Released> = (0..4 * RELEASED_AT_ONCE).map(|_| make(class)).map(|one| Released { handle: one.handle, peer: one.data as isize, ..Released::NONE }).collect();
        std::thread::spawn(move || put_down(&many)).join().unwrap();
        let mut waiting = 4 * RELEASED_AT_ONCE;
        let made: Vec<Element> = (0..2 * RELEASED_AT_ONCE)
            .map(|place| {
                let one = make(class);
                let left = crate::records::alive() - alive - place - 1;
                assert!([0, RELEASED_AT_ONCE].contains(&(waiting - left)) && (place > 0 || left < waiting), "{waiting} waited, and {left} are left");
                waiting = left;
                one
            })
            .collect();
        ferro_avalonia_release_now();
        assert_eq!(crate::records::alive(), alive + made.len());
        made.iter().for_each(Element::release);
    }

    /// Objects that are made and released together have what each would have alone: a handle, a record, a weak handle nobody else has. Called by the
    /// test of what needs the UI thread.
    pub(crate) fn objects_made_together_have_what_one_has() {
        use crate::managed::{ferro_avalonia_make, Made};
        use std::collections::HashSet;
        let class = class("Border", 0);
        // The first one shows how the others are made.
        let first = make(class);
        let alive = crate::records::alive();
        for count in [1, 3, 64, 200] {
            let (weak, mut made) = ([8_usize, 16, 24], Vec::<Made>::with_capacity(count));
            weak.iter().for_each(|weak| reuse(*weak as *mut c_void));
            // SAFETY: there is room for so many, and as many are written as it says.
            unsafe {
                let written = ferro_avalonia_make(class, count as i32, made.as_mut_ptr());
                assert_eq!(written, count.min(64) as i32);
                made.set_len(written as usize);
            }
            assert_eq!(crate::records::alive(), alive + made.len());
            // SAFETY: the handles keep the objects, and a record lives as long as the process.
            let data: Vec<usize> = made.iter().map(|one| unsafe { (*one.record).data.get() } as usize).collect();
            assert!(weak.iter().rev().zip(&data).all(|(weak, data)| weak == data), "the last one first: {data:?}");
            for (place, one) in made.iter().enumerate() {
                // SAFETY: as above.
                let (object, record) = unsafe { (&*one.object, &*one.record) };
                assert!(std::ptr::eq(record_of(object).unwrap(), record) && record.is_known());
                assert_eq!(ferroui_capi::known_handle(object), Some(one.handle));
                record.data.set((1000 + place) as *mut c_void);
            }
            assert_eq!(made.iter().map(|one| one.handle).collect::<HashSet<_>>().len(), made.len());
            // Another object of .NET came for the first one meanwhile, whose record stays until its handle goes.
            let gone: Vec<Released> = made.iter().enumerate().map(|(place, one)| Released { handle: one.handle, peer: 1000 + place as isize, ..Released::NONE }).collect();
            // SAFETY: as above.
            unsafe { (*made[0].record).data.set(8 as *mut c_void) };
            forget(gone.iter().map(|one| (one.handle, one.peer)));
            // SAFETY: as above.
            assert!(made.iter().enumerate().all(|(place, one)| record_of(unsafe { &*one.object }).is_some() == (place == 0)));
            assert_eq!(gone.chunks(RELEASED_AT_ONCE).map(|some| release_some(some, &[])).sum::<usize>(), made.len());
            assert_eq!(crate::records::alive(), alive);
            weak.iter().skip(made.len()).for_each(|_| assert!(!ferro_avalonia_unused_weak().is_null()));
        }
        drop(first);
    }
}
