//! What .NET is told of the values FerroUI has by itself: a theme or a style of FerroUI gives only its own property a value, where one of .NET gives it to both.
//!
//! A property of .NET shows the value of the nearest object that has one of the two, and the object of .NET where one has both. .NET is told each change of that
//! once, with what was shown before: an object of .NET crosses as ever, and a value of FerroUI as a number, for which .NET makes its object when somebody reads it
//! ([`ferro_avalonia_told_value`]). Where both properties change one after the other, the first change waits as a note of what was shown, and is told with the
//! second (`formal/FerroLean/Bindings/DotNet/Shown.lean`). Nothing is noted, kept or told for a property nobody in .NET hears.

use crate::managed::{address_of, managed_of, status_of, Addresses};
use crate::managed_object::{Form, ManagedObject};
use crate::managed_resources::{managed_object, ValueForm};
use crate::records::hold as hold_record;
use crate::slots::{give, Room, OBJECT};
use crate::store::{back, deliver_all, goes_back, has_own, hearing, is_given_beside, is_taking, is_taking_one, net_beside, number_of, taking, tls, Back, GIVEN};
use ferroui_base::data::core::ValueTypes;
use ferroui_base::data::BindingPriority;
use ferroui_base::language_binding::{boxed_value, current_of, default_value, holders, is_to_come, may_have_where_current, states_going, told_from, wait_for_state, who_moves};
use ferroui_base::{BoxedValue, FerroObject, FerroProperty, FerroPropertyChangedEventArgs, Ref, StyledProperty, StyledValue, WeakRef};
use ferroui_capi::FERRO_OK;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

/// A synchronous stack-scoped entry for `ferro_avalonia_told_value`, avoiding `WeakRef`/`BoxedValue` cloning and `TOLD` Vec churn
/// when `.NET` handles a notification without reading `OldValue`/`NewValue`.
#[derive(Clone, Copy)]
struct LiveEntry {
    number: u64,
    object: *const FerroObject,
    property: &'static FerroProperty,
    value: *const dyn ferroui_base::AnyValue,
}

struct LiveStack {
    seq: Cell<u64>,
    len: Cell<usize>,
    entries: [Cell<Option<LiveEntry>>; 16],
}

ferroui_base::ferro_thread_local! {
    static LIVE_STACK: LiveStack = const { LiveStack { seq: Cell::new(0), len: Cell::new(0), entries: [const { Cell::new(None) }; 16] } };
}

#[inline(always)]
fn live_stack() -> &'static LiveStack {
    // SAFETY: `LiveStack` has no `Drop` glue, so it lives as long as its thread, and references to `Cell` stay on this thread.
    LIVE_STACK.with(|stack| unsafe { &*std::ptr::from_ref(stack) })
}

/// The flags of `value_changed` for a value of FerroUI: the first number of its half is that for [`ferro_avalonia_told_value`]. The one before; the new one has
/// the next bit.
const NUMBERED: i32 = 128;

/// How many values wait for .NET at most, which reads those of the answer of a write when that is over.
const WAITING: usize = 4;

/// What a property of .NET shows.
#[derive(Clone)]
pub(crate) enum Shown {
    /// The value .NET has for it, which may be its default.
    OfNet(ManagedObject),
    /// The value of the property of FerroUI beside it.
    OfFerro(BoxedValue),
}

/// Whether a boxed FerroUI value represents null/None without cloning or allocating a normalized wrapper for the hot property types.
#[inline]
fn is_none_value(value: &BoxedValue) -> bool {
    let any = &**value;
    if let Some(opt) = any.downcast_ref::<Option<Rc<dyn ferroui_base::media::IBrush>>>() {
        return opt.is_none();
    }
    if let Some(opt) = any.downcast_ref::<Option<BoxedValue>>() {
        return opt.is_none();
    }
    if let Some(opt) = any.downcast_ref::<Option<ferroui_base::styling::ThemeVariant>>() {
        return opt.is_none();
    }
    if let Some(opt) = any.downcast_ref::<Option<String>>() {
        return opt.is_none();
    }
    if any.downcast_ref::<ferroui_base::media::FontFamily>().is_some()
        || any.downcast_ref::<ferroui_base::styling::ThemeVariant>().is_some()
        || any.downcast_ref::<f64>().is_some()
        || any.downcast_ref::<bool>().is_some()
        || any.downcast_ref::<ferroui_base::media::FontWeight>().is_some()
        || any.downcast_ref::<ferroui_base::media::FontStyle>().is_some()
        || any.downcast_ref::<ferroui_base::media::FontStretch>().is_some()
        || any.downcast_ref::<ferroui_base::media::FlowDirection>().is_some()
    {
        return false;
    }
    ValueTypes::normalize(value.clone()).is_none()
}

/// Checks if a FerroUI boxed value directly carries `object` without cloning or running `ValueTypes::normalize` on non-object types.
#[inline]
fn matches_managed_object(value: &BoxedValue, object: &ManagedObject) -> bool {
    let any = &**value;
    if let Some(opt) = any.downcast_ref::<Option<BoxedValue>>() {
        return opt.as_ref().is_some_and(|inner| managed_object(&**inner).is_some_and(|given| given == *object));
    }
    if any.downcast_ref::<Option<Rc<dyn ferroui_base::media::IBrush>>>().is_some()
        || any.downcast_ref::<ferroui_base::media::FontFamily>().is_some()
        || any.downcast_ref::<Option<ferroui_base::styling::ThemeVariant>>().is_some()
        || any.downcast_ref::<ferroui_base::styling::ThemeVariant>().is_some()
        || any.downcast_ref::<Option<String>>().is_some()
    {
        return false;
    }
    if let Some(given) = managed_object(any) {
        return given == *object;
    }
    ValueTypes::normalize(value.clone()).is_some_and(|value| managed_object(&*value).is_some_and(|given| given == *object))
}

impl Shown {
    /// The object of .NET that is shown, if there is one or none at all.
    pub fn object(&self) -> Option<&ManagedObject> {
        match self {
            Self::OfNet(object) => Some(object),
            Self::OfFerro(_) => None,
        }
    }

    pub fn is_same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::OfNet(one), Self::OfNet(other)) => one == other,
            (Self::OfFerro(one), Self::OfFerro(other)) => one.value_eq(&**other),
            (Self::OfNet(object), Self::OfFerro(value)) | (Self::OfFerro(value), Self::OfNet(object)) => {
                if let Some(native) = object.native() {
                    if native.value_eq(&**value) {
                        return true;
                    }
                }
                if object.form().number == 0 {
                    return is_none_value(value);
                }
                matches_managed_object(value, object)
            }
        }
    }
}

/// What was shown before a change .NET is told with another one.
struct Note {
    /// The object, whose address no other one gets as long as the note is there.
    object: WeakRef<FerroObject>,
    address: usize,
    /// Where the values change: the object itself, or the one it inherits them from, and its address.
    at: WeakRef<FerroObject>,
    waits_for: usize,
    net: &'static StyledProperty<ManagedObject>,
    own: &'static FerroProperty,
    before: Shown,
    /// How many changes of state were told then: the other change comes before the last of them is over, or not at all. 0 for one that waits for .NET.
    going: usize,
}

/// An object, by its address, and a property of .NET.
type Place = (usize, u32);
type Places<T> = HashMap<Place, T, std::hash::BuildHasherDefault<crate::managed::AddressHasher>>;

fn place_of(object: &FerroObject, net: &FerroProperty) -> Place {
    (address_of(object), net.id())
}

/// The notes in the order they were made, which .NET is told them in. A change of an object with many below it makes one for each of those that hears it, and all
/// of them are open until the second change comes to them one after another: nothing here may look through them for one object.
#[derive(Default)]
struct Notes {
    all: BTreeMap<u64, Note>,
    /// The number of the note of an object.
    numbers: Places<u64>,
    /// How many notes wait for the change of an object, and the number of the first one.
    waiting: Places<(usize, u64)>,
    /// How many are of a change of state that is under way.
    in_states: usize,
    last: u64,
    /// How many there may be until those of objects that are gone are looked for.
    limit: usize,
}

impl Notes {
    /// Keeps a note of an object that has none for the property. Those it gives are of objects that are gone, and dropped when nobody uses the notes.
    #[must_use]
    fn add(&mut self, note: Note) -> Vec<Note> {
        let mut gone = Vec::new();
        if self.all.len() >= self.limit.max(16) {
            let numbers: Vec<u64> = self.all.iter().filter(|(_, note)| note.object.upgrade().is_none()).map(|(number, _)| *number).collect();
            gone.extend(numbers.into_iter().filter_map(|number| self.take(number)));
            self.limit = self.all.len() * 2;
        }
        self.last += 1;
        gone.extend(self.put(self.last, note));
        gone
    }

    /// Keeps a note with its number. It gives it back where the object has another one.
    fn put(&mut self, number: u64, note: Note) -> Option<Note> {
        let net = note.net.as_property().id();
        if self.numbers.contains_key(&(note.address, net)) {
            return Some(note);
        }
        self.numbers.insert((note.address, net), number);
        let waiting = self.waiting.entry((note.waits_for, net)).or_insert((0, number));
        *waiting = (waiting.0 + 1, waiting.1.min(number));
        self.in_states += usize::from(note.going > 0);
        self.all.insert(number, note);
        tls().shown_has_notes.set(true);
        None
    }

    fn take(&mut self, number: u64) -> Option<Note> {
        let note = self.all.remove(&number)?;
        let net = note.net.as_property().id();
        self.numbers.remove(&(note.address, net));
        if let std::collections::hash_map::Entry::Occupied(mut waiting) = self.waiting.entry((note.waits_for, net)) {
            waiting.get_mut().0 -= 1;
            if waiting.get().0 == 0 {
                waiting.remove();
            }
        }
        self.in_states -= usize::from(note.going > 0);
        if self.all.is_empty() {
            tls().shown_has_notes.set(false);
        }
        Some(note)
    }

    /// Takes the note of an object.
    fn take_of(&mut self, place: Place) -> Option<Note> {
        if self.all.is_empty() {
            return None;
        }
        let number = *self.numbers.get(&place)?;
        self.take(number)
    }

    /// Takes the first one from a number on that is of a kind, with its number.
    fn take_from(&mut self, number: u64, is_one: impl Fn(&Note) -> bool) -> Option<(u64, Note)> {
        let number = self.all.range(number..).inspect(looked_at).find(|(_, note)| is_one(note)).map(|(number, _)| *number)?;
        Some((number, self.take(number)?))
    }

    /// The number of the first one made while more changes of state were under way than `going`: those are the last ones, as each change of state takes its own.
    fn first_above(&self, going: usize) -> Option<u64> {
        self.all.iter().rev().inspect(looked_at).take_while(|(_, note)| note.going > going).last().map(|(number, _)| *number)
    }
}

/// A note is looked at to find another one: the tests count them.
#[inline(always)]
fn looked_at(_: &(&u64, &Note)) {
    #[cfg(test)]
    LOOKED.with(|looked| looked.set(looked.get() + 1));
}

#[cfg(test)]
ferroui_base::ferro_thread_local! { static LOOKED: Cell<usize> = const { Cell::new(0) }; }

/// A value .NET may read by its number.
struct Told {
    number: u64,
    object: WeakRef<FerroObject>,
    property: &'static FerroProperty,
    value: BoxedValue,
    /// It is in the answer of a write, not in a call of .NET that is under way.
    waits: bool,
}

/// A change of an object's own value .NET is told now, before those below hear it, with what they showed.
struct Telling {
    object: *const FerroObject,
    net: u32,
    before: Shown,
}

/// A write of one of two properties whose change .NET is not told as other ones.
#[derive(Clone, Copy)]
pub(crate) struct Mark {
    object: *const FerroObject,
    property: u32,
    /// The property of .NET beside it does not change, though it has its value from the write: .NET hears of this one.
    is_alone: bool,
    /// A change of the property of FerroUI beside it is told now, which goes on to those below it.
    goes_on: bool,
}

ferroui_base::ferro_thread_local! {
    static NOTES: RefCell<Notes> = RefCell::default();
    static TOLD: RefCell<Vec<Told>> = const { RefCell::new(Vec::new()) };
    static TELLING: RefCell<Vec<Telling>> = const { RefCell::new(Vec::new()) };
    /// The properties of FerroUI the binding keeps something in, by the addresses of their objects ([`kept_there`]).
    static KEPT: RefCell<Addresses<Vec<u32>>> = RefCell::new(Addresses::default());
}

fn marked<T>(mark: Mark, write: impl FnOnce() -> T) -> T {
    struct Above(Option<Mark>);
    impl Drop for Above {
        fn drop(&mut self) {
            tls().shown_mark.set(self.0);
        }
    }
    let _above = Above(tls().shown_mark.replace(Some(mark)));
    write()
}

/// Runs what changes one of two properties so that .NET hears of it with the change of the other one: what takes the value of FerroUI's away that .NET sent on to
/// it before, or what gives .NET's the one FerroUI's has already.
pub(crate) fn silently<T>(this: &FerroObject, property: &FerroProperty, write: impl FnOnce() -> T) -> T {
    marked(Mark { object: this, property: property.id(), is_alone: false, goes_on: false }, write)
}

/// Runs the second half of a write that gives .NET's property a value it had by default or from above: only what FerroUI showed there changes.
pub(crate) fn alone<T>(this: &FerroObject, own: &FerroProperty, write: impl FnOnce() -> T) -> T {
    marked(Mark { object: this, property: own.id(), is_alone: true, goes_on: false }, write)
}

#[inline]
fn mark_of(at: &FerroObject, property: &FerroProperty) -> Option<Mark> {
    tls().shown_mark.get().filter(|mark| std::ptr::eq(mark.object, at) && mark.property == property.id())
}

/// Whether FerroUI's property changes in such a write of an object ([`alone`]).
#[inline]
pub(crate) fn is_alone(this: &FerroObject, own: &FerroProperty) -> bool {
    mark_of(this, own).is_some_and(|mark| mark.is_alone)
}

/// Gives a property of FerroUI what the binding needs there and .NET does not have as its value, as the places of the items an application put into a control, or
/// takes it back: .NET is told nothing of it and reads nothing of it, and without it the property shows again what a theme gives. It is for a property an object
/// does not inherit.
pub(crate) fn kept_there<T: StyledValue>(this: &FerroObject, property: &'static StyledProperty<T>, value: Option<T>) {
    let (own, keeps) = (property.as_property(), value.is_some());
    // A theme may have given it a value, which goes and comes with this.
    let before = heard_beside(this, own).map(|net| (net, take_note(this, net).unwrap_or_else(|| shown(this, net, own))));
    if keeps {
        hold_record(this);
        KEPT.with(|kept| {
            let mut kept = kept.borrow_mut();
            let all = kept.entry(address_of(this)).or_default();
            if !all.contains(&own.id()) {
                all.push(own.id());
                let count = &tls().shown_kept_count;
                count.set(count.get() + 1);
            }
        });
    }
    taking(this, own, || silently(this, own, || match value {
        Some(value) => this.set_value(property, value),
        None => this.clear_value(property),
    }));
    if !keeps {
        is_no_more_kept(this, own);
    }
    if let Some((net, before)) = before {
        tell_shown(this, net, own, before);
    }
}

/// Whether the binding keeps something in a property of FerroUI on an object, which is nothing for .NET.
#[inline]
pub(crate) fn is_kept(this: &FerroObject, own: &FerroProperty) -> bool {
    if tls().shown_kept_count.get() == 0 {
        return false;
    }
    KEPT.with(|kept| kept.borrow().get(&address_of(this)).is_some_and(|all| all.contains(&own.id())))
}

/// The binding took back what it kept, or somebody took it away.
#[inline]
pub(crate) fn is_no_more_kept(this: &FerroObject, own: &FerroProperty) {
    if tls().shown_kept_count.get() == 0 {
        return;
    }
    KEPT.with(|kept| {
        let mut kept = kept.borrow_mut();
        if let Some(all) = kept.get_mut(&address_of(this)) {
            let before = all.len();
            all.retain(|id| *id != own.id());
            let removed = before - all.len();
            if removed > 0 {
                let count = &tls().shown_kept_count;
                count.set(count.get() - removed);
            }
        }
    });
}

/// Lets go of what is known of an object .NET has no more.
#[inline]
pub(crate) fn forget_kept(address: usize) {
    if tls().shown_kept_count.get() == 0 {
        return;
    }
    let removed = KEPT.with(|kept| kept.borrow_mut().remove(&address));
    if let Some(removed) = removed {
        let count = &tls().shown_kept_count;
        count.set(count.get() - removed.len());
    }
}

/// Whether a property of FerroUI has a value on an object itself that .NET may read in the one beside.
pub(crate) fn shows(this: &FerroObject, own: &'static FerroProperty) -> bool {
    has_own(this, own) && !is_kept(this, own)
}

/// The property of .NET beside one of FerroUI that has an object of .NET.
fn object_beside(own: &'static FerroProperty) -> Option<&'static StyledProperty<ManagedObject>> {
    back(own).net()
}

/// The property of .NET beside one of FerroUI, where somebody hears what it shows on an object.
pub(crate) fn heard_beside(this: &FerroObject, own: &'static FerroProperty) -> Option<&'static StyledProperty<ManagedObject>> {
    object_beside(own).filter(|net| is_heard(this, net.as_property(), own))
}

fn is_heard(this: &FerroObject, net: &'static FerroProperty, own: &'static FerroProperty) -> bool {
    let (number, beside, is_unheard) = hearing(this, net);
    number != 0 && !is_unheard && beside.is_some_and(|beside| beside.id() == own.id())
}

/// Whether a template gave .NET's property none and FerroUI's a value: its binding brings both properties of the control, where a theme gave that of FerroUI alone.
#[inline]
fn is_brought(at: &FerroObject, net: &'static FerroProperty, own: &'static FerroProperty) -> bool {
    has_none_of_template(at, net) && shows(at, own) && is_of_template(at, own)
}

/// Whether .NET's property has the none a template gave it.
#[inline]
pub(crate) fn has_none_of_template(at: &FerroObject, net: &'static FerroProperty) -> bool {
    let is_none = || net.as_styled::<ManagedObject>().is_some_and(|net| at.with_value(net, |object| object.form().number == 0));
    at.value_priority(net) == BindingPriority::Template && is_none() && !at.value_is_overridden(net)
}

/// Whether FerroUI's property has a value on an object that a template gave, or somebody who comes before one.
pub(crate) fn is_of_template(at: &FerroObject, own: &'static FerroProperty) -> bool {
    at.value_priority(own) <= BindingPriority::Template
}

/// Who gives what a property of .NET shows on an object: the nearest one with a value for it or for the property of FerroUI beside it, and whether it is that.
pub(crate) fn giver(this: &FerroObject, net: &'static FerroProperty, own: &'static FerroProperty) -> Option<(Ref<FerroObject>, bool)> {
    let is_of_own = |at: &FerroObject| if has_own(at, net) { Some(is_brought(at, net, own)) } else { shows(at, own).then_some(true) };
    if let Some(is_own) = is_of_own(this) {
        return Some((this.to_ref(), is_own));
    }
    if net.inherits() && own.inherits() {
        holders(this, own)
            .filter(|holder| !std::ptr::eq(&**holder, this))
            .find_map(|holder| is_of_own(&holder).map(|is_own| (holder, is_own)))
    } else {
        None
    }
}

#[inline]
fn shown_with_giver(this: &FerroObject, net: &'static StyledProperty<ManagedObject>, own: &'static FerroProperty, found: Option<(Ref<FerroObject>, bool)>) -> Shown {
    match found {
        Some((holder, true)) => Shown::OfFerro(holder.get_value_untyped(own)),
        Some((holder, false)) => Shown::OfNet(holder.with_value(net, ManagedObject::clone)),
        None => Shown::OfNet(this.with_value(net, ManagedObject::clone)),
    }
}

pub(crate) fn shown(this: &FerroObject, net: &'static StyledProperty<ManagedObject>, own: &'static FerroProperty) -> Shown {
    shown_with_giver(this, net, own, giver(this, net.as_property(), own))
}

/// What an object shows without a value of its own.
fn shown_above(at: &FerroObject, net: &'static StyledProperty<ManagedObject>, own: &'static FerroProperty) -> Shown {
    match at.inheritance_parent().filter(|_| net.as_property().inherits()) {
        Some(parent) => shown(&parent, net, own),
        None => Shown::OfNet(ManagedObject::default()),
    }
}

fn is_above(object: &FerroObject, at: &FerroObject) -> bool {
    std::iter::successors(at.inheritance_parent(), |above| above.inheritance_parent()).any(|above| std::ptr::eq(&*above, object))
}

/// The object whose value a change is one of: the one that hears it, or the one it inherits the value from. None where it moved, and inherits from another one.
fn origin(this: &FerroObject, change: &FerroPropertyChangedEventArgs<'_>) -> Option<Ref<FerroObject>> {
    if change.is_inherited_value_change() { told_from(this) } else { Some(this.to_ref()) }
}

/// What an object showed that hears of a change because it came elsewhere, or something above it did: what the object above showed there. `None` where no object
/// moves, or where the value came along: nothing is other then.
fn shown_before_move(this: &FerroObject, net: &'static StyledProperty<ManagedObject>, own: &'static FerroProperty) -> Option<Shown> {
    let (moved, old) = who_moves()?;
    let came_along = giver(this, net.as_property(), own).is_some_and(|(holder, _)| std::ptr::eq(&*holder, &*moved) || is_above(&moved, &holder));
    (!came_along).then(|| old.map_or_else(|| Shown::OfNet(ManagedObject::default()), |old| shown(&old, net, own)))
}

/// Whether an object that came elsewhere inherits another value of a property of .NET there, whose change comes or came: it tells what is shown.
#[inline]
fn moves_net_with(this: &FerroObject, old: Option<&FerroObject>, net: &'static StyledProperty<ManagedObject>) -> bool {
    let default_key = (Form::default(), 0u64, false);
    let key = |at: Option<&FerroObject>| at.map_or(default_key, |at| at.with_value(net, ManagedObject::identity_key));
    !ManagedObject::same_key(key(old), key(Some(this)))
}

// ---- the notes ---------------------------------------------------------------------------------------------------------

/// Notes what was shown before the first of two changes. An earlier note stays: .NET was told nothing since.
fn note(this: &FerroObject, at: &FerroObject, net: &'static StyledProperty<ManagedObject>, own: &'static FerroProperty, before: impl FnOnce() -> Shown) {
    let going = states_going();
    let before = take_note(this, net).unwrap_or_else(before);
    let note = Note { object: this.to_weak(), address: address_of(this), at: at.to_weak(), waits_for: address_of(at), net, own, before, going };
    drop(NOTES.with(|notes| notes.borrow_mut().add(note)));
    if going > 0 {
        wait_for_state(Some(state_told));
    }
}

#[inline]
fn take_note(this: &FerroObject, net: &'static StyledProperty<ManagedObject>) -> Option<Shown> {
    if !has_notes() {
        return None;
    }
    NOTES.with(|notes| notes.borrow_mut().take_of(place_of(this, net.as_property()))).map(|note| note.before)
}

/// Tells what waits for a change that did not come, as a handler of the one before made another one of it.
fn state_told(going: usize) {
    if std::thread::panicking() {
        return;
    }
    let mut next = NOTES.with(|notes| notes.borrow().first_above(going)).unwrap_or(u64::MAX);
    while let Some((number, mut note)) = NOTES.with(|notes| notes.borrow_mut().take_from(next, |note| note.going > going)) {
        next = number + 1;
        let Some(this) = note.object.upgrade() else { continue };
        // The object it waits for may be gone: then nothing comes, and what is shown now is told.
        let is_to_come = |at: Ref<FerroObject>| is_to_come(&at, note.net.as_property()) || is_to_come(&at, note.own);
        if going > 0 && note.at.upgrade().is_some_and(is_to_come) {
            note.going = going;
            drop(NOTES.with(|notes| notes.borrow_mut().add(note)));
        } else {
            tell_shown(&this, note.net, note.own, note.before);
        }
    }
    if NOTES.with(|notes| notes.borrow().in_states == 0) {
        wait_for_state(None);
    }
}

/// Tells what waits for a value .NET was about to give an object, and what is below that.
pub(crate) fn settle(at: &FerroObject, net: &'static FerroProperty) {
    if !has_notes() {
        return;
    }
    // It is asked for each value a style or a binding gives, also below an object whose change is under way: it goes to those that wait at once.
    let (place, mut next) = (place_of(at, net), 0);
    while let Some((_, first)) = NOTES.with(|notes| notes.borrow().waiting.get(&place).copied()) {
        next = first.max(next);
        let found = NOTES.with(|notes| notes.borrow_mut().take_from(next, |note| (note.waits_for, note.net.as_property().id()) == place));
        let Some((number, note)) = found else { return };
        next = number + 1;
        if let Some(this) = note.object.upgrade() {
            tell_shown(&this, note.net, note.own, note.before);
        }
    }
}

/// Notes what an object showed before a class of FerroUI gave its property a value, which the property of .NET gets now ([`crate::store::give_back`]): whether
/// somebody hears it.
pub(crate) fn note_given(this: &FerroObject, change: &FerroPropertyChangedEventArgs<'_>, net: &'static StyledProperty<ManagedObject>) -> bool {
    let own = change.property();
    let is_heard = heard_beside(this, own).is_some();
    if is_heard {
        let at = origin(this, change);
        let before = || if has_own(this, net.as_property()) { Shown::OfNet(this.with_value(net, ManagedObject::clone)) } else { before_own(change, at.as_deref(), net) };
        note(this, at.as_deref().unwrap_or(this), net, own, before);
    }
    is_heard
}

/// Whether .NET is told the change of an object's own value now, before those below hear it.
#[inline]
pub(crate) fn is_telling() -> bool {
    tls().shown_is_telling.get()
}

/// Whether a change waits on any object.
#[inline]
pub(crate) fn has_notes() -> bool {
    let flag = &tls().shown_has_notes;
    if !flag.get() {
        return false;
    }
    let has = NOTES.with(|notes| !notes.borrow().all.is_empty());
    if !has {
        flag.set(false);
    }
    has
}

/// A change of an object that waits for the second one of another object, while .NET gives this one a value: what it shows is the new value already.
pub(crate) struct Lifted(u64, Note);

#[cold]
pub(crate) fn lift(this: &FerroObject, net: &'static FerroProperty) -> Option<Lifted> {
    let place = place_of(this, net);
    NOTES.with(|notes| {
        let mut notes = notes.borrow_mut();
        let number = *notes.numbers.get(&place)?;
        let waits = notes.all.get(&number).is_some_and(|note| note.waits_for != place.0);
        waits.then(|| notes.take(number)).flatten().map(|note| Lifted(number, note))
    })
}

impl Lifted {
    /// The write is over. If the object has a value of its own now, it was told of that, and the other change does not come to it.
    pub fn put_back(self, this: &FerroObject) {
        let Self(number, mut note) = self;
        if has_own(this, note.net.as_property()) || shows(this, note.own) {
            note.before = shown(this, note.net, note.own);
        }
        let known = NOTES.with(|notes| notes.borrow_mut().put(number, note));
        drop(known);
    }
}

/// An object is told that it shows `now`, which it inherits from `from`: a change that waits for the second one of another object goes on from there.
pub(crate) fn renew(this: &FerroObject, net: &'static StyledProperty<ManagedObject>, from: &FerroObject, now: &Shown) {
    let before = NOTES.with(|notes| {
        let mut notes = notes.borrow_mut();
        let number = *notes.numbers.get(&place_of(this, net.as_property()))?;
        let note = notes.all.get_mut(&number).filter(|note| note.waits_for != address_of(from))?;
        Some(std::mem::replace(&mut note.before, now.clone()))
    });
    drop(before);
}

pub(crate) fn is_noted(this: &FerroObject, net: &'static StyledProperty<ManagedObject>) -> bool {
    NOTES.with(|notes| notes.borrow().numbers.contains_key(&place_of(this, net.as_property())))
}

/// Lets go of what waits for a change that is told by who made it.
pub(crate) fn forget(this: &FerroObject, net: &'static FerroProperty) {
    if let Some(net) = net.as_styled::<ManagedObject>() {
        drop(take_note(this, net));
    }
}

// ---- the changes -------------------------------------------------------------------------------------------------------

/// What was shown before a change of FerroUI's property where no value of .NET hides it: what the object has from above, if `at` had none itself.
fn before_own(change: &FerroPropertyChangedEventArgs<'_>, at: Option<&FerroObject>, net: &'static StyledProperty<ManagedObject>) -> Shown {
    let own = change.property();
    let old = change.old_value().and_then(|old| boxed_value(own, old));
    let from_above = at.map(|at| match at.inheritance_parent().filter(|_| own.inherits()) {
        Some(parent) => parent.get_value_untyped(own),
        None => default_value(own, at.get_type()),
    });
    match (old, at) {
        (Some(old), _) if from_above.as_ref().is_none_or(|above| !old.value_eq(&**above)) => Shown::OfFerro(old),
        (_, Some(at)) => shown_above(at, net, own),
        _ => Shown::OfNet(ManagedObject::default()),
    }
}

/// Whether .NET has the value it gives a property of FerroUI as a current one.
pub(crate) fn is_current(this: &FerroObject, own: &FerroProperty) -> bool {
    net_beside(own).is_some_and(|net| this.value_is_overridden(net))
}

/// Whether .NET's property has only a current value (`SetCurrentValue`) of an object, and who gives FerroUI's its value gave it another one: the current one is over
/// then, as in one property.
fn is_over(this: &FerroObject, net: &'static FerroProperty, own: &'static FerroProperty) -> bool {
    current_of(this, own, net) == Some(false) && this.value_priority(net) >= BindingPriority::Inherited
}

/// Whether a change of FerroUI's property concerns the one of .NET beside it: somebody hears what that shows, a class of FerroUI gave it, or its current value is over.
/// An application may read that also where nobody hears it. What .NET writes itself is neither of the last two.
pub(crate) fn concerns_net(this: &FerroObject, own: &'static FerroProperty) -> bool {
    let back = back(own);
    let Some(net) = back.net().map(StyledProperty::as_property) else { return goes_back(this, own, back).is_some() };
    // Only an element with a current value of one of the two has more to ask, but for the values of a class that go back in any case.
    let is_class = matches!(back, Back::Goes(_));
    let is_asked = || (is_class || may_have_where_current(this, net)) && !is_taking(this, own) && (is_class || current_of(this, own, net).is_some());
    is_heard(this, net, own) || is_asked() && (goes_back(this, own, back).is_some() || is_over(this, net, own))
}

/// Whether .NET gives FerroUI's property the value that is written there now, and tells of it itself.
#[inline]
pub(crate) fn is_written_by_net(this: &FerroObject, own: &FerroProperty) -> bool {
    is_taking_one(this, own) && !is_alone(this, own)
}

/// FerroUI's property beside one of .NET changed: tells .NET, where somebody hears that one, what it shows now. A change of .NET's own property follows or came
/// before where a giver of .NET has given both.
pub(crate) fn own_changed(this: &FerroObject, change: &FerroPropertyChangedEventArgs<'_>) {
    let own = change.property();
    // What .NET writes there itself it knows. Most of what comes here is that, and is asked nothing else.
    let is_known = if change.is_inherited_value_change() { crate::heirs::is_told_later(this, own) } else { is_written_by_net(this, own) };
    if is_known {
        return;
    }
    let Some(net) = object_beside(own).filter(|_| change.is_effective_value_change()) else { return };
    let is_heard = is_heard(this, net.as_property(), own);
    if !is_heard && !is_over(this, net.as_property(), own) {
        return;
    }
    let origin = origin(this, change);
    let at = origin.as_deref();
    let mark = at.and_then(|at| mark_of(at, own));
    let is_alone = mark.is_some_and(|mark| mark.is_alone);
    // .NET writes it, and knows, or the binding has something of its own there.
    if !is_alone && (mark.is_some() || at.is_some_and(|at| is_taking_one(at, own) || is_kept(at, own))) {
        // .NET gives it what its own property has there, which is about to be told here.
        if let Some((at, before)) = at.filter(|_| change.is_inherited_value_change()).and_then(|at| Some((at, before_told(at, net)?))) {
            if giver(this, net.as_property(), own).is_some_and(|(holder, _)| std::ptr::eq(&*holder, at)) {
                note(this, at, net, own, || before);
            }
        }
        return;
    }
    if at.is_some_and(|at| std::ptr::eq(at, this)) && is_over(this, net.as_property(), own) && !is_given_beside(this, own) && !is_to_come(this, net.as_property()) {
        let before = take_note(this, net).unwrap_or_else(|| Shown::OfNet(this.with_value(net, ManagedObject::clone)));
        let mark = Mark { object: this, property: net.as_property().id(), is_alone: false, goes_on: true };
        taking(this, net.as_property(), || marked(mark, || this.clear_value(net)));
        if is_heard {
            tell_shown(this, net, own, before);
        }
        return;
    }
    if !is_heard {
        return;
    }
    if at.is_none() {
        if let Some((moved, old)) = who_moves() {
            let this_giver = giver(this, net.as_property(), own);
            let came_along = this_giver.as_ref().is_some_and(|(holder, _)| std::ptr::eq(&**holder, &*moved) || is_above(&moved, holder));
            if !came_along && !moves_net_with(this, old.as_deref(), net) {
                let before = old.map_or_else(|| Shown::OfNet(ManagedObject::default()), |old| shown(&old, net, own));
                crate::heirs::hears(this, net.as_property());
                tell_shown_with(this, net, own, take_note(this, net).unwrap_or(before), this_giver);
            }
            return;
        }
    }
    let this_giver = giver(this, net.as_property(), own);
    let is_hidden = this_giver.as_ref().is_some_and(|(holder, is_own)| !*is_own && at.is_none_or(|at| !is_above(holder, at)));
    // A template took its value away, which was not hidden.
    let was_brought = || at.is_some_and(|at| has_none_of_template(at, net.as_property()) && !shows(at, own));
    if is_hidden && !is_alone && !was_brought() {
        let waited = take_note(this, net);
        // None is a value of .NET that no change of .NET's property tells from its default: the next one starts there, unless FerroUI's property shows none too.
        let is_other = || ValueTypes::normalize(this.get_value_untyped(own)).is_some();
        if let Some(at) = at.filter(|_| this.with_value(net, |object| object.form().number == 0) && is_other()) {
            note(this, at, net, own, || waited.unwrap_or_else(|| Shown::OfNet(ManagedObject::default())));
        }
        return;
    }
    let before = || before_own(change, at, net);
    if let Some(at) = at.filter(|at| is_given_beside(at, own) || is_to_come(at, net.as_property())) {
        return note(this, at, net, own, before);
    }
    let before = take_note(this, net).unwrap_or_else(before);
    tell_shown_with(this, net, own, before, this_giver);
}

/// Tells .NET what a property shows now, where it showed something else before.
fn tell_shown(this: &FerroObject, net: &'static StyledProperty<ManagedObject>, own: &'static FerroProperty, before: Shown) {
    let after = shown(this, net, own);
    if !before.is_same(&after) {
        tell_from_to(this, net, own, before, after);
    }
}

/// [`tell_shown`] reusing an already-resolved [`giver`].
fn tell_shown_with(
    this: &FerroObject,
    net: &'static StyledProperty<ManagedObject>,
    own: &'static FerroProperty,
    before: Shown,
    found: Option<(Ref<FerroObject>, bool)>,
) {
    let after = shown_with_giver(this, net, own, found);
    if !before.is_same(&after) {
        tell_from_to(this, net, own, before, after);
    }
}

/// Tells .NET that a property showed `before`, and shows `after` now.
pub(crate) fn tell_from_to(this: &FerroObject, net: &'static StyledProperty<ManagedObject>, own: &'static FerroProperty, before: Shown, after: Shown) {
    // What an answer still has of the property came before.
    deliver_all(this, net.as_property());
    let Some((data, calls)) = managed_of(this) else { return };
    let priority = this.value_priority(if matches!(after, Shown::OfFerro(_)) { own } else { net.as_property() });
    let mut sides = Sides { origin: None, net, own, before, is_noted: true, after: Some(after), told: [0; 2] };
    let mut room = Room::default();
    let flags = 1 | GIVEN as i32 | sides.write(this, &mut room, false);
    let _tells = crate::heirs::tells(this, net.as_property());
    // What a handler does is no part of the write that is told.
    let mark = tls().shown_mark.take();
    // SAFETY: .NET gave the function and the data; the room and what is in it live through the call.
    crate::store::telling(|| unsafe { (calls.value_changed)(data, number_of(net.as_property()), priority as i32, flags, room.as_ptr().cast()) });
    tls().shown_mark.set(mark);
}

/// A change of a property of .NET somebody hears, in what is shown: its old value was hidden where FerroUI's property had a nearer one, and its new one may be.
pub(crate) struct Sides {
    origin: Option<Ref<FerroObject>>,
    net: &'static StyledProperty<ManagedObject>,
    own: &'static FerroProperty,
    before: Shown,
    /// `before` is that of a change that waited.
    is_noted: bool,
    /// What is shown now where that is not the new value of the property.
    after: Option<Shown>,
    /// The numbers of the values of FerroUI, for as long as the call.
    told: [u64; 2],
}

/// What was shown before the change of .NET's property that is told on an object now.
fn before_told(at: &FerroObject, net: &'static StyledProperty<ManagedObject>) -> Option<Shown> {
    if !is_telling() {
        return None;
    }
    let is = |telling: &&Telling| std::ptr::eq(telling.object, at) && telling.net == net.as_property().id();
    TELLING.with(|all| all.borrow().iter().rfind(is).map(|telling| telling.before.clone()))
}

/// Says as long as it is there that .NET is told a change of an object's own value ([`Sides::telling`]).
pub(crate) struct TellsNow;

impl Drop for TellsNow {
    fn drop(&mut self) {
        let last = TELLING.with(|all| {
            let mut all = all.borrow_mut();
            let last = all.pop();
            if all.is_empty() {
                tls().shown_is_telling.set(false);
            }
            last
        });
        drop(last);
    }
}

impl Drop for Sides {
    fn drop(&mut self) {
        self.told.into_iter().rev().filter(|number| *number != 0).for_each(let_go);
    }
}

impl Sides {
    /// What was shown before a change that is told now. It is asked before anything follows the change.
    pub fn of(this: &FerroObject, change: &FerroPropertyChangedEventArgs<'_>, own: &'static FerroProperty) -> Option<Self> {
        let net = change.property().as_styled::<ManagedObject>()?;
        let origin = origin(this, change);
        let noted = take_note(this, net);
        let is_noted = noted.is_some();
        let before = noted.unwrap_or_else(|| {
            if origin.is_none() && who_moves().is_some() {
                return shown_before_move(this, net, own).unwrap_or_else(|| shown(this, net, own));
            }
            let old = change.old_value().and_then(|old| old.downcast_ref::<ManagedObject>()).cloned().unwrap_or_default();
            // It had none itself where it had the one from above, or none at all.
            let is_from_above = |at: &FerroObject| old.form().number == 0
                || change.property().inherits() && at.inheritance_parent().is_some_and(|parent| parent.with_value(net, |known| known.form() == old.form()));
            match origin.as_deref().filter(|at| is_from_above(at)) {
                Some(at) if shows(at, own) => Shown::OfFerro(at.get_value_untyped(own)),
                Some(at) => shown_above(at, net, own),
                None => Shown::OfNet(old),
            }
        });
        Some(Self { origin, net, own, before, is_noted, after: None, told: [0; 2] })
    }

    /// Keeps what those below showed, for as long as .NET is told the change of the object they inherit from: it may give FerroUI's property the value then,
    /// which is what they would find there.
    pub fn telling(&self, this: &FerroObject) -> TellsNow {
        TELLING.with(|all| all.borrow_mut().push(Telling { object: this, net: self.net.as_property().id(), before: self.before.clone() }));
        tls().shown_is_telling.set(true);
        TellsNow
    }

    /// Whether another value is shown now. FerroUI's property may be about to change too: what was shown before waits for that then.
    pub fn end(&mut self, this: &FerroObject) -> bool {
        let (net, own, at) = (self.net, self.own, self.origin.as_deref());
        let mark = at.and_then(|at| mark_of(at, net.as_property()));
        // It gets what FerroUI's property has, which told it.
        if mark.is_some_and(|mark| !mark.goes_on) {
            return false;
        }
        let giver = giver(this, net.as_property(), own);
        // It lost its value to FerroUI's property, whose change comes to those below next.
        if let Some(at) = at.filter(|_| mark.is_some()) {
            if !std::ptr::eq(at, this) && giver.is_some_and(|(holder, _)| std::ptr::eq(&*holder, at)) {
                let before = std::mem::replace(&mut self.before, Shown::OfNet(ManagedObject::default()));
                note(this, at, net, own, || before);
            }
            return false;
        }
        let is_nearer = |holder: &FerroObject| at.is_some_and(|at| !std::ptr::eq(holder, at) && !is_above(holder, at));
        let waits = match &giver {
            // A nearer one than the object whose value changed.
            Some((holder, _)) if is_nearer(holder) => self.is_noted,
            _ => at.is_some_and(|at| !has_own(at, net.as_property()) && is_to_come(at, own)),
        };
        if waits {
            let before = std::mem::replace(&mut self.before, Shown::OfNet(ManagedObject::default()));
            note(this, at.unwrap_or(this), net, own, || before);
            return false;
        }
        match giver {
            // It has the value of FerroUI's property: nothing is other here. One of .NET a handler of this change gave it, and those below it hear of both, as with the
            // original.
            Some((holder, true)) if is_nearer(&holder) => false,
            // It came elsewhere, where FerroUI has the value: its property tells that.
            Some((_, true)) if at.is_none() && who_moves().is_none() => false,
            Some((_, true)) => {
                let after = Shown::OfFerro(this.get_value_untyped(own));
                let is_other = !self.before.is_same(&after);
                self.after = Some(after);
                is_other
            }
            _ => matches!(self.before, Shown::OfNet(_)) && !self.is_noted || !self.before.is_same(&Shown::OfNet(this.with_value(net, ManagedObject::clone))),
        }
    }

    /// The priority of the value that is shown now where FerroUI's property has it.
    pub fn priority(&self, this: &FerroObject) -> Option<BindingPriority> {
        matches!(self.after, Some(Shown::OfFerro(_))).then(|| this.value_priority(self.own))
    }

    /// Writes what was shown before, and what is shown now where that is no new value of the property, to the room of `value_changed`: the flags that say so.
    /// `waits` says that the room is one of the answer of a write.
    pub fn write(&mut self, this: &FerroObject, room: &mut [u64], waits: bool) -> i32 {
        let (before, after) = room.split_at_mut(4);
        let mut flags = 2;
        for (side, (shown, half)) in [(Some(&self.before), before), (self.after.as_ref(), after)].into_iter().enumerate() {
            match shown {
                Some(Shown::OfFerro(value)) => {
                    half[0] = hold(this, self.own, value, waits);
                    self.told[side] = if waits { 0 } else { half[0] };
                    flags |= NUMBERED << side;
                }
                // SAFETY: a half has room for a value of every kind.
                Some(Shown::OfNet(object)) => _ = unsafe { give(self.net.as_property(), OBJECT, object, half.as_mut_ptr().cast()) },
                None => {}
            }
        }
        flags
    }
}

// ---- the numbers -------------------------------------------------------------------------------------------------------

/// Keeps a value .NET may read, which gets a number no other one ever has.
fn hold(this: &FerroObject, property: &'static FerroProperty, value: &BoxedValue, waits: bool) -> u64 {
    let live = live_stack();
    let number = live.seq.get() + 1;
    live.seq.set(number);
    if !waits {
        let len = live.len.get();
        if len < live.entries.len() {
            live.entries[len].set(Some(LiveEntry { number, object: this, property, value: Rc::as_ptr(value) }));
            live.len.set(len + 1);
            return number;
        }
    }
    let gone = TOLD.with(|told| {
        let mut all = told.borrow_mut();
        all.push(Told { number, object: this.to_weak(), property, value: value.clone(), waits });
        // .NET reads what waits before it writes the next one.
        let is_full = waits && all.iter().filter(|told| told.waits).count() > WAITING;
        all.iter().position(|told| is_full && told.waits).map(|at| all.remove(at))
    });
    drop(gone);
    number
}

fn let_go(number: u64) {
    let live = live_stack();
    let len = live.len.get();
    if len > 0 {
        if live.entries[len - 1].get().is_some_and(|entry| entry.number == number) {
            live.entries[len - 1].set(None);
            live.len.set(len - 1);
            return;
        }
        for i in (0..len).rev() {
            if live.entries[i].get().is_some_and(|entry| entry.number == number) {
                for j in i..len - 1 {
                    live.entries[j].set(live.entries[j + 1].get());
                }
                live.entries[len - 1].set(None);
                live.len.set(len - 1);
                return;
            }
        }
    }
    let gone = TOLD.with(|told| {
        let mut all = told.borrow_mut();
        all.iter().rposition(|told| told.number == number).map(|at| all.remove(at))
    });
    drop(gone);
}

/// Reads a value of FerroUI .NET was told by its number, as [`ferro_avalonia_own_object`](crate::managed_content::ferro_avalonia_own_object) does: false where the
/// call it came with is over. One that came with the answer of a write is read once. UI thread only.
///
/// # Safety
/// `form` is writable.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_told_value(number: u64, form: *mut ValueForm) -> bool {
    // SAFETY: the caller's.
    let form = unsafe { &mut *form };
    *form = ValueForm::none();
    let live = live_stack();
    let len = live.len.get();
    for i in (0..len).rev() {
        if let Some(entry) = live.entries[i].get() {
            if entry.number == number {
                // SAFETY: `entry` is removed in `Sides::drop` before `this` or `value` is dropped, and we stay on the UI thread.
                let boxed = unsafe {
                    Rc::increment_strong_count(entry.value);
                    Rc::from_raw(entry.value)
                };
                // SAFETY: `entry.object` lives across the synchronous callback.
                let object = unsafe { &*entry.object };
                return status_of(|| crate::managed_content::read_told(Some(object), entry.property, boxed, form)) == FERRO_OK;
            }
        }
    }
    let known = TOLD.with(|told| {
        let mut all = told.borrow_mut();
        let at = all.iter().rposition(|told| told.number == number)?;
        Some(if all[at].waits { let told = all.remove(at); (told.object, told.property, told.value) } else { (all[at].object.clone(), all[at].property, all[at].value.clone()) })
    });
    let Some((object, property, value)) = known else { return false };
    status_of(|| crate::managed_content::read_told(object.upgrade().as_deref(), property, value, form)) == FERRO_OK
}

#[cfg(test)]
#[path = "shown_tests.rs"]
pub(crate) mod tests;
