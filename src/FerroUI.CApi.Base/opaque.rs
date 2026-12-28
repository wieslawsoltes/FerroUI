//! Opaque handles for generated C ABI values that are not `FerroObject` classes or plain C
//! value structs (#2099): opaque structs, shared references (`Rc<T>`, `Arc<T>`), data
//! enumerations, and trait objects (`Rc<dyn Trait>`, `Arc<dyn Trait>`, `Box<dyn Trait>`).
//!
//! Each handle is a 64-bit generational [`FerroHandle`] owned by the thread that created it: the
//! 1-based index of a slot in the low 32 bits, its non-zero generation in the next 21, the number
//! of the thread in the next 10, and the highest bit set, which no handle of an object has
//! ([`is_opaque`]). A handle used on another thread fails closed, but for those below. Retaining increments the slot's
//! reference count; releasing decrements it and frees the value when the count reaches zero,
//! advancing the generation so stale handles fail closed with `FERRO_BAD_HANDLE`.
//!
//! A value that does not change and is `Send + Sync` (a family of fonts, a list of shadows) belongs
//! to no thread: its handle has the last number, its slot is in a table of the process
//! ([`insert_value`], `opaque_values`), and every function takes it on every thread.
//!
//! For the others a release comes from any thread (the finalizer of a garbage collector): on another thread than
//! the owner's it is pushed onto a list of the owner, which gives the references back before it
//! makes its next handle, or in a job of the UI thread posted once per batch.

use crate::opaque_values::{Own, Used, Value, Values, LAST};
use ferroui_capi::shim::{
    self, FerroHandle, FerroStatus, Outcome, FERRO_INVALID_STATE, FERRO_TYPE_MISMATCH,
};
use ferroui_base::data::core::{ValueType, ValueTypes};
use ferroui_base::{BoxedValue, FerroObject};
use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::ptr::null_mut;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering};
use std::sync::{Arc, PoisonError, RwLock};

/// Stored concrete value: owned, `Rc`-shared, `Arc`-shared, or `&'static` reference.
enum Stored<T: 'static> {
    Owned(T),
    Rc(Rc<T>),
    Arc(Arc<T>),
    Static(&'static T),
}

impl<T: 'static> Stored<T> {
    fn as_ref(&self) -> &T {
        match self {
            Stored::Owned(v) => v,
            Stored::Rc(v) => v,
            Stored::Arc(v) => v,
            Stored::Static(v) => v,
        }
    }
}

/// Stored trait object: `Rc<dyn Trait>`, `Arc<dyn Trait>`, or `Box<dyn Trait>`.
enum DynStored<T: ?Sized + 'static> {
    Rc(Rc<T>),
    Arc(Arc<T>),
    Box(Box<T>),
}

impl<T: ?Sized + 'static> DynStored<T> {
    fn as_ref(&self) -> &T {
        match self {
            DynStored::Rc(v) => v,
            DynStored::Arc(v) => v,
            DynStored::Box(v) => v,
        }
    }
}

type StoredAny = Rc<dyn Any>;
type StoredPair = (StoredAny, Option<StoredAny>);
type OptionalStoredPair = (Option<StoredAny>, Option<StoredAny>);

struct OpaqueSlot {
    generation: u32,
    count: u32,
    value: Option<StoredAny>,
    /// Optional base-trait view (`DynStored<dyn Trait>`) when `value` holds a super-bounded
    /// trait object (`DynStored<dyn Trait + Send + Sync>`), so `with_dyn::<dyn Trait, _>` works
    /// transparently on handles returned with `+ Send` / `+ Sync` bounds, or a value that is given as
    /// its interface too ([`insert_shared_as`]).
    as_trait: Option<StoredAny>,
}

struct OpaqueTable {
    slots: Vec<OpaqueSlot>,
    free: Vec<u32>,
    /// The number of the thread, `0` when every number is taken.
    thread: u32,
    /// The generation a new slot starts with: above those of the last thread of this number.
    first: u32,
}

const OPAQUE: u32 = 1 << 31;
const GENERATION_BITS: u32 = 21;
const GENERATIONS: u32 = (1 << GENERATION_BITS) - 1;
const THREADS: usize = 1 << (31 - GENERATION_BITS);
/// The number of the values that belong to no thread.
const ANY_THREAD: u32 = THREADS as u32 - 1;

/// What other threads know of the thread of a number. All of it is zero at first: the table is no part of the file of the library then (it is 16 kB).
struct Owner {
    is_taken: AtomicBool,
    /// The last generation of the threads that had the number before.
    last: AtomicU32,
    returned: AtomicPtr<Returned>,
}

/// A handle another thread gave back.
struct Returned {
    next: *mut Returned,
    handle: FerroHandle,
}

static OWNERS: [Owner; THREADS] = [const {
    Owner {
        is_taken: AtomicBool::new(false),
        last: AtomicU32::new(0),
        returned: AtomicPtr::new(null_mut()),
    }
}; THREADS];

impl OpaqueTable {
    fn new() -> Self {
        let thread = (1..ANY_THREAD as usize)
            .find(|&number| !OWNERS[number].is_taken.swap(true, Ordering::Acquire))
            .unwrap_or(0);
        Self {
            slots: Vec::new(),
            free: Vec::new(),
            thread: thread as u32,
            first: next_generation(OWNERS[thread].last.load(Ordering::Relaxed)),
        }
    }

    /// The slot and the generation of a handle of this thread.
    #[inline]
    fn split(&self, handle: FerroHandle) -> Option<(usize, u32)> {
        let index = (handle & 0xFFFF_FFFF) as usize;
        let high = (handle >> 32) as u32;
        (index != 0 && (high & !GENERATIONS) == (OPAQUE | (self.thread << GENERATION_BITS)))
            .then(|| (index - 1, high & GENERATIONS))
    }

    #[inline]
    fn join(&self, index: usize, generation: u32) -> FerroHandle {
        (u64::from(OPAQUE | (self.thread << GENERATION_BITS) | generation) << 32) | (index as u64 + 1)
    }
}

impl Drop for OpaqueTable {
    fn drop(&mut self) {
        if self.thread == 0 {
            return;
        }
        let owner = &OWNERS[self.thread as usize];
        let last = self.slots.iter().map(|slot| slot.generation).max().unwrap_or(self.first);
        owner.last.store(last, Ordering::Relaxed);
        owner.is_taken.store(false, Ordering::Release);
    }
}

#[inline]
fn next_generation(generation: u32) -> u32 {
    ((generation + 1) & GENERATIONS).max(1)
}

ferroui_base::ferro_thread_local! {
    static OPAQUES: RefCell<OpaqueTable> = RefCell::new(OpaqueTable::new());
}

/// Whether `handle` is one of this table, and not the handle of an object.
#[inline]
pub fn is_opaque(handle: FerroHandle) -> bool {
    handle >> 63 != 0
}

const _: () = assert!(LAST == GENERATIONS as u64, "a handle has room for every generation");

/// The values that belong to no thread.
static VALUES: Values = Values::new();

ferroui_base::ferro_thread_local! {
    /// The slots of [`VALUES`] this thread has made free.
    static FREE_VALUES: Own = Own::new(&VALUES);
}

/// Whether the value of a handle belongs to no thread.
#[inline]
fn is_any_thread(handle: FerroHandle) -> bool {
    (handle >> (32 + GENERATION_BITS)) as u32 == (OPAQUE >> GENERATION_BITS) | ANY_THREAD
}

#[inline]
fn split_any_thread(handle: FerroHandle) -> (u32, u32) {
    // No slot has the index that a low half of 0 gives.
    ((handle as u32).wrapping_sub(1), (handle >> 32) as u32 & GENERATIONS)
}

#[inline]
fn lookup_any_thread(handle: FerroHandle) -> Outcome<Used> {
    let (index, generation) = split_any_thread(handle);
    VALUES.get(index, generation).ok_or_else(bad_handle)
}

/// Inserts a value that does not change into the table of the process: its handle is taken on
/// every thread.
#[inline]
pub fn insert_value<T: Send + Sync + 'static>(value: T) -> FerroHandle {
    insert_any_thread(Box::new(value))
}

fn insert_any_thread(value: Value) -> FerroHandle {
    // At its end a thread has no slots of its own any more: it takes one from all, and leaves what it does not need to them.
    let mut value = Some(value);
    let mut insert = |own: &Own| value.take().map(|value| own.insert(value));
    let made = FREE_VALUES.try_with(&mut insert).ok().flatten().or_else(|| insert(&Own::new(&VALUES)));
    let (index, generation) = made.expect("one of the two has put it in");
    (u64::from(OPAQUE | (ANY_THREAD << GENERATION_BITS) | generation) << 32) | (u64::from(index) + 1)
}

/// [`insert_value`] of an optional value (`None` -> `0`).
#[inline]
pub fn optional_insert_value<T: Send + Sync + 'static>(value: Option<T>) -> FerroHandle {
    value.map_or(0, insert_value)
}

/// [`insert_value`] of a copy of a borrowed value.
#[inline]
pub fn insert_cloned_value<T: Clone + Send + Sync + 'static>(value: &T) -> FerroHandle {
    insert_value(value.clone())
}

/// [`insert_value`] of a copy of an optional borrowed value (`None` -> `0`).
#[inline]
pub fn optional_insert_cloned_value<T: Clone + Send + Sync + 'static>(value: Option<&T>) -> FerroHandle {
    value.map_or(0, insert_cloned_value)
}

/// [`insert_value`] of a value the framework shares on one thread.
#[inline]
pub fn insert_rc_value<T: Clone + Send + Sync + 'static>(value: Rc<T>) -> FerroHandle {
    insert_value(Rc::unwrap_or_clone(value))
}

/// [`insert_rc_value`] of an optional value (`None` -> `0`).
#[inline]
pub fn optional_insert_rc_value<T: Clone + Send + Sync + 'static>(value: Option<Rc<T>>) -> FerroHandle {
    value.map_or(0, insert_rc_value)
}

/// The value behind `handle` as the framework shares it on one thread.
#[inline]
pub fn get_rc_value<T: Clone + 'static>(handle: FerroHandle) -> Outcome<Rc<T>> {
    if is_any_thread(handle) { clone_value(handle).map(Rc::new) } else { get_rc(handle) }
}

/// [`get_rc_value`] of an optional handle (`0` -> `None`).
#[inline]
pub fn optional_get_rc_value<T: Clone + 'static>(handle: FerroHandle) -> Outcome<Option<Rc<T>>> {
    if handle == 0 { Ok(None) } else { get_rc_value(handle).map(Some) }
}

fn retain_any_thread(handle: FerroHandle) -> Outcome<()> {
    let (index, generation) = split_any_thread(handle);
    VALUES.retain(index, generation).ok_or_else(bad_handle)
}

fn release_any_thread(handle: FerroHandle) -> Outcome<()> {
    let (index, generation) = split_any_thread(handle);
    let release = |own: Option<&Own>| VALUES.release(index, generation, own);
    FREE_VALUES.try_with(|own| release(Some(own))).unwrap_or_else(|_| release(None)).ok_or_else(bad_handle)
}

/// Gives a handle of another thread back to that thread.
fn give_back(handle: FerroHandle) {
    let thread = (handle >> (32 + GENERATION_BITS)) as usize & (THREADS - 1);
    let owner = &OWNERS[thread];
    // The values of a thread that ended are gone with it.
    if thread == 0 || !owner.is_taken.load(Ordering::Acquire) {
        return;
    }
    let node = Box::into_raw(Box::new(Returned { next: null_mut(), handle }));
    let mut head = owner.returned.load(Ordering::Relaxed);
    loop {
        // SAFETY: the node is ours until the exchange publishes it.
        unsafe { (*node).next = head };
        match owner.returned.compare_exchange_weak(head, node, Ordering::Release, Ordering::Relaxed) {
            Ok(_) => break,
            Err(current) => head = current,
        }
    }
    if head.is_null() {
        // Without a UI thread the owner takes them when it makes its next handle.
        let _ = ferroui_capi::ferro_post(Some(take_returned_job), 0);
    }
}

unsafe extern "C" fn take_returned_job(_token: i64) -> i64 {
    take_returned();
    0
}

/// Releases the handles of this thread that other threads gave back.
#[inline]
fn take_returned() {
    let thread = OPAQUES.with_borrow(|table| table.thread);
    let returned = &OWNERS[thread as usize].returned;
    if returned.load(Ordering::Relaxed).is_null() {
        return;
    }
    let mut node = returned.swap(null_mut(), Ordering::Acquire);
    while !node.is_null() {
        // SAFETY: the swap took the whole list; `give_back` made each node with `Box`.
        let given = unsafe { Box::from_raw(node) };
        node = given.next;
        // One that is not valid any more was released twice; nobody is there to be told.
        let _ = release(given.handle);
    }
}

#[cold]
fn bad_handle() -> shim::Fault {
    shim::fault(
        ferroui_capi::FERRO_BAD_HANDLE,
        "the opaque handle was released or never issued",
    )
}

#[cold]
fn type_mismatch() -> shim::Fault {
    shim::fault(
        FERRO_TYPE_MISMATCH,
        "the opaque handle does not hold the expected type",
    )
}

#[cold]
fn borrow_conflict() -> shim::Fault {
    shim::fault(
        FERRO_INVALID_STATE,
        "the opaque handle is currently borrowed or shared",
    )
}

fn insert_raw(boxed: Rc<dyn Any>) -> FerroHandle {
    insert_raw_with_trait(boxed, None)
}

fn insert_raw_with_trait(boxed: Rc<dyn Any>, as_trait: Option<Rc<dyn Any>>) -> FerroHandle {
    take_returned();
    OPAQUES.with_borrow_mut(|table| {
        let index = match table.free.pop() {
            Some(index) => index as usize,
            None => {
                table.slots.push(OpaqueSlot {
                    generation: table.first,
                    count: 0,
                    value: None,
                    as_trait: None,
                });
                table.slots.len() - 1
            }
        };
        let slot = &mut table.slots[index];
        slot.count = 1;
        slot.value = Some(boxed);
        slot.as_trait = as_trait;
        let generation = slot.generation;
        table.join(index, generation)
    })
}

fn lookup(handle: FerroHandle) -> Outcome<Rc<dyn Any>> {
    OPAQUES
        .with_borrow(|table| {
            let (index, generation) = table.split(handle)?;
            let slot = table.slots.get(index)?;
            (slot.generation == generation).then(|| slot.value.clone()).flatten()
        })
        .ok_or_else(bad_handle)
}

fn lookup_pair(handle: FerroHandle) -> Outcome<StoredPair> {
    OPAQUES
        .with_borrow(|table| {
            let (index, generation) = table.split(handle)?;
            let slot = table.slots.get(index)?;
            (slot.generation == generation)
                .then(|| slot.value.clone().map(|value| (value, slot.as_trait.clone())))
                .flatten()
        })
        .ok_or_else(bad_handle)
}

fn retire_slot(handle: FerroHandle) -> Outcome<StoredAny> {
    let (value, extra) = OPAQUES.with_borrow_mut(|table| -> Outcome<StoredPair> {
        let (index, generation) = table.split(handle).ok_or_else(bad_handle)?;
        let slot = table
            .slots
            .get_mut(index)
            .filter(|slot| slot.generation == generation && slot.value.is_some())
            .ok_or_else(bad_handle)?;
        if slot.count != 1 {
            return Err(borrow_conflict());
        }
        let value = slot.value.take().ok_or_else(bad_handle)?;
        let extra = slot.as_trait.take();
        slot.count = 0;
        slot.generation = next_generation(slot.generation);
        table.free.push(index as u32);
        Ok((value, extra))
    })?;
    drop(extra);
    Ok(value)
}

/// Inserts an owned value into the thread's opaque handle table.
#[inline]
pub fn insert<T: 'static>(value: T) -> FerroHandle {
    insert_raw(Rc::new(RefCell::new(Some(Stored::Owned(value)))))
}

/// Inserts a cloned copy of a borrowed value into the thread's opaque handle table.
#[inline]
pub fn insert_cloned<T: Clone + 'static>(value: &T) -> FerroHandle {
    insert(value.clone())
}

/// Inserts an optional cloned copy of a borrowed value (`None` -> `0`).
#[inline]
pub fn optional_insert_cloned<T: Clone + 'static>(value: Option<&T>) -> FerroHandle {
    value.map_or(0, insert_cloned)
}

/// Inserts an `Rc<T>` into the thread's opaque handle table.
#[inline]
pub fn insert_rc<T: 'static>(value: Rc<T>) -> FerroHandle {
    insert_raw(Rc::new(RefCell::new(Some(Stored::Rc(value)))))
}

/// Inserts an `Arc<T>` into the thread's opaque handle table.
#[inline]
pub fn insert_arc<T: 'static>(value: Arc<T>) -> FerroHandle {
    insert_raw(Rc::new(RefCell::new(Some(Stored::Arc(value)))))
}

/// Inserts a `&'static T` reference into the thread's opaque handle table.
#[inline]
pub fn insert_static<T: 'static>(value: &'static T) -> FerroHandle {
    insert_raw(Rc::new(RefCell::new(Some(Stored::Static(value)))))
}

/// Inserts an optional owned value (`None` -> `0`).
#[inline]
pub fn optional_insert<T: 'static>(value: Option<T>) -> FerroHandle {
    value.map_or(0, insert)
}

/// Inserts an optional `Rc<T>` (`None` -> `0`).
#[inline]
pub fn optional_insert_rc<T: 'static>(value: Option<Rc<T>>) -> FerroHandle {
    value.map_or(0, insert_rc)
}

/// Inserts an optional `Arc<T>` (`None` -> `0`).
#[inline]
pub fn optional_insert_arc<T: 'static>(value: Option<Arc<T>>) -> FerroHandle {
    value.map_or(0, insert_arc)
}

/// Inserts an optional `&'static T` (`None` -> `0`).
#[inline]
pub fn optional_insert_static<T: 'static>(value: Option<&'static T>) -> FerroHandle {
    value.map_or(0, insert_static)
}

/// Borrows the value behind `handle` as `&T` (works for owned, `Rc`, and `Arc` handles).
#[inline]
pub fn with<T: 'static, R>(
    handle: FerroHandle,
    body: impl FnOnce(&T) -> Outcome<R>,
) -> Outcome<R> {
    if is_any_thread(handle) {
        let value = lookup_any_thread(handle)?;
        return body(value.downcast_ref::<T>().ok_or_else(type_mismatch)?);
    }
    let raw = lookup(handle)?;
    let cell = raw
        .downcast_ref::<RefCell<Option<Stored<T>>>>()
        .ok_or_else(type_mismatch)?;
    let guard = cell.try_borrow().map_err(|_| borrow_conflict())?;
    let stored = guard.as_ref().ok_or_else(bad_handle)?;
    body(stored.as_ref())
}

/// Borrows the value behind `handle` as `&mut T` (requires a value nobody else has a share of).
#[inline]
pub fn with_mut<T: 'static, R>(
    handle: FerroHandle,
    body: impl FnOnce(&mut T) -> Outcome<R>,
) -> Outcome<R> {
    let raw = lookup(handle)?;
    let cell = raw
        .downcast_ref::<RefCell<Option<Stored<T>>>>()
        .ok_or_else(type_mismatch)?;
    let mut guard = cell.try_borrow_mut().map_err(|_| borrow_conflict())?;
    match guard.as_mut() {
        Some(Stored::Owned(value)) => body(value),
        Some(Stored::Rc(value)) => body(Rc::get_mut(value).ok_or_else(borrow_conflict)?),
        Some(Stored::Arc(_) | Stored::Static(_)) => Err(borrow_conflict()),
        None => Err(bad_handle()),
    }
}

/// Borrows an optional opaque handle as `Option<&T>` (`0` -> `None`).
#[inline]
pub fn optional_with<T: 'static, R>(
    handle: FerroHandle,
    body: impl FnOnce(Option<&T>) -> Outcome<R>,
) -> Outcome<R> {
    if handle == 0 {
        body(None)
    } else {
        with(handle, |value| body(Some(value)))
    }
}

/// Borrows an optional opaque handle as `Option<&mut T>` (`0` -> `None`).
#[inline]
pub fn optional_with_mut<T: 'static, R>(
    handle: FerroHandle,
    body: impl FnOnce(Option<&mut T>) -> Outcome<R>,
) -> Outcome<R> {
    if handle == 0 {
        body(None)
    } else {
        with_mut(handle, |value| body(Some(value)))
    }
}

/// Clones the `Rc<T>` behind `handle`. A value the handle owns becomes shared the first time a function asks for a
/// share of it: one function gives a value and another takes an `Rc` of the same type, and the caller has one handle.
#[inline]
pub fn get_rc<T: 'static>(handle: FerroHandle) -> Outcome<Rc<T>> {
    let raw = lookup(handle)?;
    let cell = raw
        .downcast_ref::<RefCell<Option<Stored<T>>>>()
        .ok_or_else(type_mismatch)?;
    match cell.try_borrow().map_err(|_| borrow_conflict())?.as_ref() {
        Some(Stored::Rc(rc)) => return Ok(rc.clone()),
        Some(Stored::Owned(_)) => {}
        Some(Stored::Arc(_) | Stored::Static(_)) => return Err(type_mismatch()),
        None => return Err(bad_handle()),
    }
    let mut guard = cell.try_borrow_mut().map_err(|_| borrow_conflict())?;
    let Some(Stored::Owned(value)) = guard.take() else {
        return Err(bad_handle());
    };
    let shared = Rc::new(value);
    *guard = Some(Stored::Rc(shared.clone()));
    Ok(shared)
}

/// Clones an optional `Rc<T>` behind `handle` (`0` -> `None`).
#[inline]
pub fn optional_get_rc<T: 'static>(handle: FerroHandle) -> Outcome<Option<Rc<T>>> {
    if handle == 0 {
        Ok(None)
    } else {
        get_rc(handle).map(Some)
    }
}

/// Clones the `Arc<T>` behind `handle`.
#[inline]
pub fn get_arc<T: 'static>(handle: FerroHandle) -> Outcome<Arc<T>> {
    let raw = lookup(handle)?;
    let cell = raw
        .downcast_ref::<RefCell<Option<Stored<T>>>>()
        .ok_or_else(type_mismatch)?;
    let guard = cell.try_borrow().map_err(|_| borrow_conflict())?;
    match guard.as_ref() {
        Some(Stored::Arc(arc)) => Ok(arc.clone()),
        Some(_) => Err(type_mismatch()),
        None => Err(bad_handle()),
    }
}

/// Clones an optional `Arc<T>` behind `handle` (`0` -> `None`).
#[inline]
pub fn optional_get_arc<T: 'static>(handle: FerroHandle) -> Outcome<Option<Arc<T>>> {
    if handle == 0 {
        Ok(None)
    } else {
        get_arc(handle).map(Some)
    }
}

/// Returns the `&'static T` reference behind `handle`.
#[inline]
pub fn get_static<T: 'static>(handle: FerroHandle) -> Outcome<&'static T> {
    let raw = lookup(handle)?;
    let cell = raw
        .downcast_ref::<RefCell<Option<Stored<T>>>>()
        .ok_or_else(type_mismatch)?;
    let guard = cell.try_borrow().map_err(|_| borrow_conflict())?;
    match guard.as_ref() {
        Some(Stored::Static(reference)) => Ok(*reference),
        Some(_) => Err(type_mismatch()),
        None => Err(bad_handle()),
    }
}

/// Returns an optional `&'static T` reference behind `handle` (`0` -> `None`).
#[inline]
pub fn optional_get_static<T: 'static>(handle: FerroHandle) -> Outcome<Option<&'static T>> {
    if handle == 0 {
        Ok(None)
    } else {
        get_static(handle).map(Some)
    }
}

/// Clones a `Clone` value behind `handle` without consuming the handle.
#[inline]
pub fn clone_value<T: Clone + 'static>(handle: FerroHandle) -> Outcome<T> {
    with::<T, T>(handle, |value| Ok(value.clone()))
}

/// Clones an optional `Clone` value behind `handle` (`0` -> `None`).
#[inline]
pub fn optional_clone_value<T: Clone + 'static>(handle: FerroHandle) -> Outcome<Option<T>> {
    if handle == 0 {
        Ok(None)
    } else {
        clone_value(handle).map(Some)
    }
}

/// Moves the value out of `handle` and retires the handle (requires refcount == 1, and that nobody else has a share
/// of the value).
#[inline]
pub fn take<T: 'static>(handle: FerroHandle) -> Outcome<T> {
    let raw = lookup(handle)?;
    let cell = raw
        .downcast_ref::<RefCell<Option<Stored<T>>>>()
        .ok_or_else(type_mismatch)?;
    {
        let guard = cell.try_borrow().map_err(|_| borrow_conflict())?;
        match guard.as_ref() {
            Some(Stored::Owned(_)) => {}
            Some(Stored::Rc(value)) if Rc::strong_count(value) == 1 => {}
            _ => return Err(borrow_conflict()),
        }
    }
    let retired = retire_slot(handle)?;
    let cell = retired
        .downcast_ref::<RefCell<Option<Stored<T>>>>()
        .ok_or_else(type_mismatch)?;
    let taken = cell
        .try_borrow_mut()
        .map_err(|_| borrow_conflict())?
        .take();
    match taken {
        Some(Stored::Owned(value)) => Ok(value),
        Some(Stored::Rc(value)) => Rc::into_inner(value).ok_or_else(bad_handle),
        _ => Err(bad_handle()),
    }
}

/// Moves an optional owned value out of `handle` (`0` -> `None`).
#[inline]
pub fn optional_take<T: 'static>(handle: FerroHandle) -> Outcome<Option<T>> {
    if handle == 0 {
        Ok(None)
    } else {
        take(handle).map(Some)
    }
}

/// Inserts an `Rc<dyn Trait>` into the opaque handle table.
#[inline]
pub fn insert_rc_dyn<T: ?Sized + 'static>(value: Rc<T>) -> FerroHandle {
    insert_raw(Rc::new(RefCell::new(Some(DynStored::Rc(value)))))
}

/// Inserts an `Arc<dyn Trait>` into the opaque handle table.
#[inline]
pub fn insert_arc_dyn<T: ?Sized + 'static>(value: Arc<T>) -> FerroHandle {
    insert_raw(Rc::new(RefCell::new(Some(DynStored::Arc(value)))))
}

/// Inserts a `Box<dyn Trait>` into the opaque handle table.
#[inline]
pub fn insert_box_dyn<T: ?Sized + 'static>(value: Box<T>) -> FerroHandle {
    insert_raw(Rc::new(RefCell::new(Some(DynStored::Box(value)))))
}

/// Inserts an `Rc<dyn Trait>` with an additional base-trait view (`dyn Base`) for trait dispatch.
#[inline]
pub fn insert_rc_dyn_as<T: ?Sized + 'static, B: ?Sized + 'static>(
    value: Rc<T>,
    coerce: fn(Rc<T>) -> Rc<B>,
) -> FerroHandle {
    let base = coerce(value.clone());
    insert_raw_with_trait(
        Rc::new(RefCell::new(Some(DynStored::Rc(value)))),
        Some(Rc::new(RefCell::new(Some(DynStored::Rc(base))))),
    )
}

/// Inserts an `Arc<dyn Trait>` with an additional base-trait view (`dyn Base`) for trait dispatch.
#[inline]
pub fn insert_arc_dyn_as<T: ?Sized + 'static, B: ?Sized + 'static>(
    value: Arc<T>,
    coerce: fn(Arc<T>) -> Arc<B>,
) -> FerroHandle {
    let base = coerce(value.clone());
    insert_raw_with_trait(
        Rc::new(RefCell::new(Some(DynStored::Arc(value)))),
        Some(Rc::new(RefCell::new(Some(DynStored::Arc(base))))),
    )
}

/// Inserts a value that is also given as the interface `B` it implements: its handle is taken where
/// one of either is asked for. The value is shared, so nothing takes it out of the handle or
/// borrows it mutably.
#[inline]
pub fn insert_shared_as<T: 'static, B: ?Sized + 'static>(
    value: T,
    coerce: fn(Rc<T>) -> Rc<B>,
) -> FerroHandle {
    let value = Rc::new(value);
    let view = coerce(value.clone());
    insert_raw_with_trait(
        Rc::new(RefCell::new(Some(Stored::Rc(value)))),
        Some(Rc::new(RefCell::new(Some(DynStored::Rc(view))))),
    )
}

/// Inserts an optional `Rc<dyn Trait>` with an additional base-trait view (`None` -> `0`).
#[inline]
pub fn optional_insert_rc_dyn_as<T: ?Sized + 'static, B: ?Sized + 'static>(
    value: Option<Rc<T>>,
    coerce: fn(Rc<T>) -> Rc<B>,
) -> FerroHandle {
    value.map_or(0, |v| insert_rc_dyn_as(v, coerce))
}

/// Inserts an optional `Arc<dyn Trait>` with an additional base-trait view (`None` -> `0`).
#[inline]
pub fn optional_insert_arc_dyn_as<T: ?Sized + 'static, B: ?Sized + 'static>(
    value: Option<Arc<T>>,
    coerce: fn(Arc<T>) -> Arc<B>,
) -> FerroHandle {
    value.map_or(0, |v| insert_arc_dyn_as(v, coerce))
}

/// Inserts an optional `Rc<dyn Trait>` (`None` -> `0`).
#[inline]
pub fn optional_insert_rc_dyn<T: ?Sized + 'static>(value: Option<Rc<T>>) -> FerroHandle {
    value.map_or(0, insert_rc_dyn)
}

/// Inserts an optional `Arc<dyn Trait>` (`None` -> `0`).
#[inline]
pub fn optional_insert_arc_dyn<T: ?Sized + 'static>(value: Option<Arc<T>>) -> FerroHandle {
    value.map_or(0, insert_arc_dyn)
}

/// Inserts an optional `Box<dyn Trait>` (`None` -> `0`).
#[inline]
pub fn optional_insert_box_dyn<T: ?Sized + 'static>(value: Option<Box<T>>) -> FerroHandle {
    value.map_or(0, insert_box_dyn)
}

/// The interface of an object of the object model: what the framework converts the object to where
/// a property of the interface gets it.
#[cold]
fn interface_of<T: ?Sized + 'static>(handle: FerroHandle) -> Outcome<Rc<T>> {
    object_as(handle, ValueType::of::<Rc<T>>())?.downcast_ref::<Rc<T>>().cloned().ok_or_else(type_mismatch)
}

/// An object converted to the type `target`, in one body for every interface.
#[cold]
#[inline(never)]
fn object_as(handle: FerroHandle, target: ValueType) -> Outcome<BoxedValue> {
    let object = ferroui_capi::object_of(handle).ok_or_else(bad_handle)?;
    let boxed: BoxedValue = Rc::new(object);
    ValueTypes::try_convert(Some(&boxed), target).flatten().ok_or_else(type_mismatch)
}

/// Clones the `Rc<dyn Trait>` behind `handle`, which may be the handle of an object.
#[inline]
pub fn get_rc_dyn<T: ?Sized + 'static>(handle: FerroHandle) -> Outcome<Rc<T>> {
    if !is_opaque(handle) {
        return interface_of(handle);
    }
    let (raw, view) = lookup_pair(handle)?;
    let cell = raw
        .downcast_ref::<RefCell<Option<DynStored<T>>>>()
        .or_else(|| view.as_ref()?.downcast_ref())
        .ok_or_else(type_mismatch)?;
    let guard = cell.try_borrow().map_err(|_| borrow_conflict())?;
    match guard.as_ref() {
        Some(DynStored::Rc(rc)) => Ok(rc.clone()),
        Some(_) => Err(type_mismatch()),
        None => Err(bad_handle()),
    }
}

/// Clones an optional `Rc<dyn Trait>` (`0` -> `None`).
#[inline]
pub fn optional_get_rc_dyn<T: ?Sized + 'static>(handle: FerroHandle) -> Outcome<Option<Rc<T>>> {
    if handle == 0 {
        Ok(None)
    } else {
        get_rc_dyn(handle).map(Some)
    }
}

/// Clones the `Arc<dyn Trait>` behind `handle`, also where the value is another trait and has this one as its base-trait view.
#[inline]
pub fn get_arc_dyn<T: ?Sized + 'static>(handle: FerroHandle) -> Outcome<Arc<T>> {
    let (raw, view) = lookup_pair(handle)?;
    let cell = raw
        .downcast_ref::<RefCell<Option<DynStored<T>>>>()
        .or_else(|| view.as_ref()?.downcast_ref())
        .ok_or_else(type_mismatch)?;
    let guard = cell.try_borrow().map_err(|_| borrow_conflict())?;
    match guard.as_ref() {
        Some(DynStored::Arc(arc)) => Ok(arc.clone()),
        Some(_) => Err(type_mismatch()),
        None => Err(bad_handle()),
    }
}

/// Clones an optional `Arc<dyn Trait>` (`0` -> `None`).
#[inline]
pub fn optional_get_arc_dyn<T: ?Sized + 'static>(handle: FerroHandle) -> Outcome<Option<Arc<T>>> {
    if handle == 0 {
        Ok(None)
    } else {
        get_arc_dyn(handle).map(Some)
    }
}

/// An object seen as one of its interfaces, for as long as the object is borrowed.
pub enum Seen<'a, T: ?Sized> {
    /// Its class implements the interface.
    Own(&'a T),
    /// The object has something that implements it.
    Shared(Rc<T>),
}

impl<T: ?Sized> std::ops::Deref for Seen<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        match self {
            Self::Own(value) => value,
            Self::Shared(value) => value,
        }
    }
}

/// Sees an object as the interface `T`.
type View<T> = for<'a> fn(&'a FerroObject) -> Option<Seen<'a, T>>;

/// The views of objects as interfaces: the type of the interface, and the function given for it, a [`View`] of that interface.
static VIEWS: RwLock<Vec<(TypeId, fn())>> = RwLock::new(Vec::new());

/// Keeps the view of an interface, unless it has one.
#[inline(never)]
fn add_view(of: TypeId, view: fn()) {
    let mut views = VIEWS.write().unwrap_or_else(PoisonError::into_inner);
    if !views.iter().any(|(known, _)| *known == of) {
        views.push((of, view));
    }
}

/// The view of an interface.
#[cold]
#[inline(never)]
fn view_of(of: TypeId) -> Option<fn()> {
    let views = VIEWS.read().unwrap_or_else(PoisonError::into_inner);
    views.iter().find(|(known, _)| *known == of).map(|(_, view)| *view)
}

/// Has every function of the interface `T` take the handle of an object that implements it: `view` sees the object so, and gives `None` for one that does
/// not. The first view of an interface stays. Any thread.
pub fn register_view<T: ?Sized + 'static>(view: for<'a> fn(&'a FerroObject) -> Option<Seen<'a, T>>) {
    // SAFETY: both are addresses of functions; `seen` takes it as what it is, by the type it is kept with.
    add_view(TypeId::of::<T>(), unsafe { std::mem::transmute::<View<T>, fn()>(view) });
}

/// An object as the interface `T`: by its view, else as the value the framework converts it to.
#[cold]
fn seen<T: ?Sized + 'static>(object: &FerroObject, handle: FerroHandle) -> Outcome<Seen<'_, T>> {
    // SAFETY: `register_view` kept a view of `T` with the type of `T`.
    let view = view_of(TypeId::of::<T>()).map(|view| unsafe { std::mem::transmute::<fn(), View<T>>(view) });
    match view.and_then(|view| view(object)) {
        Some(seen) => Ok(seen),
        None => interface_of(handle).map(Seen::Shared),
    }
}

/// Borrows the trait object behind `handle` as `&T` (works for `Rc`, `Arc`, and `Box`, including
/// `+ Send` / `+ Sync` handles stored with a base-trait view, and for the handle of an object that
/// implements it, [`register_view`]).
#[inline]
pub fn with_dyn<T: ?Sized + 'static, R>(
    handle: FerroHandle,
    body: impl FnOnce(&T) -> Outcome<R>,
) -> Outcome<R> {
    // Each of them goes before what it borrows, and the body is there once.
    let (raw, extra);
    let guard;
    let object;
    let view;
    let value: &T = if is_opaque(handle) {
        (raw, extra) = lookup_pair(handle)?;
        let cell = raw
            .downcast_ref::<RefCell<Option<DynStored<T>>>>()
            .or_else(|| {
                extra
                    .as_ref()
                    .and_then(|e| e.downcast_ref::<RefCell<Option<DynStored<T>>>>())
            })
            .ok_or_else(type_mismatch)?;
        guard = cell.try_borrow().map_err(|_| borrow_conflict())?;
        guard.as_ref().ok_or_else(bad_handle)?.as_ref()
    } else {
        object = ferroui_capi::object_of(handle).ok_or_else(bad_handle)?;
        view = seen::<T>(&object, handle)?;
        &view
    };
    body(value)
}

/// Borrows an optional trait object behind `handle` as `Option<&T>` (`0` -> `None`).
#[inline]
pub fn optional_with_dyn<T: ?Sized + 'static, R>(
    handle: FerroHandle,
    body: impl FnOnce(Option<&T>) -> Outcome<R>,
) -> Outcome<R> {
    if handle == 0 {
        body(None)
    } else {
        with_dyn(handle, |value| body(Some(value)))
    }
}

/// Borrows the trait object behind `handle` as `&mut T` (requires a `Box<dyn T>` handle).
#[inline]
pub fn with_mut_dyn<T: ?Sized + 'static, R>(
    handle: FerroHandle,
    body: impl FnOnce(&mut T) -> Outcome<R>,
) -> Outcome<R> {
    let raw = lookup(handle)?;
    let cell = raw
        .downcast_ref::<RefCell<Option<DynStored<T>>>>()
        .ok_or_else(type_mismatch)?;
    let mut guard = cell.try_borrow_mut().map_err(|_| borrow_conflict())?;
    match guard.as_mut() {
        Some(DynStored::Box(value)) => body(value.as_mut()),
        Some(DynStored::Rc(_) | DynStored::Arc(_)) => Err(borrow_conflict()),
        None => Err(bad_handle()),
    }
}

/// Borrows an optional trait object behind `handle` as `Option<&mut T>` (`0` -> `None`).
#[inline]
pub fn optional_with_mut_dyn<T: ?Sized + 'static, R>(
    handle: FerroHandle,
    body: impl FnOnce(Option<&mut T>) -> Outcome<R>,
) -> Outcome<R> {
    if handle == 0 {
        body(None)
    } else {
        with_mut_dyn(handle, |value| body(Some(value)))
    }
}

/// How many opaque values this thread and the table of no thread have: for tests that look for what is never released.
pub fn live_values() -> usize {
    let own = OPAQUES.with_borrow(|table| table.slots.iter().filter(|slot| slot.value.is_some()).count());
    own + VALUES.count()
}

/// Counts one more reference to an opaque handle issued by a generated area function. On the
/// thread that created the handle, or on any when its value belongs to no thread.
#[no_mangle]
pub extern "C" fn ferro_opaque_retain(handle: FerroHandle) -> FerroStatus {
    shim::run(|| {
        if is_any_thread(handle) {
            return retain_any_thread(handle);
        }
        OPAQUES.with_borrow_mut(|table| {
            let (index, generation) = table.split(handle).ok_or_else(bad_handle)?;
            let slot = table
                .slots
                .get_mut(index)
                .filter(|slot| slot.generation == generation && slot.value.is_some())
                .ok_or_else(bad_handle)?;
            slot.count = slot.count.checked_add(1).ok_or_else(bad_handle)?;
            Ok(())
        })
    })
}

fn release(handle: FerroHandle) -> Outcome<()> {
    let dropped = OPAQUES.with_borrow_mut(|table| -> Outcome<OptionalStoredPair> {
        let (index, generation) = table.split(handle).ok_or_else(bad_handle)?;
        let slot = table
            .slots
            .get_mut(index)
            .filter(|slot| slot.generation == generation && slot.value.is_some())
            .ok_or_else(bad_handle)?;
        slot.count = slot.count.saturating_sub(1);
        if slot.count == 0 {
            let value = slot.value.take();
            let extra = slot.as_trait.take();
            slot.generation = next_generation(slot.generation);
            table.free.push(index as u32);
            Ok((value, extra))
        } else {
            Ok((None, None))
        }
    })?;
    // Dropped outside the table borrow so Drop impls may release other handles safely.
    drop(dropped);
    Ok(())
}

/// Releases one reference to an opaque handle; frees the underlying value and retires the handle
/// when the reference count reaches zero. Any thread: the thread that created the handle releases
/// it, at once or after another thread gave it back.
#[no_mangle]
pub extern "C" fn ferro_opaque_release(handle: FerroHandle) -> FerroStatus {
    shim::run(|| {
        if is_any_thread(handle) {
            return release_any_thread(handle);
        }
        // At the end of a thread its table may be gone before the last one who has a handle: the value went with it.
        let is_mine = OPAQUES.try_with(|table| table.borrow().split(handle).is_some()).unwrap_or(false);
        if !is_mine && is_opaque(handle) {
            give_back(handle);
            return Ok(());
        }
        release(handle)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shared_value_is_taken_as_itself_and_as_its_interface() {
        std::thread::spawn(|| {
            let handle = insert_shared_as::<String, dyn std::fmt::Display>(String::from("a palette"), |value| value);
            assert_eq!(with::<String, usize>(handle, |value| Ok(value.len())).ok(), Some(9));
            assert_eq!(with_dyn::<dyn std::fmt::Display, String>(handle, |value| Ok(value.to_string())).ok().as_deref(), Some("a palette"));
            let kept = get_rc_dyn::<dyn std::fmt::Display>(handle).ok().expect("the interface");
            assert_eq!(ferro_opaque_release(handle), ferroui_capi::FERRO_OK);
            assert_eq!(kept.to_string(), "a palette");
            assert!(get_rc_dyn::<dyn std::fmt::Display>(handle).is_err());
        })
        .join()
        .expect("the thread of the table");
    }

    #[test]
    fn a_handle_may_be_released_at_the_end_of_its_thread() {
        static FAULTS: AtomicU32 = AtomicU32::new(0);
        struct Keeps(std::cell::Cell<FerroHandle>);
        impl Drop for Keeps {
            fn drop(&mut self) {
                if ferro_opaque_release(self.0.get()) != ferroui_capi::FERRO_OK {
                    FAULTS.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        // One is there before the table of the thread and one after it: whatever the order they go in, one goes after the table.
        ferroui_base::ferro_thread_local! {
            static BEFORE: Keeps = const { Keeps(std::cell::Cell::new(0)) };
            static AFTER: Keeps = const { Keeps(std::cell::Cell::new(0)) };
        }
        std::thread::spawn(|| {
            BEFORE.with(|_| ());
            BEFORE.with(|keeps| keeps.0.set(insert(String::from("before"))));
            AFTER.with(|keeps| keeps.0.set(insert(String::from("after"))));
        })
        .join()
        .expect("the thread of the table");
        assert_eq!(FAULTS.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn opaque_handles_retain_release_borrow_and_reject_stale_or_mismatch() {
        std::thread::spawn(|| {
            let handle = insert(String::from("hello"));
            assert_ne!(handle, 0);
            assert_eq!(with::<String, usize>(handle, |s| Ok(s.len())).ok(), Some(5));
            assert!(with::<u64, ()>(handle, |_| Ok(())).is_err());
            assert!(with_mut::<String, ()>(handle, |s| {
                s.push_str(" world");
                Ok(())
            })
            .is_ok());
            assert_eq!(
                with::<String, String>(handle, |s| Ok(s.clone())).ok().as_deref(),
                Some("hello world")
            );
            assert_eq!(ferro_opaque_retain(handle), shim::FERRO_OK);
            assert_eq!(ferro_opaque_release(handle), shim::FERRO_OK);
            assert_eq!(
                with::<String, usize>(handle, |s| Ok(s.len())).ok(),
                Some(11)
            );
            assert_eq!(ferro_opaque_release(handle), shim::FERRO_OK);
            assert!(ferro_opaque_release(handle) < 0);
            assert!(with::<String, ()>(handle, |_| Ok(())).is_err());

            let owned = insert(vec![1i32, 2, 3]);
            let moved = take::<Vec<i32>>(owned).ok().expect("take owned");
            assert_eq!(moved, vec![1, 2, 3]);
            assert!(ferro_opaque_release(owned) < 0);

            static STATIC_NUM: u32 = 42;
            let sh = insert_static(&STATIC_NUM);
            assert_eq!(get_static::<u32>(sh).ok(), Some(&STATIC_NUM));
            assert_eq!(with::<u32, u32>(sh, |v| Ok(*v)).ok(), Some(42));
            assert!(with_mut::<u32, ()>(sh, |_| Ok(())).is_err());
            assert!(take::<u32>(sh).is_err());
            assert_eq!(ferro_opaque_release(sh), shim::FERRO_OK);
            assert!(get_static::<u32>(sh).is_err());
        })
        .join()
        .expect("test thread");
    }

    #[test]
    fn a_value_of_no_thread_is_taken_and_released_on_every_thread() {
        let handle = insert_value(String::from("shared"));
        assert!(is_opaque(handle));
        std::thread::spawn(move || {
            assert_eq!(with::<String, usize>(handle, |text| Ok(text.len())).ok(), Some(6));
            assert!(with::<u64, ()>(handle, |_| Ok(())).is_err());
            assert!(with_mut::<String, ()>(handle, |_| Ok(())).is_err());
            assert_eq!(get_rc_value::<String>(handle).ok().as_deref().map(String::as_str), Some("shared"));
            assert_eq!(ferro_opaque_retain(handle), shim::FERRO_OK);
            assert_eq!(ferro_opaque_release(handle), shim::FERRO_OK);
        })
        .join()
        .expect("the other thread");
        assert_eq!(with::<String, usize>(handle, |text| Ok(text.len())).ok(), Some(6));
        assert_eq!(ferro_opaque_release(handle), shim::FERRO_OK);
        assert!(with::<String, ()>(handle, |_| Ok(())).is_err());
        assert!(ferro_opaque_release(handle) < 0);
    }

    #[test]
    fn a_value_of_no_thread_is_made_and_released_at_the_end_of_a_thread() {
        static LEFT: std::sync::Mutex<Vec<FerroHandle>> = std::sync::Mutex::new(Vec::new());
        struct Ends(std::cell::Cell<FerroHandle>);
        impl Drop for Ends {
            fn drop(&mut self) {
                assert!(FREE_VALUES.try_with(|_| ()).is_err(), "the slots of the thread have gone");
                assert_eq!(ferro_opaque_release(self.0.get()), shim::FERRO_OK);
                LEFT.lock().unwrap().extend([insert_value(String::from("one")), insert_value(String::from("two"))]);
            }
        }
        // It is there before the slots of the thread, so it goes after them.
        ferroui_base::ferro_thread_local! {
            static ENDS: Ends = const { Ends(std::cell::Cell::new(0)) };
        }
        std::thread::spawn(|| ENDS.with(|ends| ends.0.set(insert_value(String::from("none"))))).join().expect("the thread ends");
        let left = std::mem::take(&mut *LEFT.lock().unwrap());
        assert_eq!(left.iter().map(|&handle| clone_value::<String>(handle).ok().unwrap()).collect::<Vec<_>>(), ["one", "two"]);
        assert!(left.iter().all(|&handle| ferro_opaque_release(handle) == shim::FERRO_OK));
    }

    #[test]
    fn a_handle_given_back_by_another_thread_is_released_by_its_own() {
        std::thread::spawn(|| {
            let value = Rc::new(5);
            let handle = insert_rc(value.clone());
            assert!(is_opaque(handle));
            std::thread::spawn(move || {
                assert!(with::<i32, ()>(handle, |_| Ok(())).is_err());
                assert_eq!(ferro_opaque_release(handle), shim::FERRO_OK);
            })
            .join()
            .expect("the other thread");
            assert_eq!(Rc::strong_count(&value), 2);
            let next = insert(1);
            assert_eq!(Rc::strong_count(&value), 1);
            assert!(with::<i32, ()>(handle, |_| Ok(())).is_err());
            assert_eq!(ferro_opaque_release(next), shim::FERRO_OK);
        })
        .join()
        .expect("test thread");
    }
}
