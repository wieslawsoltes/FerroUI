//! The handles the objects of .NET had, until FerroUI takes them back, and the weak handles .NET knows its objects by, until other objects
//! need them.
//!
//! The objects of .NET go on the thread of the finalizers, and what FerroUI has for them belongs to the UI thread. The first only puts the
//! handles down here: the lock is held for as long as it takes to put one down or to exchange the lists, never while something is released.
//! The UI thread takes them back when it makes objects or runs jobs the next time ([`if_waiting`]), and with a job of its own at the latest.
//!
//! .NET never gives a weak handle back to its runtime, which promises nothing for one that was freed. So a number FerroUI still has stands
//! for nothing, or for another object, whose serials are other ones (`managed_object`). It saves making a handle for each element, too.

use crate::managed::{callbacks, forget, leaf};
use ferroui_capi::{call, ferro_is_ui_thread, ferro_post, FerroHandle, FERRO_OK};
use ferroui_capi_base::opaque::is_opaque;
use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

/// The handles with the weak handle of the object each belonged to, 0 for none.
struct Released {
    handles: Vec<FerroHandle>,
    peers: Vec<usize>,
}

static RELEASED: Mutex<Released> = Mutex::new(Released { handles: Vec::new(), peers: Vec::new() });
static IS_WAITING: AtomicBool = AtomicBool::new(false);
/// A job that takes them back waits for its turn.
static IS_POSTED: AtomicBool = AtomicBool::new(false);

ferroui_base::ferro_thread_local! {
    /// The weak handles nobody has any more.
    static UNUSED: RefCell<Vec<*mut c_void>> = const { RefCell::new(Vec::new()) };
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
    {
        let mut released = RELEASED.lock().unwrap_or_else(PoisonError::into_inner);
        released.handles.push(handle);
        released.peers.push(peer as usize);
        IS_WAITING.store(true, Ordering::Release);
    }
    if ferro_is_ui_thread() {
        take_back();
    } else if !IS_POSTED.swap(true, Ordering::AcqRel) && ferro_post(Some(turn), 0) != FERRO_OK {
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

/// Takes the handles that wait back now. Nothing happens on another thread than the UI thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_release_now() {
    if ferro_is_ui_thread() {
        if_waiting();
    }
}

/// Whether handles wait for the UI thread. Any thread.
#[inline]
pub(crate) fn is_waiting() -> bool {
    IS_WAITING.load(Ordering::Acquire)
}

/// Takes back what waits: for what the UI thread calls anyway. It costs one look where nothing does.
#[inline]
pub(crate) fn if_waiting() {
    if is_waiting() {
        take_back();
    }
}

#[cold]
fn take_back() {
    // What was recorded and what was written may still name these handles.
    crate::ring::ferro_avalonia_ring_flush();
    call(crate::changes::take);
    loop {
        let Released { handles, peers } = {
            let mut released = RELEASED.lock().unwrap_or_else(PoisonError::into_inner);
            IS_WAITING.store(false, Ordering::Release);
            std::mem::replace(&mut *released, Released { handles: Vec::new(), peers: Vec::new() })
        };
        if handles.is_empty() {
            return;
        }
        release(&handles, peers.iter().map(|peer| *peer as *mut c_void));
        if crate::managed_object::is_waiting() {
            if let Some(calls) = callbacks() {
                // SAFETY: .NET gave the function; it is of no object.
                unsafe { (calls.let_go)(std::ptr::null_mut()) };
            }
        }
        UNUSED.with(|unused| unused.borrow_mut().extend(peers.iter().filter(|peer| **peer != 0).map(|peer| *peer as *mut c_void)));
    }
}

/// Releases handles in one pass over their table: the objects .NET had for them are forgotten first, and what nobody else holds is dropped
/// after all of the handles are gone. How many were valid. UI thread only.
pub(crate) fn release(handles: &[FerroHandle], peers: impl Iterator<Item = *mut c_void>) -> usize {
    for (handle, peer) in handles.iter().zip(peers).filter(|(handle, _)| !is_opaque(**handle)) {
        call(|| forget(*handle, peer));
    }
    let released = handles.chunk_by(|one, next| is_opaque(*one) == is_opaque(*next)).map(|some| match is_opaque(some[0]) {
        true => some.iter().filter(|handle| ferroui_capi_base::ferro_opaque_release(**handle) == FERRO_OK).count(),
        false => ferroui_capi::release_all(some),
    });
    released.sum()
}

/// Nobody in FerroUI knows an object of .NET by this weak handle any more. UI thread only.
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
