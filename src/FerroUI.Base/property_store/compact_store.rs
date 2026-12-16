//! Compact inline property storage and page-chunked payload arena (`CompactValueStore`).
//!
//! Replaces per-property `Rc<EffectiveValue<T>>` heap allocations with up to [`INLINE_SLOTS`]
//! 16-byte [`InlinePropertySlot`] entries stored directly inside [`ValueStore`](super::ValueStore).
//! Values up to 8 bytes (`f64`, `bool`, `u32`, `Color`, `EnumValue`, `FontFamilyId`, small handles)
//! sit inline inside `payload`; larger values up to 128 bytes (`Thickness`, `Rect`, `CornerRadius`,
//! `Rc<dyn IBrush>`, `String`, `Matrix`) spill into a thread-local page-chunked
//! [`PropertyPayloadArena`] indexed by compact 8-byte slab handles.

use super::effective_value::{box_stored, cast_effective_value, with_values, EffectiveValueDyn};
use crate::data::BindingPriority;
use crate::ferro_property::value_equals;
use crate::utilities::rest_after_burst;
use crate::{BoxedValue, FerroObject, FerroProperty, StyledValue};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::mem::{align_of, size_of};
use std::ptr;
use std::rc::Rc;

/// Number of inline property slots embedded directly in each `ValueStore`.
pub(crate) const INLINE_SLOTS: usize = 6;

/// Maximum storage size (bytes) eligible for `PropertyPayloadArena` slab storage.
pub(crate) const MAX_ARENA_VALUE_BYTES: usize = 128;

/// Bitmask flags packed in the upper byte of `InlinePropertySlot::flags_and_priority`.
pub(crate) const FLAG_IN_ARENA: u16 = 0x0100;
pub(crate) const FLAG_INHERITS: u16 = 0x0200;
pub(crate) const FLAG_OVERRIDDEN_CURRENT: u16 = 0x0400;
pub(crate) const FLAG_OCCUPIED: u16 = 0x0800;

/// Bit mask for the `BindingPriority` stored in the low byte of `flags_and_priority`.
const PRIORITY_MASK: u16 = 0x00FF;

/// A 16-byte compact property slot holding either an inline value (`<= 8` bytes, align `<= 8`)
/// or an 8-byte slab handle into [`PropertyPayloadArena`].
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

    #[inline]
    pub(crate) fn is_occupied(&self) -> bool {
        (self.flags_and_priority & FLAG_OCCUPIED) != 0
    }

    #[inline]
    pub(crate) fn is_in_arena(&self) -> bool {
        (self.flags_and_priority & FLAG_IN_ARENA) != 0
    }

    #[inline]
    pub(crate) fn inherits(&self) -> bool {
        (self.flags_and_priority & FLAG_INHERITS) != 0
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
    pub(crate) fn slab_handle(&self) -> PropertySlabHandle {
        PropertySlabHandle::from_bytes(self.payload)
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

// --- Page-chunked PropertyPayloadArena ---------------------------------------------------------

/// Four 8-byte-aligned slab size classes covering 16 B, 32 B, 64 B, and 128 B values.
const CLASS_SIZES: [usize; 4] = [16, 32, 64, 128];
const CHUNK_BYTES: usize = 64 * 1024;
const CHUNK_WORDS: usize = CHUNK_BYTES / size_of::<u64>();

/// Compact 8-byte handle referencing one slot inside [`PropertyPayloadArena`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PropertySlabHandle {
    class_idx: u32,
    global_slot: u32,
}

impl PropertySlabHandle {
    #[inline]
    fn to_bytes(self) -> [u8; 8] {
        let mut out = [0u8; 8];
        out[0..4].copy_from_slice(&self.class_idx.to_le_bytes());
        out[4..8].copy_from_slice(&self.global_slot.to_le_bytes());
        out
    }

    #[inline]
    fn from_bytes(bytes: [u8; 8]) -> Self {
        let class_idx = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        let global_slot = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        Self { class_idx, global_slot }
    }
}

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
    /// Heap-allocated 8-byte-aligned 64 KiB page; address stays stable while the chunk lives.
    data: Box<[u64; CHUNK_WORDS]>,
    live_count: u32,
}

impl SlabChunk {
    fn new() -> Self {
        // Allocate directly on the heap via `vec![0u64; CHUNK_WORDS]` to avoid 64 KiB stack frame.
        let v = vec![0u64; CHUNK_WORDS].into_boxed_slice();
        // SAFETY: `v` has length exactly `CHUNK_WORDS`.
        let data = unsafe { Box::from_raw(Box::into_raw(v) as *mut [u64; CHUNK_WORDS]) };
        Self { data, live_count: 0 }
    }

    #[inline]
    fn slot_ptr(&self, slot_in_chunk: usize, slot_bytes: usize) -> *mut u8 {
        let base = self.data.as_ptr() as *mut u8;
        // SAFETY: caller ensures `slot_in_chunk * slot_bytes + slot_bytes <= CHUNK_BYTES`.
        unsafe { base.add(slot_in_chunk * slot_bytes) }
    }
}

struct SizeClassArena {
    slot_bytes: usize,
    slots_per_chunk: usize,
    chunks: Vec<SlabChunk>,
    next_bump: u32,
    free_list: Vec<u32>,
}

impl SizeClassArena {
    fn new(slot_bytes: usize) -> Self {
        Self {
            slot_bytes,
            slots_per_chunk: CHUNK_BYTES / slot_bytes,
            chunks: Vec::new(),
            next_bump: 0,
            free_list: Vec::new(),
        }
    }

    #[inline]
    fn alloc(&mut self) -> (u32, *mut u8) {
        let global_slot = if let Some(slot) = self.free_list.pop() {
            slot
        } else {
            let slot = self.next_bump;
            let chunk_idx = (slot as usize) / self.slots_per_chunk;
            if chunk_idx >= self.chunks.len() {
                self.chunks.push(SlabChunk::new());
            }
            self.next_bump = slot.checked_add(1).expect("PropertyPayloadArena slot overflow");
            slot
        };
        let chunk_idx = (global_slot as usize) / self.slots_per_chunk;
        let in_chunk = (global_slot as usize) % self.slots_per_chunk;
        let chunk = &mut self.chunks[chunk_idx];
        chunk.live_count += 1;
        let ptr = chunk.slot_ptr(in_chunk, self.slot_bytes);
        (global_slot, ptr)
    }

    #[inline]
    fn ptr(&self, global_slot: u32) -> *mut u8 {
        let chunk_idx = (global_slot as usize) / self.slots_per_chunk;
        let in_chunk = (global_slot as usize) % self.slots_per_chunk;
        self.chunks[chunk_idx].slot_ptr(in_chunk, self.slot_bytes)
    }

    #[inline]
    fn free(&mut self, global_slot: u32) {
        let chunk_idx = (global_slot as usize) / self.slots_per_chunk;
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

/// Thread-local page-chunked slab arena backing > 8-byte `InlinePropertySlot` payloads.
pub(crate) struct PropertyPayloadArena {
    classes: [SizeClassArena; 4],
    rest_registered: Cell<bool>,
}

impl PropertyPayloadArena {
    fn new() -> Self {
        Self {
            classes: [
                SizeClassArena::new(CLASS_SIZES[0]),
                SizeClassArena::new(CLASS_SIZES[1]),
                SizeClassArena::new(CLASS_SIZES[2]),
                SizeClassArena::new(CLASS_SIZES[3]),
            ],
            rest_registered: Cell::new(false),
        }
    }

    #[inline]
    fn alloc<S>(&mut self) -> (PropertySlabHandle, *mut S) {
        let class_idx = size_class_for::<S>();
        let (global_slot, raw) = self.classes[class_idx].alloc();
        (PropertySlabHandle { class_idx: class_idx as u32, global_slot }, raw as *mut S)
    }

    #[inline]
    fn ptr<S>(&self, handle: PropertySlabHandle) -> *mut S {
        self.classes[handle.class_idx as usize].ptr(handle.global_slot) as *mut S
    }

    #[inline]
    fn free(&mut self, handle: PropertySlabHandle) {
        let class_idx = handle.class_idx as usize;
        self.classes[class_idx].free(handle.global_slot);
        if self.classes[class_idx].chunks.len() > 1 && self.classes[class_idx].chunks.last().is_some_and(|c| c.live_count == 0) {
            self.schedule_rest_trim();
        }
    }

    #[cold]
    #[inline(never)]
    fn schedule_rest_trim(&self) {
        rest_after_burst(&self.rest_registered, || {
            || {
                PROPERTY_PAYLOAD_ARENA
                    .try_with(|arena| {
                        let mut arena = arena.borrow_mut();
                        let mut any = false;
                        for class in &mut arena.classes {
                            if class.release_trailing_empty() {
                                any = true;
                            }
                        }
                        any
                    })
                    .unwrap_or(false)
            }
        });
    }
}

crate::ferro_thread_local! {
    static PROPERTY_PAYLOAD_ARENA: RefCell<PropertyPayloadArena> = RefCell::new(PropertyPayloadArena::new());
}

/// Writes `value` into `slot`, allocating a slab entry in [`PropertyPayloadArena`] if `size_of::<S>() > 8`.
#[inline]
pub(crate) unsafe fn write_slot_value<S: StyledValue>(
    slot: &mut InlinePropertySlot,
    property: &'static FerroProperty,
    value: S,
    priority: BindingPriority,
) {
    let vtable_idx = vtable_index_for::<S>(property);
    let mut flags = (priority_to_u8(priority) as u16) | FLAG_OCCUPIED;
    if property.inherits() {
        flags |= FLAG_INHERITS;
    }
    if fits_inline_payload::<S>() {
        slot.payload = [0; 8];
        // SAFETY: `payload` is 8-byte aligned and `size_of::<S>() <= 8`.
        unsafe { ptr::write(slot.payload.as_mut_ptr() as *mut S, value) };
    } else {
        flags |= FLAG_IN_ARENA;
        let (handle, dst) = PROPERTY_PAYLOAD_ARENA.with(|arena| arena.borrow_mut().alloc::<S>());
        // SAFETY: `dst` is 8-byte aligned and has capacity `>= size_of::<S>()`.
        unsafe { ptr::write(dst, value) };
        slot.payload = handle.to_bytes();
    }
    slot.property_id = property.id() as u16;
    slot.flags_and_priority = flags;
    slot.vtable_idx = vtable_idx;
    slot.reserved = 0;
}

/// Replaces an existing occupied slot's value of type `S`, returning the previous value.
/// Does not allocate or free slab memory when the slot already lives in the arena.
#[inline]
pub(crate) unsafe fn replace_slot_value<S: StyledValue>(slot: &mut InlinePropertySlot, value: S) -> S {
    debug_assert!(slot.is_occupied());
    if fits_inline_payload::<S>() {
        // SAFETY: `slot.payload` holds an initialized `S`.
        let previous = unsafe { ptr::read(slot.payload.as_ptr() as *const S) };
        slot.payload = [0; 8];
        unsafe { ptr::write(slot.payload.as_mut_ptr() as *mut S, value) };
        previous
    } else {
        debug_assert!(slot.is_in_arena());
        let handle = slot.slab_handle();
        let dst = PROPERTY_PAYLOAD_ARENA.with(|arena| arena.borrow().ptr::<S>(handle));
        // SAFETY: `dst` points to a live, initialized `S` in a stable heap chunk.
        unsafe { ptr::replace(dst, value) }
    }
}

/// Returns a raw pointer to the live `S` stored in `PropertyPayloadArena` for `slot`.
///
/// The pointer remains valid across mutations to other slots because arena chunks are
/// heap-allocated boxes whose addresses never move while live.
#[inline]
pub(crate) unsafe fn slot_arena_ptr<S: StyledValue>(slot: &InlinePropertySlot) -> *const S {
    debug_assert!(slot.is_occupied() && slot.is_in_arena());
    let handle = slot.slab_handle();
    PROPERTY_PAYLOAD_ARENA.with(|arena| arena.borrow().ptr::<S>(handle) as *const S)
}

/// Copies a `!needs_drop` value of type `S` (`size_of::<S>() <= 8`) out of `slot.payload`.
#[inline]
pub(crate) unsafe fn read_inline_pod<S: StyledValue>(slot: &InlinePropertySlot) -> S {
    debug_assert!(slot.is_occupied() && !slot.is_in_arena() && fits_inline_payload::<S>() && !std::mem::needs_drop::<S>());
    // SAFETY: `slot.payload` holds an initialized POD `S` (`!needs_drop`).
    unsafe { ptr::read(slot.payload.as_ptr() as *const S) }
}

/// Reads and clones the value of type `S` out of an occupied slot.
#[inline]
pub(crate) unsafe fn clone_slot_value<S: StyledValue>(slot: &InlinePropertySlot) -> S {
    debug_assert!(slot.is_occupied());
    if fits_inline_payload::<S>() {
        // SAFETY: `slot.payload` holds an initialized `S`.
        unsafe { (&*(slot.payload.as_ptr() as *const S)).clone() }
    } else {
        debug_assert!(slot.is_in_arena());
        let handle = slot.slab_handle();
        let src = PROPERTY_PAYLOAD_ARENA.with(|arena| arena.borrow().ptr::<S>(handle));
        // SAFETY: `src` points to a live, initialized `S` in a stable heap chunk;
        // the `RefCell` borrow on `PROPERTY_PAYLOAD_ARENA` is already released before `clone()`.
        unsafe { (&*src).clone() }
    }
}

/// Compares an occupied slot's current value against `candidate` using [`value_equals`].
#[inline]
pub(crate) unsafe fn slot_value_equals<S: StyledValue>(slot: &InlinePropertySlot, candidate: &S) -> bool {
    debug_assert!(slot.is_occupied());
    if fits_inline_payload::<S>() {
        // SAFETY: `slot.payload` holds an initialized `S`.
        let existing = unsafe { &*(slot.payload.as_ptr() as *const S) };
        value_equals(existing, candidate)
    } else {
        debug_assert!(slot.is_in_arena());
        let handle = slot.slab_handle();
        let src = PROPERTY_PAYLOAD_ARENA.with(|arena| arena.borrow().ptr::<S>(handle));
        // SAFETY: `src` points to a live, initialized `S` in a stable heap chunk;
        // the `RefCell` borrow is released before `value_equals`.
        value_equals(unsafe { &*src }, candidate)
    }
}

/// Takes ownership of the value of type `S` out of `slot`, releasing any arena slab entry
/// and resetting `slot` to empty.
#[inline]
pub(crate) unsafe fn take_slot_value<S: StyledValue>(slot: &mut InlinePropertySlot) -> Option<S> {
    if !slot.is_occupied() {
        return None;
    }
    let in_arena = slot.is_in_arena();
    let payload = slot.payload;
    *slot = InlinePropertySlot::empty();
    if !in_arena {
        // SAFETY: `payload` held an initialized `S`.
        Some(unsafe { ptr::read(payload.as_ptr() as *const S) })
    } else {
        let handle = PropertySlabHandle::from_bytes(payload);
        // During thread teardown TLS may already be destroyed; skip cleanly rather than panicking.
        let src = PROPERTY_PAYLOAD_ARENA
            .try_with(|arena| arena.borrow().ptr::<S>(handle))
            .ok()?;
        // SAFETY: `src` points to the initialized `S` owned exclusively by this slot.
        let value = unsafe { ptr::read(src) };
        let _ = PROPERTY_PAYLOAD_ARENA.try_with(|arena| arena.borrow_mut().free(handle));
        Some(value)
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
        Option<&dyn EffectiveValueDyn>,
    ),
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
        let value = unsafe { take_slot_value::<S>(slot) }.expect("promoting an occupied inline slot");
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
        inherited: Option<&dyn EffectiveValueDyn>,
    ) {
        let Some(old_value) = (unsafe { take_slot_value::<S>(slot) }) else { return };
        let (new_value, priority) = match inherited {
            Some(i) => (cast_effective_value::<S>(i).value(), BindingPriority::Inherited),
            None => {
                let mut out: Option<S> = None;
                let ok = property.styled_codec().default_storage_value(owner, &mut out);
                debug_assert!(ok, "styled codec default_storage_value matched storage type");
                (out.expect("styled codec populated default storage value"), BindingPriority::Unset)
            }
        };
        if !value_equals(&new_value, &old_value) {
            with_values(property, Some(&old_value), &new_value, |old, new| {
                let old = old.expect("the old value");
                owner.raise_property_changed_values(property, Some(old), new, priority, true);
                if property.inherits() {
                    owner.values().on_inherited_effective_value_changed(owner, property, old, new);
                }
            });
        }
    }
}

crate::ferro_thread_local! {
    /// Registered per-storage-type vtables (1-based index; 0 means unregistered).
    static PROPERTY_VTABLES: RefCell<Vec<&'static PropertyVTable>> = const { RefCell::new(Vec::new()) };
    /// Property definitions indexed by `property_id` for O(1) lookup during `Drop`/diagnostics.
    static INLINE_PROPERTIES: RefCell<Vec<Option<&'static FerroProperty>>> = const { RefCell::new(Vec::new()) };
}

/// Registers (if needed) and returns the 1-based `vtable_idx` for storage type `S` and `property`.
#[inline]
pub(crate) fn vtable_index_for<S: StyledValue>(property: &'static FerroProperty) -> u16 {
    let idx = property.inline_vtable_idx();
    if idx != 0 {
        return idx;
    }
    register_vtable_slow::<S>(property)
}

#[cold]
#[inline(never)]
fn register_vtable_slow<S: StyledValue>(property: &'static FerroProperty) -> u16 {
    let target: &'static PropertyVTable = &SlotOps::<S>::VTABLE;
    let idx = PROPERTY_VTABLES.with(|vtables| {
        let mut vtables = vtables.borrow_mut();
        if let Some(pos) = vtables.iter().position(|&v| ptr::eq(v, target)) {
            (pos + 1) as u16
        } else {
            vtables.push(target);
            u16::try_from(vtables.len()).expect("more than 65,535 distinct StyledValue storage types")
        }
    });
    property.set_inline_vtable_idx(idx);
    record_inline_property(property);
    idx
}

#[cold]
#[inline(never)]
fn record_inline_property(property: &'static FerroProperty) {
    let id = property.id() as usize;
    let _ = INLINE_PROPERTIES.try_with(|props| {
        let mut props = props.borrow_mut();
        if props.len() <= id {
            props.resize(id + 1, None);
        }
        props[id] = Some(property);
    });
}

#[inline]
pub(crate) fn vtable_for(idx: u16) -> Option<&'static PropertyVTable> {
    if idx == 0 {
        return None;
    }
    PROPERTY_VTABLES
        .try_with(|vtables| vtables.borrow().get((idx - 1) as usize).copied())
        .ok()
        .flatten()
}

#[inline]
pub(crate) fn inline_property_by_id(id: u16) -> Option<&'static FerroProperty> {
    INLINE_PROPERTIES
        .try_with(|props| props.borrow().get(id as usize).copied().flatten())
        .ok()
        .flatten()
}

/// Raises local property change notifications for an inline slot update, matching
/// [`EffectiveValue::notify_value_changed`] order and reentrancy semantics.
#[inline(never)]
pub(crate) fn notify_inline_value_changed<S: StyledValue>(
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
    if S::SHARED_STORAGE {
        with_values(property, Some(old_value), new_value, |old, new| {
            owner.raise_property_changed_values(property, old, new, priority, true);
        });
        if property.inherits() {
            // Re-read current value in case a handler mutated it synchronously.
            let current = owner.values().read_stored_value_for_notify::<S>(property, new_value);
            with_values(property, Some(old_value), &current, |old, new| {
                owner.values().on_inherited_effective_value_changed(
                    owner,
                    property,
                    old.expect("the old value"),
                    new,
                );
            });
        }
    } else {
        owner.raise_property_changed_values(property, Some(old_value as &dyn Any), new_value as &dyn Any, priority, true);
        if property.inherits() {
            let current = owner.values().read_stored_value_for_notify::<S>(property, new_value);
            owner.values().on_inherited_effective_value_changed(
                owner,
                property,
                old_value as &dyn Any,
                &current as &dyn Any,
            );
        }
    }
    if let Some(notifying) = notifying {
        notifying(owner, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interactivity::{Interactive, RoutedEvent, RoutingStrategies};
    use crate::{
        ferro_class, ferro_impl_classes, ferro_properties, ferro_property, instantiate, FerroObjectImpl, Ref,
        StyledProperty, StyledPropertyOptions, Thickness,
    };
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[repr(C)]
    struct CompactTestObject {
        base: FerroObject,
    }

    ferro_class!(CompactTestObject: FerroObject);
    ferro_impl_classes!(CompactTestObject: FerroObjectImpl);

    ferro_properties! { impl CompactTestObject {
        ferro_property!(pub fn p1_property() -> StyledProperty<f64> {
            FerroProperty::register::<CompactTestObject, _>("CompactP1", 1.0)
        });
        ferro_property!(pub fn p2_property() -> StyledProperty<bool> {
            FerroProperty::register::<CompactTestObject, _>("CompactP2", false)
        });
        ferro_property!(pub fn p3_property() -> StyledProperty<i32> {
            FerroProperty::register::<CompactTestObject, _>("CompactP3", 0)
        });
        ferro_property!(pub fn p4_property() -> StyledProperty<Thickness> {
            FerroProperty::register::<CompactTestObject, _>("CompactP4", Thickness::default())
        });
        ferro_property!(pub fn p5_property() -> StyledProperty<String> {
            FerroProperty::register::<CompactTestObject, _>("CompactP5", String::new())
        });
        ferro_property!(pub fn p6_property() -> StyledProperty<u32> {
            FerroProperty::register::<CompactTestObject, _>("CompactP6", 0)
        });
        ferro_property!(pub fn p7_property() -> StyledProperty<f64> {
            FerroProperty::register::<CompactTestObject, _>("CompactP7", 7.0)
        });
        ferro_property!(pub fn inherited_p_property() -> StyledProperty<i32> {
            FerroProperty::register_with::<CompactTestObject, _>(
                "CompactInheritedP",
                StyledPropertyOptions::new(10).inherits(true),
            )
        });
    } }

    impl CompactTestObject {
        fn new() -> Ref<Self> {
            instantiate(Self { base: FerroObject::construct() })
        }
    }

    #[test]
    fn six_properties_stay_inline_without_allocating_rare_ext() {
        let obj = CompactTestObject::new();
        assert!(!obj.values().has_rare_ext());

        // Bloom miss path on unset property returns default without rare allocation.
        assert_eq!(obj.get_value(CompactTestObject::p1_property()), 1.0);
        assert!(!obj.values().has_rare_ext());

        obj.set_value(CompactTestObject::p1_property(), 42.5);
        obj.set_value(CompactTestObject::p2_property(), true);
        obj.set_value(CompactTestObject::p3_property(), -9);
        obj.set_value(CompactTestObject::p4_property(), Thickness::new(1.0, 2.0, 3.0, 4.0));
        obj.set_value(CompactTestObject::p5_property(), "arena-payload".to_string());
        obj.set_value(CompactTestObject::p6_property(), 99);

        assert!(!obj.values().has_rare_ext(), "6 local properties must not allocate ValueStoreRareExt");
        assert!(obj.values().has_inline_slot(CompactTestObject::p1_property().as_property()));
        assert!(obj.values().has_inline_slot(CompactTestObject::p4_property().as_property()));
        assert!(obj.values().has_inline_slot(CompactTestObject::p5_property().as_property()));

        assert_eq!(obj.get_value(CompactTestObject::p1_property()), 42.5);
        assert!(obj.get_value(CompactTestObject::p2_property()));
        assert_eq!(obj.get_value(CompactTestObject::p3_property()), -9);
        assert_eq!(obj.get_value(CompactTestObject::p4_property()), Thickness::new(1.0, 2.0, 3.0, 4.0));
        assert_eq!(obj.get_value(CompactTestObject::p5_property()), "arena-payload");
        assert_eq!(obj.get_value(CompactTestObject::p6_property()), 99);

        // Overwriting an existing arena-backed slot stays inline with no rare spill.
        obj.set_value(CompactTestObject::p5_property(), "updated-arena".to_string());
        assert!(!obj.values().has_rare_ext());
        assert_eq!(obj.get_value(CompactTestObject::p5_property()), "updated-arena");

        // 7th distinct property spills into ValueStoreRareExt while keeping all 7 values intact.
        obj.set_value(CompactTestObject::p7_property(), 77.0);
        assert!(obj.values().has_rare_ext());
        assert_eq!(obj.get_value(CompactTestObject::p7_property()), 77.0);
        assert_eq!(obj.get_value(CompactTestObject::p5_property()), "updated-arena");
    }

    #[test]
    fn arena_payload_slots_drop_and_recycle_freed_slabs() {
        let prop = CompactTestObject::p5_property().as_property();

        let mut slot = InlinePropertySlot::empty();
        unsafe {
            write_slot_value(
                &mut slot,
                prop,
                "first-arena-string-value".to_string(),
                BindingPriority::LocalValue,
            );
        }
        assert!(slot.is_occupied() && slot.is_in_arena());
        let first_handle = slot.slab_handle();
        let taken = unsafe { take_slot_value::<String>(&mut slot) };
        assert_eq!(taken.as_deref(), Some("first-arena-string-value"));
        assert!(!slot.is_occupied());

        // Next allocation of the same size class reuses the freed slab slot.
        unsafe {
            write_slot_value(
                &mut slot,
                prop,
                "reused-arena-string-value".to_string(),
                BindingPriority::LocalValue,
            );
        }
        assert_eq!(slot.slab_handle(), first_handle);
        let taken2 = unsafe { take_slot_value::<String>(&mut slot) };
        assert_eq!(taken2.as_deref(), Some("reused-arena-string-value"));
    }

    #[test]
    fn single_hop_inherited_lookup_skips_rare_ext_on_child() {
        let parent = CompactTestObject::new();
        let child = CompactTestObject::new();
        parent.set_value(CompactTestObject::inherited_p_property(), 123);
        assert!(!parent.values().has_rare_ext());
        child.set_inheritance_parent(parent.clone().upcast::<FerroObject>());

        assert_eq!(child.get_value(CompactTestObject::inherited_p_property()), 123);
        assert!(!child.values().has_rare_ext());
    }

    #[test]
    fn zero_capture_routed_event_handler_dispatches_cleanly() {
        static CALLS: AtomicUsize = AtomicUsize::new(0);
        let event: &'static RoutedEvent<crate::interactivity::RoutedEventArgs> = Box::leak(Box::new(
            RoutedEvent::new(
                "CompactZeroCaptureTestEvent",
                RoutingStrategies::DIRECT,
                Interactive::TYPE,
            ),
        ));
        let target = Interactive::new();
        let _sub = target.add_handler(event, |_sender, _args| {
            CALLS.fetch_add(1, Ordering::Relaxed);
        });
        let args = crate::interactivity::RoutedEventArgs::with_event_and_source(
            event,
            target.clone().upcast::<FerroObject>(),
        );
        target.raise_event(&args);
        assert_eq!(CALLS.load(Ordering::Relaxed), 1);
    }
}

