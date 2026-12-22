//! The handles the objects of .NET had, until FerroUI takes them back, and the weak handles .NET knows its objects by, until other objects
//! need them.
//!
//! The objects of .NET go on the thread of the finalizers, and what FerroUI has for them belongs to the UI thread. The first only puts the
//! handles down here: the lock is held for as long as it takes to put them down or to exchange the lists, never while something is released.
//! The UI thread takes them back when it makes objects or runs jobs the next time ([`if_waiting`]), and with a job of its own at the latest.
//!
//! After a collection there may be tens of thousands. The UI thread takes them back in parts: [`SOME`] at a time where it is asked for something
//! else, so that no frame waits for all of them, and the rest when it needs their memory for new objects ([`for_making`]) or has nothing else
//! to do. The last ones come first: their memory was used last.
//!
//! .NET never gives a weak handle back to its runtime, which promises nothing for one that was freed. So a number FerroUI still has stands
//! for nothing, or for another object, whose serials are other ones (`managed_object`). It saves making a handle for each element, too.

use crate::managed::{callbacks, forget};
use crate::records::Record;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_capi::{call, ferro_is_ui_thread, ferro_post, FerroHandle, FERRO_OK, RELEASED_AT_ONCE};
use ferroui_capi_base::opaque::is_opaque;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

/// A handle of .NET, the weak handle of the object it belongs to, 0 for none, and the record of that, null where there is none: a list of them is
/// what .NET looks through after a collection, and gives back as it is.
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
        // It goes back to its thread by itself.
        ferroui_capi_base::ferro_opaque_release(handle);
        return;
    }
    let one = [Released { handle, peer, ..Released::NONE }];
    if ferro_is_ui_thread() {
        settle();
        give_back(&one);
    } else {
        put_down(&one);
    }
}

/// Releases handles on the UI thread, as [`ferro_avalonia_release_later`] each: all that went with a collection. Any thread.
///
/// # Safety
/// `released` has `count` handles that .NET holds.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_release_all_later(released: *const Released, count: i32) {
    if count > 0 && !released.is_null() {
        // SAFETY: the caller's.
        put_down(unsafe { std::slice::from_raw_parts(released, count as usize) });
    }
}

fn put_down(some: &[Released]) {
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

/// Before an object is made in a block of `size` bytes: what has just come, and some of the rest where no block of this size waits (`pool.rs`), so that
/// the next ones are made where others were.
#[inline]
pub(crate) fn for_making(size: usize) {
    if is_waiting() || HAS_REST.with(Cell::get) && !crate::pool::has(size) {
        take_back(SOME);
    }
}

/// What was recorded and what was written may still name the handles that go now.
fn settle() {
    crate::ring::ferro_avalonia_ring_flush();
    call(crate::changes::take);
}

/// Takes back at most so many, the last ones first. UI thread only.
#[cold]
fn take_back(most: usize) {
    let mut left = most;
    while left > 0 {
        if is_waiting() {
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
        let (some, count) = REST.with(|rest| {
            let mut rest = rest.borrow_mut();
            let mut some = [Released::NONE; RELEASED_AT_ONCE];
            let from = rest.len() - rest.len().min(left).min(some.len());
            let count = rest.len() - from;
            some[..count].copy_from_slice(&rest[from..]);
            rest.truncate(from);
            if from == 0 {
                *rest = Vec::new();
                HAS_REST.with(|has| has.set(false));
            }
            (some, count)
        });
        if count == 0 {
            break;
        }
        left -= count;
        give_back(&some[..count]);
    }
    if HAS_REST.with(Cell::get) && !GOES_ON.with(|goes_on| goes_on.replace(true)) {
        let go_on = || {
            GOES_ON.with(|goes_on| goes_on.set(false));
            if_waiting();
        };
        Dispatcher::ui_thread().post(go_on, DispatcherPriority::BACKGROUND);
    }
}

/// Releases a few handles, and keeps the weak handles for the next objects of .NET.
fn give_back(some: &[Released]) {
    release_some(some);
    if crate::managed_object::is_waiting() {
        if let Some(calls) = callbacks() {
            // SAFETY: .NET gave the function; it is of no object.
            unsafe { (calls.let_go)(std::ptr::null_mut()) };
        }
    }
    UNUSED.with(|unused| unused.borrow_mut().extend(some.iter().filter(|one| one.peer != 0).map(|one| one.peer as *mut c_void)));
}

/// Releases a few handles, no more than [`RELEASED_AT_ONCE`]: the objects .NET had for them are forgotten, then the handles go, and what nobody else
/// holds is dropped. How many were valid.
fn release_some(some: &[Released]) -> usize {
    let mut own = [0; RELEASED_AT_ONCE];
    let (mut count, mut released) = (0, 0);
    for one in some {
        if is_opaque(one.handle) {
            released += usize::from(ferroui_capi_base::ferro_opaque_release(one.handle) == FERRO_OK);
        } else {
            own[count] = one.handle;
            count += 1;
        }
    }
    let own = &own[..count];
    ferroui_capi::fetch_all(own);
    for one in some.iter().filter(|one| one.peer != 0 && !is_opaque(one.handle)) {
        call(|| forget(one.handle, one.peer as *mut c_void));
    }
    released + ferroui_capi::release_all(own)
}

/// Releases handles with the weak handles of the objects of .NET they belonged to, as far as there are any: how many were valid. UI thread only.
pub(crate) fn release(handles: &[FerroHandle], peers: &[*mut c_void]) -> usize {
    let mut released = 0;
    for (at, handles) in handles.chunks(RELEASED_AT_ONCE).enumerate() {
        let mut some = [Released::NONE; RELEASED_AT_ONCE];
        for (place, one) in some.iter_mut().enumerate().take(handles.len()) {
            let peer = peers.get(at * RELEASED_AT_ONCE + place).map_or(0, |peer| *peer as isize);
            *one = Released { handle: handles[place], peer, ..Released::NONE };
        }
        released += release_some(&some[..handles.len()]);
    }
    released
}

/// Nobody in FerroUI knows an object of .NET by this weak handle any more. UI thread only.
pub(crate) fn reuse(weak: *mut c_void) {
    // At the end of the thread no object comes any more.
    let _ = UNUSED.try_with(|unused| unused.borrow_mut().push(weak));
}

/// A weak handle for the next object of .NET, null where there is none: .NET makes one then. None on another thread than the UI thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_unused_weak() -> *mut c_void {
    UNUSED.with(|unused| unused.borrow_mut().pop()).unwrap_or(std::ptr::null_mut())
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
    }
}
