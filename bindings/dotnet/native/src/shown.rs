//! What .NET is told of the values FerroUI has by itself: a theme or a style of FerroUI gives only its own property a value, where one of .NET gives it to both.
//!
//! A property of .NET shows the value of the nearest object that has one of the two, and the object of .NET where one has both. .NET is told each change of that
//! once, with what was shown before: an object of .NET crosses as ever, and a value of FerroUI as a number, for which .NET makes its object when somebody reads it
//! ([`ferro_avalonia_told_value`]). Where both properties change one after the other, the first change waits as a note of what was shown, and is told with the
//! second (`formal/FerroLean/Bindings/DotNet/Shown.lean`). Nothing is noted, kept or told for a property nobody in .NET hears.

use crate::managed::{address_of, managed_of, status_of, Addresses};
use crate::managed_object::ManagedObject;
use crate::managed_resources::{managed_object, ValueForm};
use crate::records::hold as hold_record;
use crate::slots::{give, Room, OBJECT};
use crate::store::{deliver_all, has_own, hearing, is_given_beside, is_taking, net_beside, number_of, taking, GIVEN};
use ferroui_base::data::core::ValueTypes;
use ferroui_base::data::BindingPriority;
use ferroui_base::language_binding::{boxed_value, default_value, holders, is_to_come, states_going, told_from, wait_for_state};
use ferroui_base::{BoxedValue, FerroObject, FerroProperty, FerroPropertyChangedEventArgs, Ref, StyledProperty, StyledValue, WeakRef};
use ferroui_capi::FERRO_OK;
use std::cell::{Cell, RefCell};

/// The flags of `value_changed` for a value of FerroUI: the first number of its half is that for [`ferro_avalonia_told_value`]. The one before; the new one has
/// the next bit.
const NUMBERED: i32 = 128;

/// How many values wait for .NET at most, which reads those of the answer of a write when that is over.
const WAITING: usize = 4;

/// What a property of .NET shows.
#[derive(Clone)]
enum Shown {
    /// The value .NET has for it, which may be its default.
    OfNet(ManagedObject),
    /// The value of the property of FerroUI beside it.
    OfFerro(BoxedValue),
}

impl Shown {
    fn is_same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::OfNet(one), Self::OfNet(other)) => one == other,
            (Self::OfFerro(one), Self::OfFerro(other)) => one.value_eq(&**other),
            (Self::OfNet(object), Self::OfFerro(value)) | (Self::OfFerro(value), Self::OfNet(object)) => match (object.native(), ValueTypes::normalize(value.clone())) {
                (Some(native), _) if native.value_eq(&**value) => true,
                (_, Some(value)) => managed_object(&*value).is_some_and(|given| given == *object),
                (_, None) => object.form().number == 0,
            },
        }
    }
}

/// What was shown before a change .NET is told with another one.
struct Note {
    object: WeakRef<FerroObject>,
    /// Where the values change: the object itself, or the one it inherits them from.
    at: WeakRef<FerroObject>,
    net: &'static StyledProperty<ManagedObject>,
    own: &'static FerroProperty,
    before: Shown,
    /// How many changes of state were told then: the other change comes before the last of them is over, or not at all. 0 for one that waits for .NET.
    going: usize,
}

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
struct Mark {
    object: *const FerroObject,
    property: u32,
    /// The property of .NET beside it does not change, though it has its value from the write: .NET hears of this one.
    is_alone: bool,
}

ferroui_base::ferro_thread_local! {
    static NOTES: RefCell<Vec<Note>> = const { RefCell::new(Vec::new()) };
    static TOLD: RefCell<(u64, Vec<Told>)> = const { RefCell::new((0, Vec::new())) };
    static MARK: Cell<Option<Mark>> = const { Cell::new(None) };
    static TELLING: RefCell<Vec<Telling>> = const { RefCell::new(Vec::new()) };
    /// The properties of FerroUI the binding keeps something in, by the addresses of their objects ([`kept_there`]).
    static KEPT: RefCell<Addresses<Vec<u32>>> = RefCell::new(Addresses::default());
}

fn marked<T>(mark: Mark, write: impl FnOnce() -> T) -> T {
    struct Above(Option<Mark>);
    impl Drop for Above {
        fn drop(&mut self) {
            MARK.set(self.0);
        }
    }
    let _above = Above(MARK.replace(Some(mark)));
    write()
}

/// Runs what changes one of two properties so that .NET hears of it with the change of the other one: what takes the value of FerroUI's away that .NET sent on to
/// it before, or what gives .NET's the one FerroUI's has already.
pub(crate) fn silently<T>(this: &FerroObject, property: &FerroProperty, write: impl FnOnce() -> T) -> T {
    marked(Mark { object: this, property: property.id(), is_alone: false }, write)
}

/// Runs the second half of a write that gives .NET's property none, which it had by default: only what FerroUI showed there changes.
pub(crate) fn alone<T>(this: &FerroObject, own: &FerroProperty, write: impl FnOnce() -> T) -> T {
    marked(Mark { object: this, property: own.id(), is_alone: true }, write)
}

fn mark_of(at: &FerroObject, property: &FerroProperty) -> Option<Mark> {
    MARK.get().filter(|mark| std::ptr::eq(mark.object, at) && mark.property == property.id())
}

/// Whether FerroUI's property changes in such a write of an object ([`alone`]).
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
pub(crate) fn is_kept(this: &FerroObject, own: &FerroProperty) -> bool {
    KEPT.with(|kept| kept.borrow().get(&address_of(this)).is_some_and(|all| all.contains(&own.id())))
}

/// The binding took back what it kept, or somebody took it away.
pub(crate) fn is_no_more_kept(this: &FerroObject, own: &FerroProperty) {
    KEPT.with(|kept| {
        let mut kept = kept.borrow_mut();
        if let Some(all) = kept.get_mut(&address_of(this)) {
            all.retain(|id| *id != own.id());
        }
    });
}

/// Lets go of what is known of an object .NET has no more.
pub(crate) fn forget_kept(address: usize) {
    drop(KEPT.with(|kept| kept.borrow_mut().remove(&address)));
}

/// Whether a property of FerroUI has a value on an object itself that .NET may read in the one beside.
pub(crate) fn shows(this: &FerroObject, own: &'static FerroProperty) -> bool {
    has_own(this, own) && !is_kept(this, own)
}

/// The property of .NET beside one of FerroUI, where somebody hears what it shows on an object.
pub(crate) fn heard_beside(this: &FerroObject, own: &'static FerroProperty) -> Option<&'static StyledProperty<ManagedObject>> {
    let net = net_beside(own)?.as_styled::<ManagedObject>()?;
    let (number, beside, is_unheard) = hearing(this, net.as_property());
    (number != 0 && !is_unheard && beside.is_some_and(|beside| beside.id() == own.id())).then_some(net)
}

/// Who gives what a property of .NET shows on an object: the nearest one with a value for it or for the property of FerroUI beside it, and whether it is that.
pub(crate) fn giver(this: &FerroObject, net: &'static FerroProperty, own: &'static FerroProperty) -> Option<(Ref<FerroObject>, bool)> {
    let is_of_own = |at: &FerroObject| if has_own(at, net) { Some(false) } else { shows(at, own).then_some(true) };
    if net.inherits() && own.inherits() {
        // An object whose first value is told now is not among the holders yet.
        let given = is_of_own(this).map(|is_own| (this.to_ref(), is_own));
        given.or_else(|| holders(this, own).find_map(|holder| is_of_own(&holder).map(|is_own| (holder, is_own))))
    } else {
        is_of_own(this).map(|is_own| (this.to_ref(), is_own))
    }
}

fn shown(this: &FerroObject, net: &'static StyledProperty<ManagedObject>, own: &'static FerroProperty) -> Shown {
    match giver(this, net.as_property(), own) {
        Some((_, true)) => Shown::OfFerro(this.get_value_untyped(own)),
        _ => Shown::OfNet(this.with_value(net, ManagedObject::clone)),
    }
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

// ---- the notes ---------------------------------------------------------------------------------------------------------

/// Notes what was shown before the first of two changes. An earlier note stays: .NET was told nothing since.
fn note(this: &FerroObject, at: &FerroObject, net: &'static StyledProperty<ManagedObject>, own: &'static FerroProperty, before: impl FnOnce() -> Shown) {
    let going = states_going();
    let before = take_note(this, net).unwrap_or_else(before);
    let gone = NOTES.with(|notes| {
        let mut notes = notes.borrow_mut();
        let gone = (notes.len() == notes.capacity()).then(|| notes.extract_if(.., |note| note.object.upgrade().is_none()).collect::<Vec<_>>());
        notes.push(Note { object: this.to_weak(), at: at.to_weak(), net, own, before, going });
        gone
    });
    drop(gone);
    if going > 0 {
        wait_for_state(Some(state_told));
    }
}

fn take_note(this: &FerroObject, net: &'static StyledProperty<ManagedObject>) -> Option<Shown> {
    NOTES.with(|notes| {
        let mut notes = notes.borrow_mut();
        let at = notes.iter().position(|note| note.net.as_property().id() == net.as_property().id() && note.object.points_to(&this.to_ref()))?;
        Some(notes.swap_remove(at).before)
    })
}

/// Tells what waits for a change that did not come, as a handler of the one before made another one of it.
fn state_told(going: usize) {
    if std::thread::panicking() {
        return;
    }
    while let Some(mut note) = NOTES.with(|notes| {
        let mut notes = notes.borrow_mut();
        let at = notes.iter().position(|note| note.going > going)?;
        Some(notes.swap_remove(at))
    }) {
        let Some((this, at)) = note.object.upgrade().zip(note.at.upgrade()) else { continue };
        if going > 0 && (is_to_come(&at, note.net.as_property()) || is_to_come(&at, note.own)) {
            note.going = going;
            NOTES.with(|notes| notes.borrow_mut().push(note));
        } else {
            tell_shown(&this, note.net, note.own, note.before);
        }
    }
    if NOTES.with(|notes| notes.borrow().iter().all(|note| note.going == 0)) {
        wait_for_state(None);
    }
}

/// Tells what waits for a value .NET was about to give an object, and what is below that.
pub(crate) fn settle(at: &FerroObject, net: &'static FerroProperty) {
    let at = at.to_ref();
    while let Some(note) = NOTES.with(|notes| {
        let mut notes = notes.borrow_mut();
        let place = notes.iter().position(|note| note.net.as_property().id() == net.id() && note.at.points_to(&at))?;
        Some(notes.swap_remove(place))
    }) {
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

pub(crate) fn is_noted(this: &FerroObject, net: &'static StyledProperty<ManagedObject>) -> bool {
    let this = this.to_ref();
    NOTES.with(|notes| notes.borrow().iter().any(|note| note.net.as_property().id() == net.as_property().id() && note.object.points_to(&this)))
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
    this.value_is_overridden(net) && this.value_priority(net) >= BindingPriority::Inherited && !this.value_is_overridden(own)
}

/// FerroUI's property beside one of .NET changed: tells .NET, where somebody hears that one, what it shows now. A change of .NET's own property follows or came
/// before where a giver of .NET has given both.
pub(crate) fn own_changed(this: &FerroObject, change: &FerroPropertyChangedEventArgs<'_>) {
    let own = change.property();
    let Some(net) = heard_beside(this, own).filter(|_| change.is_effective_value_change()) else { return };
    let origin = origin(this, change);
    let at = origin.as_deref();
    let mark = at.and_then(|at| mark_of(at, own));
    let is_alone = mark.is_some_and(|mark| mark.is_alone);
    // .NET writes it, and knows, or the binding has something of its own there.
    if !is_alone && (mark.is_some() || at.is_some_and(|at| is_taking(at, own) && !is_given_beside(at, own) || is_kept(at, own))) {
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
        taking(this, net.as_property(), || silently(this, net.as_property(), || this.clear_value(net)));
        return tell_shown(this, net, own, before);
    }
    let is_hidden = giver(this, net.as_property(), own).is_some_and(|(holder, is_own)| !is_own && at.is_none_or(|at| !is_above(&holder, at)));
    if is_hidden && !is_alone {
        let waited = take_note(this, net);
        // None is a value of .NET that no change of .NET's property tells from its default: the next one starts there.
        if let Some(at) = at.filter(|_| this.with_value(net, |object| object.form().number == 0)) {
            note(this, at, net, own, || waited.unwrap_or_else(|| Shown::OfNet(ManagedObject::default())));
        }
        return;
    }
    let before = || before_own(change, at, net);
    if let Some(at) = at.filter(|at| is_given_beside(at, own) || is_to_come(at, net.as_property())) {
        return note(this, at, net, own, before);
    }
    let before = take_note(this, net).unwrap_or_else(before);
    tell_shown(this, net, own, before);
}

/// Tells .NET what a property shows now, where it showed something else before.
fn tell_shown(this: &FerroObject, net: &'static StyledProperty<ManagedObject>, own: &'static FerroProperty, before: Shown) {
    let after = shown(this, net, own);
    if before.is_same(&after) {
        return;
    }
    // What an answer still has of the property came before.
    deliver_all(this, net.as_property());
    let Some((data, calls)) = managed_of(this) else { return };
    let priority = this.value_priority(if matches!(after, Shown::OfFerro(_)) { own } else { net.as_property() });
    let mut sides = Sides { origin: None, net, own, before, is_noted: true, after: Some(after), told: [0; 2] };
    let mut room = Room::default();
    let flags = 1 | GIVEN as i32 | sides.write(this, &mut room, false);
    // SAFETY: .NET gave the function and the data; the room and what is in it live through the call.
    unsafe { (calls.value_changed)(data, number_of(net.as_property()), priority as i32, flags, room.as_ptr().cast()) };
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
    let is = |telling: &&Telling| std::ptr::eq(telling.object, at) && telling.net == net.as_property().id();
    TELLING.with(|all| all.borrow().iter().rfind(is).map(|telling| telling.before.clone()))
}

/// Says as long as it is there that .NET is told a change of an object's own value ([`Sides::telling`]).
pub(crate) struct TellsNow;

impl Drop for TellsNow {
    fn drop(&mut self) {
        let last = TELLING.with(|all| all.borrow_mut().pop());
        drop(last);
    }
}

impl Drop for Sides {
    fn drop(&mut self) {
        self.told.into_iter().filter(|number| *number != 0).for_each(let_go);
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
            let old = change.old_value().and_then(|old| old.downcast_ref::<ManagedObject>()).cloned().unwrap_or_default();
            // It had none itself where it had the one from above, or none at all.
            let is_from_above = |at: &FerroObject| old.form().number == 0
                || change.property().inherits() && at.inheritance_parent().is_some_and(|parent| parent.with_value(net, |known| *known == old));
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
        TellsNow
    }

    /// Whether another value is shown now. FerroUI's property may be about to change too: what was shown before waits for that then.
    pub fn end(&mut self, this: &FerroObject) -> bool {
        let (net, own, at) = (self.net, self.own, self.origin.as_deref());
        // It gets what FerroUI's property has, which told it.
        if at.is_some_and(|at| mark_of(at, net.as_property()).is_some()) {
            return false;
        }
        let giver = giver(this, net.as_property(), own);
        let is_nearer = |holder: &FerroObject| at.is_some_and(|at| !std::ptr::eq(holder, at) && !is_above(holder, at));
        let waits = match &giver {
            // A nearer one than the object whose value changed: nothing is other here.
            Some((holder, _)) if is_nearer(holder) => self.is_noted,
            _ => at.is_some_and(|at| !has_own(at, net.as_property()) && is_to_come(at, own)),
        };
        if waits {
            let before = std::mem::replace(&mut self.before, Shown::OfNet(ManagedObject::default()));
            note(this, at.unwrap_or(this), net, own, || before);
            return false;
        }
        match giver {
            Some((holder, _)) if is_nearer(&holder) => false,
            // It came elsewhere, where FerroUI has the value: its property tells that.
            Some((_, true)) if at.is_none() => false,
            Some((_, true)) => {
                let after = Shown::OfFerro(this.get_value_untyped(own));
                let is_other = !self.before.is_same(&after);
                self.after = Some(after);
                is_other
            }
            _ => matches!(self.before, Shown::OfNet(_)) && !self.is_noted || !self.before.is_same(&Shown::OfNet(this.with_value(net, ManagedObject::clone))),
        }
    }

    /// Writes what was shown before, and what is shown now where that is no new value of the property, to the room of `value_changed`: the flags that say so.
    /// `waits` says that the room is one of the answer of a write.
    pub fn write(&mut self, this: &FerroObject, room: &mut [u64], waits: bool) -> i32 {
        let (before, after) = room.split_at_mut(4);
        let mut flags = 2;
        for (side, (shown, half)) in [(Some(&self.before), before), (self.after.as_ref(), after)].into_iter().enumerate() {
            match shown {
                Some(Shown::OfFerro(value)) => {
                    half[0] = hold(this, self.own, value.clone(), waits);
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
fn hold(this: &FerroObject, property: &'static FerroProperty, value: BoxedValue, waits: bool) -> u64 {
    let (number, gone) = TOLD.with(|told| {
        let (last, all) = &mut *told.borrow_mut();
        *last += 1;
        all.push(Told { number: *last, object: this.to_weak(), property, value, waits });
        // .NET reads what waits before it writes the next one.
        let is_full = waits && all.iter().filter(|told| told.waits).count() > WAITING;
        let gone = all.iter().position(|told| is_full && told.waits).map(|at| all.remove(at));
        (*last, gone)
    });
    drop(gone);
    number
}

fn let_go(number: u64) {
    let gone = TOLD.with(|told| {
        let all = &mut told.borrow_mut().1;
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
    let known = TOLD.with(|told| {
        let all = &mut told.borrow_mut().1;
        let at = all.iter().rposition(|told| told.number == number)?;
        Some(if all[at].waits { let told = all.remove(at); (told.object, told.property, told.value) } else { (all[at].object.clone(), all[at].property, all[at].value.clone()) })
    });
    let Some((object, property, value)) = known else { return false };
    status_of(|| crate::managed_content::read_told(object.upgrade().as_deref(), property, value, form)) == FERRO_OK
}

#[cfg(test)]
#[path = "shown_tests.rs"]
pub(crate) mod tests;
