//! What a template gives one element: its fixed values and what follows a property of the templated parent.
//!
//! A template gives nearly every element it makes a few values, and most of them stay as they are until the element
//! goes. The element has them here in one list, each with the value in a box that is shared where the value is (the
//! setter of a style and every element that has its value hold the same box), instead of an entry in a frame, an
//! effective value and, for what follows the templated parent, a binding expression with a subscription of its own.
//!
//! The list is the short form of what the store would have otherwise, and says the same: a value of the list is read
//! where an effective value of the priority of a template would be, and tells its changes at the same moments and in the
//! same order. Whatever needs more than that has the list written out first ([`ValueStore::write_out_template`]): as
//! entries, expressions and effective values, as if they had been there from the beginning, without telling anybody. So
//! there is one set of rules for the values of an element, and none of them knows the list. What needs it:
//!
//! - another value with the priority of a template for a property of the list;
//! - a look at every property of the element, and a frame among the rules that give a property of the list a value;
//! - whoever asks for an entry, a frame or an expression.
//!
//! A local value covers the one of the list. A property that has more givers than the list and the rules, as one with an animation, or with a value that
//! was set over the one there is, has an effective value of its own, and a look at it meets the list where it would meet the frame
//! ([`style_part::Giver::List`]). The others stay as they are: a transition that begins on one property costs nothing for the rest of the list.
//!
//! A rule of a style that is stronger than a template stands over the value of the list while it is on, as over the entry of a frame: the list knows
//! which of its values are not read ([`TemplatePart::covered`]), and goes on following the templated parent for them without telling anybody. When the
//! rule goes the value of the list is told where a look would come to the frame of the template ([`ValueStore::in_order_of_template`]).
//!
//! The list takes a property whose values are neither inherited nor coerced for the class of the element, as long as nothing else has a say in it.
//! Anything else goes the way of [`FerroObject::set_value_with_priority`] and of a template binding.

use super::*;
use crate::data::core::{UntypedBindingExpression, ValueTypes};
use crate::data::TemplateBindingExpression;
use crate::property_store::template_shape::ShapeItem;
use crate::property_store::{FixedValueEntry, TemplateShape};
use crate::styling::engine::{Edge, Place, StateRef, StyleState};
use crate::StyledElement;
use std::alloc::{alloc, dealloc, handle_alloc_error, realloc, Layout};
use std::marker::PhantomData;
use std::ops::Deref;
use std::ptr::NonNull;

#[cfg(test)]
crate::ferro_thread_local! {
    static GIVEN_ASKED: Cell<u32> = const { Cell::new(0) };
    static LISTS_WRITTEN: Cell<u32> = const { Cell::new(0) };
}

/// Notes that a template and a style were asked for a value without an effective value.
#[cfg(test)]
pub(super) fn count_asked() {
    GIVEN_ASKED.with(|asked| asked.set(asked.get() + 1));
}

/// The element has values of its template here.
pub(super) const FLAG_TEMPLATE_PART: u64 = 1 << 31;

/// What a template gives one element: the values, in one block of memory with this before them ([`PartBox`]). Which properties they are of says a list
/// that all elements of the step of the template have together ([`TemplateShape`]).
#[repr(C)]
pub(super) struct TemplatePart {
    /// The state of the element, while the store has no rare part (`SideCell`).
    pub style: OptionCell<StateRef>,
    /// The bits of the properties that have a value.
    presence: Cell<u64>,
    shape: OptionCell<Rc<TemplateShape>>,
    link: OptionCell<Link>,
    /// A bit for each of the first [`COVERS`] items over whose value a rule of the state stands, from when that is told until it is told that the rule goes.
    covered: Cell<u32>,
    /// So many items of the list are of the element, and so many values follow.
    count: Cell<u16>,
    /// For so many there is room.
    room: Cell<u16>,
}

/// For so many items the list knows whether a rule stands over them. It is written out where one comes over a later one.
/// Bit 31 of `covered` is reserved for [`COVERED_INDIRECT`].
const COVERS: usize = (u32::BITS - 1) as usize;
/// Flag in bit 31 of `TemplatePart::covered`: at least one stored `BoxedValue` has `any_value_held().is_some()` (e.g. `EnumMemberValue`).
const COVERED_INDIRECT: u32 = 1 << 31;

/// What the list has for a property.
pub(super) struct GivenByTemplate {
    pub index: usize,
    /// None before there is one.
    pub value: Option<BoxedValue>,
    /// A rule stands over the value.
    pub is_covered: bool,
}

/// A value, of the value type of the property; none for one that follows the templated parent before there is one.
type ValueCell = OptionCell<BoxedValue>;

/// Where the values are after the part.
const VALUES: usize = std::mem::size_of::<TemplatePart>();
const _: () = assert!(VALUES % std::mem::align_of::<ValueCell>() == 0 && std::mem::align_of::<TemplatePart>() >= std::mem::align_of::<ValueCell>());

/// The subscription of the element to its templated parent, for each property it follows, in the order of the list.
struct Link {
    parent: WeakRef<FerroObject>,
    first: u64,
}

/// The part of an element, with its values.
pub(super) struct PartBox(NonNull<TemplatePart>, PhantomData<(TemplatePart, BoxedValue)>);

/// Result of [`Part::direct_value_of`].
pub(super) enum DirectTemplate<'a, T> {
    Found(&'a T),
    Miss,
    Indirect,
}

/// A part that is read where it is.
#[derive(Clone, Copy)]
pub(super) struct Part<'a>(NonNull<TemplatePart>, PhantomData<&'a TemplatePart>);

impl Deref for Part<'_> {
    type Target = TemplatePart;

    #[inline(always)]
    fn deref(&self) -> &TemplatePart {
        // SAFETY: the part is there for as long as the lifetime says.
        unsafe { self.0.as_ref() }
    }
}

impl<'a> Part<'a> {
    /// # Safety
    /// `part` is what [`PartBox::into_raw`] gave, and is not released or resized in the lifetime.
    #[inline(always)]
    pub unsafe fn new(part: NonNull<TemplatePart>) -> Self {
        Self(part, PhantomData)
    }

    #[inline(always)]
    fn len(self) -> usize {
        self.count.get() as usize
    }

    #[inline]
    fn values(self) -> &'a [ValueCell] {
        // SAFETY: so many values were written after the part, in the same block of memory.
        unsafe { std::slice::from_raw_parts(self.0.as_ptr().byte_add(VALUES).cast::<ValueCell>(), self.len()) }
    }

    fn shape(self) -> &'a TemplateShape {
        // SAFETY: the list is replaced where an item is added, which needs the box.
        unsafe { (*self.0.as_ptr()).shape.peek() }.expect("a part has a list")
    }

    #[inline(always)]
    unsafe fn shape_unchecked(self) -> &'a TemplateShape {
        debug_assert!(unsafe { (*self.0.as_ptr()).shape.peek() }.is_some());
        // SAFETY: every `TemplatePart` stored in `SideCell` has its `shape` initialized in `PartBox::of`.
        unsafe { (*self.0.as_ptr()).shape.peek().unwrap_unchecked() }
    }

    fn item(self, at: usize) -> Option<ShapeItem> {
        (at < self.len()).then(|| self.shape().item(at))
    }

    /// Whether a rule stands over the value of an item.
    #[inline]
    fn is_covered(self, at: usize) -> bool {
        at < COVERS && self.covered.get() >> at & 1 != 0
    }

    #[inline]
    fn value_at(self, at: usize) -> Option<&'a BoxedValue> {
        // SAFETY: `at < self.len()`, and a value is written by code of the store alone, which whoever reads a part does not reach.
        unsafe { (*self.0.as_ptr().byte_add(VALUES).cast::<ValueCell>().add(at)).peek() }
    }

    /// The value of a property, where it is and is what the property has: one that a rule stands over is not.
    #[inline]
    fn value_of(self, id: u32) -> Option<&'a BoxedValue> {
        if self.presence.get() & bloom_bit(id) == 0 {
            return None;
        }
        let at = self.shape().place_of(self.len(), id)?;
        if self.is_covered(at) {
            return None;
        }
        self.value_at(at)
    }

    /// Where the value of the value type is for `id`, avoiding virtual dispatch when every stored value is direct.
    #[inline(always)]
    fn data_of_id(self, id: u32) -> Option<*const ()> {
        if self.presence.get() & bloom_bit(id) == 0 {
            return None;
        }
        let count = self.len();
        if count == 0 {
            return None;
        }
        // SAFETY: `count > 0`, a read does not call `TemplateShape::after`, and `count <= shape.longest()`.
        let at = unsafe { self.shape_unchecked().place_of_unchecked(count, id) }?;
        let flags = self.covered.get();
        if flags != 0 && at < COVERS && (flags >> at) & 1 != 0 {
            return None;
        }
        let value = self.value_at(at)?;
        if flags & COVERED_INDIRECT == 0 {
            Some(Rc::as_ptr(value).cast::<()>())
        } else {
            Some(data_of(value))
        }
    }

    /// Direct typed lookup for `id` when every stored value in this part is a direct `Rc<T>` (no `any_value_held` indirection).
    /// Returns `DirectTemplate::Found(&T)`, `DirectTemplate::Miss` (absent or covered), or `DirectTemplate::Indirect` (caller falls back).
    #[inline(always)]
    pub(super) unsafe fn direct_value_of<T: 'static>(self, id: u32) -> DirectTemplate<'a, T> {
        debug_assert!(self.len() > 0);
        // SAFETY: every live `TemplatePart` has `count >= 1` and its shape initialized in `PartBox::of`.
        let shape = unsafe { self.shape_unchecked() };
        if unsafe { shape.first_id_unchecked() } == id {
            let flags = self.covered.get();
            if flags != 0 {
                if flags & 1 != 0 {
                    return DirectTemplate::Miss;
                }
                if flags & COVERED_INDIRECT != 0 {
                    return DirectTemplate::Indirect;
                }
            }
            let Some(boxed) = self.value_at(0) else {
                return DirectTemplate::Miss;
            };
            // SAFETY: `flags & COVERED_INDIRECT == 0` guarantees `any_value_held().is_none()` for every stored box, and `fits` verified
            // the value's concrete type matches the property's value type `T`.
            let value = unsafe { rc_concrete_ref::<T, dyn crate::AnyValue>(boxed) };
            debug_assert_eq!(std::ptr::from_ref(value).cast::<()>(), data_of(boxed));
            return DirectTemplate::Found(value);
        }
        if self.presence.get() & bloom_bit(id) == 0 {
            return DirectTemplate::Miss;
        }
        let count = self.len();
        if count <= 1 {
            return DirectTemplate::Miss;
        }
        let Some(at) = (unsafe { shape.place_after_first_unchecked(count, id) }) else {
            return DirectTemplate::Miss;
        };
        let flags = self.covered.get();
        if flags != 0 {
            if at < COVERS && (flags >> at) & 1 != 0 {
                return DirectTemplate::Miss;
            }
            if flags & COVERED_INDIRECT != 0 {
                return DirectTemplate::Indirect;
            }
        }
        let Some(boxed) = self.value_at(at) else {
            return DirectTemplate::Miss;
        };
        // SAFETY: as above.
        let value = unsafe { rc_concrete_ref::<T, dyn crate::AnyValue>(boxed) };
        debug_assert_eq!(std::ptr::from_ref(value).cast::<()>(), data_of(boxed));
        DirectTemplate::Found(value)
    }

    /// The `StyleState` stored inside a lone `TemplatePart`, if any.
    #[inline(always)]
    pub(super) unsafe fn style_ref(self) -> Option<&'a StyleState> {
        // SAFETY: caller ensures the state is not replaced during the borrow.
        unsafe { (*self.0.as_ptr()).style.peek() }.map(|state| &**state)
    }
}

impl PartBox {
    fn layout(room: usize) -> Layout {
        Layout::from_size_align(VALUES + room * std::mem::size_of::<ValueCell>(), std::mem::align_of::<TemplatePart>()).expect("the size of a part")
    }

    /// The part of an object whose template gives it `item` first, without that item.
    fn of(owner: &FerroObject, item: ShapeItem) -> Self {
        let first = TemplateShape::of(owner);
        let (other, is_known) = first.after(0, item);
        let shape = other.unwrap_or(first);
        let part = Self::new(Self::room_after(&shape, 0, is_known));
        part.part().shape.set(Some(shape));
        part
    }

    /// The room to make for an item after `count` others: as much as the elements before had, where it is not the first that has these items.
    fn room_after(shape: &TemplateShape, count: usize, is_known: bool) -> usize {
        if is_known { shape.longest() } else { (count * 2).max(4) }
    }

    fn new(room: usize) -> Self {
        let layout = Self::layout(room);
        // SAFETY: the size is not 0.
        let Some(part) = NonNull::new(unsafe { alloc(layout) }.cast::<TemplatePart>()) else { handle_alloc_error(layout) };
        let empty = TemplatePart {
            style: OptionCell::new(),
            presence: Cell::new(0),
            shape: OptionCell::new(),
            link: OptionCell::new(),
            covered: Cell::new(0),
            count: Cell::new(0),
            room: Cell::new(Self::said(room)),
        };
        // SAFETY: the block begins with room for it.
        unsafe { part.write(empty) };
        Self(part, PhantomData)
    }

    /// The number of items, or of those there is room for, as the part has it.
    fn said(count: usize) -> u16 {
        u16::try_from(count).expect("a template gives an element fewer values than that")
    }

    pub fn into_raw(self) -> NonNull<TemplatePart> {
        std::mem::ManuallyDrop::new(self).0
    }

    /// # Safety
    /// `part` is what [`into_raw`](Self::into_raw) gave, and nobody else has it.
    pub unsafe fn from_raw(part: NonNull<TemplatePart>) -> Self {
        Self(part, PhantomData)
    }

    #[inline(always)]
    pub fn part(&self) -> Part<'_> {
        Part(self.0, PhantomData)
    }

    /// Makes the room as large as said, and no smaller than what is in it.
    fn resize(&mut self, room: usize) {
        let part = self.part();
        let (now, room) = (part.room.get() as usize, room.max(part.len()));
        if now == room {
            return;
        }
        let layout = Self::layout(room);
        // SAFETY: the block was made with the layout for `now`, and what is in it may move: nobody but the box has its address.
        let Some(moved) = NonNull::new(unsafe { realloc(self.0.as_ptr().cast(), Self::layout(now), layout.size()) }.cast::<TemplatePart>()) else { handle_alloc_error(layout) };
        self.0 = moved;
        self.part().room.set(Self::said(room));
    }

    /// Adds an item without a value. Its index.
    fn add(&mut self, item: ShapeItem) -> usize {
        let count = self.part().len();
        let (other, is_known) = self.part().shape().after(count, item);
        if let Some(other) = other {
            self.part().shape.set(Some(other));
        }
        if count == self.part().room.get() as usize {
            self.resize(Self::room_after(self.part().shape(), count, is_known));
        }
        // SAFETY: the value after the last one, for which there is room.
        unsafe { self.0.as_ptr().byte_add(VALUES).cast::<ValueCell>().add(count).write(ValueCell::new()) };
        self.part().count.set(Self::said(count + 1));
        count
    }

    /// Lets go of the room that is left: the template is done.
    pub fn fit(&mut self) {
        self.resize(self.part().len());
    }
}

impl Drop for PartBox {
    fn drop(&mut self) {
        let part = self.part();
        if let Some(link) = part.link.take() {
            if let Some(parent) = link.parent.upgrade() {
                parent.remove_property_changed_handlers(link.first, part.shape().followers(part.len()));
            }
        }
        let layout = Self::layout(part.room.get() as usize);
        // The values go in their order. Each is taken out before: what it was the last hold on may read the element, which has the part no more.
        part.values().iter().for_each(|value| drop(value.take()));
        // SAFETY: the box is the only one that has the block, which was made with this layout, and the values in it are gone.
        unsafe {
            self.0.drop_in_place();
            dealloc(self.0.as_ptr().cast(), layout);
        }
    }
}

fn data_of(value: &BoxedValue) -> *const () {
    let value: &dyn crate::AnyValue = &**value;
    value.as_any() as *const dyn Any as *const ()
}

/// Whether a value can be given as it is: it is of the value type and valid, and for a property that takes any value it
/// is neither one of the marks that mean something to a binding nor one that is unpacked first.
fn fits(property: &'static FerroProperty, value: &BoxedValue) -> bool {
    let held = (**value).as_any();
    if !property.is_valid_value(held) {
        return false;
    }
    // Asked for its type once: few values are of a type for any.
    let id = held.type_id();
    if !ValueTypes::is_untyped(id) {
        return true;
    }
    match held.downcast_ref::<Option<BoxedValue>>() {
        Some(value) => value.as_ref().is_none_or(ValueTypes::is_plain),
        None => held.downcast_ref::<BoxedValue>().is_none_or(ValueTypes::is_plain),
    }
}

fn templated_parent_of(owner: &FerroObject) -> Option<Ref<FerroObject>> {
    owner.downcast_ref::<StyledElement>()?.templated_parent()
}

impl ValueStore {
    #[inline(always)]
    pub(super) fn has_template_part(&self) -> bool {
        self.flag(FLAG_TEMPLATE_PART)
    }

    /// Calls `read` with what the template gives the element. `read` runs nothing that could change that.
    #[inline]
    fn with_template<R>(&self, read: impl FnOnce(Part<'_>) -> R) -> Option<R> {
        if !self.has_template_part() {
            return None;
        }
        // SAFETY: the part is taken out by code of the store alone, which `read` does not reach.
        unsafe { self.rare.template() }.map(read)
    }

    #[inline(never)]
    pub(super) fn template_presence(&self) -> u64 {
        self.with_template(|part| part.presence.get()).unwrap_or(0)
    }

    /// Where the value of a property from the template is.
    #[inline]
    pub(super) fn template_data(&self, id: u32) -> Option<*const ()> {
        // SAFETY: the part is taken out by code of the store alone, which `data_of_id` does not reach.
        unsafe { self.rare.template() }?.data_of_id(id)
    }

    /// The value of a property from the template.
    #[inline(never)]
    pub(super) fn template_value(&self, id: u32) -> Option<BoxedValue> {
        self.with_template(|part| part.value_of(id).cloned()).flatten()
    }

    /// Writes the value of a property from the template into `out`, as the store keeps it. Whether there is one.
    #[inline(never)]
    pub(super) fn template_stored(&self, id: u32, out: &mut dyn Any) -> bool {
        let found = self.with_template(|part| {
            let item = part.item(part.shape().place_of(part.len(), id)?)?;
            Some((item.property, part.value_of(id)?.clone()))
        });
        found.flatten().is_some_and(|(property, value)| property.styled_codec().copy_value((*value).as_any(), out))
    }

    /// Whether the template gives the property a value, which is stronger than that of a style that always holds.
    #[inline]
    pub(super) fn is_under_template(&self, id: u32) -> bool {
        let has_value = |part: Part<'_>| part.shape().place_of(part.len(), id).is_some_and(|at| part.values()[at].with(|value| value.is_some()));
        self.has_template_part() && self.with_template(has_value) == Some(true)
    }

    /// Whether the template has a say in a property by a list.
    #[inline]
    pub(super) fn is_listed(&self, property: &FerroProperty) -> bool {
        self.has_template_part() && self.is_of_template(property.id())
    }

    /// What the list has for a property that it has a place for.
    #[inline(never)]
    pub(super) fn given_by_template(&self, id: u32) -> Option<GivenByTemplate> {
        self.with_template(|part| {
            let index = part.shape().place_of(part.len(), id)?;
            Some(GivenByTemplate { index, value: part.values()[index].get(), is_covered: part.is_covered(index) })
        })?
    }

    /// A rule stands over the value of an item from now on, or not any more. Whether the list can say so.
    pub(super) fn cover_template(&self, index: usize, is_covered: bool) -> bool {
        if index >= COVERS {
            return false;
        }
        self.with_template(|part| {
            let others = part.covered.get() & !(1 << index);
            part.covered.set(others | u32::from(is_covered) << index);
        });
        self.advance_value_generation();
        true
    }

    /// The changes of `edge`, which leads to `to`, in the order in which an element is told them whose template gives some of the properties and which has no
    /// frame that does: a change to the value of the template comes where a look meets the frame for the values of a template. Every element of the step of
    /// the template that goes this way has the same order, so it is made once.
    #[inline]
    pub(super) fn in_order_of_template(&self, edge: Rc<Edge>, to: Option<&StyleState>) -> Rc<Edge> {
        if self.has_template_part() && edge.changes.len() != edge.all_from() { self.with_places_of_template(edge, to) } else { edge }
    }

    #[inline(never)]
    fn with_places_of_template(&self, edge: Rc<Edge>, to: Option<&StyleState>) -> Rc<Edge> {
        let Some((shape, count)) = self.with_template(|part| (part.shape.get().expect("a part has a list"), part.len())) else { return edge };
        edge.of_template(&shape, count, |edge| {
            if !edge.changes.iter().any(|change| shape.place_of(count, change.property.id()).is_some()) {
                return None;
            }
            let place = Self::place_of_template(to);
            let of_list = |property: &FerroProperty, before: Option<Place>| {
                let index = shape.place_of(count, property.id()).filter(|_| before.is_none_or(|before| place < before));
                index.map(|index| (place, 0, index))
            };
            let (places, order) = Self::told_order(edge, to, of_list);
            let (alone, together) = edge.changes.split_at(edge.all_from());
            let is_same = order.iter().enumerate().all(|(at, index)| *index as usize == at && places[at].0 == together[at].place);
            (!is_same).then(|| {
                let mut changes = alone.to_vec();
                changes.extend(order.iter().map(|index| {
                    let mut change = together[*index as usize].clone();
                    change.place = places[*index as usize].0;
                    change
                }));
                Edge::new(changes.into(), edge.all_from(), edge.looks_at_all)
            })
        })
    }

    /// Whether the template has a say in a property, with a value or before it has one.
    #[inline(never)]
    pub(super) fn is_of_template(&self, id: u32) -> bool {
        self.with_template(|part| part.shape().place_of(part.len(), id).is_some()).unwrap_or(false)
    }

    /// Whether the template has a say in one of the properties that `is` is true for.
    pub(super) fn template_has_one(&self, is: impl Fn(u32) -> bool) -> bool {
        let mut has_one = false;
        self.with_template(|part| part.shape().for_each(part.len(), |item| has_one = has_one || is(item.id)));
        has_one
    }

    /// Calls `read` with the place of the value that a template or a style gives the property without an effective value. The value is
    /// there until the styles or the template of the element change: who runs code of a program in `read`, as a clone may be, holds
    /// the box of the value before (`clone_in_place`). There is none for a property that inherits its value: it is not
    /// taken into the list, nor into a state of the styles, because its holders are counted. So nobody asks for one, neither the
    /// element nor, for each value it inherits, the holders above it.
    #[inline(always)]
    pub(super) fn with_given<R>(&self, id: u32, read: impl FnOnce(*const ()) -> R) -> Option<R> {
        self.given_data(id).map(read)
    }

    /// Where the value of the value type is that a template or a style gives the property without an effective value: there until the styles or the
    /// template of the element change.
    #[inline(never)]
    pub(super) fn given_data(&self, id: u32) -> Option<*const ()> {
        #[cfg(test)]
        count_asked();
        let of_template = if self.has_template_part() { self.template_data(id) } else { None };
        of_template.or_else(|| self.with_style_winner(id, crate::styling::engine::Winner::data))
    }

    /// How often this thread asked a template and a style for a value without an effective value.
    #[cfg(test)]
    pub(crate) fn given_asked() -> u32 {
        GIVEN_ASKED.with(Cell::get)
    }

    /// How many lists this thread wrote out; the count begins anew.
    #[cfg(test)]
    pub(crate) fn take_lists_written() -> u32 {
        LISTS_WRITTEN.with(|written| written.replace(0))
    }

    /// The value, with its priority, that a template or a style gives the property without an effective value.
    #[inline(never)]
    pub(super) fn given_value(&self, id: u32) -> Option<(BoxedValue, BindingPriority)> {
        #[cfg(test)]
        count_asked();
        match self.template_value(id) {
            Some(value) => Some((value, BindingPriority::Template)),
            None => self.with_style_winner(id, |winner| (winner.value.clone(), winner.priority)),
        }
    }

    /// The box in which a template or a style gives a property the value it has, of the value type: one that stands for a value is not it. For a property
    /// that inherits nothing and has neither a slot nor an effective value.
    #[inline(never)]
    pub(crate) fn given_box(&self, property: &'static FerroProperty) -> Option<BoxedValue> {
        let id = property.id();
        if self.bloom_mask.get() & bloom_bit(id) == 0 {
            return None;
        }
        #[cfg(test)]
        count_asked();
        // The box is counted before its value is looked at, which may be the one of a program.
        let value = match self.with_template(|part| part.value_of(id).cloned()) {
            Some(Some(value)) => value,
            _ => self.with_style_winner(id, |winner| winner.value.clone())?,
        };
        crate::ferro_property::own_box(property, &value)
    }

    /// The value of a property in a box: the one it is in already where a template or a style gives it, and the one there is for all where it is the
    /// default value.
    pub(crate) fn shared_value(&self, owner: &FerroObject, property: &'static FerroProperty) -> BoxedValue {
        let id = property.id();
        if !property.is_direct() {
            if self.bloom_mask.get() & bloom_bit(id) == 0 {
                if !property.inherits() {
                    return crate::property_store::shared_boxes::default_value(property, owner.get_type());
                }
            } else if self.find_inline_index(id).is_none() && !self.has_rare_value_for(id) {
                if let Some((value, _)) = self.given_value(id) {
                    return value;
                }
            }
        }
        owner.get_value_untyped(property)
    }

    // --- what comes into the list ------------------------------------------------------------------------------------

    /// Whether nothing but the template has a say in the property now, and the list can say all of it.
    fn is_left_to_template(&self, owner: &FerroObject, property: &FerroProperty) -> bool {
        let id = property.id();
        let is_simple = !property.inherits()
            && property.notifying().is_none()
            && !property.is_direct()
            && !property.coerces(|| owner.get_type())
            // The list is older than the styles, as the frame for the same values is.
            && (self.has_template_part() || !self.has_style());
        is_simple && self.styling_count() == 0 && self.is_free_for_template(id) && !(self.has_frames() && self.frames_give(property))
    }

    /// Whether no effective value and no rule of the styles has a say in the property.
    fn is_free_for_template(&self, id: u32) -> bool {
        !self.flag(style_part::FLAG_STYLE_GOING)
            && !self.has_rare_value_for(id)
            && self.style_now().is_none_or(|state| state.set().of_property(id).is_empty())
    }

    fn add_template_item(&self, owner: &FerroObject, property: &'static FerroProperty, source: Option<&'static FerroProperty>) -> usize {
        debug_assert!(!property.inherits());
        let at = self.template_frame().map_or(0, |frame| frame.base().entry_count()) as u32;
        let item = ShapeItem::new(property, at, source);
        let index = self.rare.change_template(|| PartBox::of(owner, item), |part| part.add(item));
        self.set_flag(FLAG_TEMPLATE_PART, true);
        index
    }

    /// Gives a property the value that the template has for it, `value` of its value type.
    #[inline(never)]
    pub(crate) fn set_template_value(&self, owner: &FerroObject, property: &'static FerroProperty, value: BoxedValue) {
        let is_valid = property.is_valid_value((*value).as_any());
        let is_free = |store: &Self| store.is_left_to_template(owner, property) && !store.has_inline_slot_id(property.id()) && !store.is_of_template(property.id());
        if !is_valid || !is_free(self) {
            // It says what is wrong with a value that is not valid.
            property.styled_codec().set_value(owner, (*value).as_any(), BindingPriority::Template);
            return;
        }
        let index = self.add_template_item(owner, property, None);
        self.begin_template_value(owner, index, property, &value);
    }

    /// Has a property follow one of the templated parent. `false`, with nothing done, where that takes an expression.
    #[inline(never)]
    pub(crate) fn follow_templated_parent(&self, owner: &FerroObject, property: &'static FerroProperty, source: &'static FerroProperty) -> bool {
        if property.property_type() != source.property_type()
            || !self.is_left_to_template(owner, property)
            || self.has_inline_slot_id(property.id())
            || self.is_of_template(property.id())
            || templated_parent_of(owner).is_some()
            || self.template_link().is_some()
        {
            return false;
        }
        self.add_template_item(owner, property, Some(source));
        self.note_templated_parent_reader();
        true
    }

    fn template_link(&self) -> Option<(WeakRef<FerroObject>, u64)> {
        self.with_template(|part| part.link.with(|link| link.map(|link| (link.parent.clone(), link.first)))).flatten()
    }

    /// The value that the list gives a property as an effective value.
    #[inline]
    pub(super) fn promote_template_value(&self, owner: &FerroObject, property: &'static FerroProperty) -> Option<EffectiveValueRef> {
        #[cfg(test)]
        count_asked();
        if !self.has_template_part() {
            return None;
        }
        self.template_value(property.id()).map(|value| self.keep_template_value(owner, property, &value))
    }

    /// Makes the value of the list for a property an effective value, over which something is about to stand.
    pub(super) fn keep_template_value(&self, owner: &FerroObject, property: &'static FerroProperty, value: &BoxedValue) -> EffectiveValueRef {
        let effective = property.styled_codec().create_effective_value(owner);
        effective.adopt(value, None, BindingPriority::Template);
        self.insert_rare_effective_value(owner, property, effective.clone(), false);
        effective
    }

    fn put_template_value(&self, index: usize, property: &FerroProperty, value: &BoxedValue) {
        let is_indirect = (**value).any_value_held().is_some();
        let old = self.with_template(|part| {
            let bit = bloom_bit(property.id());
            part.presence.set(part.presence.get() | bit);
            self.bloom_mask.set(self.bloom_mask.get() | bit);
            if is_indirect {
                part.covered.set(part.covered.get() | COVERED_INDIRECT);
            }
            part.values()[index].replace(Some(value.clone()))
        });
        drop(old);
    }

    /// The first value of an item: nothing gave the property one before, but for a local one that covers it.
    fn begin_template_value(&self, owner: &FerroObject, index: usize, property: &'static FerroProperty, value: &BoxedValue) {
        if self.inline_len() > 0 && self.find_inline_index(property.id()).is_some() {
            return self.put_template_value(index, property, value);
        }
        property.styled_codec().with_value(owner, &mut |old| {
            self.advance_value_generation();
            self.put_template_value(index, property, value);
            if !old.value_eq(&**value) {
                self.tell_template_value(owner, property, old, value);
            }
        });
    }

    fn tell_template_value(&self, owner: &FerroObject, property: &'static FerroProperty, old: &dyn crate::AnyValue, new: &BoxedValue) {
        owner.raise_property_changed_values(property, Some(old.as_any()), (**new).as_any(), BindingPriority::Template, true);
    }

    /// The list gives a property another value, which has the effective value `known`: under an animation, or one that code set over that of the list, which
    /// the new one replaces.
    fn tell_from_list(&self, owner: &FerroObject, property: &'static FerroProperty, known: EffectiveValueRef, value: &BoxedValue) {
        if known.is_of_list() && !known.changes_by_a_look() {
            return known.take_from_list(owner, value);
        }
        if known.is_of_list() {
            known.set_is_overriden_current_value(false);
        }
        self.reevaluate_effective_value(owner, property, Some(known), None, false);
    }

    // --- the templated parent ----------------------------------------------------------------------------------------

    /// The owner has another templated parent. `frame` has the entries among which the items have their places.
    pub(super) fn template_follows(&self, owner: &FerroObject, frame: Option<&Rc<dyn ValueFrame>>) {
        if self.template_link().is_some() || frame.is_some_and(|frame| self.is_told_late(frame)) {
            // It followed one before, or is not told in the order of the list.
            self.write_out_template(owner);
        } else if let Some(parent) = templated_parent_of(owner).filter(|_| self.has_template_part()) {
            self.rare.change_template(|| PartBox::new(0), PartBox::fit);
            self.listen_to_templated_parent(owner, &parent);
        }
        let count = || frame.map_or(0, |frame| frame.base().entry_count());
        let (mut item, mut entry) = (0, 0);
        while self.has_template_part() {
            let next = self.with_template(|part| part.item(item)).flatten().map(|item| (item.at as usize, item.property, item.source));
            match next {
                Some((at, property, source)) if at <= entry || entry >= count() => {
                    if let (Some(source), Some(parent)) = (source, templated_parent_of(owner)) {
                        let value = parent.values().shared_value(&parent, source);
                        if !self.is_free_for_template(property.id()) || !fits(property, &value) {
                            // Its expression is told below, and those of the rest.
                            self.write_out_template(owner);
                            break;
                        }
                        self.begin_template_value(owner, item, property, &value);
                    }
                    item += 1;
                }
                None if entry >= count() => return,
                _ => {
                    frame.iter().for_each(|frame| frame.base().get_entry(entry).templated_parent_changed());
                    entry += 1;
                }
            }
        }
        // The list was written out on the way: what is left are entries.
        let mut at = item + entry;
        while let Some(entry) = self.template_frame().filter(|frame| at < frame.base().entry_count()).map(|frame| frame.base().get_entry(at)) {
            entry.templated_parent_changed();
            at += 1;
        }
    }

    /// Whether an entry that follows the templated parent has its place before an item that follows the same property: the list listens first for all of its
    /// items.
    fn is_told_late(&self, frame: &Rc<dyn ValueFrame>) -> bool {
        let source_of = |entry: Rc<dyn IValueEntry>| {
            let expression = entry.as_binding_expression()?;
            expression.as_any().downcast_ref::<TemplateBindingExpression>()?.source().map(|source| source.id())
        };
        let of_entries = || (0..frame.base().entry_count()).filter_map(|at| Some((at, source_of(frame.base().get_entry(at))?)));
        let is_late = |part: Part<'_>| {
            of_entries().any(|(entry, source)| {
                let mut items = (0..part.len()).map(|at| part.shape().item(at));
                items.any(|item| item.at as usize > entry && item.source.is_some_and(|of| of.id() == source))
            })
        };
        self.with_template(is_late).unwrap_or(false)
    }

    fn listen_to_templated_parent(&self, owner: &FerroObject, parent: &Ref<FerroObject>) {
        let Some((shape, count)) = self.with_template(|part| (part.shape.get().expect("a part has a list"), u32::from(part.count.get()))) else { return };
        if shape.followers(count as usize) == 0 {
            return;
        }
        let first = parent.add_template_follower(owner, &shape, count);
        self.with_template(|part| part.link.set(Some(Link { parent: parent.downgrade(), first })));
    }

    /// A property of the templated parent changed: those that follow it take its value.
    pub(crate) fn templated_parent_tells(&self, owner: &FerroObject, source: &'static FerroProperty) {
        let mut next = 0;
        while self.has_template_part() {
            let found = self.with_template(|part| {
                let index = part.shape().next_that_follows(next, part.len(), source.id())?;
                Some((index, part.shape().item(index).property, part.values()[index].get(), part.is_covered(index)))
            });
            let Some((index, property, old, is_covered)) = found.flatten() else { return };
            next = index + 1;
            // It has none before the template told it one.
            let Some(old) = old else { continue };
            let Some(parent) = templated_parent_of(owner) else { return };
            let value = parent.values().shared_value(&parent, source);
            if Rc::ptr_eq(&value, &old) {
                continue;
            }
            if value.value_eq(&*old) {
                self.put_template_value(index, property, &value);
                continue;
            }
            let known = self.get_rare_effective_value(property);
            let is_under = known.as_ref().map_or(is_covered, |known| known.base_priority() < BindingPriority::Template);
            if is_under && fits(property, &value) {
                // A rule or a local value has the say, and nobody hears of the value under it.
                self.put_template_value(index, property, &value);
                continue;
            }
            let is_simple = self.styling_count() == 0 && !self.flag(style_part::FLAG_STYLE_GOING);
            if !is_simple || !fits(property, &value) {
                self.write_out_template(owner);
                break;
            }
            if let Some(known) = known {
                self.put_template_value(index, property, &value);
                self.tell_from_list(owner, property, known, &value);
                continue;
            }
            if self.inline_len() == 0 || self.find_inline_index(property.id()).is_none() {
                self.advance_value_generation();
                self.put_template_value(index, property, &value);
                self.tell_template_value(owner, property, &*old, &value);
            } else {
                self.put_template_value(index, property, &value);
            }
        }
        // The list was written out on the way, while the templated parent tells the handler of the list: the expressions
        // take the value. One that has it already tells nothing.
        let mut at = 0;
        while let Some(entry) = self.template_frame().filter(|frame| at < frame.base().entry_count()).map(|frame| frame.base().get_entry(at)) {
            if let Some(expression) = entry.as_binding_expression() {
                if let Some(expression) = expression.as_any().downcast_ref::<TemplateBindingExpression>().filter(|own| own.source().is_some_and(|of| of.id() == source.id())) {
                    if expression.base().is_running() {
                        expression.publish();
                    }
                }
            }
            at += 1;
        }
    }

    // --- the long form -----------------------------------------------------------------------------------------------

    /// The frame that has the values of the template, or gets the next one.
    pub(super) fn template_frame(&self) -> Option<Rc<dyn ValueFrame>> {
        if !self.has_frames() {
            return None;
        }
        let index = self.binary_search_frame(FramePriority::new(BindingPriority::Template, FrameType::Style)).checked_sub(1)?;
        let frame = self.rare.get()?.frames.borrow()[index].clone();
        (frame.base().priority() == BindingPriority::Template && frame.as_any().is::<ImmediateValueFrame>()).then_some(frame)
    }

    /// [`write_out_template`](Self::write_out_template), where the template has a say in `property`.
    #[inline]
    pub(super) fn write_out_template_of(&self, owner: &FerroObject, property: &FerroProperty) {
        #[cfg(test)]
        count_asked();
        if self.has_template_part() && self.is_of_template(property.id()) {
            self.write_out_template(owner);
        }
    }

    /// Writes the list out, if there is one: every value of it becomes an entry of the frame for the values of a template,
    /// at its place, with an effective value where it is the value of the property, and what follows the templated parent
    /// an expression that goes on with the value and the subscription. Where a rule stands over it, the value of that becomes the effective value. Nobody is
    /// told, as no value changes.
    #[cold]
    #[optimize(size)]
    #[inline(never)]
    pub(crate) fn write_out_template(&self, owner: &FerroObject) {
        if !self.has_template_part() {
            return;
        }
        #[cfg(test)]
        LISTS_WRITTEN.with(|written| written.set(written.get() + 1));
        self.set_flag(FLAG_TEMPLATE_PART, false);
        let Some(part) = self.rare.take_template() else { return };
        let part = part.part();
        let link = part.link.take();
        let items: Vec<(ShapeItem, Option<BoxedValue>)> = part.values().iter().enumerate().map(|(at, value)| (part.shape().item(at), value.take())).collect();
        let covered = part.covered.get();
        if items.is_empty() {
            return;
        }
        let parent = link.as_ref().and_then(|link| link.parent.upgrade());
        if let (Some(link), Some(parent)) = (&link, &parent) {
            // Each expression goes on with one of its subscriptions.
            parent.split_template_follower(link.first);
        }
        let frame = self.template_frame().unwrap_or_else(|| {
            let frame: Rc<dyn ValueFrame> = ImmediateValueFrame::new(BindingPriority::Template);
            // It is as old as the list, which began before the styles.
            self.place_frame(owner, frame.clone(), false);
            frame
        });
        let own: Rc<dyn Any> = frame.clone();
        let own = own.downcast::<ImmediateValueFrame>().expect("the frame of values given at a priority");
        let mut follows = 0;
        let entries: Vec<(usize, Rc<dyn IValueEntry>)> = items
            .iter()
            .filter_map(|(item, value)| {
                let entry: Rc<dyn IValueEntry> = match (item.source, value) {
                    (Some(source), value) => {
                        let subscription = link.as_ref().map(|link| (link.parent.clone(), link.first + follows));
                        follows += 1;
                        TemplateBindingExpression::going_on(source, owner, item.property, &own, value.clone(), subscription)
                    }
                    (None, Some(value)) => Rc::new(FixedValueEntry { property: item.property, value: value.clone() }),
                    (None, None) => return None,
                };
                Some((item.at as usize, entry))
            })
            .collect();
        frame.base().add_at(&entries);
        for (at, ((item, value), (_, entry))) in items.iter().zip(&entries).enumerate() {
            let Some(value) = value else { continue };
            if let Some(known) = self.get_rare_effective_value(item.property) {
                known.has_entry_for_list(entry);
            } else if self.find_inline_index(item.id).is_none() {
                if at < COVERS && covered >> at & 1 != 0 && self.promote_style_winner(owner, item.property).is_some() {
                    continue;
                }
                let effective = item.property.styled_codec().create_effective_value(owner);
                effective.adopt(value, Some(entry), BindingPriority::Template);
                self.insert_rare_effective_value(owner, item.property, effective, false);
            }
        }
        // A walk over the frames begins again; none of them came or went for the styles.
        self.bump_frame_generation();
        self.rebuild_bloom_mask();
    }
}
