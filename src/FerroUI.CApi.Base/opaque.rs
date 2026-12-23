//! Opaque handles for generated C ABI values that are not `FerroObject` classes or plain C
//! value structs (#2099): opaque structs, shared references (`Rc<T>`, `Arc<T>`), data
//! enumerations, and trait objects (`Rc<dyn Trait>`, `Arc<dyn Trait>`, `Box<dyn Trait>`).
//!
//! Each handle is a 64-bit generational [`FerroHandle`] (1-based slot index in the low 32 bits,
//! non-zero generation in the high 32 bits) owned by the thread that created it. Retaining
//! increments the slot's reference count; releasing decrements it and frees the value when the
//! count reaches zero, advancing the generation so stale handles fail closed with
//! `FERRO_BAD_HANDLE`.

use ferroui_capi::shim::{
    self, FerroHandle, FerroStatus, Outcome, FERRO_INVALID_STATE, FERRO_TYPE_MISMATCH,
};
use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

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
    /// transparently on handles returned with `+ Send` / `+ Sync` bounds.
    as_trait: Option<StoredAny>,
}

#[derive(Default)]
struct OpaqueTable {
    slots: Vec<OpaqueSlot>,
    free: Vec<u32>,
}

ferroui_base::ferro_thread_local! {
    static OPAQUES: RefCell<OpaqueTable> = RefCell::new(OpaqueTable::default());
}

#[inline]
fn split(handle: FerroHandle) -> Option<(usize, u32)> {
    let index = (handle & 0xFFFF_FFFF) as usize;
    let generation = (handle >> 32) as u32;
    (index != 0 && generation != 0).then(|| (index - 1, generation))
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
    OPAQUES.with_borrow_mut(|table| {
        let index = match table.free.pop() {
            Some(index) => index as usize,
            None => {
                table.slots.push(OpaqueSlot {
                    generation: 1,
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
        (u64::from(slot.generation) << 32) | (index as u64 + 1)
    })
}

fn lookup(handle: FerroHandle) -> Outcome<Rc<dyn Any>> {
    OPAQUES
        .with_borrow(|table| {
            let (index, generation) = split(handle)?;
            let slot = table.slots.get(index)?;
            (slot.generation == generation).then(|| slot.value.clone()).flatten()
        })
        .ok_or_else(bad_handle)
}

fn lookup_pair(handle: FerroHandle) -> Outcome<StoredPair> {
    OPAQUES
        .with_borrow(|table| {
            let (index, generation) = split(handle)?;
            let slot = table.slots.get(index)?;
            (slot.generation == generation)
                .then(|| slot.value.clone().map(|value| (value, slot.as_trait.clone())))
                .flatten()
        })
        .ok_or_else(bad_handle)
}

fn retire_slot(handle: FerroHandle) -> Outcome<StoredAny> {
    let (value, extra) = OPAQUES.with_borrow_mut(|table| -> Outcome<StoredPair> {
        let (index, generation) = split(handle).ok_or_else(bad_handle)?;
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
        slot.generation = slot.generation.wrapping_add(1).max(1);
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
    let raw = lookup(handle)?;
    let cell = raw
        .downcast_ref::<RefCell<Option<Stored<T>>>>()
        .ok_or_else(type_mismatch)?;
    let guard = cell.try_borrow().map_err(|_| borrow_conflict())?;
    let stored = guard.as_ref().ok_or_else(bad_handle)?;
    body(stored.as_ref())
}

/// Borrows the value behind `handle` as `&mut T` (requires an owned handle).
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
        Some(Stored::Rc(_) | Stored::Arc(_) | Stored::Static(_)) => Err(borrow_conflict()),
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

/// Clones the `Rc<T>` behind `handle`.
#[inline]
pub fn get_rc<T: 'static>(handle: FerroHandle) -> Outcome<Rc<T>> {
    let raw = lookup(handle)?;
    let cell = raw
        .downcast_ref::<RefCell<Option<Stored<T>>>>()
        .ok_or_else(type_mismatch)?;
    let guard = cell.try_borrow().map_err(|_| borrow_conflict())?;
    match guard.as_ref() {
        Some(Stored::Rc(rc)) => Ok(rc.clone()),
        Some(_) => Err(type_mismatch()),
        None => Err(bad_handle()),
    }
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

/// Moves the owned value out of `handle` and retires the handle (requires refcount == 1).
#[inline]
pub fn take<T: 'static>(handle: FerroHandle) -> Outcome<T> {
    let raw = lookup(handle)?;
    let cell = raw
        .downcast_ref::<RefCell<Option<Stored<T>>>>()
        .ok_or_else(type_mismatch)?;
    {
        let guard = cell.try_borrow().map_err(|_| borrow_conflict())?;
        if !matches!(guard.as_ref(), Some(Stored::Owned(_))) {
            return Err(borrow_conflict());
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

/// Clones the `Rc<dyn Trait>` behind `handle`.
#[inline]
pub fn get_rc_dyn<T: ?Sized + 'static>(handle: FerroHandle) -> Outcome<Rc<T>> {
    let raw = lookup(handle)?;
    let cell = raw
        .downcast_ref::<RefCell<Option<DynStored<T>>>>()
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

/// Clones the `Arc<dyn Trait>` behind `handle`.
#[inline]
pub fn get_arc_dyn<T: ?Sized + 'static>(handle: FerroHandle) -> Outcome<Arc<T>> {
    let raw = lookup(handle)?;
    let cell = raw
        .downcast_ref::<RefCell<Option<DynStored<T>>>>()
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

/// Borrows the trait object behind `handle` as `&T` (works for `Rc`, `Arc`, and `Box`, including
/// `+ Send` / `+ Sync` handles stored with a base-trait view).
#[inline]
pub fn with_dyn<T: ?Sized + 'static, R>(
    handle: FerroHandle,
    body: impl FnOnce(&T) -> Outcome<R>,
) -> Outcome<R> {
    let (raw, extra) = lookup_pair(handle)?;
    let cell = raw
        .downcast_ref::<RefCell<Option<DynStored<T>>>>()
        .or_else(|| {
            extra
                .as_ref()
                .and_then(|e| e.downcast_ref::<RefCell<Option<DynStored<T>>>>())
        })
        .ok_or_else(type_mismatch)?;
    let guard = cell.try_borrow().map_err(|_| borrow_conflict())?;
    let stored = guard.as_ref().ok_or_else(bad_handle)?;
    body(stored.as_ref())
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

/// Counts one more reference to an opaque handle issued by a generated area function. On the
/// thread that created the handle.
#[no_mangle]
pub extern "C" fn ferro_opaque_retain(handle: FerroHandle) -> FerroStatus {
    shim::run(|| {
        OPAQUES.with_borrow_mut(|table| {
            let (index, generation) = split(handle).ok_or_else(bad_handle)?;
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

/// Releases one reference to an opaque handle; frees the underlying value and retires the handle
/// when the reference count reaches zero. On the thread that created the handle.
#[no_mangle]
pub extern "C" fn ferro_opaque_release(handle: FerroHandle) -> FerroStatus {
    shim::run(|| {
        let dropped = OPAQUES.with_borrow_mut(|table| -> Outcome<OptionalStoredPair> {
            let (index, generation) = split(handle).ok_or_else(bad_handle)?;
            let slot = table
                .slots
                .get_mut(index)
                .filter(|slot| slot.generation == generation && slot.value.is_some())
                .ok_or_else(bad_handle)?;
            slot.count = slot.count.saturating_sub(1);
            if slot.count == 0 {
                let value = slot.value.take();
                let extra = slot.as_trait.take();
                slot.generation = slot.generation.wrapping_add(1).max(1);
                table.free.push(index as u32);
                Ok((value, extra))
            } else {
                Ok((None, None))
            }
        })?;
        // Dropped outside the table borrow so Drop impls may release other handles safely.
        drop(dropped);
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
