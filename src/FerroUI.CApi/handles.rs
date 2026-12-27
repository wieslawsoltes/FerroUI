//! The handle table of the UI thread: a [`FerroHandle`] is the index of a slot plus one in its
//! low 32 bits and the generation of the slot in its high 32 bits. A slot holds a strong reference
//! to its object and a count of the references the caller holds; when the count reaches zero the
//! slot is freed and its generation moves on, so the old handle no longer matches it. One object
//! has one handle at a time: asking for the handle of an object that has one counts one more
//! reference to that handle. The object itself holds the number of its slot, in four bytes it has to spare
//! (`FerroObject::record_number`), so that none is looked up.

use crate::error::{guard, status, Error, Result};
use crate::thread::{self, UiCell};
use crate::{FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_NOT_FOUND, FERRO_NOT_SUPPORTED};
use ferroui_base::{FerroObject, Ref};
#[cfg(feature = "shim")]
use ferroui_base::TypeIdentity;

struct Slot {
    generation: u32,
    count: u32,
    object: Option<Ref<FerroObject>>,
}

struct Table {
    slots: Vec<Slot>,
    free: Vec<u32>,
}

impl Table {
    /// The object of a handle that is valid.
    #[inline]
    fn object(&self, handle: FerroHandle) -> Option<&Ref<FerroObject>> {
        let (index, generation) = split(handle)?;
        self.slots.get(index).filter(|slot| slot.generation == generation)?.object.as_ref()
    }

    /// The place of the slot of an object that has a handle.
    #[inline]
    fn place(&self, object: &FerroObject) -> Option<usize> {
        let index = object.record_number().checked_sub(1)? as usize;
        // An object of another thread has the number of a slot there.
        self.slots.get(index)?.object.as_ref().is_some_and(|held| std::ptr::eq::<FerroObject>(&**held, object)).then_some(index)
    }

    /// The handle of an object with one more reference counted, which it has already or gets now. `None` where that are too many.
    #[inline]
    fn give(&mut self, object: Ref<FerroObject>) -> Option<FerroHandle> {
        if let Some(index) = self.place(&object) {
            let slot = &mut self.slots[index];
            slot.count = slot.count.checked_add(1)?;
            return Some(join(index, slot.generation));
        }
        let index = match self.free.pop() {
            Some(index) => index as usize,
            None => {
                self.slots.push(Slot { generation: 1, count: 0, object: None });
                self.slots.len() - 1
            }
        };
        let slot = &mut self.slots[index];
        object.set_record_number(index as u32 + 1);
        slot.count = 1;
        slot.object = Some(object);
        Some(join(index, slot.generation))
    }
}

impl Drop for Table {
    fn drop(&mut self) {
        // The UI thread ends with handles that were never released (a binding that has no
        // finalizer keeps them to the end): the objects are left as they are, since dropping a
        // control reaches thread-local state of the framework that is already gone.
        for slot in &mut self.slots {
            if let Some(object) = slot.object.take() {
                std::mem::forget(object);
            }
        }
    }
}

/// The table of the UI thread: a static, so that a lookup is a check of the thread and an index,
/// with no thread-local lookup.
static TABLE: UiCell<Table> =
    UiCell::new(Table { slots: Vec::new(), free: Vec::new() });

/// The address that identifies an object in the table.
#[inline]
pub(crate) fn address(object: &FerroObject) -> usize {
    object as *const FerroObject as usize
}

#[inline]
fn split(handle: FerroHandle) -> Option<(usize, u32)> {
    let index = (handle & 0xFFFF_FFFF) as usize;
    (index != 0).then(|| (index - 1, (handle >> 32) as u32))
}

#[inline]
fn join(index: usize, generation: u32) -> FerroHandle {
    (u64::from(generation) << 32) | (index as u64 + 1)
}

#[cold]
fn bad_handle(handle: FerroHandle) -> Error {
    if handle == 0 {
        Error::new(FERRO_BAD_HANDLE, "the handle is 0 (no object)")
    } else {
        Error::new(FERRO_BAD_HANDLE, format!("the handle {handle:#x} was released or never issued"))
    }
}

/// The object of `handle`; an error off the UI thread. Nearly every exported function asks for one, so it is not compiled into each.
#[inline(never)]
pub(crate) fn get(handle: FerroHandle) -> Result<Ref<FerroObject>> {
    TABLE.with(|table| table.object(handle).cloned())?.ok_or_else(|| bad_handle(handle))
}

/// [`get`] when the caller has already verified [`thread::check`].
#[inline]
pub(crate) fn get_checked(handle: FerroHandle) -> Result<Ref<FerroObject>> {
    TABLE.with_checked(|table| table.object(handle).cloned()).ok_or_else(|| bad_handle(handle))
}

/// The object of `handle` where it is of the class `class`: `None` for one of another class. Its reference is counted only then.
#[cfg(feature = "shim")]
#[inline(always)]
pub(crate) fn get_of(handle: FerroHandle, class: &'static TypeIdentity) -> Result<Option<Ref<FerroObject>>> {
    TABLE
        .with(|table| table.object(handle).map(|object| (**object).get_type().derives_from(class).then(|| object.clone())))?
        .ok_or_else(|| bad_handle(handle))
}

/// Whether `handle` is the handle of the object at `address` (a cheap check of a handle remembered
/// for an object).
#[inline]
pub(crate) fn is_handle_of(handle: FerroHandle, address: usize) -> bool {
    TABLE
        .with(|table| {
            split(handle)
                .and_then(|(index, generation)| table.slots.get(index).filter(|slot| slot.generation == generation))
                .and_then(|slot| slot.object.as_ref())
                .is_some_and(|object| self::address(object) == address)
        })
        .unwrap_or(false)
}

/// [`is_handle_of`] when the caller has already verified [`thread::check`].
#[inline]
pub(crate) fn is_handle_of_checked(handle: FerroHandle, address: usize) -> bool {
    TABLE.with_checked(|table| {
        split(handle)
            .and_then(|(index, generation)| table.slots.get(index).filter(|slot| slot.generation == generation))
            .and_then(|slot| slot.object.as_ref())
            .is_some_and(|object| self::address(object) == address)
    })
}

/// The handle an object has, if it has one; no reference is counted.
pub(crate) fn find(object: &FerroObject) -> Option<FerroHandle> {
    TABLE.with(|table| table.place(object).map(|index| join(index, table.slots[index].generation))).ok().flatten()
}

/// A handle for `object` with one more reference counted: its handle if it has one, else a new
/// one. An error off the UI thread.
pub(crate) fn insert(object: Ref<FerroObject>) -> Result<FerroHandle> {
    TABLE.with(|table| table.give(object))?.ok_or_else(|| Error::new(FERRO_BAD_HANDLE, "handle reference count overflow"))
}

/// As [`handle_of`] for each of `objects` that is there, with one look at the thread and at the table for them: `given` hears the place of each and its
/// handle, and uses no handle itself. Whether this is the UI thread.
#[doc(hidden)]
pub fn handles_of(objects: impl IntoIterator<Item = Option<Ref<FerroObject>>>, mut given: impl FnMut(usize, FerroHandle)) -> bool {
    let given = TABLE.with(|table| {
        for (place, object) in objects.into_iter().enumerate() {
            if let Some(handle) = object.and_then(|object| table.give(object)) {
                given(place, handle);
            }
        }
    });
    given.is_ok()
}

/// As [`insert`] for an object the caller keeps: where it has a handle already, no reference to the object is counted for a moment.
#[cfg(feature = "shim")]
#[inline(never)]
pub(crate) fn insert_shared(object: &Ref<FerroObject>) -> Result<FerroHandle> {
    let counted = TABLE.with(|table| {
        let index = table.place(object)?;
        let slot = &mut table.slots[index];
        slot.count = slot.count.checked_add(1)?;
        Some(join(index, slot.generation))
    })?;
    counted.map_or_else(|| insert(object.clone()), Ok)
}

/// Counts one more reference to `handle`.
pub(crate) fn retain(handle: FerroHandle) -> Result<()> {
    TABLE
        .with(|table| {
            let (index, generation) = split(handle)?;
            let slot =
                table.slots.get_mut(index).filter(|slot| slot.generation == generation && slot.object.is_some())?;
            slot.count = slot.count.checked_add(1)?;
            Some(())
        })?
        .ok_or_else(|| bad_handle(handle))
}

/// What a binding has by the number of an object (`FerroObject::record_number`) goes here, before another object gets the number.
static LAST_RELEASE: std::sync::OnceLock<fn(&FerroObject)> = std::sync::OnceLock::new();

/// Has `hook` called with an object whose last handle is released, while it still has its number. It calls nothing that uses handles.
#[doc(hidden)]
pub fn on_last_release(hook: fn(&FerroObject)) {
    let _ = LAST_RELEASE.set(hook);
}

impl Table {
    /// Counts one reference less to a handle: the object where it was the last, whose slot is free then. `None` for a handle that is not
    /// valid.
    fn give_back(&mut self, handle: FerroHandle) -> Option<Option<Ref<FerroObject>>> {
        let (index, generation) = split(handle)?;
        let slot = self.slots.get_mut(index).filter(|slot| slot.generation == generation && slot.object.is_some())?;
        slot.count -= 1;
        if slot.count > 0 {
            return Some(None);
        }
        let object = slot.object.take();
        // The highest bit marks the opaque handles of the generated areas.
        slot.generation = ((slot.generation + 1) & 0x7FFF_FFFF).max(1);
        self.free.push(index as u32);
        if let Some(object) = &object {
            if let Some(hook) = LAST_RELEASE.get() {
                hook(object);
            }
            object.set_record_number(0);
        }
        Some(object)
    }
}

/// Counts one reference less to `handle`; the last one frees the slot. The object is dropped
/// after the table is released (dropping it may run code that uses the table).
pub(crate) fn release(handle: FerroHandle) -> Result<()> {
    match TABLE.with(|table| table.give_back(handle))? {
        Some(object) => {
            drop(object);
            Ok(())
        }
        None => Err(bad_handle(handle)),
    }
}

/// The bytes the processor brings from the memory at once.
const LINE: usize = if cfg!(all(target_arch = "aarch64", target_vendor = "apple")) { 128 } else { 64 };

/// The lines of the processor some memory lies in, each once: asked for twice, a line has the processor wait for it.
#[inline]
fn lines(memory: std::ops::Range<usize>) -> impl Iterator<Item = usize> {
    (memory.start & !(LINE - 1)..memory.end).step_by(LINE)
}

/// Has the processor fetch the lines of `memory`.
#[inline]
fn fetch_memory(memory: std::ops::Range<usize>) {
    for line in lines(memory) {
        // SAFETY: a hint about memory that is there, which reads and writes nothing.
        #[cfg(target_arch = "aarch64")]
        unsafe {
            std::arch::asm!("prfm pstl2keep, [{}]", in(reg) line, options(nostack, preserves_flags, readonly));
        }
        // SAFETY: as above.
        #[cfg(target_arch = "x86_64")]
        unsafe {
            std::arch::x86_64::_mm_prefetch::<{ std::arch::x86_64::_MM_HINT_T0 }>(line as *const i8);
        }
        #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
        let _ = line;
    }
}

/// Has the processor fetch the memory of an object that is dropped soon, all of its lines at once: what is dropped was made long ago, and each line
/// would be waited for on its own. They go where many can be on their way at a time, which is not the nearest place.
#[inline]
fn fetch(object: &Ref<FerroObject>) {
    fetch_memory(object.memory());
}

/// How many objects [`release_all`] drops together: as much memory as is near the processor at once.
#[doc(hidden)]
pub const RELEASED_AT_ONCE: usize = 32;

/// Has the memory of the objects of some handles fetched, which are looked at soon. UI thread only.
#[doc(hidden)]
pub fn fetch_all(handles: &[FerroHandle]) {
    let _ = TABLE.with(|table| {
        let object = |handle: &FerroHandle| table.slots.get(split(*handle)?.0)?.object.as_ref();
        handles.iter().filter_map(object).for_each(fetch);
    });
}

/// Counts one reference less to each of the handles, with one look at the thread and at the table for each few: how many were valid, for a Rust
/// host of the ABI. The objects are dropped in this order. `next` are handles that go after these: the memory of one of them is fetched with each
/// object that is dropped, so that it is there when they go. Fetched all together, nobody could do anything else until most of it was there.
/// UI thread only.
#[doc(hidden)]
pub fn release_all(handles: &[FerroHandle], next: &[FerroHandle]) -> usize {
    let mut released = 0;
    for (at, some) in handles.chunks(RELEASED_AT_ONCE).enumerate() {
        let rest = &handles[handles.len().min((at + 1) * RELEASED_AT_ONCE)..];
        let after = if rest.is_empty() { next } else { rest };
        // Dropped after the table is released, as in `release`.
        let mut freed = [const { None }; RELEASED_AT_ONCE];
        let mut prefetch = [(0usize, 0usize); RELEASED_AT_ONCE];
        let mut prefetch_len = 0;
        let _ = TABLE.with(|table| {
            for (handle, place) in some.iter().zip(&mut freed) {
                if let Some(object) = table.give_back(*handle) {
                    *place = object;
                    released += 1;
                }
            }
            for &handle in after.iter().take(RELEASED_AT_ONCE) {
                if let Some(object) = split(handle).and_then(|(index, _)| table.slots.get(index)?.object.as_ref()) {
                    let memory = object.memory();
                    prefetch[prefetch_len] = (memory.start, memory.end);
                    prefetch_len += 1;
                }
            }
        });
        let before = ferroui_base::refusal::count();
        for (i, object) in freed.into_iter().enumerate() {
            if i < prefetch_len {
                let (start, end) = prefetch[i];
                fetch_memory(start..end);
            }
            // A panic of one keeps none of the others.
            if let Some(object) = object {
                if let Err(payload) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || drop(object))) {
                    crate::error::record_panic(&*payload);
                }
            }
        }
        if ferroui_base::refusal::since(before) {
            crate::error::record_refusal_since(before);
        }
    }
    released
}

/// The classes of the objects of the live handles, one per handle (the leak counts of
/// `lifetimes.rs`). An error off the UI thread.
#[cfg(feature = "lifetimes")]
pub(crate) fn live_types() -> Result<Vec<&'static ferroui_base::TypeInfo>> {
    TABLE.with(|table| table.slots.iter().filter_map(|slot| slot.object.as_ref().map(|object| object.get_type())).collect())
}

/// Creates an object of the type `type_id` ([`ferro_type_id`](crate::ferro_type_id)) with its
/// default constructor and returns its handle, with one reference counted. `0` on a failure
/// ([`ferro_last_error_code`](crate::ferro_last_error_code): [`FERRO_NOT_FOUND`] for an unknown
/// ID, [`FERRO_NOT_SUPPORTED`] for a type without a default constructor, such as an abstract
/// class). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_create(type_id: i64) -> FerroHandle {
    guard(0, || {
        let created = (|| -> Result<FerroHandle> {
            thread::check()?;
            let type_ = crate::ids::type_info(type_id)?;
            if !ferroui_controls::platform::PlatformManager::can_make(type_) {
                // What it was refused for is what the caller reads.
                return Ok(0);
            }
            let object = type_.create_instance().ok_or_else(|| {
                Error::new(FERRO_NOT_SUPPORTED, format!("the type {} has no default constructor", type_.name()))
            })?;
            insert(object)
        })();
        created.unwrap_or_else(|error: Error| {
            error.record();
            0
        })
    })
}

/// Counts one more reference to `object`, which one more [`ferro_release`] gives back. UI thread
/// only.
#[no_mangle]
pub extern "C" fn ferro_retain(object: FerroHandle) -> FerroStatus {
    status(|| {
        thread::check()?;
        retain(object)
    })
}

/// Gives back one reference to `object`. When the last one is given back the handle is no longer
/// valid; the object itself lives on while the framework holds it (a child in a panel, an open
/// window). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_release(object: FerroHandle) -> FerroStatus {
    status(|| {
        thread::check()?;
        release(object)
    })
}

/// The type ID of the class of `object` (as [`ferro_type_id`](crate::ferro_type_id) gives it), or
/// a negative status. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_type_of(object: FerroHandle) -> i64 {
    crate::error::status_or_value(|| {
        thread::check()?;
        let object = get(object)?;
        crate::ids::intern_type(object.get_type())
            .ok_or_else(|| Error::new(FERRO_NOT_FOUND, "the type of the object has no ID"))
    })
}

/// The object of `handle`, for a Rust host of the ABI (a launcher that hosts another language,
/// the benchmark of the crate): `None` for a handle that is not valid, or off the UI thread.
pub fn object_of(handle: FerroHandle) -> Option<Ref<FerroObject>> {
    thread::check().ok()?;
    get(handle).ok()
}

/// The handle an object has, without counting a reference: none where nobody outside holds it. UI thread
/// only.
pub fn known_handle(object: &FerroObject) -> Option<FerroHandle> {
    find(object)
}

/// The handle of `object` with one more reference counted, for a Rust host of the ABI: what
/// [`ferro_create`] would have returned for it. `None` off the UI thread.
pub fn handle_of(object: Ref<FerroObject>) -> Option<FerroHandle> {
    insert(object).ok()
}

#[cfg(test)]
mod tests {
    use super::{lines, LINE};

    /// Each byte of an object is in a line that is fetched, and no line is asked for twice.
    #[test]
    fn each_line_of_an_object_is_fetched_once() {
        for (from, size) in [(LINE, LINE), (LINE + 8, 1), (3 * LINE - 8, 16), (5 * LINE + 64, 1016), (6 * LINE - 16, 2 * LINE + 32)] {
            let mut wanted: Vec<usize> = (from..from + size).map(|at| at / LINE * LINE).collect();
            wanted.dedup();
            assert_eq!(lines(from..from + size).collect::<Vec<_>>(), wanted, "{size} bytes at {from}");
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_line_is_as_long_as_the_system_says() {
        extern "C" {
            fn sysctlbyname(name: *const std::ffi::c_char, value: *mut usize, size: *mut usize, new: *const u8, new_size: usize) -> i32;
        }
        let (mut line, mut size) = (0_usize, std::mem::size_of::<usize>());
        // SAFETY: the name ends with a zero, and there is room for the value, a number of 64 bits.
        assert_eq!(unsafe { sysctlbyname(c"hw.cachelinesize".as_ptr(), &mut line, &mut size, std::ptr::null(), 0) }, 0);
        assert_eq!(LINE, line);
    }
}
