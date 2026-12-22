//! Handle lifetimes for languages with a garbage collector (#2112, docs/c-abi.md, section 29):
//! C#, Java and Kotlin, Python, Dart, Go and Swift wrap a handle in an object of their own and give
//! the handle back from a finalizer, keep caches of wrappers that must not keep controls alive, and
//! map a handle back to its wrapper.
//!
//! - **Release from any thread** ([`ferro_release_any`], [`ferro_weak_free`]): a finalizer runs on a
//!   thread of the collector. On the UI thread the release is the release; on another thread it is
//!   pushed onto a lock-free list (one compare-and-swap) and the UI thread gives the references back
//!   in a job posted once per batch, or when the host calls [`ferro_release_drain`]. No lock is
//!   taken on either path; the post of the job takes the lock of the dispatcher once per batch.
//! - **Weak handles** ([`ferro_weak_new`], [`ferro_weak_get`]): a weak reference to an object in a
//!   table with generations, as handles are, that gives a counted handle while the object lives.
//! - **Wrappers** ([`ferro_wrapper_set`], [`ferro_wrapper_get`]): one pointer of the binding per
//!   object, with a function the library calls when the framework drops the object, so a binding
//!   finds the wrapper of a handle with one call and knows when to forget it.
//! - **Leak counts** ([`ferro_handle_count`], [`ferro_handle_counts`], [`ferro_release_pending`]):
//!   the live handles, by class, and the releases still queued.
//!
//! Behind the feature `lifetimes` and the optional group `lifetimes` of a manifest.

use ferroui_base::utilities::SharedSort;
use crate::error::{guard, status, status_or_value, Error, Result};
use crate::handles;
use crate::thread::{self, UiCell};
use crate::{FerroHandle, FerroReleaseFn, FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_NOT_FOUND, FERRO_NULL_POINTER};
use ferroui_base::{AttachedProperty, FerroObject, FerroProperty, StyledPropertyOptions, WeakRef};
use std::cell::Cell;
use std::ffi::c_void;
use std::ptr::null_mut;
use std::rc::Rc;
use std::sync::atomic::{AtomicI64, AtomicPtr, Ordering};

// ---- release from any thread -------------------------------------------------------------------

/// A release queued by a thread that is not the UI thread.
struct Pending {
    next: *mut Pending,
    value: u64,
    weak: bool,
}

/// The releases queued by other threads: a list that a push extends with one compare-and-swap and
/// the UI thread takes whole with one swap.
static PENDING: AtomicPtr<Pending> = AtomicPtr::new(null_mut());
/// The number of releases queued.
static PENDING_COUNT: AtomicI64 = AtomicI64::new(0);

/// Queues a release of `value` (a handle, or a weak handle when `weak`) for the UI thread; the
/// first release of a batch posts the job that gives them back.
fn queue(value: u64, weak: bool) -> Result<()> {
    if !thread::initialized() {
        return Err(Error::new(crate::FERRO_NOT_INITIALIZED, "no thread is the UI thread yet"));
    }
    let node = Box::into_raw(Box::new(Pending { next: null_mut(), value, weak }));
    PENDING_COUNT.fetch_add(1, Ordering::Relaxed);
    let mut head = PENDING.load(Ordering::Relaxed);
    loop {
        // SAFETY: the node is ours until the exchange publishes it.
        unsafe { (*node).next = head };
        match PENDING.compare_exchange_weak(head, node, Ordering::Release, Ordering::Relaxed) {
            Ok(_) => break,
            Err(current) => head = current,
        }
    }
    if head.is_null() {
        // The list was empty: no job is posted for it yet.
        let code = crate::ferro_post(Some(drain_job), 0);
        if code != crate::FERRO_OK {
            return Err(Error::new(code, "the release could not be posted to the UI thread"));
        }
    }
    Ok(())
}

unsafe extern "C" fn drain_job(_token: i64) -> i64 {
    drain()
}

/// Gives back every queued release, on the UI thread: the number given back.
fn drain() -> i64 {
    let mut node = PENDING.swap(null_mut(), Ordering::Acquire);
    let mut count = 0;
    while !node.is_null() {
        // SAFETY: the swap took the whole list; each node was made by `queue` with `Box`.
        let pending = unsafe { Box::from_raw(node) };
        node = pending.next;
        // A handle that is no longer valid is not reported: the thread that queued it is gone.
        let _ = if pending.weak { free_weak(pending.value as i64) } else { handles::release(pending.value) };
        PENDING_COUNT.fetch_sub(1, Ordering::Relaxed);
        count += 1;
    }
    count
}

/// Gives back one reference to `object`, from any thread: on the UI thread at once, as
/// [`ferro_release`](crate::ferro_release); on another thread (a finalizer of a garbage collector)
/// the release is queued without a lock and runs on the UI thread, in a job posted once per batch
/// or in [`ferro_release_drain`]. A handle that is not valid is [`FERRO_BAD_HANDLE`](crate::FERRO_BAD_HANDLE)
/// on the UI thread and ignored when it is queued. [`FERRO_NOT_INITIALIZED`](crate::FERRO_NOT_INITIALIZED)
/// before there is a UI thread. Any thread.
#[no_mangle]
pub extern "C" fn ferro_release_any(object: FerroHandle) -> FerroStatus {
    status(|| if thread::on_ui_thread() { handles::release(object) } else { queue(object, false) })
}

/// Gives back the releases other threads queued ([`ferro_release_any`], [`ferro_weak_free`]) now,
/// for a host that wants them at a point of its own (the end of a frame, before it measures leaks).
/// The number given back, or a negative status. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_release_drain() -> i64 {
    status_or_value(|| {
        thread::check()?;
        Ok(drain())
    })
}

/// The number of releases queued by other threads that the UI thread has not given back yet. Never
/// fails. Any thread.
#[no_mangle]
pub extern "C" fn ferro_release_pending() -> i64 {
    PENDING_COUNT.load(Ordering::Relaxed)
}

// ---- weak handles ------------------------------------------------------------------------------

struct WeakSlot {
    generation: u32,
    object: Option<WeakRef<FerroObject>>,
}

#[derive(Default)]
struct Weaks {
    slots: Vec<WeakSlot>,
    free: Vec<u32>,
}

static WEAKS: UiCell<Weaks> = UiCell::new(Weaks { slots: Vec::new(), free: Vec::new() });

/// The slot index and generation of a weak handle, as of a handle.
fn split(weak: i64) -> Option<(usize, u32)> {
    let index = (weak & 0xFFFF_FFFF) as usize;
    (weak > 0 && index != 0).then(|| (index - 1, ((weak >> 32) & 0x7FFF_FFFF) as u32))
}

#[cold]
fn bad_weak(weak: i64) -> Error {
    Error::new(FERRO_NOT_FOUND, format!("{weak:#x} is not a weak handle: it was freed or never made"))
}

fn free_weak(weak: i64) -> Result<()> {
    let freed = WEAKS.with(|weaks| {
        let (index, generation) = split(weak)?;
        let slot = weaks.slots.get_mut(index).filter(|slot| slot.generation == generation && slot.object.is_some())?;
        let object = slot.object.take();
        // Generations stay in 31 bits, so a weak handle is a positive `int64_t`.
        slot.generation = (slot.generation + 1) & 0x7FFF_FFFF;
        weaks.free.push(index as u32);
        Some(object)
    })?;
    freed.map(drop).ok_or_else(|| bad_weak(weak))
}

/// A weak handle of `object`: a positive ID that does not keep the object alive and that
/// [`ferro_weak_get`] turns into a handle while the object lives, or a negative status. A binding
/// keeps it in a cache of wrappers that must not keep controls alive. Free it with
/// [`ferro_weak_free`]. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_weak_new(object: FerroHandle) -> i64 {
    status_or_value(|| {
        let object = handles::get(object)?.downgrade();
        WEAKS.with(|weaks| {
            let index = match weaks.free.pop() {
                Some(index) => index as usize,
                None => {
                    weaks.slots.push(WeakSlot { generation: 1, object: None });
                    weaks.slots.len() - 1
                }
            };
            let slot = &mut weaks.slots[index];
            slot.object = Some(object);
            (i64::from(slot.generation) << 32) | (index as i64 + 1)
        })
    })
}

/// The handle of the object of the weak handle `weak`, with one reference counted (release it), or
/// `0` when the object is gone ([`FERRO_NOT_FOUND`], recorded) or the weak handle is not valid. UI
/// thread only.
#[no_mangle]
pub extern "C" fn ferro_weak_get(weak: i64) -> FerroHandle {
    guard(0, || {
        let found = WEAKS
            .with(|weaks| {
                let (index, generation) = split(weak)?;
                let slot = weaks.slots.get(index).filter(|slot| slot.generation == generation)?;
                slot.object.as_ref().map(WeakRef::upgrade)
            })
            .and_then(|found| found.ok_or_else(|| bad_weak(weak)))
            .and_then(|object| {
                object.ok_or_else(|| Error::new(FERRO_NOT_FOUND, "the object of the weak handle is gone"))
            })
            .and_then(handles::insert);
        found.unwrap_or_else(|error| {
            error.record();
            0
        })
    })
}

/// Frees the weak handle `weak`, from any thread (a finalizer queues it as [`ferro_release_any`]
/// does). [`FERRO_NOT_FOUND`] on the UI thread for a weak handle that is not valid. Any thread.
#[no_mangle]
pub extern "C" fn ferro_weak_free(weak: i64) -> FerroStatus {
    status(|| {
        if weak <= 0 {
            return Err(bad_weak(weak));
        }
        if thread::on_ui_thread() {
            free_weak(weak)
        } else {
            queue(weak as u64, true)
        }
    })
}

// ---- wrappers ----------------------------------------------------------------------------------

/// The pointer of a binding for an object, and the function that is called once when the object
/// is dropped or the pointer is replaced.
struct WrapperData {
    data: *mut c_void,
    destroy: FerroReleaseFn,
}

impl Drop for WrapperData {
    fn drop(&mut self) {
        if let Some(destroy) = self.destroy {
            // SAFETY: the binding gave this function for this pointer.
            unsafe { destroy(self.data) };
        }
    }
}

/// The value of the wrapper property: equal only to itself.
#[derive(Clone)]
struct Wrapper(Rc<WrapperData>);

impl PartialEq for Wrapper {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

ferroui_base::styled_value!(shared Wrapper);

ferroui_base::ferro_thread_local! {
    /// The attached property that holds the wrapper of an object, registered on first use.
    static WRAPPER: Cell<Option<&'static AttachedProperty<Option<Wrapper>>>> = const { Cell::new(None) };
}

/// The attached property of the wrappers: a property of every object that no class names, owned
/// by the class of the properties of the ABI, so it is found by no name.
fn wrapper_property() -> &'static AttachedProperty<Option<Wrapper>> {
    WRAPPER.with(|cell| match cell.get() {
        Some(property) => property,
        None => {
            let property = FerroProperty::register_attached_with::<crate::foreign::ForeignProperties, FerroObject, _>(
                "BindingWrapper",
                StyledPropertyOptions::new(None),
            );
            cell.set(Some(property));
            property
        }
    })
}

/// Gives `object` the pointer `data` of the binding's wrapper (its `GCHandle`, global reference,
/// `Unmanaged` reference, `cgo.Handle`), which [`ferro_wrapper_get`] returns for any handle of the
/// object. `destroy` (which may be `NULL`) is called once with `data` on the UI thread when the
/// framework drops the object, or when another pointer replaces it; `NULL` data removes it (and
/// calls its `destroy`). The function must not call the library for the object that is dropped.
/// UI thread only.
#[no_mangle]
pub extern "C" fn ferro_wrapper_set(object: FerroHandle, data: *mut c_void, destroy: FerroReleaseFn) -> FerroStatus {
    status(|| {
        let object = handles::get(object)?;
        let property = wrapper_property();
        if data.is_null() {
            if destroy.is_some() {
                return Err(Error::new(FERRO_INVALID_ARGUMENT, "a NULL pointer has nothing to destroy"));
            }
            object.clear_value(property);
            return Ok(());
        }
        object.set_value(property, Some(Wrapper(Rc::new(WrapperData { data, destroy }))));
        Ok(())
    })
}

/// The pointer of the wrapper of `object` ([`ferro_wrapper_set`]), `NULL` when it has none (not an
/// error) or on a failure (recorded). The pointer is owned by the caller, as it gave it: the
/// library never frees it, and it is the wrapper of the object until the destroy function runs. One call, with no lookup by the binding: the identity of an object
/// across every handle the library gives for it. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_wrapper_get(object: FerroHandle) -> *mut c_void {
    guard(null_mut(), || match handles::get(object) {
        Ok(object) => {
            object.with_value(wrapper_property(), |wrapper| wrapper.as_ref().map_or(null_mut(), |w| w.0.data))
        }
        Err(error) => {
            error.record();
            null_mut()
        }
    })
}

// ---- leak counts -------------------------------------------------------------------------------

/// The number of live handles of the UI thread (handles made and not given back), or a negative
/// status. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_handle_count() -> i64 {
    status_or_value(|| Ok(handles::live_types()?.len() as i64))
}

/// The live handles by class: writes up to `capacity` pairs of a type ID
/// ([`ferro_type_id`](crate::ferro_type_id)) and the number of live handles of objects of that
/// class to `types` and `counts`, the classes with the most handles first, and returns the number
/// of classes with live handles (which may be more than `capacity`: a `NULL` array with a capacity
/// of `0` asks for it). A negative status on a failure. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_handle_counts(capacity: i64, types: *mut i64, counts: *mut i64) -> i64 {
    status_or_value(|| {
        let capacity =
            usize::try_from(capacity).map_err(|_| Error::new(FERRO_INVALID_ARGUMENT, "the capacity is negative"))?;
        if capacity > 0 && (types.is_null() || counts.is_null()) {
            return Err(Error::new(FERRO_NULL_POINTER, "the arrays are NULL"));
        }
        let mut by_class: Vec<(i64, i64)> = Vec::new();
        for type_ in handles::live_types()? {
            let id = crate::ids::intern_type(type_).unwrap_or(0);
            match by_class.iter_mut().find(|(known, _)| *known == id) {
                Some((_, count)) => *count += 1,
                None => by_class.push((id, 1)),
            }
        }
        by_class.sort_shared_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        for (index, (id, count)) in by_class.iter().take(capacity).enumerate() {
            // SAFETY: the caller passes arrays of `capacity` elements.
            unsafe {
                types.add(index).write(*id);
                counts.add(index).write(*count);
            }
        }
        Ok(by_class.len() as i64)
    })
}
