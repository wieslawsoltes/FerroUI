//! Compact inline property storage and page-chunked payload arena (`CompactValueStore`).
//!
//! Replaces per-property `Rc<EffectiveValue<T>>` heap allocations with up to [`INLINE_SLOTS`]
//! Structure-of-Arrays inline entries (`inline_ids`, `inline_meta`, `inline_payloads`) stored
//! directly inside [`ValueStore`](super::ValueStore) in the same 96-byte budget (144 B total).
//! Values up to 8 bytes (`f64`, `bool`, `u32`, `Color`, `EnumValue`, `FontFamilyId`, `Option<Ref<T>>`)
//! sit inline inside the 8-byte payload word; larger values up to 128 bytes (`Thickness`, `Rect`,
//! `CornerRadius`, `Option<Rc<dyn IBrush>>`, `String`, `Matrix`) spill into a thread-local
//! page-chunked [`PropertyPayloadArena`] whose stable direct pointer sits in the payload word
//! (zero TLS lookup on reads, comparisons, borrows, or in-place updates).

use super::effective_value::{box_stored, cast_effective_value, notify_changed, with_values, EffectiveValueDyn};
use super::IValueEntry;
use crate::data::BindingPriority;
use crate::ferro_property::value_equals;
use crate::utilities::rest_after_burst;
use crate::{BoxedValue, FerroObject, FerroProperty, StyledValue};
use std::any::Any;
use std::cell::Cell;
use std::mem::{align_of, size_of};
use std::ptr;
use std::rc::Rc;

/// Number of inline property slots embedded directly in each `ValueStore` (SoA: 8 × (2+2+8) = 96 B).
pub(crate) const INLINE_SLOTS: usize = 8;

/// Maximum storage size (bytes) eligible for `PropertyPayloadArena` slab storage.
pub(crate) const MAX_ARENA_VALUE_BYTES: usize = 128;

// --- Compact 16-bit SoA slot metadata (`ValueStore::inline_meta`) ------------------------------
//   bits  0..10 : 1-based `vtable_idx` (1..=1023)
//   bit  10     : `META_NEEDS_DROP` (`std::mem::needs_drop::<S>()`)
//   bit  11     : `META_IN_ARENA` (payload word is a direct pointer into `PropertyPayloadArena`)
//   bit  12     : `META_INHERITS` (`property.inherits()`)
//   bits 13..16 : `with_value` active borrow count (0..=7)
pub(crate) const META_VTABLE_MASK: u16 = 0x03FF;
pub(crate) const META_NEEDS_DROP: u16 = 0x0400;
pub(crate) const META_IN_ARENA: u16 = 0x0800;
pub(crate) const META_INHERITS: u16 = 0x1000;
pub(crate) const META_BORROW_SHIFT: u32 = 13;
pub(crate) const META_BORROW_MAX: u16 = 7;

#[inline(always)]
pub(crate) const fn meta_vtable_idx(meta: u16) -> u16 {
    meta & META_VTABLE_MASK
}

#[inline(always)]
pub(crate) const fn meta_needs_drop(meta: u16) -> bool {
    (meta & META_NEEDS_DROP) != 0
}

#[inline(always)]
pub(crate) const fn meta_is_in_arena(meta: u16) -> bool {
    (meta & META_IN_ARENA) != 0
}

#[inline(always)]
pub(crate) const fn meta_inherits(meta: u16) -> bool {
    (meta & META_INHERITS) != 0
}

#[inline(always)]
pub(crate) const fn meta_borrow_count(meta: u16) -> u16 {
    meta >> META_BORROW_SHIFT
}

#[inline(always)]
pub(crate) const fn meta_with_borrow_count(meta: u16, count: u16) -> u16 {
    (meta & !(META_BORROW_MAX << META_BORROW_SHIFT)) | (count << META_BORROW_SHIFT)
}

#[inline(always)]
pub(crate) const fn pack_meta(vtable_idx: u16, needs_drop: bool, in_arena: bool, inherits: bool) -> u16 {
    debug_assert!(vtable_idx <= META_VTABLE_MASK);
    let mut meta = vtable_idx & META_VTABLE_MASK;
    if needs_drop {
        meta |= META_NEEDS_DROP;
    }
    if in_arena {
        meta |= META_IN_ARENA;
    }
    if inherits {
        meta |= META_INHERITS;
    }
    meta
}

/// Bitmask flags packed in the upper byte of `InlinePropertySlot::flags_and_priority`.
pub(crate) const FLAG_IN_ARENA: u16 = 0x0100;
pub(crate) const FLAG_INHERITS: u16 = 0x0200;
pub(crate) const FLAG_OVERRIDDEN_CURRENT: u16 = 0x0400;
pub(crate) const FLAG_OCCUPIED: u16 = 0x0800;

/// Bit mask for the `BindingPriority` stored in the low byte of `flags_and_priority`.
const PRIORITY_MASK: u16 = 0x00FF;

/// A 16-byte compact property slot transfer struct holding either an inline value (`<= 8` bytes,
/// align `<= 8`) or a direct 8-byte pointer into [`PropertyPayloadArena`]. Used by type-erased
/// vtable hooks (`drop_slot`, `promote`, `boxed_value`, `raise_unset`) and diagnostics.
#[repr(C, align(8))]
#[derive(Clone, Copy)]
pub(crate) struct InlinePropertySlot {
    pub(crate) property_id: u16,
    pub(crate) flags_and_priority: u16,
    pub(crate) vtable_idx: u16,
    pub(crate) reserved: u16,
    pub(crate) payload: [u8; 8],
}

const _: () = {
    assert!(size_of::<InlinePropertySlot>() == 16);
    assert!(align_of::<InlinePropertySlot>() == 8);
};

impl InlinePropertySlot {
    #[inline]
    pub(crate) const fn empty() -> Self {
        Self {
            property_id: 0,
            flags_and_priority: 0,
            vtable_idx: 0,
            reserved: 0,
            payload: [0; 8],
        }
    }

    #[inline(always)]
    pub(crate) fn from_soa(property_id: u16, meta: u16, payload_word: u64) -> Self {
        let mut flags = (priority_to_u8(BindingPriority::LocalValue) as u16) | FLAG_OCCUPIED;
        if meta_is_in_arena(meta) {
            flags |= FLAG_IN_ARENA;
        }
        if meta_inherits(meta) {
            flags |= FLAG_INHERITS;
        }
        Self {
            property_id,
            flags_and_priority: flags,
            vtable_idx: meta_vtable_idx(meta),
            reserved: meta_borrow_count(meta),
            payload: payload_word.to_ne_bytes(),
        }
    }

    #[inline]
    pub(crate) fn is_occupied(&self) -> bool {
        (self.flags_and_priority & FLAG_OCCUPIED) != 0
    }

    #[inline]
    pub(crate) fn is_in_arena(&self) -> bool {
        (self.flags_and_priority & FLAG_IN_ARENA) != 0
    }

    #[inline]
    pub(crate) fn is_overridden_current(&self) -> bool {
        (self.flags_and_priority & FLAG_OVERRIDDEN_CURRENT) != 0
    }

    #[inline]
    pub(crate) fn priority(&self) -> BindingPriority {
        priority_from_u8((self.flags_and_priority & PRIORITY_MASK) as u8)
    }

    #[inline]
    pub(crate) fn payload_word(&self) -> u64 {
        u64::from_ne_bytes(self.payload)
    }

    #[inline]
    #[cfg(test)]
    pub(crate) fn slab_handle(&self) -> PropertySlabHandle {
        debug_assert!(self.is_occupied() && self.is_in_arena());
        let raw = payload_to_ptr_mut::<u8>(self.payload_word());
        // SAFETY: every arena payload is immediately preceded by its 8-byte `PropertySlabHandle`.
        unsafe { ptr::read(raw.sub(SLAB_HEADER_BYTES) as *const PropertySlabHandle) }
    }
}

#[inline]
pub(crate) fn priority_to_u8(priority: BindingPriority) -> u8 {
    match priority {
        BindingPriority::Animation => 0,
        BindingPriority::LocalValue => 1,
        BindingPriority::StyleTrigger => 2,
        BindingPriority::Template => 3,
        BindingPriority::Style => 4,
        BindingPriority::Inherited => 5,
        BindingPriority::Unset => 6,
    }
}

#[inline]
fn priority_from_u8(raw: u8) -> BindingPriority {
    match raw {
        0 => BindingPriority::Animation,
        1 => BindingPriority::LocalValue,
        2 => BindingPriority::StyleTrigger,
        3 => BindingPriority::Template,
        4 => BindingPriority::Style,
        5 => BindingPriority::Inherited,
        _ => BindingPriority::Unset,
    }
}

/// Whether storage type `S` fits in `InlinePropertySlot` directly or via `PropertyPayloadArena`.
#[inline]
pub(crate) const fn can_store_in_compact_slot<S>() -> bool {
    align_of::<S>() <= 8 && size_of::<S>() <= MAX_ARENA_VALUE_BYTES
}

/// Whether storage type `S` fits inline in the 8-byte `payload` without touching the arena.
#[inline]
pub(crate) const fn fits_inline_payload<S>() -> bool {
    size_of::<S>() <= 8 && align_of::<S>() <= 8
}

/// Computes the 64-bit Bloom bit for a property ID (`1u64 << (id & 63)`).
#[inline(always)]
pub(crate) const fn bloom_bit(property_id: u32) -> u64 {
    1u64 << (property_id & 63)
}

#[inline(always)]
fn ptr_to_payload<T>(ptr: *mut T) -> u64 {
    ptr as usize as u64
}

#[inline(always)]
fn payload_to_ptr<T>(payload: u64) -> *const T {
    (payload as usize) as *const T
}

#[inline(always)]
fn payload_to_ptr_mut<T>(payload: u64) -> *mut T {
    (payload as usize) as *mut T
}

// --- Page-chunked PropertyPayloadArena ---------------------------------------------------------

/// 8-byte header stored immediately before every >8-byte arena payload so `take_slot_value`
/// recovers `(class_idx, global_slot)` in one load while hot reads dereference the payload
/// pointer directly with zero TLS lookup.
const SLAB_HEADER_BYTES: usize = 8;

/// Compact 8-byte handle stored in the slab header immediately preceding each arena payload.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PropertySlabHandle {
    class_idx: u32,
    global_slot: u32,
}

const _: () = {
    assert!(size_of::<PropertySlabHandle>() == SLAB_HEADER_BYTES);
    assert!(align_of::<PropertySlabHandle>() <= SLAB_HEADER_BYTES);
};

#[inline]
const fn size_class_for<S>() -> usize {
    let sz = size_of::<S>();
    if sz <= 16 {
        0
    } else if sz <= 32 {
        1
    } else if sz <= 64 {
        2
    } else {
        3
    }
}

struct SlabChunk {
    /// Heap-allocated 8-byte-aligned slab page; address stays stable while the chunk lives.
    data: Box<[u64]>,
    live_count: u32,
}

impl SlabChunk {
    fn new(chunk_bytes: usize) -> Self {
        debug_assert!(chunk_bytes % size_of::<u64>() == 0);
        let words = chunk_bytes / size_of::<u64>();
        let data = vec![0u64; words].into_boxed_slice();
        Self { data, live_count: 0 }
    }

    #[inline(always)]
    fn slot_base(&self, slot_in_chunk: usize, stride: usize) -> *mut u8 {
        let base = self.data.as_ptr() as *mut u8;
        // SAFETY: caller ensures `(slot_in_chunk + 1) * stride <= chunk_bytes`.
        unsafe { base.add(slot_in_chunk * stride) }
    }
}

struct SizeClassArena {
    /// Total bytes per slot (`SLAB_HEADER_BYTES + payload_class_bytes`), always a multiple of 8.
    stride: usize,
    /// `log2(slots_per_chunk)` so chunk & slot decomposition uses 1-cycle shift/mask.
    slot_shift: u32,
    slot_mask: usize,
    slots_per_chunk: usize,
    chunk_bytes: usize,
    chunks: Vec<SlabChunk>,
    next_bump: u32,
    free_list: Vec<u32>,
}

impl SizeClassArena {
    const fn new(payload_bytes: usize, slot_shift: u32) -> Self {
        let stride = SLAB_HEADER_BYTES + payload_bytes;
        let slots_per_chunk = 1usize << slot_shift;
        Self {
            stride,
            slot_shift,
            slot_mask: slots_per_chunk - 1,
            slots_per_chunk,
            chunk_bytes: slots_per_chunk * stride,
            chunks: Vec::new(),
            next_bump: 0,
            free_list: Vec::new(),
        }
    }

    #[inline]
    fn alloc(&mut self, class_idx: u32) -> *mut u8 {
        let global_slot = if let Some(slot) = self.free_list.pop() {
            slot
        } else {
            let slot = self.next_bump;
            let chunk_idx = (slot as usize) >> self.slot_shift;
            if chunk_idx >= self.chunks.len() {
                self.chunks.push(SlabChunk::new(self.chunk_bytes));
            }
            self.next_bump = slot.checked_add(1).expect("PropertyPayloadArena slot overflow");
            slot
        };
        let chunk_idx = (global_slot as usize) >> self.slot_shift;
        let in_chunk = (global_slot as usize) & self.slot_mask;
        let chunk = &mut self.chunks[chunk_idx];
        chunk.live_count += 1;
        let base = chunk.slot_base(in_chunk, self.stride);
        // SAFETY: `base` is 8-byte aligned and owns `stride >= SLAB_HEADER_BYTES + payload_bytes`.
        unsafe {
            ptr::write(base as *mut PropertySlabHandle, PropertySlabHandle { class_idx, global_slot });
            base.add(SLAB_HEADER_BYTES)
        }
    }

    #[inline]
    fn free(&mut self, global_slot: u32) {
        let chunk_idx = (global_slot as usize) >> self.slot_shift;
        if let Some(chunk) = self.chunks.get_mut(chunk_idx) {
            debug_assert!(chunk.live_count > 0);
            chunk.live_count -= 1;
            self.free_list.push(global_slot);
        }
    }

    /// Shrinks trailing completely-empty chunks back to the OS allocator at rest.
    fn release_trailing_empty(&mut self) -> bool {
        let mut released = false;
        while self.chunks.len() > 1 && self.chunks.last().is_some_and(|c| c.live_count == 0) {
            self.chunks.pop();
            released = true;
        }
        if released {
            let new_limit = (self.chunks.len() * self.slots_per_chunk) as u32;
            self.free_list.retain(|&slot| slot < new_limit);
            if self.next_bump > new_limit {
                self.next_bump = new_limit;
            }
            if self.free_list.is_empty() && self.free_list.capacity() > 1024 {
                self.free_list.shrink_to(256);
            }
        }
        if self.chunks.len() == 1 && self.chunks[0].live_count == 0 {
            self.next_bump = 0;
            self.free_list.clear();
            if self.free_list.capacity() > 1024 {
                self.free_list.shrink_to(256);
                released = true;
            }
        }
        released
    }
}

/// Thread-local page-chunked slab arena backing > 8-byte `ValueStore` inline payloads.
pub(crate) struct PropertyPayloadArena {
    classes: [SizeClassArena; 4],
    rest_registered: Cell<bool>,
    rest_pending: Cell<bool>,
}

impl PropertyPayloadArena {
    const fn new() -> Self {
        // Payload classes: 16 B (2048/chunk = 48 KiB), 32 B (1024/chunk = 40 KiB),
        // 64 B (512/chunk = 36 KiB), 128 B (256/chunk = 34 KiB).
        Self {
            classes: [
                SizeClassArena::new(16, 11),
                SizeClassArena::new(32, 10),
                SizeClassArena::new(64, 9),
                SizeClassArena::new(128, 8),
            ],
            rest_registered: Cell::new(false),
            rest_pending: Cell::new(false),
        }
    }

    #[inline]
    fn free(&mut self, handle: PropertySlabHandle) {
        let class_idx = handle.class_idx as usize;
        self.classes[class_idx].free(handle.global_slot);
        // Only schedule idle rest compaction when a large burst (>= 16 chunks, ~640 KiB+)
        // leaves trailing chunks completely empty — never during steady-state scrolling frames.
        if self.classes[class_idx].chunks.len() >= 16
            && !self.rest_pending.get()
            && self.classes[class_idx].chunks.last().is_some_and(|c| c.live_count == 0)
        {
            self.schedule_rest_trim();
        }
    }

    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn schedule_rest_trim(&self) {
        self.rest_pending.set(true);
        // Return `true` so the thread-global arena stays registered across future bursts.
        rest_after_burst(&self.rest_registered, || {
            || {
                let _ = PROPERTY_PAYLOAD_ARENA.try_with(|arena| {
                    // SAFETY: leaf idle trim; does not re-enter `PROPERTY_PAYLOAD_ARENA`.
                    let arena = unsafe { &mut *arena.get() };
                    arena.rest_pending.set(false);
                    for class in &mut arena.classes {
                        class.release_trailing_empty();
                    }
                });
                true
            }
        });
    }
}

crate::ferro_thread_local! {
    static PROPERTY_PAYLOAD_ARENA: std::cell::UnsafeCell<PropertyPayloadArena> =
        const { std::cell::UnsafeCell::new(PropertyPayloadArena::new()) };
}

/// A free slab of a size class. A function of its own: the writes of all larger values make one, whatever their type.
#[inline(never)]
fn new_slab(class_idx: usize) -> *mut u8 {
    PROPERTY_PAYLOAD_ARENA.with(|arena| {
        // SAFETY: leaf allocation on current thread; never invokes user code.
        unsafe { (&mut *arena.get()).classes[class_idx].alloc(class_idx as u32) }
    })
}

/// Gives back the slab at `raw`; `false` where the arena of the thread is gone, and the slab with it. What is in the slab stays there until the
/// next write or the idle job, so the caller takes its value out right after.
///
/// # Safety
/// `raw` is a slab of the arena of this thread that nobody else gives back.
#[inline(never)]
unsafe fn free_slab(raw: *mut u8) -> bool {
    PROPERTY_PAYLOAD_ARENA
        .try_with(|arena| {
            // SAFETY: the arena is alive, and its handle is before every slab.
            unsafe {
                let handle = ptr::read(raw.sub(SLAB_HEADER_BYTES) as *const PropertySlabHandle);
                (&mut *arena.get()).free(handle);
            }
        })
        .is_ok()
}

// --- Direct SoA hot-path operations (zero TLS on read, compare, borrow, or overwrite) ----------

/// Encodes `value` into `(meta, payload_word)` for direct SoA storage in `ValueStore`,
/// allocating a stable slab slot in [`PropertyPayloadArena`] only when `size_of::<S>() > 8`.
#[inline]
pub(crate) unsafe fn write_soa_value<S: StyledValue>(property: &'static FerroProperty, value: S) -> (u16, u64) {
    let vtable_idx = vtable_index_for::<S>(property);
    let in_arena = !fits_inline_payload::<S>();
    let payload = if !in_arena {
        let mut word = 0u64;
        // SAFETY: `word` is 8-byte aligned and `size_of::<S>() <= 8`.
        unsafe { ptr::write((&mut word) as *mut u64 as *mut S, value) };
        word
    } else {
        let dst = new_slab(size_class_for::<S>()) as *mut S;
        // SAFETY: `dst` is 8-byte aligned and owns capacity `>= size_of::<S>()`.
        unsafe { ptr::write(dst, value) };
        ptr_to_payload(dst)
    };
    (pack_meta(vtable_idx, std::mem::needs_drop::<S>(), in_arena, property.inherits()), payload)
}

/// The meta word of a slot with a value of the storage type `S`, for values that lie in the payload word itself and
/// have nothing to drop.
#[cfg(feature = "language-binding")]
pub(crate) fn word_meta<S: StyledValue>(property: &'static FerroProperty) -> Option<u16> {
    (fits_inline_payload::<S>() && !std::mem::needs_drop::<S>())
        .then(|| pack_meta(vtable_index_for::<S>(property), false, false, property.inherits()))
}

/// Frees every `!needs_drop` arena-backed inline slot in a single `PROPERTY_PAYLOAD_ARENA` lookup
/// during `ValueStore::drop`, avoiding per-slot indirect vtable calls and repeated TLS access.
#[inline]
pub(crate) unsafe fn free_soa_arena_pod_slots(metas: &[u16; INLINE_SLOTS], payloads: &[u64; INLINE_SLOTS], len: usize) {
    let _ = PROPERTY_PAYLOAD_ARENA.try_with(|arena| {
        // SAFETY: leaf free of `!needs_drop` slots; runs zero user `Drop` code.
        let arena = unsafe { &mut *arena.get() };
        for i in 0..len {
            let meta = unsafe { *metas.get_unchecked(i) };
            if meta_is_in_arena(meta) && !meta_needs_drop(meta) {
                let raw = payload_to_ptr_mut::<u8>(unsafe { *payloads.get_unchecked(i) });
                let handle = unsafe { ptr::read(raw.sub(SLAB_HEADER_BYTES) as *const PropertySlabHandle) };
                arena.free(handle);
            }
        }
    });
}

/// Replaces an existing occupied SoA slot's value of type `S`, returning the previous value.
/// Performs zero TLS lookups and zero slab allocations/frees.
#[inline(always)]
pub(crate) unsafe fn replace_soa_value<S: StyledValue>(payload: &mut u64, value: S) -> S {
    if fits_inline_payload::<S>() {
        // SAFETY: `payload` is 8-byte aligned and holds an initialized `S`.
        let previous = unsafe { ptr::read(payload as *const u64 as *const S) };
        *payload = 0;
        unsafe { ptr::write(payload as *mut u64 as *mut S, value) };
        previous
    } else {
        let dst = payload_to_ptr_mut::<S>(*payload);
        // SAFETY: `dst` points to a live, initialized `S` in a stable heap chunk.
        unsafe { ptr::replace(dst, value) }
    }
}

/// Returns a direct raw pointer to the live `S` stored in `PropertyPayloadArena`.
/// Performs zero TLS lookups.
#[inline(always)]
pub(crate) const fn soa_arena_ptr<S: StyledValue>(payload: u64) -> *const S {
    (payload as usize) as *const S
}

/// Copies a `!needs_drop` value of type `S` (`size_of::<S>() <= 8`) out of `payload`.
#[inline(always)]
pub(crate) unsafe fn read_soa_pod<S: StyledValue>(payload: u64) -> S {
    debug_assert!(fits_inline_payload::<S>() && !std::mem::needs_drop::<S>());
    // SAFETY: `payload` is 8-byte aligned and holds an initialized POD `S` (`!needs_drop`).
    unsafe { ptr::read((&payload) as *const u64 as *const S) }
}

/// Reads and clones the value of type `S` out of an occupied SoA payload word.
/// Performs zero TLS lookups even for >8-byte arena-backed values.
#[inline(always)]
pub(crate) unsafe fn clone_soa_value<S: StyledValue>(payload: u64) -> S {
    if fits_inline_payload::<S>() {
        // SAFETY: `payload` is 8-byte aligned and holds an initialized `S`.
        unsafe { (&*((&payload) as *const u64 as *const S)).clone() }
    } else {
        let src = payload_to_ptr::<S>(payload);
        // SAFETY: `src` points to a live, initialized `S` in a stable heap chunk.
        unsafe { (&*src).clone() }
    }
}

/// Compares an occupied SoA slot's current value against `candidate` using [`value_equals`].
/// Performs zero TLS lookups even for >8-byte arena-backed values.
#[inline(always)]
pub(crate) unsafe fn soa_value_equals<S: StyledValue>(payload: u64, candidate: &S) -> bool {
    if fits_inline_payload::<S>() {
        // SAFETY: `payload` is 8-byte aligned and holds an initialized `S`.
        let existing = unsafe { &*((&payload) as *const u64 as *const S) };
        value_equals(existing, candidate)
    } else {
        let src = payload_to_ptr::<S>(payload);
        // SAFETY: `src` points to a live, initialized `S` in a stable heap chunk.
        value_equals(unsafe { &*src }, candidate)
    }
}

// --- Transfer-struct helpers for vtable hooks & unit tests -------------------------------------

/// Writes `value` into `slot`, allocating a slab entry in [`PropertyPayloadArena`] if `size_of::<S>() > 8`.
#[cfg(test)]
#[inline]
pub(crate) unsafe fn write_slot_value<S: StyledValue>(
    slot: &mut InlinePropertySlot,
    property: &'static FerroProperty,
    value: S,
    priority: BindingPriority,
) {
    let (meta, word) = unsafe { write_soa_value::<S>(property, value) };
    let mut flags = (priority_to_u8(priority) as u16) | FLAG_OCCUPIED;
    if meta_is_in_arena(meta) {
        flags |= FLAG_IN_ARENA;
    }
    if meta_inherits(meta) {
        flags |= FLAG_INHERITS;
    }
    slot.property_id = property.id() as u16;
    slot.flags_and_priority = flags;
    slot.vtable_idx = meta_vtable_idx(meta);
    slot.reserved = 0;
    slot.payload = word.to_ne_bytes();
}

/// Reads and clones the value of type `S` out of an occupied [`InlinePropertySlot`].
#[inline(always)]
pub(crate) unsafe fn clone_slot_value<S: StyledValue>(slot: &InlinePropertySlot) -> S {
    debug_assert!(slot.is_occupied());
    unsafe { clone_soa_value::<S>(slot.payload_word()) }
}

/// Takes ownership of the value of type `S` out of `slot`, releasing any arena slab entry
/// and resetting `slot` to empty.
#[inline]
pub(crate) unsafe fn take_slot_value<S: StyledValue>(slot: &mut InlinePropertySlot) -> Option<S> {
    if !slot.is_occupied() {
        return None;
    }
    let in_arena = slot.is_in_arena();
    let word = slot.payload_word();
    *slot = InlinePropertySlot::empty();
    if !in_arena {
        // SAFETY: `word` is 8-byte aligned and held an initialized `S`.
        Some(unsafe { ptr::read((&word) as *const u64 as *const S) })
    } else {
        let raw = payload_to_ptr_mut::<u8>(word);
        // Guard against TLS destructor ordering: only read while `PROPERTY_PAYLOAD_ARENA` is still alive
        // on this thread. A nested `Drop` of the value runs outside of the arena.
        // SAFETY: `raw` points to the initialized `S` owned exclusively by this slot, preceded by its
        // `PropertySlabHandle`; the bytes stay as they are until the arena is used again (`free_slab`).
        unsafe { free_slab(raw).then(|| ptr::read(raw as *const S)) }
    }
}

// --- Unified PropertyVTable & Inline Property ID Table -----------------------------------------

type EffectiveValueRef = Rc<dyn EffectiveValueDyn>;

/// Type-erased operations for an [`InlinePropertySlot`], instantiated once per `StyledValue::Storage`.
pub(crate) struct PropertyVTable {
    pub(crate) drop_slot: unsafe fn(&mut InlinePropertySlot),
    pub(crate) promote: unsafe fn(&mut InlinePropertySlot, &FerroObject, &'static FerroProperty) -> EffectiveValueRef,
    pub(crate) boxed_value: unsafe fn(&InlinePropertySlot, &'static FerroProperty) -> BoxedValue,
    pub(crate) raise_unset: unsafe fn(
        &mut InlinePropertySlot,
        &FerroObject,
        &'static FerroProperty,
        Under<'_>,
    ),
}

/// What an object has for a property without the value of an inline slot.
pub(crate) enum Under<'a> {
    Default,
    Inherited(&'a dyn EffectiveValueDyn),
    /// The value a plain setter of a style gives it.
    Style(Rc<dyn IValueEntry>, BindingPriority),
}

impl Under<'_> {
    /// Writes the value into `out`, as the store keeps it: its priority.
    #[inline(never)]
    fn write(&self, owner: &FerroObject, property: &'static FerroProperty, out: &mut dyn Any) -> BindingPriority {
        if let Self::Style(entry, priority) = self {
            entry.try_get_value(out);
            return *priority;
        }
        let ok = property.styled_codec().default_storage_value(owner, out);
        debug_assert!(ok, "styled codec default_storage_value matched storage type");
        BindingPriority::Unset
    }
}

struct SlotOps<S>(std::marker::PhantomData<S>);

impl<S: StyledValue> SlotOps<S> {
    const VTABLE: PropertyVTable = PropertyVTable {
        drop_slot: Self::drop_slot,
        promote: Self::promote,
        boxed_value: Self::boxed_value,
        raise_unset: Self::raise_unset,
    };

    unsafe fn drop_slot(slot: &mut InlinePropertySlot) {
        let _ = unsafe { take_slot_value::<S>(slot) };
    }

    unsafe fn promote(
        slot: &mut InlinePropertySlot,
        owner: &FerroObject,
        property: &'static FerroProperty,
    ) -> EffectiveValueRef {
        let priority = slot.priority();
        let overridden = slot.is_overridden_current();
        let value = ferroui_system::expected!(unsafe { take_slot_value::<S>(slot) }, "promoting an occupied inline slot");
        let effective = property.styled_codec().create_effective_value(owner);
        cast_effective_value::<S>(&*effective).initialize_from_inline(value, priority, overridden);
        effective
    }

    unsafe fn boxed_value(slot: &InlinePropertySlot, property: &'static FerroProperty) -> BoxedValue {
        let value = unsafe { clone_slot_value::<S>(slot) };
        box_stored(property, &value)
    }

    unsafe fn raise_unset(
        slot: &mut InlinePropertySlot,
        owner: &FerroObject,
        property: &'static FerroProperty,
        under: Under<'_>,
    ) {
        let Some(old_value) = (unsafe { take_slot_value::<S>(slot) }) else { return };
        let (new_value, priority) = match under {
            Under::Inherited(i) => (cast_effective_value::<S>(i).value(), BindingPriority::Inherited),
            under => {
                let mut out: Option<S> = None;
                let priority = under.write(owner, property, &mut out);
                (ferroui_system::expected!(out, "a value as the store keeps it"), priority)
            }
        };
        if !value_equals(&new_value, &old_value) {
            with_values(property, Some(&old_value), &new_value, |old, new| {
                tell_unset(owner, property, old.expect("the old value"), new, priority);
            });
        }
    }
}

/// Tells who hears of `property` and who inherits it that the value of a slot is gone.
#[inline(never)]
fn tell_unset(owner: &FerroObject, property: &'static FerroProperty, old: &dyn Any, new: &dyn Any, priority: BindingPriority) {
    owner.raise_property_changed_values(property, Some(old), new, priority, true);
    if property.inherits() {
        owner.values().on_inherited_effective_value_changed(owner, property, old, new);
    }
}

use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::Mutex;

const MAX_GLOBAL_VTABLES: usize = META_VTABLE_MASK as usize;

static GLOBAL_VTABLES: [AtomicPtr<PropertyVTable>; MAX_GLOBAL_VTABLES] =
    [const { AtomicPtr::new(ptr::null_mut()) }; MAX_GLOBAL_VTABLES];
static GLOBAL_VTABLE_COUNT: Mutex<usize> = Mutex::new(0);

crate::ferro_thread_local! {
    /// Property definitions indexed by `property_id` for O(1) lookup during `Drop`/diagnostics.
    static INLINE_PROPERTIES: std::cell::UnsafeCell<Vec<Option<&'static FerroProperty>>> =
        const { std::cell::UnsafeCell::new(Vec::new()) };
}

/// Registers (if needed) and returns the 1-based `vtable_idx` for storage type `S` and `property`.
#[inline]
pub(crate) fn vtable_index_for<S: StyledValue>(property: &'static FerroProperty) -> u16 {
    let idx = property.inline_vtable_idx();
    if idx != 0 {
        return idx;
    }
    register_vtable_slow(property, &SlotOps::<S>::VTABLE)
}

#[cold]
#[optimize(size)]
#[inline(never)]
fn register_vtable_slow(property: &'static FerroProperty, target: &'static PropertyVTable) -> u16 {
    let target_ptr = target as *const PropertyVTable as *mut PropertyVTable;
    let idx = {
        let mut count = GLOBAL_VTABLE_COUNT.lock().unwrap_or_else(|e| e.into_inner());
        let mut found = None;
        for i in 0..*count {
            if ptr::eq(GLOBAL_VTABLES[i].load(Ordering::Acquire), target_ptr) {
                found = Some((i + 1) as u16);
                break;
            }
        }
        match found {
            Some(existing) => existing,
            None => {
                assert!(*count < MAX_GLOBAL_VTABLES, "more than {MAX_GLOBAL_VTABLES} distinct StyledValue storage types");
                let slot = *count;
                GLOBAL_VTABLES[slot].store(target_ptr, Ordering::Release);
                *count = slot + 1;
                (slot + 1) as u16
            }
        }
    };
    record_inline_property(property);
    property.set_inline_vtable_idx(idx);
    idx
}

#[cold]
#[optimize(size)]
#[inline(never)]
fn record_inline_property(property: &'static FerroProperty) {
    let id = property.id() as usize;
    let _ = INLINE_PROPERTIES.try_with(|props| {
        // SAFETY: leaf access on current thread; never invokes user code.
        let props = unsafe { &mut *props.get() };
        if props.len() <= id {
            props.resize(id + 1, None);
        }
        props[id] = Some(property);
    });
}

#[inline(always)]
pub(crate) fn vtable_for(idx: u16) -> Option<&'static PropertyVTable> {
    if idx == 0 || (idx as usize) > MAX_GLOBAL_VTABLES {
        return None;
    }
    let p = GLOBAL_VTABLES[(idx - 1) as usize].load(Ordering::Acquire);
    // SAFETY: entries in `GLOBAL_VTABLES` are only ever populated with `&'static PropertyVTable`.
    unsafe { p.as_ref() }
}

#[inline(always)]
pub(crate) fn inline_property_by_id(id: u16) -> Option<&'static FerroProperty> {
    INLINE_PROPERTIES
        .try_with(|props| unsafe { (&*props.get()).get(id as usize).copied().flatten() })
        .ok()
        .flatten()
}

/// Raises local property change notifications for an inline slot update, matching
/// [`EffectiveValue::notify_value_changed`](super::effective_value::EffectiveValue) order and reentrancy semantics.
#[inline(always)]
pub(crate) fn notify_inline_value_changed<S: StyledValue>(
    owner: &FerroObject,
    property: &'static FerroProperty,
    old_value: &S,
    new_value: &S,
    priority: BindingPriority,
) {
    if S::SHARED_STORAGE {
        return notify_shared_value_changed(owner, property, old_value, new_value, priority);
    }
    notify_changed(owner, property, &Cell::new(priority), old_value, new_value, &mut |emit| {
        // Re-read current value in case a handler mutated it synchronously.
        emit(&owner.values().read_stored_value_for_notify::<S>(property, new_value));
    });
}

/// [`notify_inline_value_changed`] for a storage type that more than one value type has.
#[inline(never)]
fn notify_shared_value_changed<S: StyledValue>(
    owner: &FerroObject,
    property: &'static FerroProperty,
    old_value: &S,
    new_value: &S,
    priority: BindingPriority,
) {
    let notifying = property.notifying();
    if let Some(notifying) = notifying {
        notifying(owner, true);
    }
    if owner.is_change_unheard(property) {
        #[cfg(feature = "language-binding")]
        if property.inherits() {
            crate::property_store::inherited_value_changes();
        }
        crate::perf_count!(PropertyChangesRaised);
        crate::perf_count!(PropertyChangesEffective);
    } else {
        with_values(property, Some(old_value), new_value, |old, new| {
            owner.raise_property_changed_values(property, old, new, priority, true);
        });
    }
    if property.inherits() {
        // Re-read current value in case a handler mutated it synchronously.
        let current = owner.values().read_stored_value_for_notify::<S>(property, new_value);
        with_values(property, Some(old_value), &current, |old, new| {
            owner.values().on_inherited_effective_value_changed(owner, property, old.expect("the old value"), new);
        });
    }
    if let Some(notifying) = notifying {
        notifying(owner, false);
    }
}

#[cfg(test)]
#[path = "compact_store_tests.rs"]
mod tests;

