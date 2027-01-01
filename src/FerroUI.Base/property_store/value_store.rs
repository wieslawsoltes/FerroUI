use super::compact_store::{
    bloom_bit, can_store_in_compact_slot, fits_inline_payload, free_soa_arena_pod_slots,
    inline_property_by_id, meta_borrow_count, meta_inherits, meta_is_in_arena, meta_needs_drop, meta_vtable_idx,
    meta_with_borrow_count, notify_inline_value_changed, read_soa_pod, replace_soa_value, soa_arena_ptr,
    soa_value_equals, vtable_for, write_soa_value, InlinePropertySlot, Under, INLINE_SLOTS, META_BORROW_MAX,
};
use super::effective_value::{cast_effective_value, entry_value};
use super::few::Few;
use super::placed::Placed;
use super::{
    entry_ptr_eq, frame_ptr_eq, AnimValue, BindingSource, BoxedBindingEntry, BoxedLocalValueBindingObserver, BoxedSource,
    DirectBindingObserver, DirectBoxedBindingObserver, EffectiveValue, EffectiveValueDyn, FramePriority, FrameType,
    ImmediateValueFrame, IValueEntry, LocalValueBindingObserver, OwnPropertyBinding, ValueFrame, ValueFrameBase,
};
#[cfg(feature = "language-binding")]
use super::FixedValueEntry;
use crate::data::core::SinkRef;
use crate::data::{BindingExpressionBase, BindingPriority, BindingValueType};
use crate::diagnostics::{
    IValueFrameDiagnostic, LocalValueFrameDiagnostic, StyleValueFrameDiagnostic, ValueEntryDiagnostic,
    ValueFrameDiagnostic, ValueStoreDiagnostic,
};
use crate::ferro_property_metadata::{DefaultCoercionOperations, DefaultEffectiveValueFactory};
use crate::reactive::{IDisposable, IObservable};
use crate::styled_property::StoredProperty;
use crate::utilities::OptionCell;
use crate::{
    BoxedValue, DirectPropertyBase, FerroObject, FerroProperty, PropertyValue, Ref, StyledProperty,
    StyledPropertyMetadata, StyledValue, WeakRef,
};
use std::any::Any;
use ferroui_system::cell::RefCell;
use ferroui_system::{StoredShared, UnboxedShared};
use std::cell::{Cell, OnceCell, UnsafeCell};
use std::mem::MaybeUninit;
use std::rc::{Rc, Weak};

#[cfg(feature = "language-binding")]
#[path = "inherited_record.rs"]
mod inherited_record;
#[path = "side_cell.rs"]
mod side_cell;
#[path = "style_part.rs"]
mod style_part;
#[path = "template_part.rs"]
mod template_part;
#[path = "transitions.rs"]
mod transitions;
pub(crate) use style_part::is_one_going;
#[cfg(any(test, feature = "testing"))]
pub(crate) use style_part::{frames_and_rules, take_going_counts};
#[cfg(test)]
pub(crate) use style_part::{take_activators_asked, take_beginnings, take_endings, take_entries_lent, take_turns};
#[cfg(feature = "language-binding")]
pub(crate) use style_part::states_going;

type EffectiveValueRef = Rc<dyn EffectiveValueDyn>;

// Borrowing only references keeps the factory vtable free of owning drop
// glue. The returned Rc is the original local, with no extra clone.
struct CoercedDefaultFactory<'a> {
    store: &'a ValueStore,
    owner: &'a FerroObject,
    property: &'static FerroProperty,
}

impl<T> DefaultEffectiveValueFactory<T> for CoercedDefaultFactory<'_> {
    fn create_and_add(&self) -> EffectiveValueRef {
        // The property makes the value (with its metadata as it is now), as
        // a value made for a write does.
        let effective = self.property.styled_codec().create_effective_value(self.owner);
        self.store.add_effective_value(self.owner, self.property, effective.clone());
        // No other owning locals or callable temporaries remain after this
        // result is formed. On insertion unwind, effective still drops before
        // the caller's coerced/default values and retained metadata.
        effective
    }
}

/// The value of an inherited property before and after a change of the
/// inheritance ancestor: the effective value the old ancestors hold for it
/// and the one the new ancestors hold, either of which may be absent.
struct OldNewValue {
    property: &'static FerroProperty,
    old: Option<EffectiveValueRef>,
    new: Option<EffectiveValueRef>,
}

/// The most lists the pool below keeps (the size of the pool of the
/// original).
const MAX_OLD_NEW_VALUES_POOL_SIZE: usize = 4;

crate::ferro_thread_local! {
    /// The lists in which [`ValueStore::set_inheritance_parent`] pairs the
    /// old and the new inherited values, kept for the next change (the pool
    /// of property dictionaries of the original): a change takes a list
    /// from the pool, or makes one when the pool is empty (a change that
    /// happens inside the notifications of another has its own list), and
    /// gives it back empty.
    static OLD_NEW_VALUES_POOL: RefCell<Vec<Vec<OldNewValue>>> = const { RefCell::new(Vec::new()) };
}

crate::ferro_thread_local! {
    /// Not upstream: the lists in which a reevaluation copies the effective
    /// values it visits at its end, kept for the next reevaluation (a
    /// reevaluation inside the notifications of another takes a list of its
    /// own), so that a reevaluation does not allocate one.
    static REEVALUATION_LISTS: RefCell<Vec<Vec<EffectiveValueRef>>> = const { RefCell::new(Vec::new()) };
}

crate::ferro_thread_local! {
    /// The local binding expressions being started on this thread, innermost last. One stack for
    /// the thread, not a list in each store: a store holds no state for what lasts only a call.
    static INITIALIZING_LOCAL_EXPRESSIONS: RefCell<Vec<Weak<dyn BindingExpressionBase>>> =
        const { RefCell::new(Vec::new()) };
}

/// What gives a property its local values, with the number of the property.
enum LocalBinding {
    Source(u32, Rc<dyn IDisposable>),
    Expression(u32, Rc<dyn BindingExpressionBase>),
}

impl LocalBinding {
    fn id(&self) -> u32 {
        let (Self::Source(id, _) | Self::Expression(id, _)) = self;
        *id
    }

    fn expression(&self) -> Option<&Rc<dyn BindingExpressionBase>> {
        match self {
            Self::Expression(_, expression) => Some(expression),
            Self::Source(..) => None,
        }
    }

    /// The binding, held to be ended outside of the list.
    fn source(&self) -> Rc<dyn IDisposable> {
        match self {
            Self::Source(_, source) => source.clone(),
            Self::Expression(_, expression) => expression.clone(),
        }
    }
}

/// Local value bindings: one for each property, in the order in which they came. Most objects that have one have only this.
#[derive(Default)]
struct LocalBindings(RefCell<Few<LocalBinding, 2>>);

impl LocalBindings {
    /// What `read` makes of the binding of a property.
    fn of<R>(&self, id: u32, read: impl FnOnce(&LocalBinding) -> R) -> Option<R> {
        self.0.borrow().iter().find(|binding| binding.id() == id).map(read)
    }

    fn expression_of(&self, id: u32) -> Option<Rc<dyn BindingExpressionBase>> {
        self.of(id, |binding| binding.expression().cloned()).flatten()
    }

    /// Takes the binding of a property out, where `is` it, to be dropped by the caller: that may ask for the list.
    fn take(&self, id: u32, is: impl FnOnce(&LocalBinding) -> bool) -> Option<LocalBinding> {
        let mut bindings = self.0.borrow_mut();
        let at = bindings.iter().position(|binding| binding.id() == id)?;
        is(&bindings[at]).then(|| bindings.remove(at))
    }
}

/// So many holders of inherited values are asked before what one of them inherits is kept.
const NEAR_HOLDERS: usize = 3;

/// What a holder of inherited values inherits itself, found once for all that are below it.
#[derive(Default)]
struct InheritedLookups {
    /// The generation of the inherited values (`inheritance_generation`) they were found at.
    generation: Cell<u64>,
    found: RefCell<Vec<(u32, Option<EffectiveValueRef>)>>,
}

/// What fewer objects have than the [rare part](ValueStoreRareExt) that keeps it, in one block that is allocated on first use.
#[derive(Default)]
struct Seldom {
    local_bindings: LocalBindings,
    /// For a holder of inherited values, what it inherits itself.
    inherited_lookups: OnceCell<Box<InheritedLookups>>,
}

/// Rare overflow storage for [`ValueStore`] (`CompactValueStore`), allocated strictly on demand
/// when an object has > 8 properties, style/animation frames, coercion/bindings, or instance data. What only some of those
/// objects have is in a block of its own.
#[derive(Default)]
struct ValueStoreRareExt {
    /// Value frames ordered from lowest to highest precedence.
    frames: RefCell<Few<Rc<dyn ValueFrame>, 4>>,
    /// Overflow / multi-priority / coerced effective values sorted by property ID.
    effective_values: RefCell<Placed<(u32, EffectiveValueRef)>>,
    /// Local value bindings, and what is rarer.
    seldom: OnceCell<Box<Seldom>>,
    /// Object-owned data slots (`FerroObject::instance_data` / C ABI wrappers), kept directly on
    /// `ValueStoreRareExt` so wrapper lookups (`ferro_wrapper_get`) take a single indirection.
    instance_data: OptionCell<Box<crate::ferro_object::InstanceDataMap>>,
    /// What the objects below inherit, for a holder of inherited values that some came below or left.
    #[cfg(feature = "language-binding")]
    below: OptionCell<Rc<inherited_record::InheritedRecord>>,
    /// Moves when a frame is added or removed.
    frames_changed: Cell<u32>,
    /// Moves when an inherited value is added to or removed from this store (`InheritedRecord::holds`).
    #[cfg(feature = "language-binding")]
    inherited_generation: Cell<u16>,
    /// Bit flags: bit 0 `has_unasked`, bit 1 `has_ended`, bit 2 `has_set_over`.
    rare_flags: Cell<u8>,
    /// What the element keeps beside its state, when its styles need it.
    style_extra: RefCell<Option<style_part::StyleExtra>>,
    /// The state of an element that has this part; without it the store has the state itself.
    style: OptionCell<crate::styling::engine::StateRef>,
    /// What a template gives an element that has this part; without it the store has that itself.
    template: OptionCell<template_part::PartBox>,
}

const RARE_FLAG_UNASKED: u8 = 1 << 0;
const RARE_FLAG_ENDED: u8 = 1 << 1;
#[cfg(feature = "language-binding")]
const RARE_FLAG_SET_OVER: u8 = 1 << 2;

impl ValueStoreRareExt {
    #[inline(always)]
    fn rare_flag(&self, bit: u8) -> bool {
        (self.rare_flags.get() & bit) != 0
    }

    #[inline(always)]
    fn set_rare_flag(&self, bit: u8, value: bool) {
        let f = self.rare_flags.get();
        self.rare_flags.set(if value { f | bit } else { f & !bit });
    }

    #[inline(always)]
    pub(super) fn has_unasked(&self) -> bool {
        self.rare_flag(RARE_FLAG_UNASKED)
    }

    #[inline(always)]
    pub(super) fn set_has_unasked(&self, value: bool) {
        self.set_rare_flag(RARE_FLAG_UNASKED, value);
    }

    #[inline(always)]
    pub(super) fn has_ended(&self) -> bool {
        self.rare_flag(RARE_FLAG_ENDED)
    }

    #[inline(always)]
    pub(super) fn set_has_ended(&self, value: bool) {
        self.set_rare_flag(RARE_FLAG_ENDED, value);
    }

    #[cfg(feature = "language-binding")]
    #[inline(always)]
    pub(super) fn has_set_over(&self) -> bool {
        self.rare_flag(RARE_FLAG_SET_OVER)
    }

    #[cfg(feature = "language-binding")]
    #[inline(always)]
    pub(super) fn set_has_set_over(&self, value: bool) {
        self.set_rare_flag(RARE_FLAG_SET_OVER, value);
    }
}

// Bit layout of `ValueStore::packed`:
//   bits  0..4  : inline_len (0..=8)
//   bits  4..16 : inherited_value_count (0..=4095)
//   bit  16     : is_evaluating (an evaluation in another one leaves it as it was, however deep handlers go)
//   bits 17..24 : styling (0..=127)
//   bit  24     : reevaluation_pending
//   bit  25     : reads_templated_parent
//   bit  26     : has_rare_effective_values
//   bit  27     : has_frames
//   bit  28     : has_higher_than_local_frames (Animation priority frames present)
//   bit  29     : the element goes from one style state to another (style_part.rs)
//   bit  30     : the set of styles changes at the end of the styling pass (style_part.rs)
//   bit  31     : a template gives the element values (template_part.rs)
//   bits 32..64 : frame_generation (u32)
const INLINE_LEN_MASK: u64 = 0x0F;
const INHERITED_COUNT_SHIFT: u32 = 4;
const INHERITED_COUNT_MASK: u64 = 0xFFF;
const FLAG_IS_EVALUATING: u64 = 1 << 16;
const STYLING_SHIFT: u32 = 17;
const STYLING_MASK: u64 = 0x7F;
const FLAG_REEVALUATION_PENDING: u64 = 1 << 24;
const FLAG_READS_TEMPLATED_PARENT: u64 = 1 << 25;
const FLAG_HAS_RARE_VALUES: u64 = 1 << 26;
const FLAG_HAS_FRAMES: u64 = 1 << 27;
const FLAG_HAS_HIGHER_THAN_LOCAL_FRAMES: u64 = 1 << 28;
const FRAME_GEN_SHIFT: u32 = 32;

// One element in two has this part (docs/porting/desktop-performance.md, section 9.119).
#[cfg(target_pointer_width = "64")]
const _: () = assert!(std::mem::size_of::<ValueStoreRareExt>() <= 176 && std::mem::size_of::<Seldom>() <= 48);

/// Stores the styled property values of a [`FerroObject`] and resolves the
/// effective value of each property from the values supplied at different
/// priorities.
///
/// Uses an 8-slot Structure-of-Arrays `CompactValueStore` layout: up to 8 simple local values
/// live directly inside `inline_ids`/`inline_meta`/`inline_payloads` guarded by a 64-bit
/// `bloom_mask` for O(1) miss rejection, allocating zero heap blocks for typical controls while
/// preserving the exact 144-byte `ValueStore` footprint. Style frames, bindings, animations,
/// coercion, and >8 properties spill lazily into [`ValueStoreRareExt`].
pub(crate) struct ValueStore {
    /// Up to 8 inline payloads (`<= 8 B` value or direct pointer into `PropertyPayloadArena`, 64 B).
    inline_payloads: UnsafeCell<[u64; INLINE_SLOTS]>,
    /// Contiguous property IDs for the 8 inline slots (16 B — fits in one 128-bit vector register).
    inline_ids: UnsafeCell<[u16; INLINE_SLOTS]>,
    /// Packed 16-bit metadata (`vtable_idx | in_arena | inherits | borrow_count`) per inline slot (16 B).
    inline_meta: UnsafeCell<[u16; INLINE_SLOTS]>,
    /// 64-bit Bloom bitmask (`1u64 << (property_id & 63)`) covering all inline and rare values.
    bloom_mask: Cell<u64>,
    /// The nearest ancestor that holds inherited values. `Some(Weak)` pointing
    /// at the owner itself when the owner holds inherited values.
    inheritance_ancestor: OptionCell<WeakRef<FerroObject>>,
    /// Lazily allocated overflow storage for frames, rare values, local bindings, and caches, and the state that the
    /// styles of the element give it, which all elements like it share.
    rare: side_cell::SideCell,
    /// Packed lengths, counters, flags, and frame generation.
    packed: Cell<u64>,
    /// Changes with every change of an effective value of the store: the kept copies of property
    /// values (`HotValue`) are valid while it stays the same.
    value_generation: Cell<u32>,
    /// The number the C ABI gave the object (`FerroObject::record_number`), 0 for none: in four bytes the
    /// alignment of the store leaves free.
    record_number: Cell<u32>,
    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    local_write_versions: RefCell<Vec<(u32, u64, u64)>>,
}

#[cfg(all(feature = "language-binding", target_pointer_width = "64", not(feature = "tagged-weak-references")))]
const _: () = assert!(std::mem::size_of::<OptionCell<WeakRef<FerroObject>>>() == 8);

#[cfg(all(
    target_pointer_width = "64",
    not(feature = "tagged-weak-references"),
    not(all(debug_assertions, feature = "hot-reload"))
))]
const _: () = assert!(std::mem::size_of::<ValueStore>() == 136);

/// Where an object keeps the property values a language binding reads in its memory
/// (docs/c-abi.md): offsets in bytes from the address of the object, and the number of slots.
///
/// A property whose bit (`id % 64`) is not in the presence mask has no value of its own. The slot
/// of one is where its ID is in the IDs; the payload is the value, or its address when the meta
/// word has the bit of the arena. A property with its bit but no slot is asked for by a call when
/// the address at `rare` is not null; else the bit is another property's.
#[doc(hidden)]
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct StoreLayout {
    pub payloads: u32,
    pub ids: u32,
    pub meta: u32,
    pub presence: u32,
    pub generation: u32,
    pub slots: u32,
    pub arena_bit: u32,
    pub rare: u32,
    /// The word with the number of slots in use in its lowest four bits, and its bit for values above the local ones.
    pub state: u32,
    pub higher_bit: u32,
    /// In a styled element, how many times its initialization has begun and not ended, in 32 bits.
    pub init_count: u32,
    /// The nearest holder of inherited values, 0 for none, in 64 bits that say nothing but whether two objects have the same one.
    pub holder: u32,
}

impl StoreLayout {
    pub(crate) const fn at(store: usize) -> Self {
        Self {
            payloads: (store + std::mem::offset_of!(ValueStore, inline_payloads)) as u32,
            ids: (store + std::mem::offset_of!(ValueStore, inline_ids)) as u32,
            meta: (store + std::mem::offset_of!(ValueStore, inline_meta)) as u32,
            presence: (store + std::mem::offset_of!(ValueStore, bloom_mask)) as u32,
            generation: (store + std::mem::offset_of!(ValueStore, value_generation)) as u32,
            slots: super::compact_store::INLINE_SLOTS as u32,
            arena_bit: super::compact_store::META_IN_ARENA as u32,
            rare: (store + std::mem::offset_of!(ValueStore, rare)) as u32,
            state: (store + std::mem::offset_of!(ValueStore, packed)) as u32,
            higher_bit: FLAG_HAS_HIGHER_THAN_LOCAL_FRAMES.trailing_zeros(),
            init_count: crate::StyledElement::INIT_COUNT as u32,
            holder: (store + std::mem::offset_of!(ValueStore, inheritance_ancestor)) as u32,
        }
    }
}

/// The shared value that a stored value is, or that it has if it is an optional one, unless somebody else has it: one more has it then. Which type of value
/// it is is decided when the function is compiled.
#[inline(always)]
pub(super) fn own_shared<S: 'static>(stored: &S) -> Option<StoredShared> {
    let stored: &dyn Any = stored;
    let shared = stored
        .downcast_ref::<StoredShared>()
        .or_else(|| stored.downcast_ref::<Option<StoredShared>>()?.as_ref())
        .or_else(|| stored.downcast_ref::<ferroui_system::StoredSharedPure>().map(|s| s.as_shared()))
        .or_else(|| stored.downcast_ref::<Option<ferroui_system::StoredSharedPure>>()?.as_ref().map(|s| s.as_shared()))?;
    (shared.owners() == 1).then(|| shared.clone())
}

/// The stored value that is, or has, the shared one ([`own_shared`]).
#[inline(always)]
pub(super) fn of_shared<S: 'static>(shared: StoredShared) -> S {
    let mut stored = None::<S>;
    let place: &mut dyn Any = &mut stored;
    if let Some(place) = place.downcast_mut::<Option<StoredShared>>() {
        *place = Some(shared);
    } else if let Some(place) = place.downcast_mut::<Option<Option<StoredShared>>>() {
        *place = Some(Some(shared));
    } else if let Some(place) = place.downcast_mut::<Option<ferroui_system::StoredSharedPure>>() {
        // SAFETY: `of_shared::<StoredSharedPure>` is only called with a `StoredShared`
        // obtained from a `StoredSharedPure` slot or its in-place `UnboxedShared`.
        *place = Some(unsafe { ferroui_system::StoredSharedPure::from_shared_unchecked(shared) });
    } else if let Some(place) = place.downcast_mut::<Option<Option<ferroui_system::StoredSharedPure>>>() {
        // SAFETY: as above.
        *place = Some(Some(unsafe { ferroui_system::StoredSharedPure::from_shared_unchecked(shared) }));
    }
    ferroui_system::expected!(stored, "a storage type of shared values")
}

#[cold]
#[optimize(size)]
#[inline(never)]
fn slot_is_borrowed() -> ! {
    panic!("cannot mutate a property while it is borrowed via with_value")
}

/// Borrows the concrete `T` inside an `Rc<D>` without reading `T`'s alignment from `D`'s vtable.
///
/// # Safety
/// The allocation held by `rc` must have been constructed as `Rc<T>`.
#[inline(always)]
pub(super) unsafe fn rc_concrete_ref<T: 'static, D: ?Sized>(rc: &Rc<D>) -> &T {
    const {
        assert!(std::mem::size_of::<Rc<u8>>() == std::mem::size_of::<usize>());
        assert!(std::mem::size_of::<Rc<dyn Any>>() == 2 * std::mem::size_of::<usize>());
    }
    // SAFETY: `Rc<T>` wraps `NonNull<RcInner<T>>` (1 word) and `Rc<dyn Trait>` wraps a fat pointer
    // whose first word is the same `NonNull<RcInner<T>>` (verified at compile time for fat pointers
    // in `ferro_property::Parts` and by unit tests for `Rc`). Borrowing as `&Rc<T>` does not clone or drop.
    unsafe { &**std::ptr::from_ref(rc).cast::<Rc<T>>() }
}

/// Whether a stored value can be cloned where it is, with no lock and without holding the object it is of: the clone runs no code of a program, or the
/// bytes are copied first.
#[inline(always)]
const fn is_cloned_in_place<S: StyledValue>() -> bool {
    S::CLONE_RUNS_NO_PROGRAM_CODE.is_stated() || !std::mem::needs_drop::<S>()
}

/// Clones the value at `place`. The clone may be code of a program, which can write and clear any property of the object and change its styles. So it is
/// made of a copy where the value has nothing to release, and otherwise what `hold` gives keeps the value there until it is made. The clone of a type
/// that states that it runs no such code needs neither.
///
/// # Safety
/// A value is at `place`: until code of a program runs, and for as long as what `hold` gives is there.
#[inline(always)]
pub(super) unsafe fn clone_in_place<S: StyledValue, H>(place: *const S, hold: impl FnOnce() -> H) -> S {
    // It is decided at once, so that a value that needs nothing is cloned to where the caller wants it.
    if S::CLONE_RUNS_NO_PROGRAM_CODE.is_stated() {
        // SAFETY: the caller's.
        return unsafe { (*place).clone() };
    }
    if !std::mem::needs_drop::<S>() {
        // SAFETY: the caller's, and the bytes are those of a value.
        return unsafe { place.cast::<MaybeUninit<S>>().read().assume_init_ref().clone() };
    }
    let _held = hold();
    // SAFETY: the caller's.
    unsafe { (*place).clone() }
}

/// Whether the value at `place` equals another one. The comparison may be code of a program, which can write and clear any property of the object: it is given
/// a copy where the value has nothing to release, and otherwise a clone, which holds what is counted.
///
/// # Safety
/// A value is at `place` until code of a program runs, and its type is one that is [cloned in place](is_cloned_in_place).
#[inline(always)]
unsafe fn is_equal_apart<S: StyledValue>(place: *const S, other: &S) -> bool {
    if std::mem::needs_drop::<S>() {
        // SAFETY: the caller's.
        let apart = unsafe { (*place).clone() };
        crate::ferro_property::value_equals(&apart, other)
    } else {
        // SAFETY: the caller's, and the bytes are those of a value.
        let apart = unsafe { place.cast::<MaybeUninit<S>>().read() };
        crate::ferro_property::value_equals(unsafe { apart.assume_init_ref() }, other)
    }
}

/// A change of a value that others inherit, on its way down. What is the same for each object it reaches is here, so that a step of the walk
/// takes the object and this one reference.
struct InheritedChange<'a> {
    property: &'static FerroProperty,
    notifying: Option<&'static dyn Fn(&FerroObject, bool)>,
    old_value: &'a dyn Any,
    new_value: &'a dyn Any,
}

impl InheritedChange<'_> {
    /// The change of an ancestor reaches an object, and those below it unless the object has a value of its own.
    fn reaches(&self, owner: &FerroObject) {
        crate::perf_count!(InheritedEffectiveValueWalkVisits);
        if owner.values().is_set(self.property) {
            return;
        }
        if let Some(notifying) = self.notifying {
            notifying(owner, true);
        }
        if owner.hears_inherited(self.property) {
            owner.raise_inherited_property_changed(self.property, self.old_value, self.new_value, BindingPriority::Inherited);
        }
        owner.for_each_inheritance_child(|child| self.reaches(child));
        if let Some(notifying) = self.notifying {
            notifying(owner, false);
        }
    }
}

impl ValueStore {
    pub fn new() -> Self {
        Self {
            inline_payloads: UnsafeCell::new([0; INLINE_SLOTS]),
            inline_ids: UnsafeCell::new([u16::MAX; INLINE_SLOTS]),
            inline_meta: UnsafeCell::new([0; INLINE_SLOTS]),
            bloom_mask: Cell::new(0),
            inheritance_ancestor: OptionCell::new(),
            rare: side_cell::SideCell::new(),
            packed: Cell::new(0),
            value_generation: Cell::new(1),
            record_number: Cell::new(0),
            #[cfg(all(debug_assertions, feature = "hot-reload"))]
            local_write_versions: RefCell::new(Vec::new()),
        }
    }

    // --- Packed bitfield helpers ---------------------------------------------------------------

    #[inline(always)]
    fn inline_len(&self) -> usize {
        (self.packed.get() & INLINE_LEN_MASK) as usize
    }

    #[inline(always)]
    fn set_inline_len(&self, len: usize) {
        debug_assert!(len <= INLINE_SLOTS);
        let p = self.packed.get();
        self.packed.set((p & !INLINE_LEN_MASK) | (len as u64));
    }

    #[inline(always)]
    fn inherited_value_count(&self) -> u32 {
        ((self.packed.get() >> INHERITED_COUNT_SHIFT) & INHERITED_COUNT_MASK) as u32
    }

    #[inline(always)]
    fn set_inherited_value_count(&self, count: u32) {
        debug_assert!(count as u64 <= INHERITED_COUNT_MASK);
        let p = self.packed.get();
        self.packed
            .set((p & !(INHERITED_COUNT_MASK << INHERITED_COUNT_SHIFT)) | ((count as u64) << INHERITED_COUNT_SHIFT));
    }

    /// The store evaluates values until the guard is dropped.
    #[inline(always)]
    fn evaluate(&self) -> EvaluatingGuard<'_> {
        let is_nested = self.is_evaluating();
        self.set_flag(FLAG_IS_EVALUATING, true);
        EvaluatingGuard { store: self, is_nested }
    }

    #[inline(always)]
    fn styling_count(&self) -> u32 {
        ((self.packed.get() >> STYLING_SHIFT) & STYLING_MASK) as u32
    }

    #[inline(always)]
    fn set_styling_count(&self, count: u32) {
        debug_assert!(count as u64 <= STYLING_MASK);
        let p = self.packed.get();
        self.packed.set((p & !(STYLING_MASK << STYLING_SHIFT)) | ((count as u64) << STYLING_SHIFT));
    }

    #[inline(always)]
    fn flag(&self, bit: u64) -> bool {
        (self.packed.get() & bit) != 0
    }

    #[inline(always)]
    fn set_flag(&self, bit: u64, value: bool) {
        let p = self.packed.get();
        self.packed.set(if value { p | bit } else { p & !bit });
    }

    #[inline(always)]
    fn frame_generation(&self) -> u32 {
        (self.packed.get() >> FRAME_GEN_SHIFT) as u32
    }

    #[inline(always)]
    fn bump_frame_generation(&self) {
        let p = self.packed.get();
        let next = ((p >> FRAME_GEN_SHIFT) as u32).wrapping_add(1);
        self.packed.set((p & 0xFFFF_FFFF) | ((next as u64) << FRAME_GEN_SHIFT));
    }

    /// A frame was added or removed.
    #[inline]
    fn frames_did_change(&self) {
        self.bump_frame_generation();
        if let Some(rare) = self.rare.get() {
            rare.frames_changed.set(rare.frames_changed.get().wrapping_add(1));
        }
    }

    #[inline(always)]
    fn has_rare_values(&self) -> bool {
        self.flag(FLAG_HAS_RARE_VALUES)
    }

    #[inline(always)]
    fn has_frames(&self) -> bool {
        self.flag(FLAG_HAS_FRAMES)
    }

    #[inline(always)]
    fn has_higher_than_local_frames(&self) -> bool {
        self.flag(FLAG_HAS_HIGHER_THAN_LOCAL_FRAMES)
    }

    #[inline]
    fn rare(&self) -> &ValueStoreRareExt {
        self.rare.get_or_make()
    }

    // --- Inline slot helpers -------------------------------------------------------------------

    #[inline(always)]
    fn find_inline_index(&self, id: u32) -> Option<usize> {
        if id >= u16::MAX as u32 {
            return None;
        }
        let target = id as u16;
        // Unused entries in `inline_ids` hold `u16::MAX`, which can never equal `target`
        // (`id < u16::MAX`), allowing a branchless constant-time 8-lane parallel compare without
        // loading `inline_len`.
        #[cfg(target_arch = "x86_64")]
        {
            use std::arch::x86_64::{_mm_cmpeq_epi16, _mm_loadu_si128, _mm_movemask_epi8, _mm_set1_epi16};
            // SAFETY: SSE2 is guaranteed on all x86_64 targets; `inline_ids` is a 16-byte `[u16; 8]`.
            let mask = unsafe {
                let v_ids = _mm_loadu_si128(self.inline_ids.get() as *const _);
                let v_target = _mm_set1_epi16(target as i16);
                _mm_movemask_epi8(_mm_cmpeq_epi16(v_ids, v_target)) as u32
            };
            if mask != 0 {
                return Some((mask.trailing_zeros() >> 1) as usize);
            }
            return None;
        }
        #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
        {
            use std::arch::aarch64::{vceqq_u16, vdupq_n_u16, vget_lane_u64, vld1q_u16, vreinterpret_u64_u8, vshrn_n_u16};
            // SAFETY: NEON is part of every aarch64 target with a float unit; `inline_ids` is a 16-byte `[u16; 8]`.
            let hits = unsafe {
                let is_target = vceqq_u16(vld1q_u16(self.inline_ids.get() as *const u16), vdupq_n_u16(target));
                // A byte for each number that is the one looked for.
                vget_lane_u64::<0>(vreinterpret_u64_u8(vshrn_n_u16::<4>(is_target)))
            };
            return if hits != 0 { Some((hits.trailing_zeros() >> 3) as usize) } else { None };
        }
        #[cfg(not(any(target_arch = "x86_64", all(target_arch = "aarch64", target_endian = "little"))))]
        {
            // SAFETY: `inline_ids` is only mutated on this single thread in short non-reentrant
            // sections that never call out to user code while holding `&mut`.
            let ids = unsafe { *self.inline_ids.get() };
            let hits = u32::from(ids[0] == target)
                | (u32::from(ids[1] == target) << 1)
                | (u32::from(ids[2] == target) << 2)
                | (u32::from(ids[3] == target) << 3)
                | (u32::from(ids[4] == target) << 4)
                | (u32::from(ids[5] == target) << 5)
                | (u32::from(ids[6] == target) << 6)
                | (u32::from(ids[7] == target) << 7);
            if hits != 0 {
                Some(hits.trailing_zeros() as usize)
            } else {
                None
            }
        }
    }

    /// Returns `true` if `id` is currently stored directly in an inline `LocalValue` slot.
    #[inline(always)]
    fn has_inline_slot_id(&self, id: u32) -> bool {
        (self.bloom_mask.get() & bloom_bit(id)) != 0 && self.find_inline_index(id).is_some()
    }

    /// Reads and clones a stored value of type `S` from inline SoA storage if present.
    #[inline(always)]
    fn try_read_inline_stored<S: StyledValue>(&self, id: u32) -> Option<S> {
        let idx = self.find_inline_index(id)?;
        // SAFETY: slot at `idx` was written exclusively for `StyledProperty` with storage type `S`.
        let payload = unsafe { *(&*self.inline_payloads.get()).get_unchecked(idx) };
        let place = if fits_inline_payload::<S>() { std::ptr::from_ref(&payload).cast() } else { soa_arena_ptr::<S>(payload) };
        // SAFETY: as above, and the value stays as long as the slot is lent.
        Some(unsafe { clone_in_place(place, || self.lend_slot(idx)) })
    }

    /// The value of a property from its slot, if it has one.
    #[inline(always)]
    pub(crate) fn read_slot<S: StyledValue>(&self, id: u32) -> Option<S> {
        if self.bloom_mask.get() & bloom_bit(id) == 0 { None } else { self.try_read_inline_stored::<S>(id) }
    }

    /// The value of a property from its effective value, if it has one, cloned where it is.
    #[inline(always)]
    pub(crate) fn read_effective<S: StyledValue>(&self, id: u32) -> Option<S> {
        if !self.has_rare_values() {
            return None;
        }
        // SAFETY: the flag is set by who writes the first effective value into the rare part, which stays until the object goes.
        let rare = unsafe { self.rare.get().unwrap_unchecked() };
        self.read_effective_in::<S>(rare, id)
    }

    #[inline(always)]
    fn read_effective_in<S: StyledValue>(&self, rare: &ValueStoreRareExt, id: u32) -> Option<S> {
        if !is_cloned_in_place::<S>() {
            return Self::read_effective_held::<S>(rare, id);
        }
        debug_assert!(rare.effective_values.try_borrow().is_ok());
        // SAFETY: nobody is in the middle of mutating `effective_values` during a typed read.
        let values = unsafe { &*rare.effective_values.as_ptr() };
        let len = values.len();
        if len == 0 {
            return None;
        }
        let ptr = values.as_ptr();
        // SAFETY: `len > 0`.
        let first = unsafe { &*ptr };
        let eff_ref = if first.0 >= id {
            if first.0 != id {
                return None;
            }
            &first.1
        } else if len == 1 {
            return None;
        } else {
            // SAFETY: `len >= 2`.
            let last = unsafe { &*ptr.add(len - 1) };
            if last.0 <= id {
                if last.0 != id {
                    return None;
                }
                &last.1
            } else {
                'search: {
                    let mut at = ptr;
                    if len > 12 {
                        if len > 28 {
                            let index = values.binary_search_by_key(&id, |(known, _)| *known).ok()?;
                            // SAFETY: `binary_search_by_key` returns an index within bounds.
                            break 'search &unsafe { values.get_unchecked(index) }.1;
                        }
                        // SAFETY: `12 < len <= 28`, so `mid` lies strictly inside `(ptr, ptr.add(len - 1))`.
                        let mid = unsafe { ptr.add(len >> 1) };
                        if unsafe { (*mid).0 } < id {
                            at = mid;
                        }
                    }
                    // SAFETY: `first.0 < id < last.0`, so advancing from `at` reaches an element `>= id` before `ptr.add(len - 1)`.
                    unsafe {
                        loop {
                            at = at.add(1);
                            if (*at).0 >= id {
                                break;
                            }
                        }
                        let found = &*at;
                        if found.0 != id {
                            return None;
                        }
                        &found.1
                    }
                }
            }
        };
        debug_assert!((&**eff_ref as &dyn Any).is::<EffectiveValue<S>>());
        // SAFETY: every `EffectiveValueRef` for a `StyledProperty<T>` was constructed as `Rc<EffectiveValue<T::Storage>>`.
        let value = unsafe { rc_concrete_ref::<EffectiveValue<S>, dyn EffectiveValueDyn>(eff_ref).lent() };
        if S::CLONE_RUNS_NO_PROGRAM_CODE.is_stated() || std::mem::needs_drop::<S>() {
            return Some(value.clone());
        }
        // SAFETY: a type with nothing to release can be there twice.
        let copy = unsafe { std::ptr::from_ref(value).cast::<MaybeUninit<S>>().read() };
        // SAFETY: the bytes are those of a value.
        Some(unsafe { copy.assume_init_ref() }.clone())
    }

    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn read_effective_held<S: StyledValue>(rare: &ValueStoreRareExt, id: u32) -> Option<S> {
        // What it reads is held as long as the clone is made.
        Self::value_in(&rare.effective_values.borrow(), id).map(|value| cast_effective_value::<S>(&**value).value())
    }

    /// The effective values of a store that has some, for a look that runs no code of others.
    ///
    /// # Safety
    /// [`has_rare_values`](Self::has_rare_values), and the list does not change as long as it is lent.
    #[inline(always)]
    unsafe fn values_there(&self) -> &[(u32, EffectiveValueRef)] {
        // SAFETY: the flag is set by who writes the first effective value into the rare part, which stays until the object goes. Who changes the list
        // runs no code of others until that is done, so that nobody is in the middle of it here.
        unsafe {
            let rare = self.rare.get().unwrap_unchecked();
            debug_assert!(rare.effective_values.try_borrow().is_ok());
            &*rare.effective_values.as_ptr()
        }
    }

    /// Snapshots inline slot `idx` into a transfer `InlinePropertySlot` for vtable/diagnostic calls.
    #[inline(always)]
    fn copy_inline_slot_at(&self, idx: usize) -> InlinePropertySlot {
        // SAFETY: `idx < inline_len() <= INLINE_SLOTS`, single-threaded short read.
        unsafe {
            let id = *(&*self.inline_ids.get()).get_unchecked(idx);
            let meta = *(&*self.inline_meta.get()).get_unchecked(idx);
            let payload = *(&*self.inline_payloads.get()).get_unchecked(idx);
            InlinePropertySlot::from_soa(id, meta, payload)
        }
    }

    /// Removes the inline slot at `idx` using swap-remove, updates `inline_len` and `bloom_mask`,
    /// and returns the removed slot by value (without dropping its payload).
    fn take_inline_slot_at(&self, idx: usize) -> InlinePropertySlot {
        let len = self.inline_len();
        debug_assert!(idx < len);
        let last = len - 1;
        // SAFETY: exclusive short critical section with no external calls.
        let taken = unsafe {
            let ids = &mut *self.inline_ids.get();
            let metas = &mut *self.inline_meta.get();
            let payloads = &mut *self.inline_payloads.get();
            assert!(
                meta_borrow_count(metas[idx]) == 0,
                "cannot mutate or remove a property while it is borrowed via with_value"
            );
            let slot = InlinePropertySlot::from_soa(ids[idx], metas[idx], payloads[idx]);
            if idx != last {
                ids[idx] = ids[last];
                metas[idx] = metas[last];
                payloads[idx] = payloads[last];
            }
            ids[last] = u16::MAX;
            metas[last] = 0;
            payloads[last] = 0;
            slot
        };
        self.set_inline_len(last);
        if last == 0 && !self.has_rare_values() {
            self.bloom_mask.set(self.given_presence());
        } else {
            self.rebuild_bloom_mask();
        }
        taken
    }

    /// Lends the slot at `idx`: until the guard goes, a write or a removal of its value panics.
    #[inline(always)]
    fn lend_slot(&self, idx: usize) -> InlineSlotBorrowGuard<'_> {
        InlineSlotBorrowGuard { store: self, idx, property_id: self.increment_slot_borrow(idx) }
    }

    #[inline]
    fn increment_slot_borrow(&self, idx: usize) -> u16 {
        // SAFETY: short non-reentrant mutation of borrow count in `inline_meta`.
        unsafe {
            let metas = &mut *self.inline_meta.get();
            let count = meta_borrow_count(metas[idx]);
            assert!(count < META_BORROW_MAX, "with_value borrow count overflow");
            metas[idx] = meta_with_borrow_count(metas[idx], count + 1);
            (&*self.inline_ids.get())[idx]
        }
    }

    /// `idx` is where the slot was: it is still there, unless another slot was removed meanwhile.
    #[inline]
    fn decrement_slot_borrow(&self, idx: usize, property_id: u16) -> Option<usize> {
        // SAFETY: a short look, and `idx` is that of a slot.
        let is_there = unsafe { (&*self.inline_ids.get())[idx] == property_id };
        let idx = if is_there { Some(idx) } else { self.find_inline_index(u32::from(property_id)) };
        if let Some(idx) = idx {
            // SAFETY: short non-reentrant decrement of borrow count in `inline_meta`.
            unsafe {
                let metas = &mut *self.inline_meta.get();
                let count = meta_borrow_count(metas[idx]);
                debug_assert!(count > 0);
                metas[idx] = meta_with_borrow_count(metas[idx], count - 1);
            }
        }
        idx
    }

    /// The bits of the properties that have a value of the element's style or template, which need no value of its own.
    #[inline]
    fn given_presence(&self) -> u64 {
        self.style_presence() | if self.has_template_part() { self.template_presence() } else { 0 }
    }

    #[inline]
    fn rebuild_bloom_mask_with_rare(&self, rare_values: Option<&[(u32, EffectiveValueRef)]>) {
        let mut mask = self.given_presence();
        let len = self.inline_len();
        if len > 0 {
            // SAFETY: no mutable borrow exists.
            let ids = unsafe { &*self.inline_ids.get() };
            for i in 0..len {
                mask |= bloom_bit(u32::from(unsafe { *ids.get_unchecked(i) }));
            }
        }
        if let Some(values) = rare_values {
            for (id, _) in values {
                mask |= bloom_bit(*id);
            }
        }
        self.bloom_mask.set(mask);
    }

    fn rebuild_bloom_mask(&self) {
        if self.has_rare_values() {
            if let Some(rare) = self.rare.get() {
                let values = rare.effective_values.borrow();
                self.rebuild_bloom_mask_with_rare(Some(&values));
                return;
            }
        }
        self.rebuild_bloom_mask_with_rare(None);
    }

    /// Promotes an inline slot for `property` into `rare.effective_values`, preserving its
    /// priority and value without raising duplicate notifications.
    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn promote_inline_slot(&self, owner: &FerroObject, property: &'static FerroProperty) -> Option<EffectiveValueRef> {
        let idx = self.find_inline_index(property.id())?;
        // The slots move, which who has the number of one asks this for (`change_slot`).
        self.advance_value_generation();
        let mut slot = self.take_inline_slot_at(idx);
        let vtable = vtable_for(slot.vtable_idx).expect("inline slot has a valid vtable");
        // SAFETY: `vtable` matches the type stored in `slot`.
        let effective = unsafe { (vtable.promote)(&mut slot, owner, property) };
        // The inline slot already accounted for `property.add_holder()` and `inherited_value_count`.
        self.insert_rare_effective_value(owner, property, effective.clone(), false);
        Some(effective)
    }

    /// Promotes all inline slots holding inheriting properties into `rare.effective_values`.
    fn promote_inheriting_inline_slots(&self, owner: &FerroObject) {
        loop {
            let next_prop = {
                let len = self.inline_len();
                // SAFETY: short read-only scan.
                let ids = unsafe { &*self.inline_ids.get() };
                let metas = unsafe { &*self.inline_meta.get() };
                let mut found = None;
                for i in 0..len {
                    if meta_inherits(metas[i]) {
                        found = inline_property_by_id(ids[i]);
                        if found.is_some() {
                            break;
                        }
                    }
                }
                found
            };
            match next_prop {
                Some(prop) => {
                    let _ = self.promote_inline_slot(owner, prop);
                }
                None => break,
            }
        }
    }

    /// Used by `compact_store::notify_inline_value_changed` to re-read the live value of an
    /// inheriting property after synchronous handlers may have mutated it.
    pub(crate) fn read_stored_value_for_notify<S: StyledValue>(&self, property: &'static FerroProperty, fallback: &S) -> S {
        self.own_stored::<S>(property).unwrap_or_else(|| fallback.clone())
    }

    /// Whether `property` is currently stored directly in an inline slot (for unit tests).
    #[cfg(test)]
    pub(crate) fn has_inline_slot(&self, property: &FerroProperty) -> bool {
        (self.bloom_mask.get() & bloom_bit(property.id())) != 0 && self.find_inline_index(property.id()).is_some()
    }

    /// Whether overflow `ValueStoreRareExt` storage has been allocated (for unit tests).
    #[cfg(test)]
    pub(crate) fn has_rare_ext(&self) -> bool {
        self.rare.get().is_some()
    }

    /// The value of the slot of a property in a box, if it has one. The box is made of a clone, which may be code of a program, so the slot is lent to it.
    #[inline(never)]
    fn box_of_slot(&self, property: &'static FerroProperty) -> Option<BoxedValue> {
        let idx = self.find_inline_index(property.id())?;
        let slot = self.copy_inline_slot_at(idx);
        let vtable = vtable_for(slot.vtable_idx)?;
        let _lent = self.lend_slot(idx);
        // SAFETY: the table is that of the type of the value, which is there as long as the slot is lent.
        Some(unsafe { (vtable.boxed_value)(&slot, property) })
    }

    /// Returns the boxed base value of `property` without promoting inline slots.
    pub fn get_boxed_base_value(&self, property: &'static FerroProperty) -> Option<BoxedValue> {
        let id = property.id();
        if (self.bloom_mask.get() & bloom_bit(id)) == 0 {
            return None;
        }
        if let Some(boxed) = self.box_of_slot(property) {
            return Some(boxed);
        }
        match self.get_rare_effective_value(property) {
            Some(effective) => effective.boxed_base_value(),
            None => self.given_value(id).map(|(value, _)| value),
        }
    }

    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    pub fn local_write_version(&self, property: &FerroProperty) -> u64 {
        let mut versions = self.local_write_versions.borrow_mut();
        if let Some((_, version, _)) = versions.iter().find(|(id, _, _)| *id == property.id()) {
            return *version;
        }
        versions.push((property.id(), 0, 0));
        0
    }

    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    pub fn local_assignment_version(&self, property: &FerroProperty) -> u64 {
        self.local_write_version(property);
        self.local_write_versions
            .borrow()
            .iter()
            .find(|(id, _, _)| *id == property.id())
            .unwrap()
            .2
    }

    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    pub(super) fn record_local_write(&self, property: &FerroProperty) {
        self.record_local_write_of(property.id());
    }

    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    fn record_local_write_of(&self, property: u32) {
        if let Some((_, version, assignment)) = self
            .local_write_versions
            .borrow_mut()
            .iter_mut()
            .find(|(id, _, _)| *id == property)
        {
            *version = version.checked_add(1).expect("local write version overflow");
            *assignment = assignment.checked_add(1).expect("local assignment version overflow");
        }
    }

    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    fn record_current_write(&self, property: &FerroProperty) {
        if let Some((_, version, _)) = self
            .local_write_versions
            .borrow_mut()
            .iter_mut()
            .find(|(id, _, _)| *id == property.id())
        {
            *version = version.checked_add(1).expect("local write version overflow");
        }
    }

    pub fn is_evaluating(&self) -> bool {
        self.flag(FLAG_IS_EVALUATING)
    }

    pub fn frames(&self) -> Vec<Rc<dyn ValueFrame>> {
        if !self.has_frames() {
            return Vec::new();
        }
        self.rare.get().map_or_else(Vec::new, |rare| rare.frames.borrow().to_vec())
    }

    fn local_bindings_opt(&self) -> Option<&LocalBindings> {
        self.rare.get().and_then(|rare| rare.seldom.get().map(|seldom| &seldom.local_bindings))
    }

    /// The local value bindings, made when the first one is set.
    fn local_bindings(&self) -> &LocalBindings {
        &self.seldom().local_bindings
    }

    fn seldom(&self) -> &Seldom {
        self.rare().seldom.get_or_init(Default::default)
    }

    /// The object-owned data slots of the owner, when the rare part of the store exists.
    #[inline]
    pub(crate) fn instance_data(&self) -> Option<&OptionCell<Box<crate::ferro_object::InstanceDataMap>>> {
        self.rare.get().map(|rare| &rare.instance_data)
    }

    /// The object-owned data slots of the owner, allocating the rare part of the store.
    #[inline]
    pub(crate) fn instance_data_or_create(&self) -> &OptionCell<Box<crate::ferro_object::InstanceDataMap>> {
        &self.rare().instance_data
    }

    /// Whether the store keeps the lists of its local value bindings.
    #[cfg(test)]
    pub(crate) fn has_local_bindings(&self) -> bool {
        self.local_bindings_opt().is_some()
    }

    pub fn inheritance_ancestor(&self) -> Option<Ref<FerroObject>> {
        self.inheritance_ancestor.upgrade()
    }

    pub fn begin_styling(&self) {
        self.set_styling_count(self.styling_count() + 1);
    }

    pub fn end_styling(&self, owner: &FerroObject) {
        let styling = self.styling_count() - 1;
        self.set_styling_count(styling);
        if styling == 0 {
            crate::perf_count!(StylingPassesCompleted);
            let is_pending = self.flag(FLAG_REEVALUATION_PENDING);
            self.set_flag(FLAG_REEVALUATION_PENDING, false);
            if self.ends_with_style() {
                self.end_style_pass(owner, is_pending);
            } else if is_pending {
                self.reevaluate_effective_values(owner, None);
            }
        }
    }

    /// Makes the end of the current styling pass reevaluate every value.
    #[cfg(test)]
    pub(crate) fn request_reevaluation(&self) {
        self.set_flag(FLAG_REEVALUATION_PENDING, true);
    }

    pub fn add_frame(&self, owner: &FerroObject, frame: Rc<dyn ValueFrame>) {
        self.insert_frame(owner, frame);
        // In a styling pass the end of it works the values out, once for all the frames that came.
        if self.styling_count() == 0 {
            self.reevaluate_effective_values(owner, None);
        }
    }

    /// Adds a binding to a styled property.
    pub fn add_binding<T: StyledValue, U: 'static>(
        &self,
        owner: &FerroObject,
        property: &'static StyledProperty<T>,
        source: Rc<dyn IObservable<U>>,
        priority: BindingPriority,
        start_local: fn(&Rc<LocalValueBindingObserver<T>>, Rc<dyn IObservable<U>>),
        frame_source: fn(Rc<dyn IObservable<U>>) -> BindingSource<T>,
    ) -> Rc<dyn IDisposable> {
        if priority == BindingPriority::LocalValue {
            let observer = LocalValueBindingObserver::new(owner, property);
            self.dispose_existing_local_value_binding(property);
            self.set_local_value_binding(LocalBinding::Source(property.id(), observer.clone()));
            start_local(&observer, source);
            observer
        } else {
            let existing_priority = self.get_direct_priority(property);
            let frame = self.get_or_create_immediate_value_frame(owner, property, priority);
            let result = frame.add_binding(property, frame_source(source));
            if existing_priority.is_none_or(|p| priority <= p) {
                result.start();
            }
            result
        }
    }

    /// Installs a boxed source without specializing subscription ownership,
    /// priority selection or delivery for every property value type: the
    /// observer and the entry of a boxed source are not typed.
    pub fn add_boxed_binding(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        source: Rc<dyn IObservable<BoxedValue>>,
        priority: BindingPriority,
    ) -> Rc<dyn IDisposable> {
        if priority == BindingPriority::LocalValue {
            let observer = BoxedLocalValueBindingObserver::new(owner, property);
            self.dispose_existing_local_value_binding(property);
            self.set_local_value_binding(LocalBinding::Source(property.id(), observer.clone()));
            observer.start(source);
            observer
        } else {
            self.add_boxed_entry(owner, property, source, priority)
        }
    }

    /// Adds an entry for values with a priority other than that of local values. With a binding of another language it may have no
    /// source: that gives it the values.
    #[inline]
    pub(crate) fn add_boxed_entry(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        source: impl Into<BoxedSource>,
        priority: BindingPriority,
    ) -> Rc<BoxedBindingEntry> {
        let existing_priority = self.get_direct_priority(property);
        let frame = self.get_or_create_immediate_value_frame(owner, property, priority);
        let result = frame.add_boxed_binding(property, source.into());
        if existing_priority.is_none_or(|p| priority <= p) {
            result.start();
        }
        result
    }

    /// Has the local value of a property follow another property of the object ([`OwnPropertyBinding`]).
    pub(crate) fn bind_to_own<T: StyledValue>(
        &self,
        owner: &FerroObject,
        property: &'static StyledProperty<T>,
        source: &'static FerroProperty,
        read: fn(&FerroObject) -> T,
    ) {
        let binding = OwnPropertyBinding::new(owner, property, source, read);
        self.dispose_existing_local_value_binding(property);
        self.set_local_value_binding(LocalBinding::Source(property.id(), binding.clone()));
        binding.start(owner);
    }

    /// Installs an animation binding whose source always produces [`AnimValue`]
    /// payloads of `property`'s exact value type, without specializing per value type.
    pub(crate) fn add_animation_binding(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        source: Rc<dyn IObservable<AnimValue>>,
    ) -> Rc<dyn IDisposable> {
        let priority = BindingPriority::Animation;
        let existing_priority = self.get_direct_priority(property);
        let frame = self.get_or_create_immediate_value_frame(owner, property, priority);
        let result = frame.add_animation_binding(property, source);
        if existing_priority.is_none_or(|p| priority <= p) {
            result.start();
        }
        result
    }

    /// Adds a binding to a direct property.
    pub fn add_direct_binding<T: PropertyValue, U: 'static>(
        &self,
        owner: &FerroObject,
        property: &'static DirectPropertyBase<T>,
        source: Rc<dyn IObservable<U>>,
        start: fn(&Rc<DirectBindingObserver<T>>, Rc<dyn IObservable<U>>),
    ) -> Rc<dyn IDisposable> {
        let observer = DirectBindingObserver::new(owner, property);
        self.dispose_existing_local_value_binding(property);
        self.set_local_value_binding(LocalBinding::Source(property.id(), observer.clone()));
        start(&observer, source);
        observer
    }

    /// Adds a binding of untyped values to a direct property, `property` as
    /// registered for the owner. The observer is not typed.
    pub fn add_direct_boxed_binding(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        source: Rc<dyn IObservable<BoxedValue>>,
    ) -> Rc<dyn IDisposable> {
        let observer = DirectBoxedBindingObserver::new(owner, property);
        self.dispose_existing_local_value_binding(property);
        self.set_local_value_binding(LocalBinding::Source(property.id(), observer.clone()));
        observer.start(source);
        observer
    }

    /// Adds a binding expression to a property. The expression's default
    /// priority decides where it is stored; bindings to direct properties
    /// always have local value priority.
    pub fn add_binding_expression(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        source: Rc<dyn BindingExpressionBase>,
    ) -> Rc<dyn BindingExpressionBase> {
        let priority = source.default_priority();
        self.add_binding_expression_with_priority(owner, property, source, priority)
    }

    /// [`add_binding_expression`](Self::add_binding_expression) at the given priority instead of
    /// the expression's default priority (an addition: the values of WinUI's visual states are
    /// bound at animation priority).
    pub fn add_binding_expression_with_priority(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        source: Rc<dyn BindingExpressionBase>,
        priority: BindingPriority,
    ) -> Rc<dyn BindingExpressionBase> {
        if priority == BindingPriority::LocalValue || property.is_direct() {
            self.dispose_existing_local_value_binding(property);
            self.set_local_value_binding(LocalBinding::Expression(property.id(), source.clone()));
            INITIALIZING_LOCAL_EXPRESSIONS.with(|stack| stack.borrow_mut().push(Rc::downgrade(&source)));
            let _initializing = LocalBindingInitializationGuard;
            source.attach(SinkRef::Store(owner.to_weak()), None, owner, property, BindingPriority::LocalValue);
            source.start(true);
        } else {
            let existing_priority = self.get_direct_priority(property);
            let frame = self.get_or_create_immediate_value_frame(owner, property, priority);
            source.attach(SinkRef::Store(owner.to_weak()), Some(Rc::downgrade(&frame)), owner, property, priority);
            frame.add_binding_expression(source.clone());
            if existing_priority.is_none_or(|p| priority <= p) {
                source.start(true);
                self.note_unasked(property, priority);
            }
        }
        source
    }

    /// An expression that found nothing when it began, as one of a resource that is missing, told nothing, and gives its property the default value from the
    /// next look at every property on. An element that has such a one goes to its next state with a look at it (`take_unasked`).
    fn note_unasked(&self, property: &FerroProperty, priority: BindingPriority) {
        let is_given = |value: EffectiveValueRef| value.priority() <= priority || value.base_priority() <= priority;
        if !self.get_rare_effective_value(property).is_some_and(is_given) {
            self.rare().set_has_unasked(true);
        }
    }

    /// A binding expression of the store that reads the templated parent of the owner started:
    /// a change of the templated parent is told to the expressions of the store from now on.
    pub(crate) fn note_templated_parent_reader(&self) {
        self.set_flag(FLAG_READS_TEMPLATED_PARENT, true);
    }

    /// Tells the binding expressions of the store that the templated parent of
    /// the owner changed (`StyledElement::set_templated_parent`), and what follows it without one.
    pub(crate) fn templated_parent_changed(&self, owner: &FerroObject) {
        if !self.flag(FLAG_READS_TEMPLATED_PARENT) {
            return;
        }
        let mut index = 0;
        loop {
            let expression = self
                .local_bindings_opt()
                .and_then(|local| local.0.borrow().iter().filter_map(LocalBinding::expression).nth(index).cloned());
            let Some(expression) = expression else { break };
            if let Some(untyped) = expression.as_untyped() {
                untyped.templated_parent_changed();
            }
            index += 1;
        }
        for entry in self.own_style_entries() {
            entry.templated_parent_changed();
        }
        let among = if self.has_template_part() { self.template_frame() } else { None };
        if self.has_template_part() && among.is_none() {
            self.template_follows(owner, None);
        }
        if !self.has_frames() {
            return;
        }
        let mut index = 0;
        loop {
            let frame = self.rare.get().and_then(|rare| rare.frames.borrow().get(index).cloned());
            let Some(frame) = frame else { break };
            let base = frame.base();
            if self.has_template_part() && among.as_ref().is_some_and(|among| frame_ptr_eq(among, &frame)) {
                self.template_follows(owner, among.as_ref());
            } else if !base.is_shared() {
                let mut entry = 0;
                while entry < base.entry_count() {
                    base.get_entry(entry).templated_parent_changed();
                    entry += 1;
                }
            }
            index += 1;
        }
    }

    /// The binding expression that is currently active on the property, if
    /// any.
    pub fn get_expression(&self, owner: &FerroObject, property: &'static FerroProperty) -> Option<Rc<dyn BindingExpressionBase>> {
        self.expression(owner, property, true)
    }

    /// [`get_expression`](Self::get_expression), or, where it is not handed out (`is_kept`), one that says what kind of value the property has: it
    /// may be another one than that of the element, which goes on as it is.
    pub(crate) fn expression(&self, owner: &FerroObject, property: &'static FerroProperty, is_kept: bool) -> Option<Rc<dyn BindingExpressionBase>> {
        self.write_out_template_of(owner, property);
        let local = || self.get_local_expression(property);
        let has_local = self.has_local_value_binding(property);
        if self.has_style() {
            return self.style_expression(owner, property, has_local, is_kept).unwrap_or_else(local);
        }

        for frame in self.frames().iter().rev() {
            if frame.base().priority() > BindingPriority::LocalValue && has_local {
                return local();
            }
            if let (Some(entry), _) = frame.try_get_entry_if_active(property) {
                return entry.as_binding_expression();
            }
        }
        local()
    }

    pub fn get_local_expression(&self, property: &'static FerroProperty) -> Option<Rc<dyn BindingExpressionBase>> {
        self.local_bindings_opt()?.expression_of(property.id())
    }

    pub fn is_local_binding_expression_initializing(&self, property: &FerroProperty) -> bool {
        let Some(local) = self.local_bindings_opt() else { return false };
        let current = local.expression_of(property.id()).map(|expression| Rc::downgrade(&expression));
        current.is_some_and(|current| {
            INITIALIZING_LOCAL_EXPRESSIONS
                .with(|stack| stack.borrow().iter().any(|expression| Weak::ptr_eq(expression, &current)))
        })
    }

    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    pub(crate) fn detach_expression_for_reload(
        &self,
        property: &'static FerroProperty,
        expression: &Rc<dyn BindingExpressionBase>,
    ) -> bool {
        let Some(local) = self.local_bindings_opt() else { return false };
        let is_it = |binding: &LocalBinding| binding.expression().is_some_and(|value| Rc::ptr_eq(value, expression));
        if local.take(property.id(), is_it).is_none() {
            return false;
        }
        self.record_local_write(property);
        true
    }

    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    pub(crate) fn restore_expression_after_reload(
        &self,
        property: &'static FerroProperty,
        expression: Rc<dyn BindingExpressionBase>,
    ) {
        assert!(!self.has_local_value_binding(property));
        self.set_local_value_binding(LocalBinding::Expression(property.id(), expression));
    }

    fn is_current_local_expression(
        &self,
        property: &'static FerroProperty,
        expression: &Rc<dyn BindingExpressionBase>,
    ) -> bool {
        let is_it = |binding: &LocalBinding| binding.expression().is_some_and(|value| Rc::ptr_eq(value, expression));
        self.local_bindings_opt().and_then(|local| local.of(property.id(), is_it)).unwrap_or(false)
    }

    /// Called by a binding expression attached to this store when its value
    /// or error state changes.
    pub fn on_expression_changed(
        &self,
        owner: &FerroObject,
        instance: &Rc<dyn BindingExpressionBase>,
        has_value_changed: bool,
        has_error_changed: bool,
    ) {
        let (property, priority) = (instance.target_property().expect("the binding expression is attached"), instance.priority());
        if priority == BindingPriority::LocalValue
            && !self.is_current_local_expression(property, instance)
        {
            return;
        }
        let entry: Rc<dyn IValueEntry> = instance.clone();
        self.on_entry_changed(owner, property, &entry, priority, has_value_changed, has_error_changed);
    }

    pub(crate) fn on_entry_changed(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        entry: &Rc<dyn IValueEntry>,
        priority: BindingPriority,
        has_value_changed: bool,
        has_error_changed: bool,
    ) {
        if property.is_direct() {
            if has_value_changed {
                crate::direct_property::set_from_entry(owner, property, &**entry);
            }
        } else if has_value_changed {
            if priority == BindingPriority::LocalValue {
                // What a binding gives is a local value, and has the place of one: in the object, where it is read and laid
                // out from, and where a language binding writes it itself. A typed binding gives it without a box.
                let codec = property.styled_codec_if_any().filter(|_| self.get_rare_effective_value(property).is_none());
                let mut give = |out: &mut dyn Any| entry_value(&**entry, out).filter(|value| (**value).type_id() == property.property_type());
                if !codec.is_some_and(|codec| codec.set_local_given(owner, None, &mut give)) {
                    let effective = self.get_or_add_effective_value(owner, property);
                    effective.takes_local_value();
                    effective.set_local_value_and_raise_entry(owner, &**entry);
                }
            } else if priority > BindingPriority::LocalValue
                && !self.has_higher_than_local_frames()
                && self.has_inline_slot_id(property.id())
            {
                // Lower-precedence frames cannot override an inline LocalValue slot.
            } else {
                match self.get_or_promote_effective_value(owner, property) {
                    // A value set over that of another rule, where this one is off.
                    Some(existing)
                        if existing.is_overriden_current_value() && self.has_style() && !self.is_giving(entry) && self.waits_for_its_rule(entry) => {}
                    Some(existing) => {
                        if priority <= existing.base_priority() {
                            if self.changes_in_place(&existing, property, entry, priority) {
                                // One that the next look replaces is that still: this was none.
                                let is_replaced = existing.changes_by_a_look();
                                existing.set_and_raise(owner, entry, priority);
                                if is_replaced {
                                    existing.came_without_a_look();
                                }
                            } else {
                                self.reevaluate_effective_value(owner, property, Some(existing), Some(entry), false);
                            }
                        }
                    }
                    None => self.add_value_of_source(owner, property, entry, priority),
                }
            }
        }

        if has_error_changed {
            if let Some((state, error)) = entry.get_data_validation_state() {
                owner.on_update_data_validation(property, state, error);
            }
        }
    }

    /// Called by a binding expression attached to this store when it
    /// completes.
    pub fn on_expression_completed(&self, owner: &FerroObject, instance: &Rc<dyn BindingExpressionBase>) {
        let (property, priority) = (instance.target_property().expect("the binding expression is attached"), instance.priority());
        if priority == BindingPriority::LocalValue
            && !self.is_current_local_expression(property, instance)
        {
            return;
        }

        if instance.is_data_validation_enabled() {
            owner.on_update_data_validation(property, BindingValueType::UNSET_VALUE, None);
        }

        if priority == BindingPriority::LocalValue {
            self.on_local_value_binding_completed(owner, property, instance.as_ref());
        }
    }

    pub fn clear_value(&self, owner: &FerroObject, property: &'static FerroProperty) {
        self.value_changes(owner);
        #[cfg(all(debug_assertions, feature = "hot-reload"))]
        self.record_local_write(property);
        let id = property.id();
        if (self.bloom_mask.get() & bloom_bit(id)) == 0 {
            return;
        }
        if let Some(idx) = self.find_inline_index(id) {
            if !self.has_frames() && !self.has_style() && !self.has_template_part() && self.styling_count() == 0 {
                self.clear_inline_slot_direct(owner, property, idx);
                return;
            }
            if let Some((entry, priority)) = self.style_under_local(property) {
                self.advance_value_generation();
                self.end_inline_slot(owner, property, idx, Under::Style(entry, priority));
                return;
            }
            if let Some(effective) = self.promote_inline_slot(owner, property) {
                effective.set_is_overriden_current_value(false);
                self.reevaluate_effective_value(owner, property, Some(effective), None, true);
            }
            return;
        }
        if let Some(effective) = self.get_rare_effective_value(property) {
            let overridden = effective.is_overriden_current_value();
            if effective.priority() == BindingPriority::LocalValue || overridden {
                effective.set_is_overriden_current_value(false);
                self.reevaluate_effective_value(owner, property, Some(effective), None, true);
            } else if effective.clears_coercion_on_clear() {
                if effective.base_priority() == BindingPriority::LocalValue {
                    self.reset_coercion(owner, property);
                } else {
                    self.reevaluate_effective_value(owner, property, Some(effective), None, true);
                }
            }
        }
    }

    pub fn clear_local_value(&self, owner: &FerroObject, property: &'static FerroProperty) {
        self.value_changes(owner);
        #[cfg(all(debug_assertions, feature = "hot-reload"))]
        self.record_local_write(property);
        let id = property.id();
        if (self.bloom_mask.get() & bloom_bit(id)) == 0 {
            return;
        }
        if let Some(idx) = self.find_inline_index(id) {
            if !self.has_frames() && !self.has_style() && !self.has_template_part() && self.styling_count() == 0 {
                self.clear_inline_slot_direct(owner, property, idx);
                return;
            }
            if let Some((entry, priority)) = self.style_under_local(property) {
                self.advance_value_generation();
                self.end_inline_slot(owner, property, idx, Under::Style(entry, priority));
                return;
            }
            if let Some(effective) = self.promote_inline_slot(owner, property) {
                effective.set_is_overriden_current_value(false);
                self.reevaluate_effective_value(owner, property, Some(effective), None, true);
            }
            return;
        }
        if let Some(effective) = self.get_rare_effective_value(property) {
            if effective.base_priority() == BindingPriority::LocalValue {
                effective.set_is_overriden_current_value(false);
                self.reevaluate_effective_value(owner, property, Some(effective), None, true);
            }
        }
    }

    fn clear_inline_slot_direct(&self, owner: &FerroObject, property: &'static FerroProperty, idx: usize) {
        self.advance_value_generation();
        if !property.inherits() {
            return self.end_inline_slot(owner, property, idx, Under::Default);
        }
        let mut slot = self.take_inline_slot_at(idx);
        self.on_inherited_value_removed(owner, property);
        let inherited = self.try_get_inherited_value(property);
        Self::raise_slot_ended(&mut slot, owner, property, inherited.as_deref().map_or(Under::Default, Under::Inherited));
    }

    /// Takes the value of a slot away, and tells the change to what is under it.
    fn end_inline_slot(&self, owner: &FerroObject, property: &'static FerroProperty, idx: usize, under: Under<'_>) {
        let mut slot = self.take_inline_slot_at(idx);
        Self::raise_slot_ended(&mut slot, owner, property, under);
    }

    fn raise_slot_ended(slot: &mut InlinePropertySlot, owner: &FerroObject, property: &'static FerroProperty, under: Under<'_>) {
        if let Some(vtable) = vtable_for(slot.vtable_idx) {
            // SAFETY: `vtable` matches the value stored in `slot`.
            unsafe { (vtable.raise_unset)(slot, owner, property, under) };
        }
    }

    pub fn clear_local_value_and_binding(&self, owner: &FerroObject, property: &'static FerroProperty) {
        if let Some(local) = self.local_bindings_opt() {
            let binding = local.take(property.id(), |_| true);
            let had_validation = binding.as_ref().and_then(LocalBinding::expression).is_some_and(|e| e.is_data_validation_enabled());
            if let Some(binding) = binding {
                binding.source().dispose();
            }
            self.clear_local_value(owner, property);
            if had_validation {
                owner.on_update_data_validation(property, BindingValueType::UNSET_VALUE, None);
            }
            return;
        }
        self.clear_local_value(owner, property);
    }

    /// Gives a property a value, as the store keeps it, at a priority.
    #[inline]
    pub(crate) fn set_stored_value<S: StyledValue>(
        &self,
        owner: &FerroObject,
        property: &'static StoredProperty<S>,
        value: S,
        priority: BindingPriority,
    ) -> Option<Rc<dyn IDisposable>> {
        if priority == BindingPriority::LocalValue {
            self.set_local_stored_value(owner, property, value, true);
            return None;
        }
        if !property.is_valid(&value) {
            property.as_property().value_not_valid();
            return None;
        }
        self.set_frame_value(owner, property.as_property(), value, priority)
    }

    /// The value of `property` with a priority other than the local value, as the store keeps
    /// it: an entry of the immediate value frame of the priority.
    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn set_frame_value<S: StyledValue>(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        value: S,
        priority: BindingPriority,
    ) -> Option<Rc<dyn IDisposable>> {
        let frame = self.get_or_create_immediate_value_frame(owner, property, priority);
        let entry = frame.new_value(property, value);
        self.add_frame_value(owner, property, &frame, entry.clone(), priority);
        Some(entry)
    }

    /// [`set_stored_value`](Self::set_stored_value) at a priority other than that of local values, with a value of any type the property takes: the frame that
    /// has it. What takes the value back is [`ImmediateValueFrame::on_entry_disposed`].
    #[cfg(feature = "language-binding")]
    pub(crate) fn set_boxed_value(&self, owner: &FerroObject, property: &'static FerroProperty, value: BoxedValue, priority: BindingPriority) -> (Weak<ImmediateValueFrame>, Weak<FixedValueEntry>) {
        let frame = self.get_or_create_immediate_value_frame(owner, property, priority);
        let entry = FixedValueEntry::new_recycled(property, value);
        let entry_weak = Rc::downgrade(&entry);
        if priority > BindingPriority::LocalValue && self.inline_len() > 0 && self.find_inline_index(property.id()).is_some() && !self.has_higher_than_local_frames() {
            // It waits in its frame, and the local value stays in its slot.
            frame.add_entry(entry);
        } else {
            self.add_frame_value(owner, property, &frame, entry, priority);
        }
        (Rc::downgrade(&frame), entry_weak)
    }

    /// Puts an entry of [`set_frame_value`](Self::set_frame_value) into its frame and gives the property the value: for every type of value.
    #[inline(never)]
    fn add_frame_value(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        frame: &ImmediateValueFrame,
        entry: Rc<dyn IValueEntry>,
        priority: BindingPriority,
    ) {
        frame.add_entry(entry.clone());
        let effective = match self.get_or_promote_effective_value(owner, property) {
            // Deviation (DEVIATIONS.md, Styling): a value weaker than the one there is waits in its frame. The entry that gives the value stays, and goes
            // on following its source.
            Some(existing) if priority > existing.base_priority() => return,
            Some(existing) => {
                existing.set_and_raise(owner, &entry, priority);
                existing
            }
            None => self.add_effective_value_and_raise(owner, property, &entry, priority),
        };
        if effective.priority() != priority && self.has_style() {
            // The entry is noted under an animation, which gives the value.
            effective.came_without_a_look();
        }
    }

    #[inline(never)]
    pub(crate) fn set_current_stored_value<S: StyledValue>(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        value: S,
    ) {
        #[cfg(all(debug_assertions, feature = "hot-reload"))]
        self.record_current_write(property);
        self.value_changes(owner);
        let effective = self.get_or_add_effective_value(owner, property);
        #[cfg(feature = "language-binding")]
        self.is_set_over(owner, property, effective.base_priority());
        cast_effective_value::<S>(&*effective).set_current_value_and_raise(owner, value);
    }

    pub fn restore_current_value<T: StyledValue>(
        &self,
        owner: &FerroObject,
        property: &'static StyledProperty<T>,
        previous_local_value: T,
    ) {
        self.restore_current_stored_value(owner, property.as_property(), previous_local_value.into_storage());
    }

    fn restore_current_stored_value<S: StyledValue>(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        previous_local_value: S,
    ) {
        self.value_changes(owner);
        let Some(effective) = self.get_or_promote_effective_value(owner, property) else { return };
        #[cfg(all(debug_assertions, feature = "hot-reload"))]
        self.record_current_write(property);
        if effective.priority() == BindingPriority::LocalValue {
            // SetCurrentValue replaced this input. Restore it through the
            // effective value, retaining the local binding and clearing the
            // temporary override before its one change notification.
            cast_effective_value::<S>(&*effective).set_local_value_and_raise(owner, previous_local_value);
        } else {
            // A lower-priority write may already have cleared the override
            // flag without replacing the effective animated value. Always
            // reevaluate the owning source; do not clear its local base input.
            effective.set_is_overriden_current_value(false);
            self.reevaluate_effective_value(owner, property, Some(effective), None, false);
        }
    }

    #[inline]
    pub fn set_local_value<T: StyledValue>(&self, owner: &FerroObject, property: &'static StyledProperty<T>, value: T) {
        #[cfg(all(debug_assertions, feature = "hot-reload"))]
        self.record_local_write(property.as_property());
        self.set_local_stored_value(owner, property.stored(), value.into_storage(), false);
    }

    /// Fast local write path targeting [`InlinePropertySlot`] when eligible (zero heap blocks for
    /// up to 8 non-coerced local properties), falling back transparently to `EffectiveValue<S>`
    /// when slots are full, coercion is registered, or animation frames exist.
    ///
    /// Parameterized on `S = T::Storage` (not `T`) and marked `#[inline(never)]` so all enum/Ref
    /// types sharing a storage representation reuse one compiled body instead of duplicating it
    /// across hundreds of `StyledProperty<T>` wrappers.
    ///
    /// It counts no local write (`local_write_version`): the value may be that of the binding expression the
    /// property has ([`on_entry_changed`](Self::on_entry_changed)), which nobody assigned. Who writes counts it.
    ///
    /// The validation of the property is asked where the value `may_be_refused`: one that an application sets. A binding has asked before, and goes on with
    /// another value. It is asked here, and neither in each of the thousand functions that set a property nor in one more call before this one.
    #[inline(never)]
    pub(crate) fn set_local_stored_value<S: StyledValue>(
        &self,
        owner: &FerroObject,
        property: &'static StoredProperty<S>,
        mut value: S,
        may_be_refused: bool,
    ) {
        let prop = property.as_property();
        if may_be_refused {
            if property.is_checked() {
                let Some(accepted) = property.accepted(value) else { return };
                value = accepted;
            }
            #[cfg(all(debug_assertions, feature = "hot-reload"))]
            self.record_local_write(prop);
        }
        self.value_changes(owner);

        let id = prop.id();
        let bit = bloom_bit(id);

        // 1. Fast path: already stored in an inline slot.
        let known = if (self.bloom_mask.get() & bit) != 0 {
            if let Some(idx) = self.find_inline_index(id) {
                let Some(back) = self.change_slot::<S>(owner, prop, idx, value) else { return };
                value = back;
                self.get_or_promote_effective_value(owner, prop)
            } else {
                self.get_rare_effective_value(prop)
            }
        } else {
            None
        };

        // 2. Brand-new property: store inline if eligible (zero EffectiveValue allocation). Nearly every one: the
        // store has nothing for the property, which its Bloom bit says, and a slot is free.
        let fits = can_store_in_compact_slot::<S>();
        let at_once = known.is_none() && fits && self.is_slot_free_at_once(id) && !prop.coerces(|| owner.get_type());
        let effective = if at_once || known.is_some() { known } else { self.effective_for_local(owner, prop, fits) };
        let effective = match effective {
            Some(effective) => effective,
            None => {
                // The value of a style, else the inherited value, else the default value. The store has neither a slot nor an effective value here.
                let generation = self.value_generation();
                let old_value = if prop.inherits() {
                    self.inherited_value::<S>(prop).unwrap_or_else(|| property.get_default_value_for(owner))
                } else {
                    let given = if at_once { None } else { self.style_stored::<S>(id) };
                    given.unwrap_or_else(|| property.get_default_value_for(owner))
                };
                let is_other = !crate::ferro_property::value_equals(&old_value, &value);
                let told = is_other.then(|| value.clone());
                // The clones and the comparison may be code of a program: the slot is free, and the value before is what it was, if nothing has changed.
                if self.value_generation() == generation {
                    debug_assert!(self.is_slot_free_at_once(id) || self.has_free_slot_for(id));
                    // SAFETY: the slot takes the value over.
                    let (meta, payload) = unsafe { write_soa_value::<S>(prop, value) };
                    self.append_inline_slot(prop, meta, payload);
                    if prop.inherits() {
                        self.on_inherited_value_added(owner, prop);
                    }
                    if let Some(told) = told {
                        notify_inline_value_changed::<S>(owner, prop, &old_value, &told, BindingPriority::LocalValue);
                    }
                    return;
                }
                self.get_or_add_effective_value(owner, prop)
            }
        };
        // 3. Coerced, > 8 properties, > 128 B, or an active animation frame.
        cast_effective_value::<S>(&*effective).take_local_value_and_raise(owner, value);
    }

    /// Gives the slot at `idx` another value, and tells it if it is another.
    ///
    /// A clone and a comparison may be code of a program, which can write and clear any property of the object: then the slots move, and what was in
    /// them is released. So the value that is there is held apart from its slot while it is compared ([`is_equal_apart`]), and nothing is written if the
    /// store has changed then: that gives the value back, which is written over what that code wrote, and told last. Only a value that a program clones and
    /// that has something to release is not held apart: its slot is lent for as long as that code runs, which cannot write the property itself.
    ///
    /// Each way parts at the comparison and not later: an equal value is put in the place of the other one, and that is all.
    #[inline(always)]
    fn change_slot<S: StyledValue>(&self, owner: &FerroObject, prop: &'static FerroProperty, idx: usize, value: S) -> Option<S> {
        // SAFETY: slot at `idx` holds an initialized `S`.
        let payload = unsafe { *(&*self.inline_payloads.get()).get_unchecked(idx) };
        if S::CLONE_RUNS_NO_PROGRAM_CODE.is_stated_with_comparison() {
            // SAFETY: as above.
            if unsafe { soa_value_equals::<S>(payload, &value) } {
                drop(self.replace_in_slot(idx, value));
            } else {
                self.replace_and_tell(owner, prop, idx, value.clone(), value);
            }
            return None;
        }
        if !is_cloned_in_place::<S>() {
            let lent = self.lend_slot(idx);
            // SAFETY: as above, and it stays there as long as the slot is lent.
            if unsafe { soa_value_equals::<S>(payload, &value) } {
                drop(self.replace_in_slot(lent.end(), value));
            } else {
                let told = value.clone();
                self.replace_and_tell(owner, prop, lent.end(), told, value);
            }
            return None;
        }
        let generation = self.value_generation();
        let place = if fits_inline_payload::<S>() { std::ptr::from_ref(&payload).cast() } else { soa_arena_ptr::<S>(payload) };
        // SAFETY: as above.
        if unsafe { is_equal_apart(place, &value) } {
            if self.value_generation() != generation {
                return Some(value);
            }
            drop(self.replace_in_slot(idx, value));
        } else {
            let told = value.clone();
            if self.value_generation() != generation {
                return Some(value);
            }
            self.replace_and_tell(owner, prop, idx, told, value);
        }
        None
    }

    /// Puts another value into the slot at `idx` and tells it: `told` is a clone of it, which stays while a handler writes the property again.
    #[inline(always)]
    fn replace_and_tell<S: StyledValue>(&self, owner: &FerroObject, prop: &'static FerroProperty, idx: usize, told: S, value: S) {
        let previous = self.replace_in_slot(idx, value);
        notify_inline_value_changed::<S>(owner, prop, &previous, &told, BindingPriority::LocalValue);
        drop(told);
        drop(previous);
    }

    /// Writes a local value that the store keeps as a [`StoredShared`] and that has no memory of its own yet: it takes the place of the value the property
    /// has, if nobody else has that one. So an equal value costs the comparison, and neither an equal nor another one is brought to the heap. Gives the value
    /// back where it is to have memory of its own: the property has no value yet, or somebody else has the one there is, as who is told of it while it is
    /// written again.
    ///
    /// What code of a program does while it runs counts as it does for each other value ([`change_slot`](Self::change_slot)): one more has the value that is
    /// there while it is compared, and nothing is written into the slot if the store has changed then.
    #[inline(never)]
    pub(crate) fn write_in_place<S: StyledValue>(
        &self,
        owner: &FerroObject,
        property: &'static StoredProperty<S>,
        value: &mut UnboxedShared<'_>,
        may_be_refused: bool,
    ) -> bool {
        let prop = property.as_property();
        if self.bloom_mask.get() & bloom_bit(prop.id()) == 0 {
            return false;
        }
        if may_be_refused && property.is_checked() {
            // A value that goes the other way is checked there.
            let has_place = match self.find_inline_index(prop.id()) {
                Some(idx) => self.own_shared::<S>(idx).is_some(),
                None => self.get_rare_effective_value(prop).is_some_and(|effective| cast_effective_value::<S>(&*effective).own_shared().is_some()),
            };
            if !has_place {
                return false;
            }
            // SAFETY: a check is lent the value, and keeps none.
            if !property.is_valid(&of_shared(unsafe { value.as_stored() })) {
                prop.value_not_valid();
                return true;
            }
        }
        self.value_changes(owner);
        let Some(idx) = self.find_inline_index(prop.id()) else {
            let Some(effective) = self.get_rare_effective_value(prop) else { return false };
            return cast_effective_value::<S>(&*effective).write_in_place(owner, value);
        };
        let Some(held) = self.own_shared::<S>(idx) else { return false };
        let generation = self.value_generation();
        let Some(is_equal) = value.is_equal_to(&held) else { return false };
        if self.value_generation() != generation || held.owners() != 2 {
            return false;
        }
        self.advance_value_generation();
        // SAFETY: a short look, and the slot at `idx` is that of the property still.
        if meta_borrow_count(unsafe { *(&*self.inline_meta.get()).get_unchecked(idx) }) != 0 {
            slot_is_borrowed();
        }
        // SAFETY: they were compared, and nobody has the value but the slot and `held`.
        unsafe { value.swap(&held) };
        if !is_equal {
            // SAFETY: who is told is lent the value before, and keeps none.
            let previous = of_shared::<S>(unsafe { value.as_stored() });
            notify_inline_value_changed::<S>(owner, prop, &previous, &of_shared(held), BindingPriority::LocalValue);
        }
        true
    }

    /// The value in the slot at `idx`, if nobody has it but the slot: one more has it then.
    #[inline(always)]
    fn own_shared<S: StyledValue>(&self, idx: usize) -> Option<StoredShared> {
        // SAFETY: the slot at `idx` holds an initialized `S`, which is looked at without a call to others.
        let payload = unsafe { *(&*self.inline_payloads.get()).get_unchecked(idx) };
        let place = if fits_inline_payload::<S>() { std::ptr::from_ref(&payload).cast() } else { soa_arena_ptr::<S>(payload) };
        // SAFETY: as above.
        own_shared(unsafe { &*place })
    }

    /// Puts a value into the slot at `idx` and gives the one that was there.
    #[inline(always)]
    fn replace_in_slot<S: StyledValue>(&self, idx: usize, value: S) -> S {
        self.advance_value_generation();
        // SAFETY: a short change with no call to others, and the slot at `idx` holds an initialized `S`.
        unsafe {
            if meta_borrow_count(*(&*self.inline_meta.get()).get_unchecked(idx)) != 0 {
                slot_is_borrowed();
            }
            replace_soa_value::<S>((&mut *self.inline_payloads.get()).get_unchecked_mut(idx), value)
        }
    }

    /// Sets a local `Option<String>` styled property without allocating a `String` when
    /// the effective value (inline slot or rare effective value) is already an uncoerced local
    /// value equal to `value`.
    pub fn set_local_option_str(
        &self,
        owner: &FerroObject,
        property: &'static StyledProperty<Option<String>>,
        value: Option<&str>,
    ) {
        if property.validate_value().is_none() {
            #[cfg(all(debug_assertions, feature = "hot-reload"))]
            self.record_local_write(property.as_property());
            let id = property.id();
            if (self.bloom_mask.get() & bloom_bit(id)) != 0 {
                if let Some(idx) = self.find_inline_index(id) {
                    // SAFETY: slot at `idx` was written exclusively for `StyledProperty<Option<String>>`.
                    let payload = unsafe { *(&*self.inline_payloads.get()).get_unchecked(idx) };
                    let place: *const Option<String> = if fits_inline_payload::<Option<String>>() {
                        std::ptr::from_ref(&payload).cast()
                    } else {
                        soa_arena_ptr::<Option<String>>(payload)
                    };
                    if unsafe { (&*place).as_deref() == value } {
                        return;
                    }
                }
            }
            if self.has_rare_values() {
                // SAFETY: `has_rare_values()` guarantees `self.rare` is initialized.
                let rare = unsafe { self.rare.get().unwrap_unchecked() };
                let unchanged = {
                    let values = rare.effective_values.borrow();
                    Self::find(&values, id).is_some_and(|index| {
                        cast_effective_value::<Option<String>>(&*values[index].1)
                            .is_uncoerced_local_option_str_equal(value)
                    })
                };
                if unchanged {
                    return;
                }
            }
        }
        let _ = self.set_stored_value(owner, property.stored(), value.map(str::to_owned), BindingPriority::LocalValue);
    }

    /// Whether a property gets a slot of its own without a look at what the store has: it has nothing for it, which the Bloom bit says, and a slot
    /// is free.
    #[inline(always)]
    fn is_slot_free_at_once(&self, id: u32) -> bool {
        (self.bloom_mask.get() & bloom_bit(id)) == 0
            && self.inline_len() < INLINE_SLOTS
            && id < u16::MAX as u32
            && !self.has_higher_than_local_frames()
    }

    /// The effective value a local value of a property goes to that has neither a slot nor an effective value, for every type of value; `None` where
    /// the property gets a slot of its own. `fits` says whether a value of the property fits in one.
    #[inline(never)]
    fn effective_for_local(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        fits: bool,
    ) -> Option<EffectiveValueRef> {
        let has_slot = fits
            && self.inline_len() < INLINE_SLOTS
            && property.id() < u16::MAX as u32
            && !self.has_higher_than_local_frames()
            && !property.coerces(|| owner.get_type());
        if has_slot { None } else { Some(self.get_or_add_effective_value(owner, property)) }
    }

    /// Whether there is a slot for a property, and the store has no value of its own for it.
    #[inline(never)]
    fn has_free_slot_for(&self, id: u32) -> bool {
        self.inline_len() < INLINE_SLOTS && self.find_inline_index(id).is_none() && !self.has_rare_value_for(id)
    }

    /// Makes the first free slot, which there is, that of a value `write_soa_value` wrote, of a property that has none.
    #[inline(never)]
    fn append_inline_slot(&self, prop: &'static FerroProperty, meta: u16, payload: u64) {
        let at = self.inline_len();
        debug_assert!(at < INLINE_SLOTS);
        self.advance_value_generation();
        // SAFETY: `at < INLINE_SLOTS` and slot is unoccupied.
        unsafe {
            *(&mut *self.inline_ids.get()).get_unchecked_mut(at) = prop.id() as u16;
            *(&mut *self.inline_meta.get()).get_unchecked_mut(at) = meta;
            *(&mut *self.inline_payloads.get()).get_unchecked_mut(at) = payload;
        }
        self.set_inline_len(at + 1);
        self.bloom_mask.set(self.bloom_mask.get() | bloom_bit(prop.id()));
    }

    /// Gives a property that has no local value one, over the value of a style or the default, and tells nobody: the value before. `None`, with
    /// nothing done, where the store has more to look at: another value of the object, one above the local ones, one it inherits, or changes that
    /// are told now ([`crate::language_binding::put_over`]).
    #[cfg(feature = "language-binding")]
    pub(crate) fn put_local_over<S: StyledValue>(&self, prop: &'static FerroProperty, value: S, default: impl FnOnce() -> Option<S>) -> Option<S> {
        let id = prop.id();
        if self.flag(FLAG_HAS_HIGHER_THAN_LOCAL_FRAMES | style_part::FLAG_STYLE_GOING)
            || !can_store_in_compact_slot::<S>()
            || prop.inherits()
            || id >= u16::MAX as u32
            || !self.has_free_slot_for(id)
        {
            return None;
        }
        let generation = self.value_generation();
        let before = self.style_stored::<S>(id).or_else(default)?;
        // A clone may be code of a program, which writes values: the slot may be taken.
        if !S::CLONE_RUNS_NO_PROGRAM_CODE.is_stated() && self.value_generation() != generation {
            return None;
        }
        #[cfg(all(debug_assertions, feature = "hot-reload"))]
        self.record_local_write(prop);
        // SAFETY: the slot takes the value over.
        let (meta, payload) = unsafe { write_soa_value::<S>(prop, value) };
        self.append_inline_slot(prop, meta, payload);
        Some(before)
    }

    /// Whether two properties both have a local value in a slot that nobody is lent, while no change of the looks is told: [`exchange`](Self::exchange) goes by it.
    #[cfg(feature = "language-binding")]
    #[inline]
    pub(crate) fn slots_of(&self, one: &FerroProperty, other: &FerroProperty) -> Option<(usize, usize)> {
        // SAFETY: a short look, and `at` is that of a slot.
        let is_free = |at: &usize| unsafe { meta_borrow_count((&*self.inline_meta.get())[*at]) == 0 };
        let slot = |property: &FerroProperty| self.find_inline_index(property.id()).filter(is_free);
        if self.flag(style_part::FLAG_STYLE_GOING) { None } else { slot(one).zip(slot(other)) }
    }

    /// Puts other values into the slots of two properties and tells nobody: those that were there. `None`, with nothing done and `values` not called, where they
    /// have no slots for it ([`crate::language_binding::exchange`]).
    #[cfg(feature = "language-binding")]
    pub(crate) fn exchange<S: StyledValue, U: StyledValue>(&self, one: &'static FerroProperty, other: &'static FerroProperty, values: impl FnOnce() -> (S, U)) -> Option<(S, U)> {
        let (at, beside) = self.slots_of(one, other)?;
        #[cfg(all(debug_assertions, feature = "hot-reload"))]
        [one, other].into_iter().for_each(|property| self.record_local_write(property));
        let (value, other) = values();
        Some((self.replace_in_slot(at, value), self.replace_in_slot(beside, other)))
    }

    #[inline]
    fn has_rare_value_for(&self, id: u32) -> bool {
        self.has_rare_values()
            && self
                .rare
                .get()
                .is_some_and(|rare| Self::value_in(&rare.effective_values.borrow(), id).is_some())
    }

    /// The value of a styled property: the inline slot, else the rare effective value,
    /// else the inherited value, else the default value.
    // Inlined into the accessors: a local value and the default one. The other places are functions of their own.
    #[inline]
    pub fn get_value<T: StyledValue>(&self, owner: &FerroObject, property: &'static StyledProperty<T>) -> T {
        // <!> Performance critical method.
        let id = property.id();
        if (self.bloom_mask.get() & bloom_bit(id)) != 0 {
            if let Some(stored) = self.try_read_inline_stored::<T::Storage>(id) {
                // SAFETY: a slot has what `StyledProperty<T>` stored.
                return unsafe { T::from_storage_trusted(stored) };
            }
            return self.get_given_value(owner, property.stored());
        }
        if property.inherits() && property.as_property().holders() != 0 {
            return self.get_value_from_elsewhere(owner, property.stored());
        }
        property.get_default_value_for(owner)
    }

    /// Clones a value of `T` in place when [`is_cloned_in_place::<T>`] holds (zero re-entrancy / hold overhead).
    #[inline(always)]
    unsafe fn clone_given_in_place<T: StyledValue>(place: *const T) -> T {
        debug_assert!(is_cloned_in_place::<T>());
        if T::CLONE_RUNS_NO_PROGRAM_CODE.is_stated() {
            // SAFETY: caller guarantees a valid `T` at `place`.
            unsafe { (*place).clone() }
        } else {
            // SAFETY: `!needs_drop::<T>()`; copy bytes first before calling `Clone`.
            unsafe { place.cast::<MaybeUninit<T>>().read().assume_init_ref().clone() }
        }
    }

    #[inline(never)]
    fn lookup_given_raw(&self, id: u32, allow_in_place: bool) -> (*const (), *const ValueStoreRareExt) {
        let word = self.rare.raw_word();
        if word.is_null() {
            return (std::ptr::null(), std::ptr::null());
        }
        let addr = word.addr();
        if addr & side_cell::IS_STATE != 0 {
            if allow_in_place && !self.flag(style_part::FLAG_STYLE_GOING) {
                // SAFETY: `IS_STATE` marks a non-null `StyleState` pointer owned by `SideCell`.
                let state = unsafe { &*(word.map_addr(|a| a & !side_cell::IS_STATE) as *const crate::styling::engine::StyleState) };
                if let Some(winner) = state.winner(id) {
                    #[cfg(test)]
                    template_part::count_asked();
                    return (winner.data(), std::ptr::null());
                }
            }
            return (std::ptr::null(), std::ptr::null());
        }
        if addr & side_cell::IS_TEMPLATE != 0 {
            if allow_in_place && !self.flag(style_part::FLAG_STYLE_GOING) {
                // SAFETY: `IS_TEMPLATE` marks a non-null `TemplatePart` pointer owned by `SideCell`.
                let part = unsafe {
                    template_part::Part::new(std::ptr::NonNull::new_unchecked(
                        word.map_addr(|a| a & !side_cell::MARKS) as *mut template_part::TemplatePart,
                    ))
                };
                match unsafe { part.direct_data_of(id) } {
                    template_part::DirectData::Found(ptr) => {
                        #[cfg(test)]
                        template_part::count_asked();
                        return (ptr, std::ptr::null());
                    }
                    template_part::DirectData::Indirect => return (std::ptr::null(), std::ptr::null()),
                    template_part::DirectData::Miss => {}
                }
                if let Some(winner) = unsafe { part.style_ref() }.and_then(|s| s.winner(id)) {
                    #[cfg(test)]
                    template_part::count_asked();
                    return (winner.data(), std::ptr::null());
                }
            }
            return (std::ptr::null(), std::ptr::null());
        }
        (std::ptr::null(), word as *const ValueStoreRareExt)
    }

    #[inline(never)]
    fn lookup_rare_style_ptr(&self, rare: &ValueStoreRareExt, id: u32, allow_in_place: bool) -> *const () {
        if allow_in_place && !self.flag(style_part::FLAG_STYLE_GOING) && !self.flag(template_part::FLAG_TEMPLATE_PART) {
            if let Some(winner) = unsafe { rare.style.peek() }.and_then(|s| s.winner(id)) {
                #[cfg(test)]
                template_part::count_asked();
                return winner.data();
            }
        }
        std::ptr::null()
    }

    /// The value of a property without a slot, for which the object may have another one: its effective value, which is where all that has more than one
    /// source is, or that of a template or the state its styles give it. What is left is a function of its own, so that this one saves no registers for it.
    /// The type-independent SideCell/StyleState/TemplatePart dispatch lives in `lookup_given_raw` once for the whole binary.
    #[inline(never)]
    fn get_given_value<T: StyledValue>(&self, owner: &FerroObject, property: &'static StoredProperty<T::Storage>) -> T {
        let id = property.as_property().id();
        let (direct, rare_ptr) = self.lookup_given_raw(id, is_cloned_in_place::<T>());
        if !direct.is_null() {
            // SAFETY: what a style or template gives a property is of the value type of the property.
            return unsafe { Self::clone_given_in_place(direct.cast::<T>()) };
        }
        if !rare_ptr.is_null() {
            // SAFETY: non-null with low tag bits clear is the owned `Box<ValueStoreRareExt>`.
            let rare = unsafe { &*rare_ptr };
            if let Some(stored) = self.read_effective_in::<T::Storage>(rare, id) {
                // SAFETY: an effective value has what `StyledProperty<T>` stored.
                return unsafe { T::from_storage_trusted(stored) };
            }
            let style_ptr = self.lookup_rare_style_ptr(rare, id, is_cloned_in_place::<T>());
            if !style_ptr.is_null() {
                return unsafe { Self::clone_given_in_place(style_ptr.cast::<T>()) };
            }
        }
        self.get_value_from_elsewhere(owner, property)
    }

    /// The value of a property without a slot, an effective value and one of the state: that of a template, of a state that goes or of the parent, or the
    /// default one.
    #[inline(never)]
    fn get_value_from_elsewhere<T: StyledValue>(&self, owner: &FerroObject, property: &'static StoredProperty<T::Storage>) -> T {
        let prop = property.as_property();
        if !prop.inherits() {
            if let Some(given) = self.given_data(prop.id()) {
                // SAFETY: what a template or a style gives a property is of the value type of the property, and in the box they give.
                return unsafe { clone_in_place(given.cast::<T>(), || self.given_value(prop.id())) };
            }
        }
        // SAFETY: the metadata of the property and the holders have what `StyledProperty<T>` stored.
        unsafe { T::from_storage_trusted(self.get_inherited_or_default::<T::Storage>(owner, property)) }
    }

    /// Out-of-line inheritance + default lookup monomorphized only on storage type `S` (17 types instead of every `T`).
    #[inline(never)]
    fn get_inherited_or_default<S: StyledValue>(&self, owner: &FerroObject, property: &'static StoredProperty<S>) -> S {
        let prop = property.as_property();
        let inherited = if prop.inherits() { self.inherited_value::<S>(prop) } else { None };
        inherited.unwrap_or_else(|| property.get_default_value_for(owner))
    }

    /// The value of a property as the store keeps it, for who is lent one of another type.
    #[inline(never)]
    pub(crate) fn get_stored_value<S: StyledValue>(&self, owner: &FerroObject, property: &'static StoredProperty<S>) -> S {
        let prop = property.as_property();
        let stored = self.own_stored::<S>(prop).or_else(|| if prop.inherits() { self.inherited_value::<S>(prop) } else { None });
        stored.unwrap_or_else(|| property.get_default_value_for(owner))
    }

    pub fn with_value<T: StyledValue, R>(
        &self,
        owner: &FerroObject,
        property: &'static StyledProperty<T>,
        read: impl FnOnce(&T) -> R,
    ) -> R {
        let id = property.id();
        // Without its bit in the mask the object has no value of its own.
        let mut effective = None;
        if (self.bloom_mask.get() & bloom_bit(id)) != 0 {
            if let Some(idx) = self.find_inline_index(id) {
                // SAFETY: short read-only copy of metadata & payload word.
                let (meta, payload) = unsafe {
                    (
                        *(&*self.inline_meta.get()).get_unchecked(idx),
                        *(&*self.inline_payloads.get()).get_unchecked(idx),
                    )
                };
                if meta_is_in_arena(meta) {
                    // Borrow directly from the stable heap chunk with ZERO cloning and ZERO TLS;
                    // `guard` prevents mutating this property during `read`.
                    let _guard = self.lend_slot(idx);
                    // SAFETY: `ptr` points into a stable heap chunk kept alive while borrowed.
                    let ptr = soa_arena_ptr::<T::Storage>(payload);
                    return unsafe { T::with_storage_trusted(&*ptr, read) };
                } else if fits_inline_payload::<T::Storage>() && !std::mem::needs_drop::<T::Storage>() {
                    let _guard = self.lend_slot(idx);
                    // SAFETY: `T::Storage` is `<= 8 B` and `!needs_drop`; zero user `Clone` runs.
                    let copy = unsafe { read_soa_pod::<T::Storage>(payload) };
                    return unsafe { T::with_storage_trusted(&copy, read) };
                }
                // A handle with something to release, which is in the word of the slot: `read` gets a handle of its own, as whoever asks for the value does. The
                // value stays in its slot, where the next write finds it, and `read` may do with the property what it wants.
                let place = std::ptr::from_ref(&payload).cast::<T::Storage>();
                // SAFETY: the slot holds a `T::Storage` that fits into its word, and it stays there as long as the slot is lent.
                let held = unsafe { clone_in_place(place, || self.lend_slot(idx)) };
                // SAFETY: the slots of a property are made for `StyledProperty<T>`.
                return unsafe { T::with_storage_trusted(&held, read) };
            }
            effective = self.get_rare_effective_value(property.as_property());
            if effective.is_none() && !property.inherits() {
                // The box is held while it is read.
                if let Some((value, _)) = self.given_value(id) {
                    let value: &dyn Any = (*value).as_any();
                    debug_assert!(value.is::<T>());
                    // SAFETY: what a template or a style gives a property is of the value type of the property.
                    return read(unsafe { &*(value as *const dyn Any as *const T) });
                }
            }
        }
        if effective.is_none() && property.inherits() {
            if let Some((holder, idx)) = self.holder_with_slot(property) {
                // SAFETY: a short look, and `idx` is that of a slot.
                if unsafe { meta_borrow_count((&*holder.values().inline_meta.get())[idx]) } + 1 < META_BORROW_MAX {
                    return holder.values().with_value(&holder, property, read);
                }
                // One inside the other, as many look at the value of one holder as a tree has levels, and a slot is lent to a few only.
                let held = self.inherited_value::<T::Storage>(property.as_property()).expect("the holder has a value");
                // SAFETY: a holder has what `StyledProperty<T>` stored.
                return unsafe { T::with_storage_trusted(&held, read) };
            }
            effective = self.try_get_inherited_value(property);
        }
        match effective {
            // SAFETY: effective value slot was created exclusively for `StyledProperty<T>`.
            Some(value) => cast_effective_value::<T::Storage>(&*value)
                .with_value(|value| unsafe { T::with_storage_trusted(value, read) }),
            // SAFETY: the metadata of the property has values made for `StyledProperty<T>`.
            None => unsafe { T::with_storage_trusted(property.stored().get_metadata_for(owner).default_value(), read) },
        }
    }

    /// The nearest holder above with a value of an inherited property, where it has that in a slot and is one of those that are asked each time ([`NEAR_HOLDERS`]), with the number of the
    /// slot: who looks at the value there leaves it there, for the next write of it.
    fn holder_with_slot(&self, property: &FerroProperty) -> Option<(Ref<FerroObject>, usize)> {
        let id = property.id();
        if property.holders() == 0 {
            return None;
        }
        let mut holder = self.inheritance_ancestor()?;
        for _ in 0..=NEAR_HOLDERS {
            let values = holder.values();
            if values.bloom_mask.get() & bloom_bit(id) != 0 {
                if let Some(idx) = values.find_inline_index(id) {
                    return Some((holder, idx));
                }
                if values.has_rare_value_for(id) {
                    return None;
                }
            }
            let above = values.holder_above(&holder)?;
            holder = above;
        }
        None
    }

    /// The value an inherited property has from the parent, if it has one. The nearest holder is looked at here, which is the one that has it nearly
    /// always.
    #[inline(never)]
    pub(crate) fn inherited_value<S: StyledValue>(&self, prop: &'static FerroProperty) -> Option<S> {
        if prop.holders() == 0 {
            return None;
        }
        // One place after the other: a value that is found goes to who asks at once, and the last place is the last call.
        if is_cloned_in_place::<S>() {
            use crate::utilities::OptionCellWeakExt;
            // SAFETY: nothing of the holder is needed once code of others may run.
            if let Some(Some(value)) = unsafe { self.inheritance_ancestor.with_live(|holder| holder.values().read_own::<S>(prop.id())) } {
                return Some(value);
            }
        } else if let Some(value) = self.inheritance_ancestor().and_then(|holder| holder.values().read_own::<S>(prop.id())) {
            // The holder was held as long as the clone was made.
            return Some(value);
        }
        self.held_further_up::<S>(prop)
    }

    /// The value of a property that the object has in a slot or an effective value. A property that inherits its value has no other of the object itself
    /// ([`with_given`](Self::with_given)).
    #[inline(always)]
    pub(crate) fn read_own<S: StyledValue>(&self, id: u32) -> Option<S> {
        if (self.bloom_mask.get() & bloom_bit(id)) == 0 {
            return None;
        }
        match self.try_read_inline_stored::<S>(id) {
            Some(value) => Some(value),
            None => self.read_effective::<S>(id),
        }
    }

    /// The value the object has of its own, as the store keeps it, from wherever it is: for those who are in no hurry.
    #[inline(never)]
    fn own_stored<S: StyledValue>(&self, property: &'static FerroProperty) -> Option<S> {
        let id = property.id();
        if (self.bloom_mask.get() & bloom_bit(id)) == 0 {
            return None;
        }
        // What a style gives an inheriting property is an effective value.
        self.read_own::<S>(id).or_else(|| if property.inherits() { None } else { self.style_stored::<S>(id) })
    }

    /// The inherited value from the holders above the nearest one, which has none, read where it is: a slot of a holder stays a slot.
    #[inline(never)]
    fn held_further_up<S: StyledValue>(&self, prop: &'static FerroProperty) -> Option<S> {
        let mut holder = self.inheritance_ancestor()?;
        for _ in 0..NEAR_HOLDERS {
            let above = holder.values().holder_above(&holder)?;
            holder = above;
            if let Some(value) = holder.values().own_stored::<S>(prop) {
                return Some(value);
            }
        }
        holder.values().inherited_by_holder(&holder, prop).map(|value| cast_effective_value::<S>(&*value).value())
    }

    pub fn is_animating(&self, property: &FerroProperty) -> bool {
        if !self.has_rare_values() {
            return false;
        }
        self.get_rare_effective_value(property)
            .is_some_and(|v| v.priority() <= BindingPriority::Animation)
    }

    /// Whether the value of a property is its base value: neither an animation nor a value that was set over that of a style stands before it.
    pub(crate) fn shows_base_value(&self, property: &FerroProperty) -> bool {
        self.get_rare_effective_value(property).is_none_or(|value| value.priority() > BindingPriority::Animation && !value.is_overriden_current_value())
    }

    // The answer of an object that never had a value with the bit is inlined: that is most of the objects a value is inherited to.
    #[inline(always)]
    pub fn is_set(&self, property: &FerroProperty) -> bool {
        let id = property.id();
        (self.bloom_mask.get() & bloom_bit(id)) != 0 && self.holds(id)
    }

    /// Whether the object has no value of its own for either of two properties: for most objects two bits say that.
    #[inline]
    pub(crate) fn has_neither(&self, one: &FerroProperty, other: &FerroProperty) -> bool {
        self.bloom_mask.get() & (bloom_bit(one.id()) | bloom_bit(other.id())) == 0 || !self.is_set(one) && !self.is_set(other)
    }

    fn holds(&self, id: u32) -> bool {
        self.find_inline_index(id).is_some() || self.has_rare_value_for(id) || self.with_given(id, |_| ()).is_some()
    }

    pub fn has_local_value_binding(&self, property: &FerroProperty) -> bool {
        self.local_bindings_opt().is_some_and(|local| local.of(property.id(), |_| ()).is_some())
    }

    pub fn coerce_value(&self, owner: &FerroObject, property: &'static FerroProperty) {
        match self.get_or_promote_effective_value(owner, property) {
            Some(v) => v.coerce_value(owner),
            None => {
                if let Some(codec) = property.styled_codec_if_any() {
                    codec.coerce_default_value(owner);
                }
            }
        }
    }

    pub fn reset_coercion(&self, owner: &FerroObject, property: &'static FerroProperty) {
        if let Some(value) = self.get_or_promote_effective_value(owner, property) {
            value.reset_coercion(owner);
            if value.can_remove() {
                self.remove_effective_value(owner, property);
                value.dispose_and_raise_unset(owner);
            }
        }
    }

    /// [`coerce_stored_default`](Self::coerce_stored_default) of the typed view of a property.
    #[cfg(test)]
    pub(crate) fn coerce_default_value<T: StyledValue>(&self, owner: &FerroObject, property: &'static StyledProperty<T>) {
        self.coerce_stored_default(owner, property.stored());
    }

    /// Coerces the default value of a property.
    #[inline]
    pub(crate) fn coerce_stored_default<S: StyledValue>(&self, owner: &FerroObject, property: &'static StoredProperty<S>) {
        if !property.as_property().has_coercion() {
            return;
        }
        let metadata = property.get_metadata_for(owner);
        if metadata.coercion().is_none() {
            return;
        }
        self.coerce_default_stored_value(owner, property.as_property(), &metadata);
    }

    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn coerce_default_stored_value<S: StyledValue>(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        metadata: &Rc<StyledPropertyMetadata<S>>,
    ) {
        let Some(coercion) = metadata.coercion() else { return };
        coercion.coerce_default(
            metadata,
            owner,
            &CoercedDefaultFactory { store: self, owner, property },
            DefaultCoercionOperations {
                equals: <S as PartialEq>::eq,
                set_default: EffectiveValue::<S>::set_coerced_default_value_and_raise,
            },
        );
    }

    pub fn get_base_value<T: StyledValue>(&self, property: &'static StyledProperty<T>) -> Option<T> {
        // SAFETY: slot was created exclusively for `StyledProperty<T>`.
        self.get_stored_base_value::<T::Storage>(property).map(|v| unsafe { T::from_storage_trusted(v) })
    }

    pub(crate) fn unanimated_value<T: StyledValue>(
        &self,
        owner: &FerroObject,
        property: &'static StyledProperty<T>,
    ) -> T {
        self.get_base_value(property).unwrap_or_else(|| {
            let inherited = if property.inherits() { self.inherited_value::<T::Storage>(property.as_property()) } else { None };
            // SAFETY: a holder has what `StyledProperty<T>` stored.
            inherited.map_or_else(|| property.get_default_value_for(owner), |stored| unsafe { T::from_storage_trusted(stored) })
        })
    }

    /// Non-generic form of [`unanimated_value`](Self::unanimated_value): the base
    /// value, or the inherited / default value if there is no stored base.
    pub(crate) fn unanimated_value_boxed(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
    ) -> BoxedValue {
        if let Some(base) = self.get_boxed_base_value(property) {
            return base;
        }
        if property.inherits() {
            if let Some(inherited) = self.try_get_inherited_value(property) {
                return inherited.boxed_value();
            }
        }
        property.routes().route_get_default_value(owner.get_type())
    }

    fn get_stored_base_value<S: StyledValue>(&self, property: &FerroProperty) -> Option<S> {
        let id = property.id();
        if (self.bloom_mask.get() & bloom_bit(id)) == 0 {
            return None;
        }
        if let Some(val) = self.try_read_inline_stored::<S>(id) {
            return Some(val);
        }
        let Some(effective) = self.get_rare_effective_value(property) else { return self.style_stored::<S>(id) };
        cast_effective_value::<S>(&*effective).try_get_base_value()
    }

    pub fn get_local_value<T: StyledValue>(&self, property: &'static StyledProperty<T>) -> Option<T> {
        // SAFETY: slot was created exclusively for `StyledProperty<T>`.
        self.get_stored_local_value::<T::Storage>(property).map(|v| unsafe { T::from_storage_trusted(v) })
    }

    fn get_stored_local_value<S: StyledValue>(&self, property: &FerroProperty) -> Option<S> {
        let id = property.id();
        if (self.bloom_mask.get() & bloom_bit(id)) == 0 {
            return None;
        }
        if let Some(val) = self.try_read_inline_stored::<S>(id) {
            return Some(val);
        }
        let effective = self.get_rare_effective_value(property)?;
        cast_effective_value::<S>(&*effective).try_get_local_value()
    }

    /// Finds the effective value of an inherited property on the nearest
    /// ancestor that has one.
    ///
    /// Only holders of inherited values are asked. The nearest ones ([`NEAR_HOLDERS`]) are asked each time: that costs as much as to look into a list.
    /// What is further up is kept by the next one, for everybody below it, and not by each object that asks: who has the same holders inherits the same.
    pub fn try_get_inherited_value(&self, property: &'static FerroProperty) -> Option<EffectiveValueRef> {
        debug_assert!(property.inherits());
        if property.holders() == 0 {
            return None;
        }
        let mut holder = self.inheritance_ancestor()?;
        for _ in 0..NEAR_HOLDERS {
            if let Some(value) = holder.values().get_or_promote_effective_value(&holder, property) {
                return Some(value);
            }
            let above = holder.values().holder_above(&holder)?;
            holder = above;
        }
        let store = holder.values();
        store.get_or_promote_effective_value(&holder, property).or_else(|| store.inherited_by_holder(&holder, property))
    }

    /// The holder that a holder inherits from.
    #[inline]
    pub(crate) fn holder_above(&self, owner: &Ref<FerroObject>) -> Option<Ref<FerroObject>> {
        self.inheritance_ancestor().filter(|above| !above.ptr_eq(owner))
    }

    /// What a holder of inherited values that has none for the property inherits itself: found at the generation of the inherited values and kept
    /// until it moves. A holder that comes elsewhere lets go of it (`on_inheritance_ancestor_changed`).
    #[inline(never)]
    fn inherited_by_holder(&self, owner: &Ref<FerroObject>, property: &'static FerroProperty) -> Option<EffectiveValueRef> {
        let mut holder = self.holder_above(owner);
        let known = holder.as_ref().map(|_| self.seldom().inherited_lookups.get_or_init(Box::default))?;
        let generation = inheritance_generation::current();
        if known.generation.get() == generation {
            if let Some((_, found)) = known.found.borrow().iter().find(|(id, _)| *id == property.id()) {
                return found.clone();
            }
        }
        let mut found = None;
        while let Some(above) = holder {
            found = above.values().get_or_promote_effective_value(&above, property);
            if found.is_some() {
                break;
            }
            holder = above.values().holder_above(&above);
        }
        let before = if known.generation.replace(generation) == generation { Vec::new() } else { known.found.take() };
        known.found.borrow_mut().push((property.id(), found.clone()));
        // A value that goes may ask for others.
        drop(before);
        found
    }

    /// [`create_stored_effective_value`](Self::create_stored_effective_value) of the typed view
    /// of a property.
    #[cfg(test)]
    pub(crate) fn create_effective_value<T: StyledValue>(
        &self,
        owner: &FerroObject,
        property: &'static StyledProperty<T>,
    ) -> Rc<EffectiveValue<T::Storage>> {
        self.create_stored_effective_value(property.as_property(), property.stored().get_metadata_for(owner))
    }

    /// A new effective value of a property with its `metadata` for the class of the object.
    pub(crate) fn create_stored_effective_value<S: StyledValue>(
        &self,
        property: &'static FerroProperty,
        metadata: Rc<StyledPropertyMetadata<S>>,
    ) -> Rc<EffectiveValue<S>> {
        let inherited = if property.inherits() { self.try_get_inherited_value(property) } else { None };
        let inherited = inherited.as_deref().map(cast_effective_value::<S>);
        Rc::new(EffectiveValue::new(property, metadata, inherited))
    }

    fn ancestor_for(object: &Ref<FerroObject>) -> Option<Ref<FerroObject>> {
        if object.values().inherited_value_count() == 0 {
            object.values().parent_ancestor()
        } else {
            Some(object.clone())
        }
    }

    fn parent_ancestor(&self) -> Option<Ref<FerroObject>> {
        self.inheritance_ancestor()
    }

    pub fn set_inheritance_parent(&self, owner: &FerroObject, new_parent: Option<&Ref<FerroObject>>) {
        let old_ancestor = self.inheritance_ancestor();
        let new_ancestor = new_parent.and_then(Self::ancestor_for);

        let same = match (&old_ancestor, &new_ancestor) {
            (Some(a), Some(b)) => a.ptr_eq(b),
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        crate::perf_count!(InheritanceAncestorChanges);

        // Beside a holder there is nobody: what differs is all that is inherited from it, which it knows.
        #[cfg(feature = "language-binding")]
        if let (Some(holder), None) | (None, Some(holder)) = (&old_ancestor, &new_ancestor) {
            if let Some(record) = inherited_record::InheritedRecord::below(holder) {
                self.on_inheritance_ancestor_changed(owner, new_ancestor.as_ref());
                record.tell(owner, new_ancestor.is_some());
                return;
            }
        }

        let mut values: Vec<OldNewValue> =
            OLD_NEW_VALUES_POOL.try_with(|pool| pool.borrow_mut().pop()).ok().flatten().unwrap_or_default();

        let collect = |start: Option<Ref<FerroObject>>, visit: &mut dyn FnMut(&'static FerroProperty, &EffectiveValueRef)| {
            Self::for_each_holder(start, |holder, store| store.for_each_inherited_value(holder, &mut *visit));
        };

        collect(old_ancestor, &mut |property, value| {
            if !values.iter().any(|v| v.property.id() == property.id()) {
                values.push(OldNewValue { property, old: Some(value.clone()), new: None });
            }
        });

        collect(new_ancestor.clone(), &mut |property, value| {
            match values.iter_mut().find(|v| v.property.id() == property.id()) {
                Some(existing) => {
                    if existing.new.is_none() {
                        existing.new = Some(value.clone());
                    }
                }
                None => values.push(OldNewValue { property, old: None, new: Some(value.clone()) }),
            }
        });

        self.on_inheritance_ancestor_changed(owner, new_ancestor.as_ref());

        values.retain(|v| {
            crate::perf_count!(InheritedValuesCompared);
            let same = match (&v.old, &v.new) {
                (Some(a), Some(b)) => std::ptr::addr_eq(Rc::as_ptr(a), Rc::as_ptr(b)),
                _ => false,
            };
            if !same {
                crate::perf_count!(InheritedValuesDiffering);
            }
            !same
        });
        if !values.is_empty() {
            self.inherited_values_changed(owner, &values);
        }
        values.clear();

        let _ = OLD_NEW_VALUES_POOL.try_with(|pool| {
            let mut pool = pool.borrow_mut();
            if pool.len() < MAX_OLD_NEW_VALUES_POOL_SIZE {
                pool.push(values);
            }
        });
    }

    /// Calls `visit` for each holder of inherited values from `start` on, the nearest first.
    fn for_each_holder(start: Option<Ref<FerroObject>>, mut visit: impl FnMut(&Ref<FerroObject>, &ValueStore)) {
        let mut current = start;
        while let Some(ancestor) = current {
            let store = ancestor.values();
            visit(&ancestor, store);
            current = store.parent_ancestor_of(&ancestor);
        }
    }

    /// Calls `visit` for each value the store holds that others inherit.
    fn for_each_inherited_value(&self, owner: &FerroObject, mut visit: impl FnMut(&'static FerroProperty, &EffectiveValueRef)) {
        if self.inherited_value_count() > 0 && self.inline_len() > 0 {
            self.promote_inheriting_inline_slots(owner);
        }
        if let Some(rare) = self.rare.get() {
            for (_, value) in rare.effective_values.borrow().iter() {
                if value.property().inherits() {
                    visit(value.property(), value);
                }
            }
        }
    }

    fn parent_ancestor_of(&self, this_object: &Ref<FerroObject>) -> Option<Ref<FerroObject>> {
        match self.inheritance_ancestor() {
            Some(a) if a.ptr_eq(this_object) => {
                this_object.inheritance_parent().and_then(|p| Self::ancestor_for(&p))
            }
            other => other,
        }
    }

    pub fn on_binding_value_changed(&self, owner: &FerroObject, entry: &Rc<dyn IValueEntry>, priority: BindingPriority) {
        debug_assert!(priority != BindingPriority::LocalValue);
        let property = entry.property();
        let id = property.id();
        let existing = if (self.bloom_mask.get() & bloom_bit(id)) == 0 {
            None
        } else if self.inline_len() > 0 && self.find_inline_index(id).is_some() {
            if priority > BindingPriority::LocalValue && !self.has_higher_than_local_frames() {
                return;
            }
            self.promote_inline_slot(owner, property)
        } else {
            self.get_or_promote_effective_value(owner, property)
        };
        match existing {
            Some(existing) if !existing.changes_by_a_look() && self.changes_in_place(&existing, property, entry, priority) => {
                existing.set_and_raise(owner, entry, priority);
            }
            // An animation begins: no other one gives the property a value.
            Some(existing)
                if priority == BindingPriority::Animation
                    && existing.priority() > priority
                    && self.keeps_base(property, &existing)
                    && entry.has_value() =>
            {
                existing.set_and_raise(owner, entry, priority);
            }
            Some(existing) => {
                if priority <= existing.base_priority() {
                    self.reevaluate_effective_value(owner, property, Some(existing), Some(entry), false);
                }
            }
            None => self.add_value_of_source(owner, property, entry, priority),
        }
    }

    /// Whether a look at the property finds the base value as it is: an animation of it begins and ends without one. Each change of what gives the base
    /// value is told when it comes, but for what [`changes_in_place`](Self::changes_in_place) says, and an expression that was ended.
    fn keeps_base(&self, property: &'static FerroProperty, value: &EffectiveValueRef) -> bool {
        self.styling_count() == 0
            && value.is_settled()
            && !value.changes_by_a_look()
            && !property.has_coercion()
            && !self.waits_to_be_told(property.id())
            && !self.rare.get().is_some_and(|rare| rare.has_ended())
    }

    /// An animation of a property that has the value `existing` ended: `entry`, or the one of a binding that is in its frame no more.
    fn animation_ended(&self, owner: &FerroObject, property: &'static FerroProperty, existing: EffectiveValueRef, entry: Option<&Rc<dyn IValueEntry>>) {
        let is_other = |frame: &Rc<dyn ValueFrame>| {
            let is_its_own = |entry| frame.base().find_entry(property).is_some_and(|other| entry_ptr_eq(&other, entry));
            frame.has_say_in(property) && !entry.is_some_and(is_its_own)
        };
        let has_others = || {
            let frames = self.rare().frames.borrow();
            let mut animations = frames.iter().rev().take_while(|frame| frame.base().priority() <= BindingPriority::Animation);
            animations.any(is_other)
        };
        if existing.priority() == BindingPriority::Animation && self.keeps_base(property, &existing) && !has_others() {
            let _guard = self.evaluate();
            existing.end_animation(owner);
        } else {
            self.reevaluate_effective_value(owner, property, Some(existing), None, false);
        }
    }

    /// Whether the value of a property is the one of `entry`, which has another one now: that is written in its place, and no
    /// frame is looked at, as none of the others changed. An animation does this with every tick, but where a look finds more
    /// than its new value: another strongest entry, an explicit coercion, or the coercion of the base value, which is asked
    /// again. Below the animations the new value always counts: also over a value that was set over it, whether the style of
    /// `entry` is on or not, and before a stronger entry of its priority that the last look passed over. Not where a look at
    /// every property is on its way to this one.
    fn changes_in_place(
        &self,
        existing: &EffectiveValueRef,
        property: &'static FerroProperty,
        entry: &Rc<dyn IValueEntry>,
        priority: BindingPriority,
    ) -> bool {
        let is_base = existing.base_priority() == priority;
        self.styling_count() == 0
            && existing.priority() == priority
            && (is_base || priority == BindingPriority::Animation && !property.has_coercion() && !existing.changes_by_a_look())
            && existing.is_given_by(entry)
            && !self.waits_to_be_told(property.id())
            && entry.has_value()
    }

    /// A frame has another value of a property that nobody asked it for. What is below an animation is current all the same. Where the property has no value the
    /// frame is asked when it is on.
    #[cfg(feature = "language-binding")]
    pub(super) fn on_unasked_value_changed(&self, owner: &FerroObject, property: &'static FerroProperty, priority: BindingPriority) {
        if let Some(existing) = self.below_animation(property, priority) {
            self.reevaluate_effective_value(owner, property, Some(existing), None, false);
        }
    }

    /// The value of a property where one of this priority would be seen, if there were no animation.
    #[cfg(feature = "language-binding")]
    pub(super) fn below_animation(&self, property: &'static FerroProperty, priority: BindingPriority) -> Option<EffectiveValueRef> {
        self.get_rare_effective_value(property).filter(|existing| priority <= existing.base_priority())
    }

    /// A value that a source gives, where the property has none. Nobody asks whether the frame is on: a source that
    /// began while it was goes on until another value takes its place, and looks decide from then on. The next value of
    /// the source is not written in place therefore, where the frame may be off.
    fn add_value_of_source(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        entry: &Rc<dyn IValueEntry>,
        priority: BindingPriority,
    ) {
        if self.has_style() && self.waits_for_its_rule(entry) {
            return;
        }
        let effective = self.add_effective_value_and_raise(owner, property, entry, priority);
        if (self.has_style() || self.has_style_frames()) && !self.is_first_animation(entry, priority) && !self.is_given_by_a_look(property, entry) {
            effective.came_without_a_look();
        }
    }

    /// Whether `entry` is of the strongest animation of its property that runs: a look meets it before all else that gives the property a value.
    fn is_first_animation(&self, entry: &Rc<dyn IValueEntry>, priority: BindingPriority) -> bool {
        priority == BindingPriority::Animation
            && self.rare.get().is_some_and(|rare| {
                let frames = rare.frames.borrow();
                let mut animations = frames.iter().rev().take_while(|frame| frame.base().priority() <= BindingPriority::Animation);
                let first = animations.find(|frame| frame.is_active() && frame.has_say_in(entry.property()));
                first.and_then(|frame| frame.base().find_entry(entry.property())).is_some_and(|first| entry_ptr_eq(&first, entry))
            })
    }

    #[inline]
    pub fn on_frame_activation_changed(&self, owner: &FerroObject, frame: &Rc<dyn ValueFrame>) {
        match frame.base().entry_count() {
            0 => {}
            1 => {
                let property = frame.base().get_entry(0).property();
                let id = property.id();
                let current = if (self.bloom_mask.get() & bloom_bit(id)) == 0 {
                    None
                } else if self.inline_len() > 0 && self.find_inline_index(id).is_some() {
                    if frame.base().priority() > BindingPriority::LocalValue
                        && !self.has_higher_than_local_frames()
                    {
                        return;
                    }
                    self.promote_inline_slot(owner, property)
                } else {
                    self.get_or_promote_effective_value(owner, property)
                };
                self.reevaluate_effective_value(owner, property, current, None, false);
            }
            _ => self.reevaluate_effective_values(owner, None),
        }
    }

    pub fn on_inheritance_ancestor_changed(&self, owner: &FerroObject, ancestor: Option<&Ref<FerroObject>>) {
        crate::perf_count!(InheritanceAncestorWalkVisits);
        let is_self = ancestor.is_some_and(|a| {
            let a: &FerroObject = a;
            std::ptr::eq(a, owner)
        });
        if !is_self {
            self.inheritance_ancestor.set(ancestor.map(Ref::downgrade));
            if let Some(known) = self.rare.get().and_then(|rare| rare.seldom.get()?.inherited_lookups.get()) {
                drop(known.found.take());
            }
            if self.inherited_value_count() > 0 {
                // What is below this holder has the same nearest one, which inherits from another one itself: what the holders below it keep is
                // looked up again.
                if owner.has_inheritance_children() {
                    inheritance_generation::advance();
                }
                #[cfg(feature = "language-binding")]
                inherited_value_changes();
                return;
            }
        }
        owner.for_each_inheritance_child(|child| {
            child.values().on_inheritance_ancestor_changed(child, ancestor);
        });
    }

    pub fn on_inherited_effective_value_changed(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        old_value: &dyn Any,
        new_value: &dyn Any,
    ) {
        debug_assert!(property.inherits());
        #[cfg(feature = "language-binding")]
        let _below = crate::language_binding::Below::of(owner);
        #[cfg(feature = "language-binding")] if crate::language_binding::takes_inherited(owner, property, old_value, new_value) { return; }
        let change = InheritedChange { property, notifying: property.notifying(), old_value, new_value };
        owner.for_each_inheritance_child(|child| change.reaches(child));
    }

    pub fn on_local_value_binding_completed(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        observer: &dyn IDisposable,
    ) {
        let is_it = |binding: &LocalBinding| match binding {
            LocalBinding::Source(_, source) => std::ptr::addr_eq(Rc::as_ptr(source), std::ptr::from_ref(observer)),
            LocalBinding::Expression(_, expression) => std::ptr::addr_eq(Rc::as_ptr(expression), std::ptr::from_ref(observer)),
        };
        let ended = self.local_bindings_opt().and_then(|local| local.take(property.id(), is_it));
        if ended.is_some() {
            self.clear_value(owner, property);
        }
    }

    pub fn on_value_entry_removed(
        &self,
        owner: &FerroObject,
        frame: &Rc<dyn ValueFrame>,
        property: &'static FerroProperty,
    ) {
        if let Some(frame) = frame.as_any().downcast_ref::<style_part::EntryFrame>() {
            frame.lose(property);
            // The entry of a rule: a look that asked it begins anew, as with the frame of a style.
            self.frames_did_change();
        } else if frame.base().entry_count() == 0 {
            if let Some(rare) = self.rare.get() {
                let mut frames = rare.frames.borrow_mut();
                if let Some(index) = frames.iter().position(|f| frame_ptr_eq(f, frame)) {
                    frames.remove(index);
                    drop(frames);
                    self.note_frames();
                    self.frames_did_change();
                }
            }
        }
        if frame.base().priority() > BindingPriority::LocalValue
            && !self.has_higher_than_local_frames()
            && self.has_inline_slot_id(property.id())
        {
            return;
        }
        if let Some(existing) = self.get_or_promote_effective_value(owner, property) {
            if frame.base().priority() <= existing.priority() {
                self.animation_ended(owner, property, existing, None);
            } else if frame.base().priority() <= existing.base_priority() {
                // Under an animation nobody hears that the base value has gone: the next look finds what is there now.
                existing.came_without_a_look();
            }
        }
    }

    /// How often this thread looked at one property to find its value; the count begins anew.
    #[cfg(test)]
    pub(crate) fn take_looks() -> u32 {
        LOOKS.with(|looks| looks.replace(0))
    }

    /// Notes whether there are frames, and whether one of them is above the local values. One that is idle counts as absent.
    fn note_frames(&self) {
        let frames = self.rare().frames.borrow();
        let mut there = frames.iter().rev().map(|frame| frame.base()).filter(|frame| !frame.is_idle());
        // The strongest is the last one.
        let strongest = there.next().map(ValueFrameBase::priority);
        self.set_flag(FLAG_HAS_FRAMES, strongest.is_some());
        self.set_flag(FLAG_HAS_HIGHER_THAN_LOCAL_FRAMES, strongest.is_some_and(|priority| priority < BindingPriority::LocalValue));
    }

    #[cfg(test)]
    pub fn remove_frame(&self, owner: &FerroObject, frame: &Rc<dyn ValueFrame>) -> bool {
        let Some(rare) = self.rare.get() else { return false };
        let removed = {
            let mut frames = rare.frames.borrow_mut();
            frames.iter().position(|f| frame_ptr_eq(f, frame)).map(|i| frames.remove(i))
        };
        match removed {
            Some(frame) => {
                self.note_frames();
                frame.dispose();
                self.frames_did_change();
                self.reevaluate_effective_values(owner, None);
                true
            }
            None => false,
        }
    }

    pub fn remove_frames(&self, owner: &FerroObject, type_: FrameType) {
        self.remove_style_rules(type_);
        if !self.has_frames() {
            return;
        }
        self.remove_frames_where(owner, |frame| {
            frame.is_of_style() && frame.base().frame_priority().is_type(type_)
        });
    }

    pub fn remove_frames_where(&self, owner: &FerroObject, predicate: impl Fn(&Rc<dyn ValueFrame>) -> bool) {
        if !self.has_frames() {
            return;
        }
        let Some(rare) = self.rare.get() else { return };
        let removed: smallvec::SmallVec<[Rc<dyn ValueFrame>; 4]> = {
            let mut frames = rare.frames.borrow_mut();
            let mut removed = smallvec::SmallVec::new();
            let mut i = frames.len();
            while i > 0 {
                i -= 1;
                if predicate(&frames[i]) {
                    removed.push(frames.remove(i));
                }
            }
            removed
        };
        if !removed.is_empty() {
            self.note_frames();
            for frame in &removed {
                frame.dispose();
            }
            self.frames_did_change();
            self.reevaluate_effective_values(owner, None);
        }
    }

    /// Priority of a property directly stored in this store (inline or rare), without checking inheritance.
    #[inline]
    pub(super) fn get_direct_priority(&self, property: &FerroProperty) -> Option<BindingPriority> {
        let id = property.id();
        if (self.bloom_mask.get() & bloom_bit(id)) == 0 {
            return None;
        }
        if self.find_inline_index(id).is_some() {
            return Some(BindingPriority::LocalValue);
        }
        let effective = self.get_rare_effective_value(property).map(|v| v.priority());
        effective.or_else(|| self.given_value(id).map(|(_, priority)| priority))
    }

    /// Whether the effective value is one of `set_current_value`.
    pub fn is_overridden_current_value(&self, property: &FerroProperty) -> bool {
        self.get_rare_effective_value(property).is_some_and(|value| value.is_overriden_current_value())
    }

    /// Whether the object itself holds a value for `property` (local/style/template/animation or overridden current value),
    /// without walking the inheritance chain.
    #[cfg(feature = "language-binding")]
    #[inline]
    pub(crate) fn has_own_value(&self, property: &FerroProperty) -> bool {
        let id = property.id();
        if (self.bloom_mask.get() & bloom_bit(id)) == 0 {
            return false;
        }
        if self.find_inline_index(id).is_some() {
            return true;
        }
        if let Some(value) = self.get_rare_effective_value(property) {
            return value.priority() < BindingPriority::Inherited || value.is_overriden_current_value();
        }
        self.given_value(id).is_some_and(|(_, p)| p < BindingPriority::Inherited)
    }

    /// Generation bumped only when an inherited property is added to or removed from this store.
    #[cfg(feature = "language-binding")]
    #[inline]
    pub(super) fn inherited_generation(&self) -> u16 {
        self.rare.get().map_or(0, |rare| rare.inherited_generation.get())
    }

    /// The priority the property's effective value currently has.
    pub fn get_priority(&self, property: &'static FerroProperty) -> BindingPriority {
        match self.get_direct_priority(property) {
            Some(p) => p,
            None if property.inherits() && (self.holder_with_slot(property).is_some() || self.try_get_inherited_value(property).is_some()) => {
                BindingPriority::Inherited
            }
            None => BindingPriority::Unset,
        }
    }

    fn insert_frame(&self, owner: &FerroObject, frame: Rc<dyn ValueFrame>) -> usize {
        // The frame for the values of a template would have come with the first of them.
        let is_of_template = self.has_template_part()
            && frame.base().priority() == BindingPriority::Template
            && frame.as_any().is::<ImmediateValueFrame>();
        let index = self.place_frame(owner, frame, self.has_style() && !is_of_template);
        self.frames_did_change();
        if self.styling_count() > 0 {
            self.set_flag(FLAG_REEVALUATION_PENDING, true);
        }
        index
    }

    /// Puts a frame into the list, and says to nobody that it came.
    fn place_frame(&self, owner: &FerroObject, frame: Rc<dyn ValueFrame>, is_after_styles: bool) -> usize {
        let mut frames = self.rare().frames.borrow_mut();
        debug_assert!(!frames.iter().any(|f| frame_ptr_eq(f, &frame)));
        let base = frame.base();
        let (priority, is_higher) = (base.frame_priority(), base.priority() < BindingPriority::LocalValue);
        if !base.is_shared() {
            base.set_owner(Some(owner.to_weak()));
        }
        base.set_after_styles(is_after_styles);
        // Styles are applied from the weakest to the strongest: nearly every frame comes behind those that are there.
        let is_last = frames.last().is_none_or(|last| priority <= last.base().frame_priority());
        let index = if is_last { frames.len() } else { frames.partition_point(|f| priority <= f.base().frame_priority()) };
        frames.insert(index, frame);
        self.set_flag(FLAG_HAS_FRAMES, true);
        if is_higher {
            self.set_flag(FLAG_HAS_HIGHER_THAN_LOCAL_FRAMES, true);
        }
        index
    }

    pub(super) fn get_or_create_immediate_value_frame(
        &self,
        owner: &FerroObject,
        property: &FerroProperty,
        priority: BindingPriority,
    ) -> Rc<ImmediateValueFrame> {
        debug_assert!(priority != BindingPriority::LocalValue);
        if priority == BindingPriority::Template {
            // It has a value of that priority already.
            self.write_out_template_of(owner, property);
        }
        let index = self.binary_search_frame(FramePriority::new(priority, FrameType::Style));
        if index > 0 {
            if let Some(rare) = self.rare.get() {
                let frames = rare.frames.borrow();
                let candidate = &frames[index - 1];
                if candidate.base().priority() == priority && !candidate.base().contains(property) {
                    let any: Rc<dyn std::any::Any> = candidate.clone();
                    if let Ok(frame) = any.downcast::<ImmediateValueFrame>() {
                        return frame;
                    }
                }
            }
        }
        // What the template gave until now has its places among the entries of the frame before this one.
        if priority == BindingPriority::Template && self.has_template_part() && self.template_frame().is_some() {
            self.write_out_template(owner);
        }
        let result = ImmediateValueFrame::new(priority);
        self.insert_frame(owner, result.clone());
        result
    }

    #[inline(never)]
    fn get_or_add_effective_value(&self, owner: &FerroObject, property: &'static FerroProperty) -> EffectiveValueRef {
        match self.get_or_promote_effective_value(owner, property) {
            Some(existing) => existing,
            None => self.create_and_add_effective_value(owner, property),
        }
    }

    fn create_and_add_effective_value(&self, owner: &FerroObject, property: &'static FerroProperty) -> EffectiveValueRef {
        let value = property.styled_codec().create_effective_value(owner);
        self.add_effective_value(owner, property, value.clone());
        value
    }

    #[cfg(feature = "language-binding")]
    pub(crate) const NUMBER_PLACE: usize = std::mem::offset_of!(ValueStore, record_number);

    /// The generation of the effective values of the store.
    #[inline]
    pub(crate) fn record_number(&self) -> u32 {
        self.record_number.get()
    }

    #[inline]
    pub(crate) fn set_record_number(&self, number: u32) {
        self.record_number.set(number);
    }

    #[inline(always)]
    pub(crate) fn value_generation(&self) -> u32 {
        self.value_generation.get()
    }

    /// Records a change of an effective value of the store.
    #[inline]
    pub(crate) fn advance_value_generation(&self) {
        self.value_generation.set(self.value_generation.get().wrapping_add(1).max(1));
    }

    fn on_inherited_value_added(&self, owner: &FerroObject, property: &FerroProperty) {
        self.advance_value_generation();
        #[cfg(feature = "language-binding")]
        if let Some(rare) = self.rare.get() {
            rare.inherited_generation.set(rare.inherited_generation.get().wrapping_add(1));
        }
        property.add_holder();
        inheritance_generation::advance();
        #[cfg(feature = "language-binding")]
        inherited_value_changes();
        let count = self.inherited_value_count();
        self.set_inherited_value_count(count + 1);
        if count == 0 {
            self.on_inheritance_ancestor_changed(owner, Some(&owner.to_ref()));
        }
    }

    fn on_inherited_value_removed(&self, owner: &FerroObject, property: &FerroProperty) {
        self.advance_value_generation();
        #[cfg(feature = "language-binding")]
        if let Some(rare) = self.rare.get() {
            rare.inherited_generation.set(rare.inherited_generation.get().wrapping_add(1));
        }
        property.remove_holder();
        inheritance_generation::advance();
        #[cfg(feature = "language-binding")]
        inherited_value_changes();
        let count = self.inherited_value_count() - 1;
        self.set_inherited_value_count(count);
        if count == 0 {
            let ancestor = owner.inheritance_parent().and_then(|p| Self::ancestor_for(&p));
            self.inheritance_ancestor.set(ancestor.as_ref().map(Ref::downgrade));
            inheritance_generation::advance();
            #[cfg(feature = "language-binding")]
            inherited_value_changes();
            owner.for_each_inheritance_child(|child| {
                child.values().on_inheritance_ancestor_changed(child, ancestor.as_ref());
            });
        }
    }

    fn add_effective_value(&self, owner: &FerroObject, property: &FerroProperty, value: EffectiveValueRef) {
        self.advance_value_generation();
        self.insert_rare_effective_value(owner, property, value, true);
    }

    fn insert_rare_effective_value(
        &self,
        owner: &FerroObject,
        property: &FerroProperty,
        value: EffectiveValueRef,
        count_inherited: bool,
    ) {
        let rare = self.rare();
        {
            // A read looks at the list without a lock ([`values_there`](Self::values_there)): until the lock is released here no code of others runs, and
            // nothing is dropped or compared that is of a value.
            let mut values = rare.effective_values.borrow_mut();
            // Those of a style mostly come in the order of the properties.
            let is_last = values.last().is_none_or(|(id, _)| *id < property.id());
            let index = if is_last { values.len() } else { values.partition_point(|(id, _)| *id < property.id()) };
            debug_assert!(values.get(index).is_none_or(|(id, _)| *id != property.id()));
            // SAFETY: the rare part, which has the list, stays where it was made until it is dropped there (`SideCell`).
            unsafe { values.insert(index, (property.id(), value)) };
        }
        self.set_flag(FLAG_HAS_RARE_VALUES, true);
        self.bloom_mask.set(self.bloom_mask.get() | bloom_bit(property.id()));
        if count_inherited && property.inherits() {
            self.on_inherited_value_added(owner, property);
        }
    }

    /// Makes room for the effective values that come now, where there are none yet.
    fn reserve_effective_values(&self, count: impl FnOnce() -> usize) {
        if self.has_rare_values() {
            return;
        }
        let count = count();
        if count > 0 {
            // A read looks at the list without a lock ([`values_there`](Self::values_there)): until the lock is released here no code of others runs.
            let mut values = self.rare().effective_values.borrow_mut();
            values.reserve(count);
        }
    }

    fn add_effective_value_and_raise(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        entry: &Rc<dyn IValueEntry>,
        priority: BindingPriority,
    ) -> EffectiveValueRef {
        debug_assert!(priority < BindingPriority::Inherited);
        let effective = self.create_and_add_effective_value(owner, property);
        effective.begin_and_raise(owner, entry, priority);
        effective
    }

    fn remove_effective_value(&self, owner: &FerroObject, property: &FerroProperty) -> bool {
        self.advance_value_generation();
        if let Some(idx) = self.find_inline_index(property.id()) {
            let mut slot = self.take_inline_slot_at(idx);
            if let Some(vtable) = vtable_for(slot.vtable_idx) {
                unsafe { (vtable.drop_slot)(&mut slot) };
            }
            if property.inherits() {
                self.on_inherited_value_removed(owner, property);
            }
            return true;
        }
        let Some(rare) = self.rare.get() else { return false };
        self.remove_rare_effective_value(owner, property, rare)
    }

    #[inline]
    fn remove_rare_effective_value(&self, owner: &FerroObject, property: &FerroProperty, rare: &ValueStoreRareExt) -> bool {
        let id = property.id();
        let removed = {
            // A read looks at the list without a lock ([`values_there`](Self::values_there)): until the lock is released here no code of others runs, and
            // the value that is taken out is let go behind it.
            let mut values = rare.effective_values.borrow_mut();
            let removed = Self::find(&values, id).map(|index| values.remove(index));
            if removed.is_some() {
                let is_empty = values.is_empty();
                self.set_flag(FLAG_HAS_RARE_VALUES, !is_empty);
                if is_empty && self.inline_len() == 0 {
                    self.bloom_mask.set(self.given_presence());
                } else {
                    self.rebuild_bloom_mask_with_rare(if is_empty { None } else { Some(&values) });
                }
            }
            removed
        };
        if removed.is_none() {
            return false;
        }
        if property.inherits() {
            self.on_inherited_value_removed(owner, property);
        }
        true
    }

    fn inherited_values_changed(&self, owner: &FerroObject, values: &[OldNewValue]) {
        if values.len() == 1 || values.len() > u64::BITS as usize {
            for v in values {
                self.inherited_value_changed(owner, v.property, v.old.as_deref(), v.new.as_deref());
            }
            return;
        }
        let mut notify_mask = 0u64;
        let mut probe_mask = 0u64;
        for (i, v) in values.iter().enumerate() {
            if v.property.notifying().is_some() {
                notify_mask |= 1u64 << i;
            } else {
                probe_mask |= 1u64 << i;
            }
        }
        let mut heard_mask = notify_mask;
        if probe_mask != 0 {
            let mut found = 0u64;
            self.inherited_values_heard_mask(owner, values, probe_mask, &mut found);
            heard_mask |= found;
        }
        if heard_mask == 0 {
            return;
        }
        for (i, v) in values.iter().enumerate() {
            if (heard_mask & (1u64 << i)) != 0 {
                self.inherited_value_changed(owner, v.property, v.old.as_deref(), v.new.as_deref());
            }
        }
    }

    fn inherited_values_heard_mask(
        &self,
        owner: &FerroObject,
        values: &[OldNewValue],
        mut active: u64,
        found: &mut u64,
    ) {
        let mut remaining = active & !*found;
        while remaining != 0 {
            let index = remaining.trailing_zeros() as usize;
            let bit = 1u64 << index;
            remaining &= remaining - 1;
            crate::perf_count!(InheritedValueWalkVisits);
            let property = values[index].property;
            if self.is_set(property) {
                active &= !bit;
            } else if owner.hears_inherited(property) {
                *found |= bit;
                active &= !bit;
            }
        }
        active &= !*found;
        if active == 0 {
            return;
        }
        owner.for_each_inheritance_child(|child| {
            let sub_active = active & !*found;
            if sub_active != 0 {
                child.values().inherited_values_heard_mask(child, values, sub_active, found);
            }
        });
    }

    fn inherited_value_changed(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        old_value: Option<&dyn EffectiveValueDyn>,
        new_value: Option<&dyn EffectiveValueDyn>,
    ) {
        debug_assert!(old_value.is_some() || new_value.is_some());
        crate::perf_count!(InheritedValueWalkVisits);

        if self.is_set(property) {
            return;
        }

        let notifying = property.notifying();
        if let Some(notifying) = notifying {
            notifying(owner, true);
        }

        if owner.hears_inherited(property) {
            let raiser = old_value.or(new_value).expect("one of the values is set");
            raiser.raise_inherited_value_changed(property, owner, old_value, new_value);
        }

        owner.for_each_inheritance_child(|child| {
            child.values().inherited_value_changed(child, property, old_value, new_value)
        });

        if let Some(notifying) = notifying {
            notifying(owner, false);
        }
    }

    fn reevaluate_effective_value(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        mut current: Option<EffectiveValueRef>,
        changed_value_entry: Option<&Rc<dyn IValueEntry>>,
        ignore_local_value: bool,
    ) {
        let _guard = self.evaluate();
        #[cfg(test)]
        LOOKS.with(|looks| looks.set(looks.get() + 1));

        if current.is_none() && self.styling_count() == 0 && self.is_listed(property) && self.find_inline_index(property.id()).is_none() {
            current = self.get_or_promote_effective_value(owner, property);
        }

        'restart: loop {
            if self.styling_count() > 0 {
                if ignore_local_value {
                    if let Some(current) = current.as_ref().filter(|current| current.clears_coercion_on_clear()) {
                        record_deferred_clear(&**current, changed_value_entry.is_some());
                    }
                }
                self.set_flag(FLAG_REEVALUATION_PENDING, true);
                return;
            }

            if self.has_style() || self.is_listed(property) {
                return self.reevaluate_one_with_style(owner, property, current, changed_value_entry, ignore_local_value);
            }

            let generation = self.frame_generation();

            crate::perf_count!(SingleValueReevaluations);
            if let Some(current) = &current {
                current.begin_reevaluation(ignore_local_value, changed_value_entry.is_some());
            }

            let rare = self.rare.get();
            if let Some(rare) = rare {
                let mut index = rare.frames.borrow().len();
                while index > 0 {
                    index -= 1;
                    let frame = rare.frames.borrow()[index].clone();
                    let priority = frame.base().priority();

                    if let Some(current) = &current {
                        let (now, under, _) = current.ranks();
                        if now < priority && under < priority {
                            break;
                        }
                    }

                    let (entry, active_changed) = frame.try_get_entry_if_active(property);

                    if active_changed && frame.base().entry_count() > 1 {
                        self.reevaluate_effective_values(owner, changed_value_entry);
                        return;
                    }

                    if let Some(entry) = entry {
                        if Self::has_higher_priority(&entry, priority, current.as_deref(), changed_value_entry)
                            && entry.has_value()
                        {
                            match &current {
                                Some(current) => current.set_and_raise(owner, &entry, priority),
                                None => current = Some(self.add_effective_value_and_raise(owner, property, &entry, priority)),
                            }
                        }
                    }

                    if generation != self.frame_generation() {
                        continue 'restart;
                    }
                }
            }

            // Deviation (DEVIATIONS.md, Styling): a handler may have ended this value and begun another one, which stays.
            if let Some(current) = current.as_ref().filter(|current| self.is_held(property, current)) {
                current.finish_reevaluation(owner);

                if current.can_remove() {
                    if current.base_priority() == BindingPriority::Unset {
                        self.advance_value_generation();
                        if let Some(rare) = rare.or_else(|| self.rare.get()) {
                            self.remove_rare_effective_value(owner, property, rare);
                        }
                        current.dispose_and_raise_unset(owner);
                    } else {
                        current.remove_animation(owner);
                    }
                }

                current.unsubscribe_if_necessary();
            }
            return;
        }
    }

    fn reevaluate_effective_values(&self, owner: &FerroObject, changed_value_entry: Option<&Rc<dyn IValueEntry>>) {
        // Who waits for the end of it may give the element a value.
        #[cfg(feature = "language-binding")]
        let _looks = crate::language_binding::Looks::begin();
        let _guard = self.evaluate();

        'restart: loop {
            if self.styling_count() > 0 {
                self.set_flag(FLAG_REEVALUATION_PENDING, true);
                return;
            }

            self.write_out_template(owner);

            if self.has_style() {
                return self.reevaluate_all_with_style(owner, changed_value_entry);
            }

            if !self.has_frames() && !self.has_rare_values() {
                return;
            }

            let Some(rare) = self.rare.get() else {
                return;
            };

            let generation = self.frame_generation();

            crate::perf_count!(FullValueReevaluations);

            for (_, value) in rare.effective_values.borrow().iter() {
                crate::perf_count!(ReevaluatedEffectiveValues);
                value.begin_reevaluation(false, changed_value_entry.is_some());
            }

            let mut index = rare.frames.borrow().len();
            while index > 0 {
                index -= 1;
                let frame = rare.frames.borrow()[index].clone();
                if !frame.is_active() {
                    continue;
                }

                let base = frame.base();
                let priority = base.priority();
                let count = base.entry_count();

                for j in 0..count {
                    let Some(property) = base.property_at(j) else { break };
                    crate::perf_count!(ReevaluatedFrameEntries);
                    let id = property.id();
                    // Most often a stronger frame gave the property a value already: then the entry is not even taken.
                    if self.with_rare_effective_value(property, |held| !Self::may_give(priority, Some(&**held))) == Some(true) {
                        continue;
                    }
                    let entry = base.get_entry(j);

                    // If `property` sits in an inline LocalValue slot:
                    // - Lower-precedence frames (Style, Template, StyleTrigger) cannot override LocalValue,
                    //   so skip without promoting!
                    // - Higher-precedence frames (Animation) promote the inline slot cleanly.
                    let effective = if (self.bloom_mask.get() & bloom_bit(id)) == 0 {
                        None
                    } else if self.inline_len() > 0 && self.find_inline_index(id).is_some() {
                        if priority > BindingPriority::LocalValue {
                            continue;
                        }
                        self.promote_inline_slot(owner, property)
                    } else {
                        self.get_rare_effective_value(property)
                    };

                    if !Self::has_higher_priority(&entry, priority, effective.as_deref(), changed_value_entry) {
                        continue;
                    }
                    if !entry.has_value() {
                        continue;
                    }

                    match effective {
                        Some(effective) => effective.set_and_raise(owner, &entry, priority),
                        None => {
                            self.add_effective_value_and_raise(owner, property, &entry, priority);
                        }
                    }

                    if generation != self.frame_generation() {
                        continue 'restart;
                    }

                    // Deviation (DEVIATIONS.md, Styling): a handler of this value may have turned the frame off, which
                    // then gives no more values.
                    if j + 1 < count && !frame.is_active() {
                        break;
                    }
                }
            }

            let mut values = REEVALUATION_LISTS.with(|lists| lists.borrow_mut().pop()).unwrap_or_default();
            values.extend(rare.effective_values.borrow().iter().map(|(_, v)| v.clone()));
            for value in values.iter().rev() {
                let property = value.property();
                // A handler of one before may have ended it.
                if !self.is_held(property, value) {
                    continue;
                }
                value.finish_reevaluation(owner);
                if value.can_remove() {
                    if value.base_priority() == BindingPriority::Unset {
                        self.advance_value_generation();
                        self.remove_rare_effective_value(owner, property, rare);
                        value.dispose_and_raise_unset(owner);
                    } else {
                        value.remove_animation(owner);
                    }
                }
                value.unsubscribe_if_necessary();
            }
            values.clear();
            if values.capacity() <= 64 {
                REEVALUATION_LISTS.with(|lists| lists.borrow_mut().push(values));
            }
            return;
        }
    }

    /// Whether an entry of a priority is asked for a value at all: where not, it is not even made. What [`has_higher_priority`](Self::has_higher_priority)
    /// says of the entry afterwards may still be no.
    fn may_give(entry_priority: BindingPriority, current: Option<&dyn EffectiveValueDyn>) -> bool {
        let Some(current) = current else { return true };
        let (priority, base, is_set_over) = current.ranks();
        entry_priority < priority && entry_priority < base
            || entry_priority == priority && is_set_over
            || entry_priority > BindingPriority::Animation && entry_priority < base
    }

    fn has_higher_priority(
        entry: &Rc<dyn IValueEntry>,
        entry_priority: BindingPriority,
        current: Option<&dyn EffectiveValueDyn>,
        changed_value_entry: Option<&Rc<dyn IValueEntry>>,
    ) -> bool {
        let Some(current) = current else { return true };
        let (priority, base, is_set_over) = current.ranks();

        if entry_priority < priority && entry_priority < base {
            return true;
        }

        if entry_priority == priority && is_set_over && Self::overrides_current_value(entry, current, changed_value_entry) {
            return true;
        }

        entry_priority > BindingPriority::Animation && entry_priority < base
    }

    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn overrides_current_value(
        entry: &Rc<dyn IValueEntry>,
        current: &dyn EffectiveValueDyn,
        changed_value_entry: Option<&Rc<dyn IValueEntry>>,
    ) -> bool {
        let is_current_entry = current.value_entry().is_some_and(|e| entry_ptr_eq(&e, entry));
        let is_changed_entry = changed_value_entry.is_some_and(|e| entry_ptr_eq(e, entry));
        !is_current_entry || is_changed_entry
    }

    /// The effective value of a property in the list, which is sorted by the numbers of the properties. A few are looked at in turn, which takes less than
    /// a binary search as long as they are no more than this.
    #[inline]
    fn value_in(values: &[(u32, EffectiveValueRef)], id: u32) -> Option<&EffectiveValueRef> {
        let (last, value) = values.last()?;
        if *last <= id {
            return (*last == id).then_some(value);
        }
        let (found, value) = if values.len() <= 20 {
            let mut at = values.as_ptr();
            // SAFETY: the last one has a higher number, so the walk ends there at the latest.
            unsafe {
                while (*at).0 < id {
                    at = at.add(1);
                }
                &*at
            }
        } else {
            let index = values.binary_search_by_key(&id, |(known, _)| *known).ok()?;
            // SAFETY: `binary_search_by_key` returns an index within bounds.
            return Some(&unsafe { values.get_unchecked(index) }.1);
        };
        (*found == id).then_some(value)
    }

    /// Where the list has a property.
    #[inline]
    fn find(values: &[(u32, EffectiveValueRef)], id: u32) -> Option<usize> {
        let value = std::ptr::from_ref(Self::value_in(values, id)?).addr();
        Some((value - values.as_ptr().addr()) / std::mem::size_of::<(u32, EffectiveValueRef)>())
    }

    /// Whether `value` is the effective value that the store has for the property now.
    #[inline]
    fn is_held(&self, property: &FerroProperty, value: &EffectiveValueRef) -> bool {
        self.with_rare_effective_value(property, |held| std::ptr::addr_eq(Rc::as_ptr(held), Rc::as_ptr(value))).unwrap_or(false)
    }

    /// Whether the store has an effective value for the property. Asked where it mostly has none, and mostly has those of the properties before it.
    #[inline]
    fn has_rare_effective_value(&self, property: &FerroProperty) -> bool {
        self.has_rare_values() && self.rare.get().is_some_and(|rare| {
            Self::value_in(&rare.effective_values.borrow(), property.id()).is_some()
        })
    }

    /// What `read` says of the effective value of a property, where it has one: without a count more. `read` runs nothing that could change the values.
    #[inline]
    fn with_rare_effective_value<R>(&self, property: &FerroProperty, read: impl FnOnce(&EffectiveValueRef) -> R) -> Option<R> {
        if !self.has_rare_values() {
            return None;
        }
        Self::value_in(&self.rare.get()?.effective_values.borrow(), property.id()).map(read)
    }

    #[inline]
    fn get_rare_effective_value(&self, property: &FerroProperty) -> Option<EffectiveValueRef> {
        if self.has_rare_values() { self.effective_value_of(property.id()) } else { None }
    }

    /// The effective value of a property where the store has some.
    #[inline(never)]
    fn effective_value_of(&self, id: u32) -> Option<EffectiveValueRef> {
        debug_assert!(self.has_rare_values());
        // SAFETY: as asserted, and the list is let go before anybody does something with the value.
        Self::value_in(unsafe { self.values_there() }, id).cloned()
    }

    #[inline]
    pub fn get_effective_value(&self, property: &FerroProperty) -> Option<EffectiveValueRef> {
        self.get_rare_effective_value(property)
    }

    /// Reads the effective `(value, priority, is_overridden_current_value)` for
    /// diagnostics without promoting inline slots into `ValueStoreRareExt`.
    pub(crate) fn get_diagnostic_value(&self, property: &FerroProperty) -> Option<(BoxedValue, BindingPriority, bool)> {
        let id = property.id();
        if (self.bloom_mask.get() & bloom_bit(id)) == 0 {
            return None;
        }
        if let Some(boxed) = u16::try_from(id).ok().and_then(inline_property_by_id).and_then(|property| self.box_of_slot(property)) {
            return Some((boxed, BindingPriority::LocalValue, false));
        }
        match self.get_rare_effective_value(property) {
            Some(effective) => {
                Some((effective.boxed_value(), effective.priority(), effective.is_overriden_current_value()))
            }
            None => self.given_value(id).map(|(value, priority)| (value, priority, false)),
        }
    }

    #[inline]
    pub(crate) fn get_or_promote_effective_value(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
    ) -> Option<EffectiveValueRef> {
        let id = property.id();
        if (self.bloom_mask.get() & bloom_bit(id)) == 0 {
            return None;
        }
        if self.find_inline_index(id).is_some() {
            return self.promote_inline_slot(owner, property);
        }
        if property.inherits() {
            // Neither a template nor a style gives it one without an effective value.
            return self.get_rare_effective_value(property);
        }
        let known = self.get_rare_effective_value(property);
        known.or_else(|| self.promote_template_value(owner, property)).or_else(|| self.promote_style_winner(owner, property))
    }

    /// The diagnostic of the store: its effective values of local value
    /// priority as one frame, followed by a diagnostic of each frame.
    pub fn get_store_diagnostic(&self) -> ValueStoreDiagnostic {
        let mut frames: Vec<Rc<dyn IValueFrameDiagnostic>> = Vec::new();
        let mut effective_local_values = Vec::new();

        // Collect inline LocalValue slots without promoting them.
        // SAFETY: a short read.
        let slots = unsafe { *self.inline_ids.get() };
        for property in slots[..self.inline_len()].iter().filter_map(|id| inline_property_by_id(*id)) {
            // Who clones a value may clear the next one.
            if let Some(boxed) = self.box_of_slot(property) {
                effective_local_values.push(ValueEntryDiagnostic::new(property, Some(boxed)));
            }
        }

        if let Some(rare) = self.rare.get() {
            let effective_values: Vec<EffectiveValueRef> =
                rare.effective_values.borrow().iter().map(|(_, value)| value.clone()).collect();
            for effective_value in effective_values {
                if effective_value.priority() == BindingPriority::LocalValue {
                    effective_local_values.push(ValueEntryDiagnostic::new(
                        effective_value.property(),
                        Some(effective_value.boxed_value()),
                    ));
                }
            }
        }

        if !effective_local_values.is_empty() {
            frames.push(Rc::new(LocalValueFrameDiagnostic::new(effective_local_values)));
        }

        for (_, giver) in self.all_givers() {
            frames.push(match giver {
                style_part::Giver::Frame(frame) if frame.base().is_idle() => continue,
                style_part::Giver::Frame(frame) => match StyleValueFrameDiagnostic::new(&frame) {
                    Some(style_frame) => Rc::new(style_frame),
                    None => Rc::new(ValueFrameDiagnostic::new(frame)),
                },
                style_part::Giver::Rule(rule, _) => match self.rule_diagnostic(rule) {
                    Some(rule) => Rc::new(rule),
                    None => continue,
                },
                style_part::Giver::List => continue,
            });
        }

        ValueStoreDiagnostic::new(frames)
    }

    /// Notes what gives a property its local values, in the place of what did before.
    fn set_local_value_binding(&self, binding: LocalBinding) {
        let id = binding.id();
        #[cfg(all(debug_assertions, feature = "hot-reload"))]
        self.record_local_write_of(id);
        let local = self.local_bindings();
        let before = local.take(id, |_| true);
        let mut bindings = local.0.borrow_mut();
        let last = bindings.len();
        bindings.insert(last, binding);
        drop(bindings);
        drop(before);
    }

    fn dispose_existing_local_value_binding(&self, property: &FerroProperty) {
        let existing = self.local_bindings_opt().and_then(|local| local.of(property.id(), LocalBinding::source));
        if let Some(existing) = existing {
            existing.dispose();
        }
    }

    fn binary_search_frame(&self, priority: FramePriority) -> usize {
        self.rare.get().map_or(0, |rare| {
            rare.frames.borrow().partition_point(|f| priority <= f.base().frame_priority())
        })
    }

    /// Takes away the local value of a property, which a style or nothing is under, and tells nobody. False, with nothing done, where the store has more to look at, as for
    /// [`put_local_over`](Self::put_local_over): a value elsewhere, or that somebody reads, one that is inherited, frames, a template, or changes that are told now.
    #[cfg(feature = "language-binding")]
    pub(crate) fn take_local_away(&self, owner: &FerroObject, property: &'static FerroProperty) -> bool {
        let is_simple = !self.flag(FLAG_HAS_HIGHER_THAN_LOCAL_FRAMES | style_part::FLAG_STYLE_GOING) && !self.has_frames() && !self.has_template_part();
        // SAFETY: a slot that was found, read while nothing writes it.
        let is_unread = |at: usize| meta_borrow_count(unsafe { *(&*self.inline_meta.get()).get_unchecked(at) }) == 0;
        if !is_simple || self.styling_count() != 0 || property.inherits() || !self.find_inline_index(property.id()).is_some_and(is_unread) {
            return false;
        }
        #[cfg(all(debug_assertions, feature = "hot-reload"))]
        self.record_local_write(property);
        self.remove_effective_value(owner, property)
    }
}

#[cfg(test)]
crate::ferro_thread_local! {
    static LOOKS: Cell<u32> = const { Cell::new(0) };
}

struct EvaluatingGuard<'a> {
    store: &'a ValueStore,
    is_nested: bool,
}

#[cold]
#[optimize(size)]
#[inline(never)]
fn record_deferred_clear(current: &dyn EffectiveValueDyn, changed_value_entry: bool) {
    current.begin_reevaluation(true, changed_value_entry);
}

#[cfg(test)]
crate::ferro_thread_local! {
    /// How often an object that ended had something to look for, in its places or beside them.
    pub(crate) static LOOKED_FOR: Cell<usize> = const { Cell::new(0) };
}

impl Drop for ValueStore {
    /// The code of an object is made for each class, so what has values is given to a function of its own: an object without any looks at two words here.
    #[inline]
    fn drop(&mut self) {
        // What inherited from this object has none above it now.
        #[cfg(feature = "language-binding")]
        if self.inherited_value_count() > 0 {
            inherited_value_changes();
        }
        if self.inline_len() > 0 || self.rare.get_mut().is_some() {
            self.let_go_of_values();
        }
    }
}

impl ValueStore {
    /// The values go, and what counts who has a value hears of it.
    #[inline(never)]
    fn let_go_of_values(&mut self) {
        #[cfg(test)]
        LOOKED_FOR.set(LOOKED_FOR.get() + 1);
        let len = self.inline_len();
        if len > 0 {
            let ids = *self.inline_ids.get_mut();
            let metas = *self.inline_meta.get_mut();
            let payloads = *self.inline_payloads.get_mut();
            let mut has_pod_arena = false;
            for ((&id, &meta), &payload) in ids.iter().zip(&metas).zip(&payloads).take(len) {
                if meta_inherits(meta) {
                    if let Some(property) = inline_property_by_id(id) {
                        property.remove_holder();
                    }
                }
                if meta_needs_drop(meta) {
                    if let Some(vtable) = vtable_for(meta_vtable_idx(meta)) {
                        let mut slot = InlinePropertySlot::from_soa(id, meta, payload);
                        // SAFETY: `vtable` matches the value stored in `slot`.
                        unsafe { (vtable.drop_slot)(&mut slot) };
                    }
                } else if meta_is_in_arena(meta) {
                    has_pod_arena = true;
                }
            }
            if has_pod_arena {
                // SAFETY: frees all `!needs_drop && in_arena` slots in a single TLS lookup.
                unsafe { free_soa_arena_pod_slots(&metas, &payloads, len) };
            }
        }
        if let Some(rare) = self.rare.get_mut() {
            for (_, value) in rare.effective_values.get_mut().iter() {
                let property = value.property();
                if property.inherits() {
                    property.remove_holder();
                }
            }
        }
    }
}

struct LocalBindingInitializationGuard;

impl Drop for LocalBindingInitializationGuard {
    fn drop(&mut self) {
        let popped = INITIALIZING_LOCAL_EXPRESSIONS.with(|stack| stack.borrow_mut().pop());
        debug_assert!(popped.is_some());
    }
}

impl Drop for EvaluatingGuard<'_> {
    fn drop(&mut self) {
        if !self.is_nested {
            self.store.set_flag(FLAG_IS_EVALUATING, false);
        }
    }
}

struct InlineSlotBorrowGuard<'a> {
    store: &'a ValueStore,
    idx: usize,
    property_id: u16,
}

impl InlineSlotBorrowGuard<'_> {
    /// Ends the loan: where the slot is now. It cannot have gone.
    #[inline(always)]
    fn end(self) -> usize {
        let this = std::mem::ManuallyDrop::new(self);
        ferroui_system::expected!(this.store.decrement_slot_borrow(this.idx, this.property_id), "a slot that is lent stays")
    }
}

impl Drop for InlineSlotBorrowGuard<'_> {
    fn drop(&mut self) {
        self.store.decrement_slot_borrow(self.idx, self.property_id);
    }
}

#[cfg(test)]
#[path = "value_store_default_coercion_tests.rs"]
mod default_coercion_tests;

/// A number that only grows: with every change of an inherited value, of who holds inherited values, and of what a holder inherits from. While it
/// stays the same, all objects with the same nearest holder ([`StoreLayout::holder`]) and no value of their own inherit the same value of a
/// property. An object that comes below another holder says so by that alone.
#[cfg(feature = "language-binding")]
pub fn inherited_version() -> &'static std::sync::atomic::AtomicU64 {
    &INHERITED_VERSION
}

#[cfg(feature = "language-binding")]
static INHERITED_VERSION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// What is below a holder of inherited values may inherit another value from now on.
#[cfg(feature = "language-binding")]
pub(crate) fn inherited_value_changes() {
    INHERITED_VERSION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    #[cfg(test)]
    INHERITED_CHANGES.with(|changes| changes.set(changes.get() + 1));
}

#[cfg(all(test, feature = "language-binding"))]
crate::ferro_thread_local! {
    /// The changes of the version this thread made.
    pub(super) static INHERITED_CHANGES: Cell<u64> = const { Cell::new(0) };
}

mod inheritance_generation {
    use std::sync::atomic::{AtomicU64, Ordering};

    // One for the process, not one a thread: every read of an inherited value compares it, and a
    // load of a static costs less than the address of a thread-local value. A change on one thread
    // makes the stores of every thread look their inherited values up once more.
    static GENERATION: AtomicU64 = AtomicU64::new(1);

    #[inline]
    pub(super) fn current() -> u64 {
        GENERATION.load(Ordering::Relaxed)
    }

    pub(super) fn advance() {
        GENERATION.fetch_add(1, Ordering::Relaxed);
    }
}
