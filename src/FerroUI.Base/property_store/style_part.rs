//! The styles of one element in the engine that shares states (`styling::engine`): its state, the few things it keeps
//! for itself, and how it goes from one state to another.
//!
//! A property of the element has its value in one of four places, asked in this order: a slot of the store (a local
//! value), an effective value, the state, and what is inherited or the default. The state is only asked for properties
//! whose setters are plain values. Every other property of a style has an effective value, evaluated over the frames of
//! the element and the rules of its state together, as if each rule were a frame.
//!
//! While an element goes to another state the values change one after the other, and a handler sees the new value of
//! those before and the old value of those after (`Going`).

use super::template_part::GivenByTemplate;
use super::*;
use crate::controls::ClassChange;
use crate::controls::Classes;
use crate::property_store::resource_entry::ResourceEntry;
use crate::property_store::{BoxedBindingEntry, SetterBindingEntry, ValueFrameBase};
use crate::styling::activators::IStyleActivatorSink;
use crate::styling::engine::{self, is_on, set_on, Activated, ActivatedRules, By, Edge, EntryKind, On, ParentClasses, Place, StateRef, StyleSet, StyleState, Winner};
use crate::styling::{PropertySetterTemplateInstance, SetterValue, StyleBase};
use crate::StyledElement;
use ferroui_system::collections::SharedSort;
use smallvec::SmallVec;
use std::rc::Rc;

/// The element is going from one state to another: `Going` has what is told already.
pub(super) const FLAG_STYLE_GOING: u64 = 1 << 29;
/// The set of the element changes at the end of the styling pass (`NEXT`).
const FLAG_STYLE_NEXT: u64 = 1 << 30;

/// What an element keeps beside its state: made with the first entry it needs for itself, or with what runs beside its values.
///
/// Of the entries a set has for each element most are never made: their rules are off, or a stronger one gives the value. So the list has those that
/// were made, each with its place, and is made as long as the state says that there will be (`StyleState::own_givers`).
pub(super) struct StyleExtra {
    /// The set that `entries` belong to, by which their places are numbered (`StyleSet::layout`).
    set: Rc<StyleSet>,
    /// The entries the element made for itself, in the order in which it made them.
    entries: Vec<OwnEntry>,
    /// Few sets ask for something that runs.
    runs: Option<Box<Runs>>,
}

/// What runs at an element beside its values.
#[derive(Default)]
struct Runs {
    /// Listens to the classes of the templated parent.
    parent: Option<Rc<ParentClasses>>,
    /// The activators of the open rules of the set, in their order, and what they tell.
    activators: Vec<(Activated, Rc<RuleTurned>)>,
    /// The generation of the metadata when all of them were asked last: another one may have another default value in a property, which nobody is told.
    asked_at: Cell<u32>,
    /// The animations of the rules that have some, applied to the element.
    animations: Vec<RuleAnimations>,
    /// The element keeps what its setters find by itself, though it could share it (`ValueStore::keep_found_alone`).
    #[cfg(feature = "language-binding")]
    keeps_found: bool,
}

/// The animations of a rule at an element: they run while the rule is on, as those of a style instance do while it is
/// active. Ending them stops them.
struct RuleAnimations {
    rule: Rc<engine::Rule>,
    trigger: crate::reactive::LightweightSubject<bool>,
    /// Ended with the rule: dropping them stops the animations.
    _applied: Vec<crate::reactive::Subscription>,
    /// What the trigger told last.
    told: Cell<Option<bool>>,
}

impl RuleAnimations {
    fn new(rule: &Rc<engine::Rule>, element: &StyledElement) -> Self {
        let trigger = crate::reactive::LightweightSubject::new();
        let observed: Rc<dyn crate::reactive::IObservable<bool>> = Rc::new(trigger.clone());
        let animations = rule.animations.as_deref().unwrap_or_default();
        let applied = animations
            .iter()
            .map(|animation| crate::reactive::Subscription::new(animation.apply(element, None, observed.clone(), None, false)))
            .collect();
        Self { rule: rule.clone(), trigger, _applied: applied, told: Cell::new(None) }
    }
}

/// Is told by an activator of an element that its rule turned.
struct RuleTurned {
    element: WeakRef<FerroObject>,
    rule: Weak<engine::Rule>,
}

impl IStyleActivatorSink for RuleTurned {
    fn on_next(&self, _value: bool) {
        if let Some(element) = self.element.upgrade() {
            element.values().style_changed(&element, None, Some(self.rule.as_ptr()), None);
        }
    }
}

/// An entry of one element for a setter. A source of values has a frame to tell its values to, one for all of those of a
/// rule, and the frame loses the entry when the source ends.
struct OwnEntry {
    /// The place among the entries of its set that elements make for themselves (`StyleSet::own_entry`).
    place: u32,
    /// The entry is a [`ResourceEntry`], looked up again when the resources or the theme variant of the element change.
    is_resource: bool,
    /// The source goes on while the rule is off, so that the next turn finds the value ready: a resource reference. Then it gives the element nothing.
    is_kept: bool,
    entry: Rc<dyn IValueEntry>,
    frame: Option<Rc<EntryFrame>>,
}

/// An entry of a rule at an element, with the frame it is in where its source has one: an entry whose source ended is not in it any more.
type Framed = (Rc<dyn IValueEntry>, Option<Rc<EntryFrame>>);

#[inline]
fn has_ended(entry: &Rc<dyn IValueEntry>, frame: &Option<Rc<EntryFrame>>) -> bool {
    frame.as_ref().is_some_and(|frame| frame.has_lost(entry))
}

impl OwnEntry {
    /// That of a setter whose value is a source, which gets the frame that `frame` finds, or a template. Making it runs nothing that could ask for the entry
    /// as well. `None` for another setter.
    #[inline]
    fn of_source(
        owner: &FerroObject,
        setter: &crate::styling::Setter,
        property: &'static FerroProperty,
        place: usize,
        frame: impl FnOnce() -> Rc<EntryFrame>,
    ) -> Option<Self> {
        let (entry, frame): (Rc<dyn IValueEntry>, _) = setter.with_source(|value| match value {
            SetterValue::Binding(source) => {
                let frame = frame();
                let for_values: Weak<dyn ValueFrame> = Rc::downgrade(&frame) as Weak<dyn ValueFrame>;
                Some((BoxedBindingEntry::new(owner, for_values, property, source.clone()) as Rc<dyn IValueEntry>, Some(frame)))
            }
            SetterValue::Template(template) => {
                let element = owner.downcast_ref::<StyledElement>()?;
                Some((Rc::new(PropertySetterTemplateInstance::new(property, template.clone(), element)) as Rc<dyn IValueEntry>, None))
            }
            _ => None,
        })??;
        Some(Self { place: place as u32, is_resource: false, is_kept: false, entry, frame })
    }

    fn get(&self) -> Option<Framed> {
        (!has_ended(&self.entry, &self.frame)).then(|| (self.entry.clone(), self.frame.clone()))
    }

    /// The entry as what looks a resource up, where it is.
    fn as_resource(&self) -> Option<&ResourceEntry> {
        // SAFETY: as [`resource`](Self::resource) says.
        self.is_resource.then(|| unsafe { &*(Rc::as_ptr(&self.entry) as *const ResourceEntry) })
    }

    /// The entry as what looks a resource up.
    fn resource(&self) -> Option<Rc<ResourceEntry>> {
        if !self.is_resource {
            return None;
        }
        let entry = Rc::into_raw(self.entry.clone()) as *const ResourceEntry;
        // SAFETY: `ValueStore::rule_entry` says so of the entries it made as one, and the count that is given away here is the one taken above.
        Some(unsafe { Rc::from_raw(entry) })
    }
}

/// The frame of the entries of a rule that have a source: what they tell their values to. It is not among the frames of the element, its rule stands for
/// it, and it lists no entries: the element has them.
pub(super) struct EntryFrame {
    base: ValueFrameBase,
    /// The bits of the properties it has or had an entry for ([`bloom_bit`]). A bit is given once: an entry for another property with the same one, or one
    /// that comes in the place of another, gets another frame.
    given: Cell<u64>,
    /// The bits of those whose source ended.
    lost: Cell<u64>,
}

impl EntryFrame {
    /// A frame for the sources of `rule`, the first of which gives `property`.
    fn new(owner: &FerroObject, rule: &engine::Rule, property: &FerroProperty) -> Rc<Self> {
        let base = ValueFrameBase::new(rule.priority, rule.type_);
        let frame = Rc::new(Self { base, given: Cell::new(bloom_bit(property.id())), lost: Cell::new(0) });
        frame.base.set_owner(Some(owner.to_weak()));
        frame
    }

    /// Takes an entry for the property, where it can.
    #[inline]
    fn takes(&self, property: &FerroProperty) -> bool {
        let given = self.given.get();
        self.given.set(given | bloom_bit(property.id()));
        given & bloom_bit(property.id()) == 0
    }

    /// The source of the entry for the property ended.
    pub(super) fn lose(&self, property: &FerroProperty) {
        debug_assert!(self.given.get() & bloom_bit(property.id()) != 0, "the frame has an entry for it");
        self.lost.set(self.lost.get() | bloom_bit(property.id()));
    }

    /// Whether the source of an entry that the frame took ended.
    #[inline]
    fn has_lost(&self, entry: &Rc<dyn IValueEntry>) -> bool {
        self.lost.get() != 0 && self.lost.get() & bloom_bit(entry.property().id()) != 0
    }
}

impl ValueFrame for EntryFrame {
    fn base(&self) -> &ValueFrameBase {
        &self.base
    }

    fn get_is_active(&self) -> (bool, bool) {
        (true, false)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The entries that end with their rules: one or two of an element that leaves.
type EndedEntries = SmallVec<[OwnEntry; 2]>;

impl StyleExtra {
    fn of(set: Rc<StyleSet>) -> Self {
        Self { set, entries: Vec::new(), runs: None }
    }

    fn find(&self, place: usize) -> Option<&OwnEntry> {
        self.entries.iter().find(|own| own.place as usize == place)
    }

    /// The frame that the source made last for `rule` has.
    #[inline]
    fn frame_of(&self, rule: u32) -> Option<&Rc<EntryFrame>> {
        self.entries.iter().rev().filter(|own| self.set.own_entries[own.place as usize].0 == rule).find_map(|own| own.frame.as_ref())
    }

    /// Has the entries fit another set: those of rules that it has too get their places there, and the others end (`ended`, with the places they had), as
    /// do those of the kinds of rules in `removed`, a bit for each, though the set has the rules, and those that are of no use any more (`is_idle`). Whether
    /// some of a kind in `removed` did.
    fn fit(&mut self, set: &Rc<StyleSet>, removed: u8, is_idle: impl Fn(&OwnEntry) -> bool, ended: &mut EndedEntries) -> bool {
        let mut is_renewed = false;
        let before = std::mem::replace(&mut self.set, set.clone());
        let mut at = 0;
        while at < self.entries.len() {
            let (rule, entry) = before.own_entries[self.entries[at].place as usize];
            let known = &before.rules[rule as usize];
            let rule = set.rules.iter().position(|other| Rc::ptr_eq(other, known));
            let place = rule.and_then(|rule| set.own_entry(rule as u32, entry));
            let is_removed = place.is_some() && removed >> known.type_ as u8 & 1 != 0;
            is_renewed |= is_removed;
            match place.filter(|_| !is_removed && !is_idle(&self.entries[at])) {
                Some(place) => {
                    self.entries[at].place = place as u32;
                    at += 1;
                }
                None => ended.push(self.entries.remove(at)),
            }
        }
        is_renewed
    }

    /// Keeps an entry: the one that was at its place before. `expected`: so many there will be.
    fn put(&mut self, own: OwnEntry, expected: usize) -> Option<OwnEntry> {
        if let Some(known) = self.entries.iter_mut().find(|known| known.place == own.place) {
            return Some(std::mem::replace(known, own));
        }
        self.add(own, expected);
        None
    }

    /// [`put`](Self::put) for an entry whose place has none.
    fn add(&mut self, own: OwnEntry, expected: usize) {
        debug_assert!(self.find(own.place as usize).is_none(), "the place has no entry yet");
        let count = self.entries.len();
        if count == self.entries.capacity() {
            self.entries.reserve_exact(expected.saturating_sub(count).max(1));
        }
        self.entries.push(own);
    }
}

impl Runs {
    fn stop_listening(&mut self) {
        if let Some(parent) = self.parent.take() {
            parent.stop();
        }
    }
}

impl Drop for Runs {
    fn drop(&mut self) {
        self.stop_listening();
        self.activators.iter().for_each(|((_, activator), _)| activator.dispose());
    }
}

/// What a setter gives an element that is in a state, where nothing but the rules of the state gives it the property.
struct Given {
    entry: Framed,
    priority: BindingPriority,
    /// The state, to compare with.
    state: *const StyleState,
}

/// An element that goes to another state: the changes, and how many of them are told.
struct Going {
    owner: *const ValueStore,
    edge: RefCell<Rc<Edge>>,
    /// The state before, and whether the classes changed and not the set.
    from: Option<StateRef>,
    turned: bool,
    told: Cell<usize>,
    /// The place of the change that is told, and the number of its property.
    at: Cell<Place>,
    tells: Cell<u32>,
    /// What has met the rules so far, once a handler changed the state on the way.
    met: RefCell<Option<Rc<Met>>>,
    /// The frames and the set when it began: with others every look begins anew.
    frames: Cell<(u32, *const StyleSet)>,
    /// The one in whose handler it began, or null.
    outer: Cell<*const Going>,
}

/// The changes of state that are told now, the innermost first.
///
/// # Safety
///
/// Each is used only while it is told.
unsafe fn all_going<'a>() -> impl Iterator<Item = &'a Going> {
    // SAFETY: as the caller says.
    let next = |going: *const Going| unsafe { going.as_ref() };
    std::iter::successors(next(GOING.with(Cell::get)), move |going| next(going.outer.get()))
}

/// Whether the changes of the state of some element are told now.
#[inline]
pub(crate) fn is_one_going() -> bool {
    !GOING.with(Cell::get).is_null()
}

impl Going {
    fn new(owner: &ValueStore, edge: Rc<Edge>, from: Option<StateRef>, turned: bool) -> Self {
        Self { owner, edge: RefCell::new(edge), from, turned, told: Cell::new(0), at: Cell::new(Place::Here), tells: Cell::new(u32::MAX), met: RefCell::default(), frames: Cell::new(owner.change_of_frames()), outer: Cell::new(std::ptr::null()) }
    }

    fn edge(&self) -> Rc<Edge> {
        self.edge.borrow().clone()
    }

    /// From now on the values are told by looks: none of the state is read before it is an effective value.
    fn by_looks(&self, state: Option<&StateRef>, met: Option<Rc<Met>>) {
        *self.edge.borrow_mut() = Rc::new(state.map_or_else(Edge::nothing, |state| Edge::untold(state)));
        self.told.set(0);
        *self.met.borrow_mut() = met;
    }
}

/// What an element that is on its way knows of its rules, as frames with an activator for each would: a handler that
/// changes a class has only those rules react that were met, and a rule reacts to what it was when it last did.
struct Met {
    set: Rc<StyleSet>,
    /// The rules that were met: all of them, but for those that are new and that the look at all did not come to yet.
    met: RefCell<On>,
    /// Whether a rule was on when it was told of the last change.
    told: RefCell<On>,
    /// Whether a rule was on when a look met it last.
    seen: RefCell<On>,
}

impl Met {
    fn all(state: &StyleState) -> Self {
        let met = state.on.iter().map(|_| u64::MAX).collect();
        Self { set: state.set_rc(), met: RefCell::new(met), told: RefCell::new(state.on.clone()), seen: RefCell::new(state.on.clone()) }
    }

    /// What is known of the rules that are in another set too, after a handler changed the set.
    fn carried(&self, to: &StyleState) -> Self {
        let met = Self::all(to);
        for rule in 0..met.set.rules.len() {
            match self.set.rules.iter().position(|known| Rc::ptr_eq(known, &met.set.rules[rule])) {
                Some(known) => {
                    for (from, to) in [(&self.met, &met.met), (&self.told, &met.told), (&self.seen, &met.seen)] {
                        set_on(&mut to.borrow_mut(), rule, is_on(&from.borrow(), known));
                    }
                }
                None => met.is_new(rule),
            }
        }
        met
    }

    /// Whether this is what is known of the rules of a set, whatever was found for their resources.
    fn is_for(&self, set: &StyleSet) -> bool {
        std::ptr::eq(self.set.layout(), set.layout())
    }

    /// The rule is new, and no look came to it yet: the one that does finds it turned. A frame that elements share is
    /// new only once.
    fn is_new(&self, rule: usize) {
        set_on(&mut self.met.borrow_mut(), rule, false);
        let was_met = self.set.rules[rule].shared.as_ref().is_some_and(|shared| shared.is_met());
        set_on(&mut self.seen.borrow_mut(), rule, was_met);
    }

    /// A look meets a rule: whether it turned since the last one did.
    fn meet(&self, rule: usize, now: bool) -> bool {
        if !is_on(&self.met.borrow(), rule) {
            set_on(&mut self.met.borrow_mut(), rule, true);
            set_on(&mut self.told.borrow_mut(), rule, now);
        }
        let turned = is_on(&self.seen.borrow(), rule) != now;
        self.set.rules[rule].shared.iter().for_each(|shared| shared.set_met());
        set_on(&mut self.seen.borrow_mut(), rule, now);
        turned
    }
}

/// The set an element gets at the end of its styling pass, and the kinds of rules that were taken off in the pass, a bit
/// for each: one that comes back is applied anew. The activators are those of its open rules that are new.
type Next = (*const ValueStore, Option<Rc<StyleSet>>, u8, ActivatedRules);

crate::ferro_thread_local! {
    static GOING: Cell<*const Going> = const { Cell::new(std::ptr::null()) };
    /// The sets that elements get at the end of their styling pass.
    static NEXT: RefCell<Vec<Next>> = const { RefCell::new(Vec::new()) };
}

/// The place of each change of an edge at an element that is given some of the properties by its own frames.
type Places = SmallVec<[Place; 16]>;

/// Properties that a look at every property gives a value that nobody asked for before, each with the place where it comes to it.
type Unasked = SmallVec<[(Place, &'static FerroProperty); 4]>;

/// For each of those, how many changes of the edge come before it.
type Before = SmallVec<[usize; 4]>;

/// What an element adds to an edge by itself: none of it where only its rules give it values.
#[derive(Default)]
struct Order {
    places: Places,
    before: Before,
    unasked: Unasked,
}

/// Where a look comes to a change: the place among the rules, and of what frames give at one place the numbers of the frame and of the entry.
pub(super) type LookPlace = (Place, usize, usize);
pub(super) type LookPlaces = SmallVec<[LookPlace; 16]>;
pub(super) type LookOrder = SmallVec<[u32; 16]>;

/// Where a look tells a change.
enum NextPlace {
    /// Here, with what the setter gives that was asked for it.
    Here(Option<Given>),
    /// At a later place, as nothing at this one has a value.
    Later(Place),
}

/// What can give a property a value, weakest first.
#[derive(Clone)]
pub(super) enum Giver {
    Frame(Rc<dyn ValueFrame>),
    /// The list of the template, which has the place of the frame for the values of a template.
    List,
    Rule(u32, u32),
}

/// What gives a property a value, for the trace of a value: a frame, or a rule of the shared state of the element.
pub(crate) struct ValueGiver {
    pub priority: BindingPriority,
    pub entry: Rc<dyn IValueEntry>,
    /// The style it comes from, where a style gives it.
    pub source: Option<Ref<StyleBase>>,
    /// Whether the style holds for the element now.
    pub is_active: bool,
}

impl ValueStore {
    /// The state as it is, which a caller keeps no longer than it runs no code of others.
    #[inline(always)]
    pub(super) fn style_now(&self) -> Option<&StyleState> {
        // SAFETY: nothing replaces the state while the reference is used (the rule above).
        unsafe { self.rare.peek_state() }
    }

    #[inline(always)]
    pub(super) fn has_style(&self) -> bool {
        self.style_now().is_some()
    }

    #[inline(always)]
    pub(super) fn style_presence(&self) -> u64 {
        let now = self.style_now().map_or(0, |state| state.presence);
        if self.flag(FLAG_STYLE_GOING) { now | self.untold_presence() } else { now }
    }

    /// The bits of the properties that still have the value of the state the element comes from.
    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn untold_presence(&self) -> u64 {
        let Some(going) = self.going() else { return 0 };
        going.edge().untold_old(going.told.get())
    }

    /// Calls `read` with the value a style gives the property without an effective value. `read` runs no code that
    /// changes the styles of the element.
    #[inline(always)]
    pub(super) fn with_style_winner<R>(&self, id: u32, read: impl FnOnce(&Winner) -> R) -> Option<R> {
        if self.flag(FLAG_STYLE_GOING) {
            return self.with_told_winner(id, read);
        }
        self.style_now()?.winner(id).map(read)
    }

    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn with_told_winner<R>(&self, id: u32, read: impl FnOnce(&Winner) -> R) -> Option<R> {
        let going = self.going()?;
        let edge = going.edge();
        let untold = edge.changes.get(going.told.get()..).unwrap_or_default();
        match untold.iter().find(|change| change.property.id() == id) {
            Some(change) => change.old.as_ref().map(read),
            None => self.rare.state()?.winner(id).map(read),
        }
    }

    /// The change of state that is told now, the innermost.
    fn going(&self) -> Option<&Going> {
        // SAFETY: what is in the list is on the stack of `go` or `go_by_looks`, which takes it out when it ends, and who asks is called from there.
        unsafe { all_going() }.find(|going| std::ptr::eq(going.owner, self))
    }

    /// Whether the element may have a value of the property: without one it has the default of its class, or what it inherits.
    #[cfg(not(feature = "language-binding"))]
    #[inline]
    pub(crate) fn may_have_value(&self, property: &FerroProperty) -> bool {
        self.bloom_mask.get() & bloom_bit(property.id()) != 0
    }

    /// See [`is_to_come`](crate::language_binding::is_to_come).
    #[cfg(feature = "language-binding")]
    pub(crate) fn is_to_come(&self, property: &FerroProperty) -> bool {
        // While all values are looked at, one without a giver is not told yet: it goes, or somebody gives it again.
        if crate::language_binding::Looks::is_one_going() && self.with_rare_effective_value(property, |value| value.can_remove()) == Some(true) {
            return true;
        }
        let Some(going) = self.going().filter(|_| self.flag(FLAG_STYLE_GOING)) else { return false };
        let edge = going.edge();
        let untold = edge.changes.get(going.told.get()..).unwrap_or_default();
        going.met.borrow().is_some() && self.may_change_by_looks(property) || untold.iter().any(|change| change.is_other && change.property.id() == property.id())
    }

    /// See [`current_of`](crate::language_binding::current_of).
    #[cfg(feature = "language-binding")]
    #[inline]
    pub(crate) fn current_of(&self, first: &FerroProperty, second: &FerroProperty) -> Option<bool> {
        // SAFETY: the store has such values.
        if self.may_have_where_current(second) { unsafe { self.current_among_rare(first, second) } } else { None }
    }

    /// See [`may_have_where_current`](crate::language_binding::may_have_where_current).
    #[cfg(feature = "language-binding")]
    #[inline]
    pub(crate) fn may_have_where_current(&self, property: &FerroProperty) -> bool {
        self.has_rare_values() && self.bloom_mask.get() & bloom_bit(property.id()) != 0
    }

    /// # Safety
    /// [`has_rare_values`](Self::has_rare_values).
    #[cfg(feature = "language-binding")]
    #[inline(never)]
    unsafe fn current_among_rare(&self, first: &FerroProperty, second: &FerroProperty) -> Option<bool> {
        // SAFETY: the caller's, and what is asked of a value here is a word of it.
        let values = unsafe { self.values_there() };
        let is_current = |property: &FerroProperty| Self::value_in(values, property.id()).is_some_and(|value| value.is_overriden_current_value());
        if is_current(first) { Some(true) } else { is_current(second).then_some(false) }
    }

    /// Whether looks at the element may give a property another value: something gives it one now, or gave it the one it has. One that was set over none, by
    /// `set_current_value`, stays what it is without a giver, and nobody has to wait for it.
    #[cfg(feature = "language-binding")]
    fn may_change_by_looks(&self, property: &FerroProperty) -> bool {
        let id = property.id();
        self.with_rare_effective_value(property, |value| !value.is_overriden_current_value() || value.base_priority() < BindingPriority::Inherited) == Some(true)
            || self.rare.state().is_some_and(|state| state.on_for(id).next().is_some())
            || self.has_template_part() && self.is_of_template(id)
            || self.rare.get().is_some_and(|rare| rare.frames.borrow().iter().any(|frame| frame.base().contains(property)))
    }

    /// The value of a property as the store keeps values, from the template or the state.
    #[inline]
    pub(super) fn style_stored<S: StyledValue>(&self, id: u32) -> Option<S> {
        if !S::SHARED_STORAGE {
            // SAFETY: a storage type that is that of one value type alone is the value type of the property (`StoredProperty` says so when it is made), of
            // which what a template or a style gives it is, and it is in the box they give.
            return self.with_given(id, |value| unsafe { clone_in_place(value.cast::<S>(), || self.given_value(id)) });
        }
        let mut out: Option<S> = None;
        self.write_style_stored(id, &mut out);
        out
    }

    /// Writes the value of a property from the template or the state into `out`, an `Option` of its storage type: for every type of value.
    #[inline(never)]
    fn write_style_stored(&self, id: u32, out: &mut dyn Any) {
        if self.has_template_part() && self.template_stored(id, out) {
            return;
        }
        if let Some(entry) = self.with_style_winner(id, |winner| winner.entry.clone()) {
            entry.try_get_value(out);
        }
    }

    /// Makes the value that a style gives a property an effective value with the same value, priority and entry.
    pub(super) fn promote_style_winner(&self, owner: &FerroObject, property: &'static FerroProperty) -> Option<EffectiveValueRef> {
        let winner = self.with_style_winner(property.id(), Winner::clone)?;
        Some(self.keep_winner(owner, &winner))
    }

    fn keep_winner(&self, owner: &FerroObject, winner: &Winner) -> EffectiveValueRef {
        let effective = winner.property.styled_codec().create_effective_value(owner);
        effective.adopt(&winner.value, Some(&winner.entry), winner.priority);
        self.insert_rare_effective_value(owner, winner.property, effective.clone(), true);
        effective
    }

    // --- the set of the element --------------------------------------------------------------------------------------

    /// The set the element has, or will have at the end of its styling pass.
    pub(crate) fn style_set(&self) -> Option<Rc<StyleSet>> {
        if self.flag(FLAG_STYLE_NEXT) {
            let next = NEXT.with(|next| {
                let next = next.borrow();
                next.iter().rev().find(|next| std::ptr::eq(next.0, self)).map(|next| next.1.clone())
            });
            if let Some(next) = next {
                return next;
            }
        }
        self.style_base()
    }

    /// The set of the state without what the element found for it.
    fn style_base(&self) -> Option<Rc<StyleSet>> {
        self.style_now().map(|state| state.set_rc().base())
    }

    /// Gives the element another set, at the end of the styling pass that runs.
    pub(crate) fn set_style_set(&self, set: Option<Rc<StyleSet>>, activated: ActivatedRules) {
        self.set_next(set, 0, activated);
    }

    fn set_next(&self, set: Option<Rc<StyleSet>>, removed: u8, mut activated: ActivatedRules) {
        debug_assert!(self.styling_count() > 0, "a set changes in a styling pass");
        NEXT.with(|next| {
            let mut next = next.borrow_mut();
            match next.iter_mut().rev().find(|next| std::ptr::eq(next.0, self)) {
                Some(known) => {
                    (known.1, known.2) = (set, known.2 | removed);
                    // Behind those of before: a rule takes the last one that is for it. The order among the new ones is of no matter, as two for one rule
                    // tell the same.
                    while let Some(new) = activated.pop() {
                        known.3.push(new);
                    }
                }
                None => next.push((self, set, removed, activated)),
            }
        });
        self.set_flag(FLAG_STYLE_NEXT, true);
    }

    fn take_next(&self) -> Option<Next> {
        if !self.flag(FLAG_STYLE_NEXT) {
            return None;
        }
        self.set_flag(FLAG_STYLE_NEXT, false);
        NEXT.with(|next| {
            let mut next = next.borrow_mut();
            next.iter().rposition(|next| std::ptr::eq(next.0, self)).map(|index| next.remove(index))
        })
    }

    /// Takes the rules of a kind off.
    pub(super) fn remove_style_rules(&self, type_: FrameType) {
        // Without one there is nothing to look at again either.
        if let Some(set) = self.style_set().filter(|set| set.has_kind(type_)) {
            let rest = engine::without(&set, type_);
            if !rest.as_ref().is_some_and(|rest| Rc::ptr_eq(rest, &set)) {
                self.set_next(rest, 1 << type_ as u8, ActivatedRules::new());
            }
        }
    }

    /// Takes the rules of some styles off.
    pub(crate) fn remove_styles(&self, styles: &[Ref<StyleBase>]) {
        if let Some(set) = self.style_set() {
            let rest = engine::without_styles(&set, styles);
            if !rest.as_ref().is_some_and(|rest| Rc::ptr_eq(rest, &set)) {
                self.set_style_set(rest, ActivatedRules::new());
            }
        }
    }

    /// Whether a style of the element has a frame of its own.
    pub(super) fn has_style_frames(&self) -> bool {
        self.has_frames()
            && self.rare.get().is_some_and(|rare| {
                rare.frames.borrow().iter().any(|frame| frame.is_of_style())
            })
    }

    /// Whether the end of a styling pass is a matter of the styles of the element.
    #[inline]
    pub(super) fn ends_with_style(&self) -> bool {
        self.flag(FLAG_STYLE_NEXT) || self.has_style()
    }

    /// The end of a styling pass. `is_pending`: something other than the set changed, and every value is looked at.
    pub(super) fn end_style_pass(&self, owner: &FerroObject, is_pending: bool) {
        let next = self.take_next().map(|next| (next.1, next.2, next.3));
        let Some((next, removed, activated)) = next.or_else(|| is_pending.then(|| (self.style_base(), 0, ActivatedRules::new()))) else { return };
        self.go_to_set(owner, next, removed, activated, is_pending);
    }

    /// The frames and the rules of the element.
    #[cfg(test)]
    pub(crate) fn applied_styles(&self) -> usize {
        self.frames().len() + self.style_now().map_or(0, |state| state.set().rules.len())
    }

    fn go_to_set(&self, owner: &FerroObject, set: Option<Rc<StyleSet>>, removed: u8, activated: ActivatedRules, is_pending: bool) {
        // Rules that stay are told of a change before those that came later, as activators are in the order they listen in.
        let set = set.map(|set| match self.style_now().map(StyleState::set) {
            Some(before) => engine::in_batches(&set, before, removed),
            None => set,
        });
        #[cfg(feature = "language-binding")]
        let keeps_found = self.keeps_found_alone() || set.as_ref().is_some_and(|set| self.has_set_over(set));
        #[cfg(not(feature = "language-binding"))]
        let keeps_found = false;
        #[cfg(feature = "language-binding")]
        let set = set.map(|set| engine::found::for_element(set, keeps_found));
        let naming = self.naming_rules();
        if naming != 0 && naming & !removed & set.as_ref().map_or(0, |set| set.naming) == 0 {
            owner.downcast_ref::<StyledElement>().into_iter().for_each(StyledElement::styles_begin_anew);
        }
        #[cfg(feature = "language-binding")]
        let gave = self.gave_by_itself(removed);
        let is_renewed = self.prepare_extra(owner, set.as_ref(), removed, activated, keeps_found);
        set.iter().for_each(|set| self.come_before_styles(set));
        #[cfg(feature = "language-binding")]
        {
            let has_values = self.has_rare_values();
            let is_idle = |found: &Rc<engine::found::FoundEntry>| {
                let entry: Rc<dyn IValueEntry> = found.clone();
                self.get_rare_effective_value(entry.property()).is_some() && !self.is_giving(&entry)
            };
            let state = self.rare.state().filter(|_| removed != 0 || has_values);
            if let Some(state) = state.and_then(|state| state.without_told(removed, |found| has_values && is_idle(found))) {
                self.rare.set_state(Some(state));
            }
        }
        let parent = self.parent_classes();
        let state = set.map(|set| engine::state(&set, owner, parent.as_deref(), self.open_rules(&set)));
        #[cfg(feature = "language-binding")]
        let state = state.map(|state| self.with_found(owner, state, removed, &gave));
        #[cfg(feature = "language-binding")]
        self.keep_givers(state.as_ref(), removed);
        // The animations of a style are told whether it is on at the first look, before its values.
        self.tell_animations(state.as_deref());
        if (is_pending || is_renewed) && !self.flag(FLAG_STYLE_GOING) {
            return self.go_by_looks(owner, self.rare.state(), state, false);
        }
        self.go(owner, state, false);
    }

    /// The element gets the rules of `set`: frames of the same rank that are there already come before the styles, where it had none.
    #[inline(never)]
    fn come_before_styles(&self, set: &StyleSet) {
        let has_styles = |set: &StyleSet| set.has_kind(FrameType::Style);
        if has_styles(set) && !self.style_now().is_some_and(|state| has_styles(state.set())) {
            self.frames().iter().for_each(|frame| frame.base().set_after_styles(false));
        }
    }

    /// Whether `edge`, which leads to `to`, is told to the element as to one that has nothing but its rules: no frame has a say in what changes, and no value
    /// that the element has changes by a look alone.
    #[inline]
    fn is_left_to_rules(&self, edge: &Edge, to: Option<&StyleState>) -> bool {
        !(self.has_frames() && self.frames_have_one_of(edge))
            && !(self.has_current_values() && self.looks_change_current_values(edge, to.map(StyleState::hold).as_ref()))
    }

    /// Gives an element that has no rules those of a set: what a styling pass does that brings nothing but them, without the pass and without the questions
    /// that the set answers for all its elements. `activated`: the activators of its open rules, which are taken. Whether that was so, and nothing is done
    /// where it was not: where the element has frames of styles, or keeps something of rules it had, or is on its way from one state to another, and for a set
    /// that asks for more than the classes of the element and what its activators say.
    pub(crate) fn begin_with(&self, owner: &StyledElement, set: &Rc<StyleSet>, activated: &mut ActivatedRules, is_applied: impl FnOnce()) -> bool {
        let keeps = || self.rare.get().is_some_and(|rare| rare.style_extra.borrow().is_some());
        let is_busy = self.styling_count() > 0 || self.flag(FLAG_STYLE_NEXT | FLAG_STYLE_GOING | FLAG_REEVALUATION_PENDING);
        if is_busy || self.has_style() || self.has_style_frames() || keeps() {
            return false;
        }
        #[cfg(feature = "language-binding")]
        if self.has_set_over(set) {
            return false;
        }
        #[cfg(feature = "language-binding")]
        let set = &engine::found::for_element(set.clone(), false);
        let asked = set.asked();
        // Rules that name a class have the list of the classes made before it is read.
        let classes = if asked.is_none() { owner.classes_if_created() } else { Some(owner.classes_ref()) };
        let own = classes.map_or(Some(0), |classes| Self::own_of(classes, asked.marks));
        let Some(own) = own.filter(|_| set.is_plain || set.goes_by_classes && !set.asks_parent()) else { return false };
        if let Some(classes) = classes {
            classes.set_styled(owner, asked);
        }
        is_applied();
        if self.has_frames() {
            self.come_before_styles(set);
        }
        let state = if set.is_plain {
            let state = set.plain_state(own, owner);
            debug_assert!(state == engine::state(set, owner, None, SmallVec::new()), "the state its classes lead to");
            state
        } else {
            if !set.open.is_empty() {
                let runs = self.runs_of(owner, set, &mut Runs::default(), 0, 0, std::mem::take(activated), &mut Vec::new());
                *self.rare().style_extra.borrow_mut() = Some(StyleExtra { set: set.layout_rc(), entries: Vec::new(), runs: Some(Box::new(runs)) });
            }
            engine::state(set, owner, None, self.open_rules(set))
        };
        crate::perf_count!(StylingPassesCompleted);
        #[cfg(any(test, feature = "testing"))]
        BEGINNINGS.with(|beginnings| beginnings.set(beginnings.get() + 1));
        self.go(owner, Some(state), false);
        true
    }

    /// Takes the rules of a kind off an element whose rules alone have a say in what changes: what a styling pass does that brings nothing else, without the
    /// pass, as [`begin_with`](Self::begin_with) gives them. Whether that was so, and nothing is done where it was not.
    pub(crate) fn end_with(&self, owner: &StyledElement, type_: FrameType) -> bool {
        let is_busy = self.styling_count() > 0 || self.flag(FLAG_STYLE_NEXT | FLAG_STYLE_GOING | FLAG_REEVALUATION_PENDING);
        if is_busy || self.has_style_frames() || self.has_unasked() {
            return false;
        }
        let Some(now) = self.style_now().filter(|state| state.set().has_kind(type_)) else { return true };
        #[cfg(test)]
        if engine::ONE_BY_ONE.with(Cell::get) {
            return false;
        }
        let set = now.set();
        let keeps = self.rare.get().is_some_and(|rare| rare.style_extra.borrow().is_some());
        if keeps || set.is_stale() {
            return false;
        }
        #[cfg(feature = "language-binding")]
        if !set.resources.is_empty() || set.has_found() {
            return false;
        }
        let from = now.hold();
        let removed = 1 << type_ as u8;
        let state = match engine::without(&from.set_rc(), type_) {
            None => None,
            Some(rest) => {
                let own = owner.classes_if_created().map_or(Some(0), |classes| Self::own_of(classes, rest.asked().marks));
                let Some(own) = own.filter(|_| rest.is_plain && !rest.is_stale()) else { return false };
                Some(engine::in_batches(&rest, set, removed).plain_state(own, owner))
            }
        };
        let edge = Edge::between(Some(&from), state.as_deref(), false);
        if !self.is_left_to_rules(&edge, state.as_deref()) {
            return false;
        }
        let edge = self.in_order_of_template(edge, state.as_deref());
        let (asked, naming) = state.as_ref().map(|state| (state.set().asked(), state.set().naming)).unwrap_or_default();
        if let Some(classes) = owner.classes_if_created() {
            classes.set_styled(owner, asked);
        } else if !asked.is_none() {
            owner.classes().set_styled(owner, asked);
        }
        if set.naming != 0 && set.naming & !removed & naming == 0 {
            owner.styles_begin_anew();
        }
        crate::perf_count!(StylingPassesCompleted);
        #[cfg(any(test, feature = "testing"))]
        {
            testing_note([false; 3]);
            ENDINGS.with(|endings| endings.set(endings.get() + 1));
        }
        #[cfg(feature = "language-binding")]
        self.change_state(owner, Some(from), state, edge, false, &Order::default(), true, false);
        #[cfg(not(feature = "language-binding"))]
        self.change_state(owner, Some(from), state, edge, false, &Order::default());
        true
    }

    /// What the activators of the element say, a bit for each open rule of its set. One that heard of every change since it was asked says the same again,
    /// and is not asked ([`IStyleActivator::kept`](crate::styling::activators::IStyleActivator::kept)).
    fn open_rules(&self, set: &StyleSet) -> SmallVec<[u64; 1]> {
        let mut bits: SmallVec<[u64; 1]> = SmallVec::new();
        let Some(rare) = self.rare.get().filter(|_| !set.open.is_empty()) else { return bits };
        let generation = crate::property_store::metadata_generation();
        let is_known = !crate::ferro_object::is_tested_property_told()
            && rare.style_extra.borrow().as_ref().and_then(|extra| extra.runs.as_ref()).is_some_and(|runs| runs.asked_at.replace(generation) == generation);
        let next = |index: usize| {
            let extra = rare.style_extra.borrow();
            let (_, activator) = &extra.as_ref()?.runs.as_ref()?.activators.get(index)?.0;
            let kept = if is_known { activator.kept() } else { None };
            Some((kept, (kept.is_none() || cfg!(debug_assertions)).then(|| activator.clone())))
        };
        let mut index = 0;
        while let Some((kept, activator)) = next(index) {
            if index % 64 == 0 {
                bits.push(0);
            }
            // Each is asked with nothing borrowed.
            let is_on = kept.unwrap_or_else(|| {
                #[cfg(test)]
                ACTIVATORS_ASKED.with(|asked| asked.set(asked.get() + 1));
                activator.as_ref().is_some_and(|activator| activator.look())
            });
            debug_assert!(activator.is_none_or(|activator| activator.get_is_active() == is_on), "an activator that heard of every change");
            bits[index / 64] |= u64::from(is_on) << (index % 64);
            index += 1;
        }
        bits
    }

    /// How many activators the element has, and how many the list has room for.
    #[cfg(test)]
    pub(crate) fn activators(&self) -> (usize, usize) {
        let extra = self.rare().style_extra.borrow();
        let Some(runs) = extra.as_ref().and_then(|extra| extra.runs.as_ref()) else { return (0, 0) };
        (runs.activators.len(), runs.activators.capacity())
    }

    fn parent_classes(&self) -> Option<Rc<ParentClasses>> {
        let extra = self.rare.get()?.style_extra.borrow();
        extra.as_ref()?.runs.as_ref()?.parent.clone()
    }

    /// The classes changed that a rule asks of the templated parent.
    pub(crate) fn parent_classes_changed(&self, owner: &FerroObject, change: &ClassChange<'_>) {
        self.style_changed(owner, None, None, Some(change));
    }

    /// Makes what the element keeps beside its state fit the set: the entries of rules that stay go with them, those of
    /// the others end, and the classes the rules ask for are listened to. `removed`: the kinds of rules whose entries end
    /// though the set has the rules. Whether some did.
    fn prepare_extra(&self, owner: &FerroObject, set: Option<&Rc<StyleSet>>, removed: u8, activated: ActivatedRules, keeps_found: bool) -> bool {
        let element = owner.downcast_ref::<StyledElement>();
        if let Some(element) = element {
            let asked = set.map(|set| set.asked()).unwrap_or_default();
            match element.classes_if_created() {
                Some(classes) => classes.set_styled(element, asked),
                None if !asked.is_none() => element.classes().set_styled(element, asked),
                None => {}
            }
        }
        let known = self.rare.get().is_some_and(|rare| rare.style_extra.borrow().is_some());
        let asks_parent = set.is_some_and(|set| set.asks_parent());
        #[cfg(feature = "language-binding")]
        let keeps_found = keeps_found && set.is_some_and(|set| set.is_alone());
        let runs = |set: &StyleSet| asks_parent || !set.open.is_empty() || set.animated || keeps_found;
        // Entries come with the first one that is asked for.
        let needs = set.filter(|set| runs(set) || known && !set.own_entries.is_empty());
        if !known && needs.is_none() {
            return false;
        }
        let mut extra = self.rare().style_extra.take();
        let listens = |extra: &StyleExtra| extra.runs.as_ref().is_some_and(|runs| runs.parent.is_some());
        let fits = removed == 0 && activated.is_empty() && matches!((&extra, needs), (Some(extra), Some(needs)) if std::ptr::eq(&*extra.set, needs.layout()) && listens(extra) == asks_parent);
        if fits {
            *self.rare().style_extra.borrow_mut() = extra;
            return false;
        }
        let mut is_renewed = false;
        let mut ended = EndedEntries::new();
        let mut ended_animations: Vec<RuleAnimations> = Vec::new();
        // What runs with the new rules has the block of what ran.
        let mut block = extra.as_mut().and_then(|extra| extra.runs.take());
        let mut before = block.as_deref_mut().map(std::mem::take).unwrap_or_default();
        // The kinds of rules that stay.
        let kept = extra.as_ref().map_or(0, |extra| extra.set.kinds & !removed);
        let next = needs.map(|set| {
            let layout = set.layout_rc();
            let entries = extra.as_mut().map_or_else(Vec::new, |extra| {
                // A resource is looked up anew for a setter that gives nothing now, as the expression of the reference begins anew.
                is_renewed = extra.fit(&layout, removed, |own| own.is_kept && !self.is_giving(&own.entry), &mut ended);
                std::mem::take(&mut extra.entries)
            });
            #[cfg_attr(not(feature = "language-binding"), allow(unused_mut))]
            let mut runs = runs(set).then(|| {
                let runs = self.runs_of(owner, set, &mut before, removed, kept, activated, &mut ended_animations);
                match block.take() {
                    Some(mut block) => {
                        *block = runs;
                        block
                    }
                    None => Box::new(runs),
                }
            });
            #[cfg(feature = "language-binding")]
            runs.iter_mut().for_each(|runs| runs.keeps_found = keeps_found);
            StyleExtra { set: layout, entries, runs }
        });
        *self.rare().style_extra.borrow_mut() = next;
        match extra {
            // Those of the last rules, in the list they are in.
            Some(extra) if ended.is_empty() => ended = EndedEntries::from_vec(extra.entries),
            Some(extra) => ended.extend(extra.entries),
            None => {}
        }
        // From the weakest rule to the strongest.
        ended.sort_shared_by_key(|own| own.place);
        ended_animations.append(&mut before.animations);
        drop(before);
        ended.iter().for_each(|own: &OwnEntry| own.entry.unsubscribe());
        // Out of the element before they end: what an animation stops may ask for it. The strongest ends first, as its frame would: of two that keep
        // their last value the one of the weaker style stays.
        ended_animations.into_iter().rev().for_each(drop);
        is_renewed
    }

    /// What runs at the element with a set, made of what ran `before`, from which it takes what goes on.
    fn runs_of(&self, owner: &FerroObject, set: &Rc<StyleSet>, before: &mut Runs, removed: u8, kept: u8, activated: ActivatedRules, ended: &mut Vec<RuleAnimations>) -> Runs {
        let element = owner.downcast_ref::<StyledElement>();
        let mut runs = Runs::default();
        for running in std::mem::take(&mut before.animations) {
            let stays = set.rules.iter().any(|rule| Rc::ptr_eq(rule, &running.rule)) && removed >> running.rule.type_ as u8 & 1 == 0;
            if stays { runs.animations.push(running) } else { ended.push(running) }
        }
        if let Some(element) = element.filter(|_| set.animated) {
            for rule in set.rules.iter().filter(|rule| rule.animations.is_some()) {
                if !runs.animations.iter().any(|running: &RuleAnimations| Rc::ptr_eq(&running.rule, rule)) {
                    runs.animations.push(RuleAnimations::new(rule, element));
                }
            }
            // From the weakest rule to the strongest, also where some went on: they end in that order.
            runs.animations.sort_shared_by_key(|running| set.rules.iter().position(|rule| Rc::ptr_eq(rule, &running.rule)));
        }
        if set.asks_parent() {
            runs.parent = element.and_then(|element| ParentClasses::for_element(element, set, before.parent.take(), kept));
        }
        if !set.open.is_empty() {
            let mut known = std::mem::take(&mut before.activators);
            let mut activated = activated;
            let open = || set.open.iter().map(|rule| &set.rules[*rule as usize]);
            if activated.is_empty() {
                // Rules went and none came: the activators of those that stay keep their places and their list.
                known.retain(|((of, activator), _)| {
                    let stays = open().any(|rule| Rc::ptr_eq(rule, of));
                    if !stays {
                        activator.dispose();
                    }
                    stays
                });
                let is_all = known.len() == set.open.len() && known.iter().zip(open()).all(|(((of, _), _), rule)| Rc::ptr_eq(of, rule));
                if is_all && known.iter().all(|((_, activator), _)| activator.is_subscribed()) {
                    runs.activators = known;
                    return runs;
                }
            }
            runs.activators.reserve_exact(set.open.len());
            // The strongest first, as a look meets them, and the newest where a rule was applied again.
            for rule in open().rev() {
                let own = if let Some(at) = activated.iter().rposition(|(of, _)| Rc::ptr_eq(of, rule)) {
                    let sink = RuleTurned { element: owner.to_weak(), rule: Rc::downgrade(rule) };
                    (activated.remove(at), Rc::new(sink))
                } else if let Some(at) = known.iter().rposition(|((of, _), _)| Rc::ptr_eq(of, rule)) {
                    known.remove(at)
                } else {
                    continue;
                };
                if !own.0 .1.is_subscribed() {
                    let sink: Weak<dyn IStyleActivatorSink> = Rc::downgrade(&own.1) as Weak<dyn IStyleActivatorSink>;
                    own.0 .1.subscribe(sink);
                }
                runs.activators.push(own);
            }
            runs.activators.reverse();
            debug_assert_eq!(runs.activators.len(), set.open.len(), "an activator for each open rule");
            known.iter().map(|(known, _)| known).chain(&activated).for_each(|(_, activator)| activator.dispose());
        }
        runs
    }

    /// The entry of a rule for this element, made when it is asked for.
    fn rule_entry(&self, owner: &FerroObject, state: &StateRef, rule: u32, place: u32) -> Option<Rc<dyn IValueEntry>> {
        Some(self.framed_rule_entry(owner, state, rule, place)?.0)
    }

    /// [`rule_entry`](Self::rule_entry) with its frame.
    fn framed_rule_entry(&self, owner: &FerroObject, state: &StateRef, rule: u32, place: u32) -> Option<Framed> {
        let set = state.set();
        let of = &set.rules[rule as usize];
        let entry = &of.entries[place as usize];
        let setter = match &entry.kind {
            EntryKind::Shared(given) => return Some((given.entry.clone(), None)),
            EntryKind::Own(setter) => setter,
        };
        #[cfg(feature = "language-binding")]
        if let Some((_, resource)) = set.resource(rule, place) {
            // One whose rule is off is asked for by the trace of a value alone.
            let found = set.found_entry(rule, place).map(|found| found.clone() as Rc<dyn IValueEntry>);
            return found.or_else(|| owner.downcast_ref::<StyledElement>().map(|element| resource.alone(element))).map(|entry| (entry, None));
        }
        let place = set.own_entry(rule, place)?;
        {
            // One look at the entries that are there: for this one, for the frame that the sources of the rule have, and for its place among them.
            let mut extra = self.own_entries();
            if extra.as_ref().is_some_and(|extra| !std::ptr::eq(&*extra.set, set.layout())) {
                drop(extra);
                self.fit_entries(state);
                extra = self.own_entries();
            }
            if let Some(known) = extra.as_ref().and_then(|extra| extra.find(place)) {
                return known.get();
            }
            let frame = || {
                let known = extra.as_ref().and_then(|extra| extra.frame_of(rule)).filter(|frame| frame.takes(entry.property));
                known.cloned().unwrap_or_else(|| EntryFrame::new(owner, of, entry.property))
            };
            if let Some(own) = OwnEntry::of_source(owner, setter, entry.property, place, frame) {
                let made = (own.entry.clone(), own.frame.clone());
                extra.get_or_insert_with(|| StyleExtra::of(state.set_rc().layout_rc())).add(own, state.own_givers as usize);
                return Some(made);
            }
        }
        let (mut is_resource, mut is_kept) = (false, false);
        let made: Rc<dyn IValueEntry> = match setter.value()? {
            // A resource reference keeps running while the element keeps the entry: the next turn of the rule finds its
            // value ready instead of looking the resource up and listening to it again.
            SetterValue::BindingBase(binding) if binding.is_resource_reference() => {
                is_kept = true;
                match owner.downcast_ref::<StyledElement>().and_then(|element| Some((element, ResourceEntry::new(element, entry.property, &binding, of.priority)?))) {
                    Some((element, made)) => {
                        // One listener for all of them (`style_resources_changed`).
                        element.hear_resources();
                        is_resource = true;
                        made
                    }
                    None => SetterBindingEntry::kept(owner, entry.property, binding, of.priority),
                }
            }
            SetterValue::BindingBase(binding) => SetterBindingEntry::new(owner, entry.property, binding, of.priority),
            _ => return None,
        };
        self.keep_entry(state, OwnEntry { place: place as u32, is_resource, is_kept, entry: made.clone(), frame: None });
        Some((made, None))
    }

    /// The entries the element made for setters, to look at and to add to.
    #[inline]
    fn own_entries(&self) -> std::cell::RefMut<'_, Option<StyleExtra>> {
        #[cfg(test)]
        ENTRIES_LENT.with(|lent| lent.set(lent.get() + 1));
        self.rare().style_extra.borrow_mut()
    }

    fn keep_entry(&self, state: &StateRef, own: OwnEntry) {
        self.fit_entries(state);
        // Making it may have asked for it, and there is another one already.
        let before = {
            let mut extra = self.own_entries();
            extra.get_or_insert_with(|| StyleExtra::of(state.set_rc().layout_rc())).put(own, state.own_givers as usize)
        };
        drop(before);
    }

    /// Has the entries the element made for itself have their places in the set of `state`. Whether they had others.
    #[inline]
    fn fit_entries(&self, state: &StyleState) -> bool {
        let Some(rare) = self.rare.get() else { return false };
        let is_fit = rare.style_extra.borrow().as_ref().is_none_or(|extra| std::ptr::eq(&*extra.set, state.set().layout()));
        !is_fit && self.fit_other_entries(rare, state)
    }

    #[inline(never)]
    fn fit_other_entries(&self, rare: &ValueStoreRareExt, state: &StyleState) -> bool {
        let mut ended = EndedEntries::new();
        match rare.style_extra.borrow_mut().as_mut() {
            Some(extra) if !std::ptr::eq(&*extra.set, state.set().layout()) => {
                extra.fit(&state.set_rc().layout_rc(), 0, |_| false, &mut ended);
            }
            _ => return false,
        }
        ended.iter().for_each(|own: &OwnEntry| own.entry.unsubscribe());
        true
    }

    /// What the setters of resources gave the element where it keeps that by itself, in the order in which they did, but for the kinds of rules in `removed`,
    /// a bit for each.
    #[cfg(feature = "language-binding")]
    fn gave_by_itself(&self, removed: u8) -> Vec<engine::found::Gave> {
        if !self.style_now().is_some_and(|state| state.set().is_alone()) {
            return Vec::new();
        }
        let extra = self.rare.get().map(|rare| rare.style_extra.borrow());
        let Some(extra) = extra.as_ref().and_then(|extra| extra.as_ref()) else { return Vec::new() };
        let gave = |own: &OwnEntry| {
            let value = own.resource().filter(|_| self.is_giving(&own.entry))?.get_value_boxed()?;
            let (rule, place) = extra.set.own_entries[own.place as usize];
            let rule = &extra.set.rules[rule as usize];
            (removed >> rule.type_ as u8 & 1 == 0).then(|| engine::found::Gave { rule: rule.clone(), place, value, entry: own.entry.clone() })
        };
        extra.entries.iter().filter_map(gave).collect()
    }

    /// The state of a set the element comes to, where the setters of the rules that stay give what they gave until it is told that resources changed: those
    /// the element shared (its state still is the one before), or those in `gave`. `removed`: the kinds of rules that are applied again, whose setters look
    /// anew.
    #[cfg(feature = "language-binding")]
    fn with_found(&self, owner: &FerroObject, state: StateRef, removed: u8, gave: &[engine::found::Gave]) -> StateRef {
        if !gave.is_empty() {
            let state = engine::found::shared_from(state, gave);
            for gave in gave {
                if let Some((_, found)) = state.gives(&gave.rule, gave.place) {
                    self.give_instead(&gave.entry, found.clone());
                }
            }
            return state;
        }
        let Some(before) = self.rare.state().filter(|before| before.set().has_found()) else { return state };
        let stays = |rule: &engine::Rule| removed >> rule.type_ as u8 & 1 == 0;
        if !state.set().is_alone() {
            return engine::found::kept_from(state, |rule, place| {
                let (resource, found) = before.gives(rule, place).filter(|_| stays(rule))?;
                (before.was_told(resource) && !self.hides(&before, resource)).then(|| found.value.clone())
            });
        }
        for (_, gave) in before.givers().into_iter().filter(|(resource, gave)| stays(&gave.rule) && !self.hides(&before, resource)) {
            let set = state.set();
            let Some(rule) = set.rules.iter().position(|rule| Rc::ptr_eq(rule, &gave.rule)) else { continue };
            let (Some(own), EntryKind::Own(setter)) = (set.own_entry(rule as u32, gave.place), &gave.rule.entries[gave.place as usize].kind) else { continue };
            let (Some(SetterValue::BindingBase(binding)), Some(element)) = (setter.value(), owner.downcast_ref::<StyledElement>()) else { continue };
            element.hear_resources();
            let entry = ResourceEntry::with_value(gave.rule.entries[gave.place as usize].property, binding, gave.rule.priority, gave.value);
            self.give_instead(&gave.entry, entry.clone());
            self.keep_entry(&state, OwnEntry { place: own as u32, is_resource: true, is_kept: true, entry, frame: None });
        }
        state
    }

    /// The entry at a place of the set of `state` that the element made for itself, `None` within for one whose source ended.
    fn made_entry(&self, state: &StyleState, place: usize) -> Option<Option<Framed>> {
        let extra = self.rare.get()?.style_extra.borrow();
        let extra = extra.as_ref().filter(|extra| std::ptr::eq(&*extra.set, state.set().layout()))?;
        extra.find(place).map(OwnEntry::get)
    }

    /// The resources (`Some`) or the theme variant of the element changed: the values of its resource setters are looked
    /// up again, each unless it was after the change was made (an element attached to a tree is told after the styles it
    /// gets there have looked up), at their place among the handlers of the element.
    #[inline]
    pub(crate) fn style_resources_changed(&self, element: &StyledElement, resources: Option<&crate::controls::ResourcesChangedEventArgs>) {
        #[cfg(feature = "language-binding")]
        if let Some(state) = self.rare.state().filter(|state| state.set().has_found()) {
            return self.find_anew(element, &state);
        }
        // Each element of a subtree that is attached comes here, most with nothing.
        if self.rare.get().is_some_and(|rare| rare.style_extra.borrow().is_some()) {
            self.look_up_changed(element, resources);
        }
    }

    #[inline(never)]
    fn look_up_changed(&self, element: &StyledElement, resources: Option<&crate::controls::ResourcesChangedEventArgs>) {
        let Some(rare) = self.rare.get() else { return };
        // In the order in which they began to give a value, or in which they were made (`ResourceEntry::began`), those that give nothing now before the others:
        // they tell nothing, and a handler of another one may have their rule come on, where they give what is found then.
        let mut entries = SmallVec::<[(u64, Rc<ResourceEntry>); 8]>::new();
        {
            let extra = rare.style_extra.borrow();
            let Some(extra) = extra.as_ref() else { return };
            // Most stay as they are, and are not asked for what they give: those looked up since the change was made, and without other resources
            // those that are found for every theme variant.
            let looks = |entry: &ResourceEntry| resources.map_or(!entry.stays_found(), |e| e.is_newer_than(entry.looked_up_at()));
            for own in &extra.entries {
                let Some(entry) = own.as_resource().filter(|entry| looks(entry)) else { continue };
                #[cfg(not(feature = "language-binding"))]
                let began = 1 + u64::from(entry.began());
                #[cfg(feature = "language-binding")]
                let began = { let _ = entry; 1 };
                let place = if self.is_giving(&own.entry) { began } else { 0 };
                entries.extend(own.resource().map(|entry| (place, entry)));
            }
        }
        entries.sort_shared_by_key(|(place, _)| *place);
        // Read once for all of them, until a handler heard of another value.
        let mut theme = None;
        for (_, entry) in entries {
            if resources.is_none_or(|e| e.is_newer_than(entry.looked_up_at())) {
                let known = theme.get_or_insert_with(|| element.actual_theme_variant()).as_ref();
                if entry.look_up(element, resources.is_some(), known) {
                    theme = None;
                }
            }
        }
    }

    /// The element goes to the state with the resources it finds now, where they are others.
    #[cfg(feature = "language-binding")]
    fn find_anew(&self, element: &StyledElement, state: &StateRef) {
        if self.styling_count() > 0 {
            self.set_flag(FLAG_REEVALUATION_PENDING, true);
            return;
        }
        let Some(next) = engine::found::find_anew(state, element) else { return };
        if self.flag(FLAG_STYLE_GOING) {
            self.go_on_the_way(element, Some(next), true, None);
        } else {
            self.go(element, Some(next), true);
        }
    }

    /// Looks at the properties whose setters found other resources in one state than in the other, each alone, as the expressions of the reference have
    /// it done.
    #[cfg(feature = "language-binding")]
    fn look_at_found(&self, owner: &FerroObject, from: &StyleState, to: &StyleState, met: &Rc<Met>) {
        self.look_at_each(owner, StyleSet::found_others(from, to).into_iter(), Some(met));
    }

    #[cfg(feature = "language-binding")]
    fn look_at_each(&self, owner: &FerroObject, properties: impl Iterator<Item = &'static FerroProperty>, met: Option<&Rc<Met>>) {
        for property in properties {
            if self.find_inline_index(property.id()).is_none() {
                let current = self.get_rare_effective_value(property);
                let _guard = self.evaluate();
                self.look_at_one(owner, property, current, None, false, met);
            }
        }
    }

    /// The state the element goes to, with what is known of the order in which the setters of resources gave it a value (`found::History`). `edge`: what
    /// tells the change of classes that leads there, where it is made already.
    #[cfg(feature = "language-binding")]
    fn reached(&self, from: Option<&StateRef>, to: Option<StateRef>, turned: bool, edge: Option<&Edge>, by_looks: bool) -> Option<StateRef> {
        let to = to?;
        if !to.set().has_found() {
            return Some(to);
        }
        let made = from.filter(|_| turned && edge.is_none()).map(|from| Edge::between(Some(&**from), Some(&*to), true));
        let edge = edge.or(made.as_deref());
        let state = to.clone();
        let is_hidden = |resource: &engine::found::Resource| self.hides(&state, resource);
        Some(StyleState::reached(from.map(|from| &**from), to, edge, by_looks, |presence| self.bloom_mask.get() & presence != 0, is_hidden))
    }

    /// Whether the element has a value that is before what a setter gives, so that the setter is not asked.
    #[cfg(feature = "language-binding")]
    fn hides(&self, state: &StateRef, resource: &engine::found::Resource) -> bool {
        let id = resource.property.id();
        let priority = state.set().rules[resource.rule as usize].priority;
        if self.find_inline_index(id).is_some() || priority > BindingPriority::Template && self.is_under_template(id) {
            return true;
        }
        let is_before = |value: &EffectiveValueRef| {
            value.base_priority() == BindingPriority::LocalValue || value.is_overriden_current_value() && value.priority() < priority
        };
        if self.has_rare_values() && self.get_rare_effective_value(resource.property).as_ref().is_some_and(is_before) {
            return true;
        }
        let place = Place::of(state, resource.rule, resource.place);
        self.has_frames() && self.given_by_frames(state, place, resource.property).iter().any(|(_, priority)| *priority > BindingPriority::Animation)
    }

    /// A rule gives a property its value: where the setter follows a resource and gave none yet, as something hid it, it comes after the others from now
    /// on when resources change.
    #[cfg(feature = "language-binding")]
    fn gives(&self, rule: u32, place: u32) {
        if let Some(state) = self.rare.state().and_then(|state| state.with_told(rule, place)) {
            self.rare.set_state(Some(state));
        }
    }

    /// Whether a style gives the element a value that follows a resource: [`style_resources_changed`](Self::style_resources_changed) is called for it when
    /// the resources or the theme variant change, also where nobody else hears of that at the element.
    pub(crate) fn style_hears_resources(&self) -> bool {
        #[cfg(feature = "language-binding")]
        if self.style_now().is_some_and(|state| state.set().has_found()) {
            return true;
        }
        self.rare.get().is_some_and(|rare| rare.style_extra.borrow().as_ref().is_some_and(|extra| extra.entries.iter().any(|own| own.is_resource)))
    }

    /// The kinds of rules of the element, on or off, of which a setter names a resource, a bit for each.
    #[inline]
    pub(crate) fn naming_rules(&self) -> u8 {
        self.style_now().map_or(0, |state| state.set().naming)
    }

    /// The entry of a rule that the element made for itself, if it did.
    fn made_rule_entry(&self, state: &StateRef, rule: u32, place: u32) -> Option<Rc<dyn IValueEntry>> {
        #[cfg(feature = "language-binding")]
        if let Some(found) = state.set().found_entry(rule, place) {
            return Some(found.clone());
        }
        Some(self.made_entry(state, state.set().own_entry(rule, place)?)??.0)
    }

    /// The entries the element made for itself.
    pub(super) fn own_style_entries(&self) -> Vec<Rc<dyn IValueEntry>> {
        let Some(rare) = self.rare.get() else { return Vec::new() };
        let extra = rare.style_extra.borrow();
        let mut own: SmallVec<[&OwnEntry; 8]> = extra.iter().flat_map(|extra| &extra.entries).collect();
        // From the weakest rule to the strongest.
        own.sort_shared_by_key(|own| own.place);
        own.into_iter().map(|own| own.entry.clone()).collect()
    }

    // --- from state to state -----------------------------------------------------------------------------------------

    /// The classes of the element or of its templated parent changed.
    #[inline]
    pub(crate) fn style_classes_changed(&self, owner: &FerroObject, classes: &Classes, class: Option<u32>) {
        // All bits say that the rules ask for a class without one, which may be another one than this.
        if class.is_some_and(|class| self.style_now().is_some_and(|state| !state.set().asks_for(class, false))) {
            return;
        }
        self.style_changed(owner, Some(classes), None, None);
    }

    /// What the classes of the element and of its templated parent and its activators, which say `open`, are to the rules of its set. `classes`: those of
    /// the element, where who asks has them. `None` where that is not all that the rules ask.
    fn by_classes(&self, owner: &FerroObject, classes: Option<&Classes>, set: &StyleSet, open: u64) -> Option<By> {
        let own = classes.or_else(|| owner.downcast_ref::<StyledElement>()?.classes_if_created());
        debug_assert!(
            own.is_some() || set.asked().is_none() || !owner.downcast_ref::<StyledElement>().is_some_and(StyledElement::has_unlisted_class),
            "a set that asks for a class has the list made"
        );
        let mut by = set.by(own, open)?;
        if set.asks_parent() {
            let extra = self.rare.get()?.style_extra.borrow();
            if let Some(parent) = &extra.as_ref()?.runs.as_ref()?.parent {
                set.add_parent(&mut by, parent.only()?)?;
            }
        }
        Some(by)
    }

    /// The classes of a list that selectors name, unless one is there twice; those with these marks alone have to be right.
    fn own_of(classes: &Classes, marks: u64) -> Option<engine::Mask> {
        let (own, is_twice) = classes.mask_for(marks);
        (!is_twice).then_some(own)
    }

    /// Goes to the state another element went to from `from`, the one this is in, when the classes were these and its activators said `open`, where that is known.
    /// Whether that was so.
    ///
    /// It is what [`style_changed`](Self::style_changed) does then, without what is the same for every element: the look-up of the state and of the edge, and
    /// the questions about rules that ask for more. An element whose frames give a property that changes, or with values that a look changes, goes the way where
    /// each is asked.
    fn turn(&self, owner: &FerroObject, classes: Option<&Classes>, from: &StyleState, open: u64) -> bool {
        let set = from.set();
        let is_busy = || self.styling_count() > 0 || self.flag(FLAG_STYLE_GOING);
        if !set.goes_by_classes || is_busy() || self.has_style_frames() || self.has_unasked() || set.is_stale() {
            return false;
        }
        #[cfg(test)]
        if engine::ONE_BY_ONE.with(Cell::get) {
            return false;
        }
        // How far a look goes depends on a value the element holds.
        if set.uncertain.iter().any(|id| self.held(*id).is_some()) {
            return false;
        }
        let Some((to, edge)) = self.by_classes(owner, classes, set, open).and_then(|by| from.turn(by)) else { return false };
        debug_assert!(
            std::ptr::eq(&*engine::state(&from.set_rc(), owner, self.parent_classes().as_deref(), if set.open.is_empty() { SmallVec::new() } else { smallvec::smallvec![open] }), to.as_ptr()),
            "the state its classes lead to"
        );
        let Some(edge) = edge else { return true };
        // SAFETY: a state of the set of `from`, which the element holds.
        let next = unsafe { to.as_ref() };
        if !self.is_left_to_rules(&edge, Some(next)) {
            return false;
        }
        #[cfg(feature = "language-binding")]
        {
            let quiet = if edge.changes.is_empty() { None } else {
                let Some((quiet, own)) = self.quiet_changes(owner, &edge, &[]) else { return false };
                let Some(effects) = quiet.all_but(own) else { return false };
                Some((quiet, effects))
            };
            debug_assert!(edge.changes.iter().all(|change| !self.is_of_template(change.property.id())), "a change of a property of the template is not quiet");
            #[cfg(any(test, feature = "testing"))]
            {
                testing_note([false; 3]);
                TURNS.with(|turns| turns.set(turns.get() + 1));
            }
            crate::perf_count!(FullValueReevaluations);
            // SAFETY: a state only knows ways to those of its set. Nothing uses the state there was any more.
            unsafe { self.rare.turn_state(to) };
            self.bump_frame_generation();
            self.advance_value_generation();
            self.has_presence_after(&edge);
            if let Some((quiet, effects)) = quiet {
                quiet.give(owner, &edge.changes, effects);
            }
        }
        #[cfg(not(feature = "language-binding"))]
        {
            let edge = self.in_order_of_template(edge, Some(next));
            #[cfg(any(test, feature = "testing"))]
            {
                testing_note([false; 3]);
                TURNS.with(|turns| turns.set(turns.get() + 1));
            }
            self.change_state(owner, Some(from.hold()), Some(next.hold()), edge, true, &Order::default());
        }
        true
    }

    /// What turns the rules of the element changed: its `classes`, where they are given, or what the activator of the rule `only` says, on the way to another
    /// state no other one reacts to that, or a class of the templated `parent`.
    fn style_changed(&self, owner: &FerroObject, classes: Option<&Classes>, only: Option<*const engine::Rule>, parent: Option<&ClassChange<'_>>) {
        let Some(now) = self.style_now() else { return };
        if self.styling_count() > 0 {
            self.set_flag(FLAG_REEVALUATION_PENDING, true);
            return;
        }
        // A class of the templated parent that the rules do not ask for, where none is open (an activator is read
        // anew with the state), leaves the state; on the way to another state it is taken in all the same.
        if let Some(class) = parent.and_then(ClassChange::class) {
            let set = now.set();
            if set.open.is_empty() && !self.flag(FLAG_STYLE_GOING) && !class.is_some_and(|class| set.asks_for(class, true)) {
                return;
            }
        }
        if now.set().open.is_empty() && self.turn(owner, classes, now, 0) {
            return;
        }
        let state = now.hold();
        let open = self.open_rules(state.set());
        // What an activator looks at may have changed the element.
        let is_there = || self.style_now().is_some_and(|now| std::ptr::eq(now, &*state));
        if open.first().is_some_and(|open| is_there() && self.turn(owner, classes, &state, *open)) {
            return;
        }
        let said = open.first().copied().unwrap_or(0);
        let next = engine::state(&state.set_rc(), owner, self.parent_classes().as_deref(), open);
        if let Some(by) = state.set().goes_by_classes.then(|| self.by_classes(owner, classes, state.set(), said)).flatten() {
            state.remember_turn(by, &next);
        }
        if self.flag(FLAG_STYLE_GOING) {
            self.go_on_the_way(owner, Some(next), true, only);
        } else if next != state {
            self.go(owner, Some(next), true);
        }
        // After the values, as an instance tells its animations after the look its activator asked for.
        self.tell_animations(self.rare.state().as_deref());
    }

    /// Tells the animations of the rules whether their rules are on in `state`, where that is not what they were told: in the order in which the instances
    /// of the styles would tell them. Those of a style that always holds start where it is applied, the others where a look meets it, the strongest first,
    /// or where its activator is told. The order decides which of two for one property gives it the value, and from which value the other one starts.
    fn tell_animations(&self, state: Option<&StyleState>) {
        // A set without animated rules leaves none at the element: those of the set before ended with it.
        let Some(state) = state.filter(|state| state.set().animated) else { return };
        let Some(rare) = self.rare.get() else { return };
        let set = state.set();
        let told: SmallVec<[(crate::reactive::LightweightSubject<bool>, bool); 2]> = {
            let extra = rare.style_extra.borrow();
            let Some(runs) = extra.as_ref().and_then(|extra| extra.runs.as_ref()) else { return };
            let always = (0..set.rules.len()).filter(|rule| set.rules[*rule].when.is_none());
            let others = set.in_told_order().filter(|rule| set.rules[*rule].when.is_some());
            always
                .chain(others)
                .filter(|rule| set.rules[*rule].animations.is_some())
                .filter_map(|place| {
                    let running = runs.animations.iter().find(|running| Rc::ptr_eq(&running.rule, &set.rules[place]))?;
                    let on = is_on(&state.on, place);
                    (running.told.replace(Some(on)) != Some(on)).then(|| (running.trigger.clone(), on))
                })
                .collect()
        };
        told.into_iter().for_each(|(trigger, on)| crate::reactive::IObserver::on_next(&trigger, on));
    }

    /// Gives the element another state and tells what changes by it. `turned`: the classes changed, the set is the same.
    fn go(&self, owner: &FerroObject, to: Option<StateRef>, turned: bool) {
        if self.flag(FLAG_STYLE_GOING) {
            return self.go_on_the_way(owner, to, turned, None);
        }
        let from = self.rare.state();
        #[cfg(feature = "language-binding")]
        let unreached = to.clone();
        #[cfg(feature = "language-binding")]
        let to = if turned { to } else { self.reached(from.as_ref(), to, false, None, false) };
        // Other resources were found, and no rule turned.
        #[cfg(feature = "language-binding")]
        let is_found = turned && matches!((&from, &to), (Some(from), Some(to)) if from.on == to.on);
        #[cfg(not(feature = "language-binding"))]
        let is_found = false;
        // A look has an effect where a setter was given another value since the state was made.
        let is_stale = |state: &Option<StateRef>| state.as_ref().is_some_and(|state| state.set().is_stale());
        let has_unasked = self.has_unasked();
        if self.has_style_frames() || is_stale(&from) || is_stale(&to) || has_unasked && turned && !is_found && from != to {
            #[cfg(any(test, feature = "testing"))]
            testing_note([self.has_style_frames(), false, true]);
            #[cfg(feature = "language-binding")]
            let to = unreached;
            return self.go_by_looks(owner, from, to, turned);
        }
        let current = self.has_current_values();
        let unasked = if has_unasked && !turned { self.take_unasked(from.as_deref(), to.as_deref()) } else { Unasked::new() };
        if from == to && !current && unasked.is_empty() {
            #[cfg(any(test, feature = "testing"))]
            testing_note([false; 3]);
            return;
        }
        #[cfg(feature = "language-binding")]
        let mut is_shared = true;
        let edge = match (turned, &from, &to) {
            // Values the element holds on to decide how far a look goes.
            (true, Some(from), Some(to)) if to.set().uncertain.iter().any(|id| self.held(*id).is_some()) => {
                #[cfg(feature = "language-binding")]
                {
                    is_shared = false;
                }
                Rc::new(Edge::turned(from, to, &|id| self.held(id)))
            }
            _ => Edge::between(from.as_deref(), to.as_deref(), turned),
        };
        // A look has an effect on values that were set over the value of a style, where something else gives their
        // property a value: it replaces them by it. One that nothing else gives a value keeps what it is.
        if current && self.looks_change_current_values(&edge, to.as_ref()) {
            #[cfg(any(test, feature = "testing"))]
            testing_note([false, true, false]);
            #[cfg(feature = "language-binding")]
            let to = unreached;
            return self.go_by_looks(owner, from, to, turned);
        }
        #[cfg(any(test, feature = "testing"))]
        testing_note([false; 3]);
        if from == to && unasked.is_empty() {
            return;
        }
        let edge = if from == to { Rc::new(Edge::nothing()) } else { edge };
        // Values the element is given itself (as by the bindings of a template) have their place among the rules: the
        // changes are told in the order of the reference, each with the value of all that gives it.
        let mut order = Order { unasked, ..Order::default() };
        let in_frames = !is_found && self.has_frames() && self.frames_have_one_of(&edge);
        if (in_frames || !order.unasked.is_empty()) && self.template_has_one(|id| edge.changes.iter().any(|change| change.property.id() == id)) {
            // The values of the list have their places among the entries of the frames.
            self.write_out_template(owner);
        }
        let in_frames = in_frames || !is_found && self.has_frames() && self.frames_have_one_of(&edge);
        let edge = if is_found || in_frames { edge } else { self.in_order_of_template(edge, to.as_deref()) };
        if !order.unasked.is_empty() {
            order.before.extend(order.unasked.iter().map(|(place, _)| edge.changes.partition_point(|change| change.place < *place)));
        }
        let edge = if in_frames {
            #[cfg(any(test, feature = "testing"))]
            GOING_BY.with(|by| by[4].set(by[4].get() + 1));
            self.keep_over_frames(owner, &edge);
            let (other, at, unasked_at) = self.in_reference_order(&edge, to.as_deref(), &order.unasked);
            (order.places, order.before) = (at, unasked_at);
            other.map_or(edge, Rc::new)
        } else {
            edge
        };
        #[cfg(feature = "language-binding")]
        let to = if turned { self.reached(from.as_ref(), to, true, Some(&*edge), false) } else { to };
        #[cfg(feature = "language-binding")]
        self.change_state(owner, from, to, edge, turned, &order, is_shared, is_found);
        #[cfg(not(feature = "language-binding"))]
        self.change_state(owner, from, to, edge, turned, &order);
    }

    /// Has the element in the state `to` and tells the changes of `edge`, which lead there, in their order. `is_shared`: the edge is the one of every element
    /// that goes this way. `is_found`: other resources were found, and no rule turned.
    fn change_state(
        &self,
        owner: &FerroObject,
        from: Option<StateRef>,
        to: Option<StateRef>,
        edge: Rc<Edge>,
        turned: bool,
        order: &Order,
        #[cfg(feature = "language-binding")] is_shared: bool,
        #[cfg(feature = "language-binding")] is_found: bool,
    ) {
        let unasked = &order.unasked;
        crate::perf_count!(FullValueReevaluations);
        self.rare.set_state(to);
        self.bump_frame_generation();
        self.advance_value_generation();

        if edge.changes.is_empty() && unasked.is_empty() {
            self.rebuild_bloom_mask();
            return;
        }
        // What nobody hears is not told: its effects are given together, where a handler of another change could see that they are missing.
        #[cfg(feature = "language-binding")]
        let quiet = is_shared.then(|| self.quiet_changes(owner, &edge, unasked)).flatten();
        #[cfg(feature = "language-binding")]
        if let Some((quiet, effects)) = quiet.as_ref().filter(|_| unasked.is_empty()).and_then(|(quiet, own)| Some((quiet, quiet.all_but(*own)?))) {
            self.has_presence_after(&edge);
            let set = self.style_now().filter(|_| !turned).map(StyleState::set).filter(|set| !set.is_met.replace(true));
            drop(set.map(SharedAreMet));
            quiet.give(owner, &edge.changes, effects);
            return;
        }
        self.reserve_effective_values(|| edge.changes.iter().filter(|change| change.is_kept && change.new.is_some()).count());
        let going = Going::new(self, edge.clone(), from, turned);
        let mut end = self.begin_going(&going);
        let state = self.rare.state();
        // The presence bits have what the element had, which it has until it is told, and have what the state gives from now on. Where that is all of it, they
        // are those of the state already.
        let presence = state.as_ref().map_or(0, |state| state.presence);
        self.bloom_mask.set(self.bloom_mask.get() | presence);
        end.ends_with = state.as_ref().filter(|_| edge.untold_old(0) & !presence == 0).map(|state| &**state as *const StyleState);
        let set = state.as_ref().filter(|_| !turned).map(|state| state.set()).filter(|set| !set.is_met.replace(true));
        let _met = set.map(|set| SharedAreMet(set));
        let mut next = 0;
        // Most changes come one after the other in the order of the edge: the values an element begins with, which nobody else has one for, those that end, and
        // those of properties that need nothing of the element's own. The first that is another one is the next one below, where its setter is not asked again.
        let mut was_asked = false;
        #[cfg(feature = "language-binding")]
        let is_told_whole = quiet.is_none();
        #[cfg(not(feature = "language-binding"))]
        let is_told_whole = true;
        if is_told_whole && unasked.is_empty() && order.places.is_empty() {
            while let Some(change) = edge.changes.get(next) {
                let first = state.as_ref().filter(|_| change.is_kept && change.old.is_none());
                // As `next_place` says.
                let is_here = match change.place {
                    Place::Lost(_) => true,
                    Place::Front | Place::Of(_, u32::MAX) => !change.is_kept && self.is_of_template(change.property.id()),
                    _ => !change.is_kept,
                };
                if first.is_none() && !is_here {
                    break;
                }
                self.tells_up_to(&going, next + 1);
                going.at.set(change.place);
                if let Some(state) = first {
                    if !self.tell_first(owner, &going, state, change, change.place) {
                        was_asked = true;
                        break;
                    }
                } else {
                    going.tells.set(change.property.id());
                    self.tell(owner, change, None);
                }
                next += 1;
                if self.was_diverted(owner, &going, change.property, change.place) {
                    #[cfg(feature = "language-binding")]
                    self.look_at_rest_found(owner, &going, &edge, next, is_found);
                    return;
                }
            }
            if next == edge.changes.len() {
                return;
            }
        }
        #[cfg(feature = "language-binding")]
        self.tell_by_places(owner, &going, &edge, state.as_ref(), order, (next, was_asked), quiet, is_found);
        #[cfg(not(feature = "language-binding"))]
        self.tell_by_places(owner, &going, &edge, state.as_ref(), order, (next, was_asked));
    }

    /// Tells the changes of `going` from the one with the number `next` on, each where a look comes to it: at a place of `order`, or behind others where the
    /// setter at its place has no value. `was_asked`: the setter of the first one was asked already and has none.
    #[inline(never)]
    fn tell_by_places(
        &self,
        owner: &FerroObject,
        going: &Going,
        edge: &Edge,
        state: Option<&StateRef>,
        order: &Order,
        (mut next, mut was_asked): (usize, bool),
        #[cfg(feature = "language-binding")] mut quiet: Option<(Rc<crate::language_binding::Quiet>, crate::language_binding::Marks)>,
        #[cfg(feature = "language-binding")] is_found: bool,
    ) {
        let Order { places, before, unasked } = order;
        let place_of = |index: usize| places.get(index).copied().or_else(|| edge.changes.get(index).map(|change| change.place));
        #[cfg(feature = "language-binding")]
        let mut waiting_effects = 0;
        // Changes that wait for a later place: the setter that would give the value has none (a binding without one). Each
        // setter is asked when the look comes to it and not before: asking one begins its binding, and a source tells
        // those that listen in the order in which they began.
        // What frames of the element give and nobody asked for waits as well, numbered behind the changes.
        let mut waiting: SmallVec<[(Place, usize); 4]> = SmallVec::new();
        if !unasked.is_empty() {
            waiting.extend(unasked.iter().enumerate().map(|(index, (place, _))| (*place, edge.changes.len() + index)));
        }
        let property_at = |index: usize| edge.changes.get(index).map_or_else(|| unasked[index - edge.changes.len()].1, |change| change.property);
        loop {
            // Of a property that nobody asked for before, a frame gives the value where the change of a rule is told that it hides: the frame comes first.
            let waits = if waiting.is_empty() { None } else { waiting.iter().position(|(place, index)| match index.checked_sub(edge.changes.len()) {
                Some(unasked) => before[unasked] <= next,
                None => place_of(next).is_none_or(|at| *place < at || *place == at && self.is_before_in_frames(property_at(*index), property_at(next))),
            }) };
            let (place, index) = match waits {
                Some(waits) => waiting.remove(waits),
                None => {
                    let (Some(change), Some(place)) = (edge.changes.get(next), place_of(next)) else {
                        #[cfg(feature = "language-binding")]
                        if waiting_effects != 0 {
                            crate::language_binding::apply_effects(owner, waiting_effects);
                        }
                        return;
                    };
                    next += 1;
                    #[cfg(not(feature = "language-binding"))]
                    let _ = change;
                    #[cfg(feature = "language-binding")]
                    if let Some((quiet, effects)) = quiet.as_ref().and_then(|(quiet, own)| Some((quiet, quiet.effects_but(next - 1, *own)?))) {
                        self.tells_up_to(going, next);
                        quiet.follow(owner, next - 1, change);
                        waiting_effects |= effects;
                        continue;
                    }
                    (place, next - 1)
                }
            };
            #[cfg(feature = "language-binding")]
            if waiting_effects != 0 {
                crate::language_binding::apply_effects(owner, std::mem::take(&mut waiting_effects));
            }
            self.tells_up_to(going, next);
            going.at.set(place);
            let Some(change) = edge.changes.get(index) else {
                let property = unasked[index - edge.changes.len()].1;
                // One that has no value yet leaves the property to the rules.
                if self.rare.state().is_some_and(|state| self.given_by_frames(&state, Place::Lost(0), property).is_empty()) {
                    continue;
                }
                going.tells.set(property.id());
                let known = self.get_or_promote_effective_value(owner, property);
                self.reevaluate_effective_value(owner, property, known, None, false);
                if self.was_diverted(owner, going, property, place) {
                    return;
                }
                #[cfg(feature = "language-binding")]
                if quiet.is_some() {
                    quiet = self.quiet_changes(owner, edge, unasked);
                }
                continue;
            };
            if std::mem::take(&mut was_asked) || !state.is_some_and(|state| self.tell_first(owner, going, state, change, place)) {
                match self.next_place(owner, change, place) {
                    NextPlace::Later(later) => {
                        if self.get_rare_effective_value(change.property).is_none() {
                            change.old.iter().for_each(|old| { self.keep_winner(owner, old); });
                        }
                        let at = waiting.partition_point(|(known, other)| {
                            *known < later || *known == later && self.is_before_in_frames(property_at(*other), change.property)
                        });
                        waiting.insert(at, (later, index));
                        continue;
                    }
                    NextPlace::Here(given) => {
                        going.tells.set(change.property.id());
                        self.tell(owner, change, given);
                    }
                }
            }
            if self.was_diverted(owner, going, change.property, place) {
                #[cfg(feature = "language-binding")]
                self.look_at_rest_found(owner, going, edge, next, is_found);
                return;
            }
            // A handler may have begun to hear another one, or given it a value of the element itself.
            #[cfg(feature = "language-binding")]
            if quiet.is_some() {
                quiet = self.quiet_changes(owner, edge, unasked);
            }
        }
    }

    /// The changes before the one with the number `next` count as told: their properties have the new values from now on. A handler of another one may have read
    /// the value from before, and the layout and the drawing keep what they read of an element until its generation is another one (`HotValue`).
    #[inline]
    fn tells_up_to(&self, going: &Going, next: usize) {
        going.told.set(next);
        self.advance_value_generation();
    }

    /// Whether a frame of the element gives a value that nobody asked for yet.
    fn has_unasked(&self) -> bool {
        self.has_frames() && self.rare.get().is_some_and(|rare| rare.has_unasked())
    }

    /// The properties for which a look at every property, as every change of the rules has one, asks a frame of the element that nobody asked before, each
    /// with the place where the look comes to it. From then on they have a value like any other. Under a stronger rule the frame waits for its turn
    /// (`keep_over_frames`).
    fn take_unasked(&self, from: Option<&StyleState>, to: Option<&StyleState>) -> Unasked {
        let mut unasked = Unasked::new();
        let has_rules = |state: Option<&StyleState>| state.is_some_and(|state| !state.set().rules.is_empty());
        let Some(rare) = self.rare.get().filter(|_| has_rules(from) || has_rules(to)) else { return unasked };
        rare.set_has_unasked(false);
        let (frames, values) = (rare.frames.borrow(), rare.effective_values.borrow());
        for frame in frames.iter().rev().filter(|frame| frame.is_active()) {
            let priority = frame.base().priority();
            let place = Self::place_of_frame(frame.base(), to.map_or(&[], |to| &to.set().rules));
            for index in 0..frame.base().entry_count() {
                let property = frame.base().get_entry(index).property();
                let id = property.id();
                let is_given = Self::find(&values, id).is_some_and(|at| values[at].1.priority() <= priority || values[at].1.base_priority() <= priority)
                    || priority > BindingPriority::LocalValue && self.find_inline_index(id).is_some()
                    || to.is_some_and(|to| to.on_for(id).next().is_some_and(|(rule, entry)| Place::of(to, rule, entry) < place))
                    || unasked.iter().any(|(_, known)| known.id() == id);
                if !is_given && frame.has_say_in(property) {
                    unasked.push((place, property));
                }
            }
        }
        unasked
    }

    /// Makes the values that rules gave until now effective values of the element, for the properties of the edge that a frame of the element gives too. A
    /// frame that has waited under the rule from the start was never asked, and a look finds it for a value that the element has.
    fn keep_over_frames(&self, owner: &FerroObject, edge: &Edge) {
        for change in edge.changes.iter().filter(|change| self.frames_give(change.property)) {
            let id = change.property.id();
            let has_none = self.find_inline_index(id).is_none() && !self.has_rare_value_for(id) && !self.is_under_template(id);
            change.old.iter().filter(|_| has_none).for_each(|old| { self.keep_winner(owner, old); });
        }
    }

    /// Which of the changes of an edge between two states nobody hears on this element, but for the properties that this element hears itself or has a
    /// value of its own for: those are told, as are those it will have one for (`unasked`).
    #[cfg(feature = "language-binding")]
    fn quiet_changes(
        &self,
        owner: &FerroObject,
        edge: &Edge,
        unasked: &[(Place, &'static FerroProperty)],
    ) -> Option<(Rc<crate::language_binding::Quiet>, crate::language_binding::Marks)> {
        let (quiet, heard) = edge.quiet(owner)?;
        let own = Cell::new(heard);
        let has = |id: u32| own.set(own.get().and(crate::language_binding::Marks::of(id)));
        unasked.iter().for_each(|(_, property)| has(property.id()));
        // SAFETY: nothing changes the numbers of the slots while they are read.
        let slots = unsafe { &*self.inline_ids.get() };
        slots[..self.inline_len()].iter().for_each(|id| has(u32::from(*id)));
        self.template_has_one(|id| {
            has(id);
            false
        });
        if self.has_rare_values() {
            self.rare.get().into_iter().for_each(|rare| rare.effective_values.borrow().iter().for_each(|(id, _)| has(*id)));
        }
        Some((quiet, own.get()))
    }

    /// Where a look at every property, the strongest giver first, comes to a frame of the element: behind the rules it meets before, those stronger than the
    /// frame and those of its rank too where it came after styles.
    fn place_of_frame(frame: &ValueFrameBase, rules: &[Rc<engine::Rule>]) -> Place {
        Self::place_behind(frame.frame_priority(), frame.is_after_styles(), rules)
    }

    fn place_behind(at: FramePriority, is_after_styles: bool, rules: &[Rc<engine::Rule>]) -> Place {
        let before = rules.iter().filter(|rule| at > rule.rank || at == rule.rank && !is_after_styles).count() as u32;
        before.checked_sub(1).map_or(Place::Front, |last| Place::Of(last, u32::MAX))
    }

    /// Where a look comes to the frame for the values of a template, which is older than the styles.
    pub(super) fn place_of_template(to: Option<&StyleState>) -> Place {
        Self::place_behind(FramePriority::new(BindingPriority::Template, FrameType::Style), false, to.map_or(&[], |to| &to.set().rules))
    }

    /// Where a look at every property comes to each change that it tells, those of `edge` from `all_from` on, and the order in which it does. `of_frame`: where a
    /// frame gives the property, if that is before the place of the rule that does.
    pub(super) fn told_order(edge: &Edge, to: Option<&StyleState>, of_frame: impl Fn(&FerroProperty, Option<Place>) -> Option<LookPlace>) -> (LookPlaces, LookOrder) {
        let place_of = |change: &engine::Change| -> LookPlace {
            let id = change.property.id();
            let rule = to.and_then(|to| to.on_for(id).next().map(|(rule, place)| (Place::of(to, rule, place), 0, 0)));
            let frame = of_frame(change.property, rule.map(|(place, ..)| place));
            frame.or(rule).unwrap_or((Place::Lost(u32::MAX - id), 0, 0))
        };
        // Most edges are in that order already: the places are kept inline and checked as they are found.
        let rest = &edge.changes[edge.all_from()..];
        let mut places = LookPlaces::with_capacity(rest.len());
        let mut is_sorted = true;
        for change in rest {
            let at = place_of(change);
            is_sorted &= places.last().is_none_or(|last| *last <= at);
            places.push(at);
        }
        let mut order: LookOrder = (0..places.len() as u32).collect();
        if !is_sorted {
            order.sort_shared_by_key(|index| places[*index as usize]);
        }
        (places, order)
    }

    /// The order in which the reference tells an edge to this element, where frames of the element give properties that change: a change is told where a
    /// look meets the giver of the new value: its rule, the frame, or the end for a value that goes. The edge in that order, where it is another one, the
    /// place of each change, and how many of them come before each property of `unasked`.
    fn in_reference_order(&self, edge: &Edge, to: Option<&StyleState>, unasked: &Unasked) -> (Option<Edge>, Places, Before) {
        let mut places: Places = edge.changes.iter().map(|change| change.place).collect();
        let Some(rare) = self.rare.get() else { return (None, places, Before::new()) };
        let frames = rare.frames.borrow();
        let rules: &[Rc<engine::Rule>] = to.map_or(&[], |to| &to.set().rules);
        // The place of each active frame among the rules, once for the edge, the strongest first.
        let among_rules = |frame: &&Rc<dyn ValueFrame>| frame.base().priority() > BindingPriority::Animation && frame.is_active();
        let placed: SmallVec<[(&ValueFrameBase, Place); 4]> =
            frames.iter().rev().filter(among_rules).map(|frame| (frame.base(), Self::place_of_frame(frame.base(), rules))).collect();
        // Of two frames at one place the stronger comes first, and of a frame the entries as they are. None is asked for its value here: that begins its source,
        // whose code may change the element, which is not on its way yet. One that turns out to have none leaves the change to a later place (`next_place`).
        let of_frame = |property: &FerroProperty, before: Option<Place>| {
            let mut placed = placed.iter().enumerate().take_while(|(_, (_, place))| before.is_none_or(|before| *place < before));
            placed.find_map(|(at, (frame, place))| frame.entry_place(property).map(|(index, _)| (*place, at, index)))
        };
        let (keys, order) = Self::told_order(edge, to, of_frame);
        let rest = &edge.changes[edge.all_from()..];
        let is_sorted = order.iter().enumerate().all(|(at, index)| *index as usize == at);
        order.iter().zip(&mut places[edge.all_from()..]).for_each(|(index, place)| *place = keys[*index as usize].0);
        let changes_before = |at: Option<(Place, usize, usize)>| edge.all_from() + order.partition_point(|index| Some(keys[*index as usize]) < at);
        let before: Before = unasked.iter().map(|(_, property)| changes_before(of_frame(*property, None))).collect();
        if is_sorted {
            return (None, places, before);
        }
        let mut changes: Vec<engine::Change> = Vec::with_capacity(edge.changes.len());
        changes.extend_from_slice(&edge.changes[..edge.all_from()]);
        changes.extend(order.into_iter().map(|index| rest[index as usize].clone()));
        (Some(Edge::new(changes.into(), edge.all_from(), edge.looks_at_all)), places, before)
    }

    /// Of two properties that frames of the element give at one place, whether the first is told before the second: the one of the stronger frame, and of one
    /// frame as its entries are.
    #[cold]
    #[optimize(size)]
    fn is_before_in_frames(&self, first: &FerroProperty, second: &FerroProperty) -> bool {
        let Some(rare) = self.rare.get() else { return false };
        let at = |property: &FerroProperty| {
            let entries: SmallVec<[(usize, usize, Rc<dyn IValueEntry>); 2]> = {
                let frames = rare.frames.borrow();
                let active = frames.iter().rev().filter(|frame| frame.is_active()).enumerate();
                active.filter_map(|(at, frame)| frame.base().entry_place(property).map(|(index, entry)| (at, index, entry))).collect()
            };
            entries.into_iter().find(|(.., entry)| entry.has_value()).map(|(at, index, _)| (at, index))
        };
        at(first).is_some_and(|first| at(second).is_none_or(|second| first < second))
    }

    /// Whether the element goes to another state now and was not told yet what that changes for a property.
    pub(super) fn waits_to_be_told(&self, id: u32) -> bool {
        self.flag(FLAG_STYLE_GOING)
            && self.going().is_some_and(|going| {
                let edge = going.edge();
                edge.changes.iter().skip(going.told.get()).any(|change| change.property.id() == id)
            })
    }

    /// Whether a frame of the element has an entry for the property.
    pub(super) fn frames_give(&self, property: &FerroProperty) -> bool {
        self.rare.get().is_some_and(|rare| rare.frames.borrow().iter().any(|frame| frame.has_say_in(property)))
    }

    /// Whether a frame of the element has a property that changes: what it gives has its place among the rules. An animation has none: it stands over them.
    #[inline(never)]
    fn frames_have_one_of(&self, edge: &Edge) -> bool {
        self.rare.get().is_some_and(|rare| {
            let frames = rare.frames.borrow();
            let among_rules = || frames.iter().map(|frame| frame.base()).take_while(|frame| frame.priority() > BindingPriority::Animation);
            among_rules().next().is_some() && edge.changes.iter().any(|change| among_rules().any(|frame| frame.contains(change.property)))
        })
    }

    /// Whether a handler changed the state of the element while the change at `place` was told. What is left of a look
    /// at all properties goes on from there, with the state as it is now.
    #[inline]
    fn was_diverted(&self, owner: &FerroObject, going: &Going, property: &'static FerroProperty, place: Place) -> bool {
        let is_by_looks = going.met.borrow().is_some();
        is_by_looks && self.go_on_by_looks(owner, going, property, place)
    }

    /// The rest of the changes of `going`, which are told by looks since the one at `place`. Whether there are such looks.
    #[inline(never)]
    fn go_on_by_looks(&self, owner: &FerroObject, going: &Going, property: &'static FerroProperty, place: Place) -> bool {
        let Some(met) = going.met.borrow().clone() else { return false };
        if self.change_of_frames() != going.frames.get() {
            // Frames or styles came or went: the look begins anew.
            if place == Place::Here {
                let current = self.get_or_promote_effective_value(owner, property);
                self.reevaluate_effective_value(owner, property, current, None, false);
            } else {
                self.reevaluate_effective_values(owner, None);
            }
        } else if place != Place::Here {
            let _guard = self.evaluate();
            self.look_at_the_rest(owner, None, Some(place), &met);
        }
        if going.turned {
            // The rules that turned and did not react yet.
            self.react(owner, &met, None);
        }
        true
    }

    /// The changes that are left are told by looks from here on: the values become effective values, and what the look
    /// did not come to yet waits for it. What the element knows of its rules.
    fn divert(&self, owner: &FerroObject, going: &Going) -> Option<Rc<Met>> {
        let Some(state) = self.rare.state() else {
            // Nothing is left but values that end.
            self.keep_style_winners(owner);
            let edge = going.edge();
            for change in edge.changes.get(going.told.get()..).unwrap_or_default() {
                self.get_rare_effective_value(change.property).iter().for_each(|value| value.begin_reevaluation(false, false));
            }
            return going.from.as_ref().map(|from| Rc::new(Met::all(from)));
        };
        let state = &state;
        let met = Met::all(state);
        self.keep_style_winners(owner);
        let (told, edge) = (going.told.get(), going.edge());
        let place = going.at.get();
        // Told by the look at every property, not by the look at one before it.
        let is_of_all = told > edge.all_from() || edge.all_from() == 0 || place != Place::Here;
        if is_of_all {
            self.wait_for_look(owner, state, place, going.tells.get());
            if !going.turned {
                for rule in 0..state.set().rules.len() {
                    let is_new = !from_rules(&going.from, &state.set().rules[rule]);
                    if is_new && Place::of(state, rule as u32, u32::MAX) > place.end_of_rule() {
                        met.is_new(rule);
                    }
                }
            }
        }
        if let (true, Some(before)) = (going.turned, &going.from) {
            // The rules that turned and were not told of it yet.
            let by = told.checked_sub(1).and_then(|last| edge.changes.get(last)).map_or(0, |change| change.by as usize);
            let later = state.set().in_told_order().skip_while(|rule| *rule != by).skip(1);
            for rule in later.filter(|rule| is_on(&before.on, *rule) != is_on(&state.on, *rule)) {
                set_on(&mut met.told.borrow_mut(), rule, is_on(&before.on, rule));
                if !is_of_all {
                    set_on(&mut met.seen.borrow_mut(), rule, is_on(&before.on, rule));
                }
            }
        }
        // The setters that were to give their first value later on do it when the look comes to them.
        #[cfg(feature = "language-binding")]
        {
            let waits = |property: &FerroProperty| edge.changes.iter().skip(told).any(|change| change.property.id() == property.id());
            if let Some(state) = state.without_waiting(going.from.as_deref(), waits) {
                self.rare.set_state(Some(state));
            }
        }
        Some(Rc::new(met))
    }

    /// A handler sets or clears a value while changes are told: the looks that go on may come to it again, or not to it
    /// any more.
    #[inline(always)]
    pub(super) fn value_changes(&self, owner: &FerroObject) {
        if self.flag(FLAG_STYLE_GOING) {
            self.value_changes_on_the_way(owner);
        }
    }

    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn value_changes_on_the_way(&self, owner: &FerroObject) {
        let Some(going) = self.going() else { return };
        if going.met.borrow().is_none() {
            let met = self.divert(owner, &going);
            going.by_looks(self.rare.state().as_ref(), met);
            self.rebuild_bloom_mask();
        }
    }

    /// A handler gives the element another state while the changes to the last one are told.
    fn go_on_the_way(&self, owner: &FerroObject, to: Option<StateRef>, turned: bool, only: Option<*const engine::Rule>) {
        let Some(going) = self.going() else { return };
        let from = self.rare.state();
        let met = going.met.borrow().clone();
        let met = met.or_else(|| self.divert(owner, &going));
        #[cfg(feature = "language-binding")]
        let to = self.reached(from.as_ref(), to, turned, None, true);
        self.rare.set_state(to.clone());
        self.bump_frame_generation();
        self.advance_value_generation();
        let same = to.as_ref().is_some_and(|to| met.as_ref().is_some_and(|met| met.is_for(to.set())));
        let met = match (same && turned, met, &to) {
            (true, Some(met), _) => met,
            (_, Some(met), Some(to)) => Rc::new(met.carried(to)),
            (_, None, Some(to)) => Rc::new(Met::all(to)),
            (_, _, None) => {
                going.by_looks(None, from.as_ref().map(|from| Rc::new(Met::all(from))));
                self.rebuild_bloom_mask();
                return self.reevaluate_effective_values(owner, None);
            }
        };
        going.by_looks(to.as_ref(), Some(met.clone()));
        self.rebuild_bloom_mask();
        if same && turned {
            #[cfg(feature = "language-binding")]
            if let (Some(from), Some(to)) = (&from, &to) {
                self.look_at_found(owner, from, to, &met);
            }
            self.react(owner, &met, only);
        } else {
            self.look_at_every(owner, None, &met);
        }
    }

    /// The values that a look at all did not come to yet, beyond `place`, are evaluated anew when it does. Not that of the property number `tells`, whose
    /// change is told just now: it has its value from the strongest that gives one, also where that is a frame, and a weaker one has no turn any more.
    fn wait_for_look(&self, owner: &FerroObject, state: &StateRef, place: Place, tells: u32) {
        let Some(rare) = self.rare.get() else { return };
        let values: Vec<(u32, EffectiveValueRef)> = rare.effective_values.borrow().to_vec();
        for (id, value) in values.iter().filter(|(id, _)| *id != tells) {
            let at = state.on_for(*id).map(|(rule, entry)| (rule, entry, Place::of(state, rule, entry))).find(|(rule, entry, at)| {
                // One that the look came to and that has no value did not give it.
                *at > place || self.rule_entry(owner, state, *rule, *entry).is_some_and(|entry| entry.has_value())
            });
            if at.map_or(Place::Lost(u32::MAX - id), |(_, _, at)| at) <= place {
                continue;
            }
            let given = self.given_by_frames(state, place, value.property());
            if given.iter().any(|(_, priority)| *priority > BindingPriority::Animation) {
                continue;
            }
            value.begin_reevaluation(false, false);
            // An animation has given its value, and what is under it waits.
            given.first().iter().for_each(|(entry, priority)| value.set_and_raise(owner, entry, *priority));
        }
    }

    /// What the frames of the element that a look at all came to before `place` give a property, the strongest first: an animation, and what gives the value
    /// under it. A look asks none behind that one.
    fn given_by_frames(&self, state: &StateRef, place: Place, property: &FerroProperty) -> SmallVec<[(Rc<dyn IValueEntry>, BindingPriority); 2]> {
        let mut given = SmallVec::new();
        let rules = &state.set().rules;
        let rule = match place {
            Place::Here | Place::Front => return given,
            Place::Of(from_strongest, _) => Some(&rules[rules.len() - 1 - from_strongest as usize]),
            Place::Lost(_) => None,
        };
        if let Some(rare) = self.rare.get().filter(|_| self.has_frames()) {
            for frame in rare.frames.borrow().iter().rev().filter(|frame| frame.is_active()) {
                let at = frame.base().frame_priority();
                if rule.is_none_or(|rule| at < rule.rank || at == rule.rank && frame.base().is_after_styles()) {
                    given.extend(frame.base().entry_place(property).map(|(_, entry)| (entry, frame.base().priority())));
                }
            }
        }
        // Asked with no frame borrowed: an expression that begins may give the element another one.
        let mut is_given = false;
        given.retain(|(entry, priority)| {
            let gives = !is_given && entry.has_value();
            is_given |= gives && *priority > BindingPriority::Animation;
            gives
        });
        given
    }

    /// The rules that were met and turned since they were told last react, the strongest first: with a look at their
    /// only property, or, with several, at all. `only` one rule, where one is told.
    fn react(&self, owner: &FerroObject, met: &Rc<Met>, only: Option<*const engine::Rule>) {
        for rule in met.set.in_told_order() {
            if only.is_some_and(|only| !std::ptr::eq(only, Rc::as_ptr(&met.set.rules[rule]))) {
                continue;
            }
            let Some(state) = self.rare.state().filter(|state| met.is_for(state.set())) else { return };
            let now = is_on(&state.on, rule);
            // It reacts to what it was told last, and to what a look saw since.
            let knows = is_on(&met.told.borrow(), rule) == now && is_on(&met.seen.borrow(), rule) == now;
            if !is_on(&met.met.borrow(), rule) || knows {
                continue;
            }
            set_on(&mut met.told.borrow_mut(), rule, now);
            match &*met.set.rules[rule].entries {
                [] => {}
                [entry] => {
                    if self.find_inline_index(entry.property.id()).is_none() {
                        let current = self.get_rare_effective_value(entry.property);
                        let _guard = self.evaluate();
                        self.look_at_one(owner, entry.property, current, None, false, Some(met));
                    }
                }
                _ => self.look_at_every(owner, None, met),
            }
        }
    }

    /// Where the look tells a change that it came to at `at`: here, as the setter or the frame at that place has a value. One that has none (a binding
    /// without a value) leaves it to the next one of the property, and the last one to the properties that lose theirs.
    fn next_place(&self, owner: &FerroObject, change: &engine::Change, at: Place) -> NextPlace {
        const HERE: NextPlace = NextPlace::Here(None);
        let id = change.property.id();
        // The rules that a look came to before a frame at that place.
        let before_frame = match at {
            Place::Front => Some(0),
            Place::Of(rule, u32::MAX) => Some(rule + 1),
            _ => None,
        };
        // Under a value that stays the setter is not asked, and a binding does not begin.
        if !change.is_kept && before_frame.is_none() || matches!(at, Place::Lost(_)) || self.held(id).is_some() {
            return HERE;
        }
        let Some(state) = self.rare.state() else { return HERE };
        if self.has_template_part() && self.is_of_template(id) {
            // The value of the list, or one that is weaker.
            if before_frame.is_some() || Self::rule_over_template(&state, id).is_none() {
                return HERE;
            }
            if at == Place::Here && change.meets.is_some() {
                self.write_out_template(owner);
            }
        }
        // A frame before that place has given the value, and the setter is not asked: an animation alone leaves the value under it.
        let by_frame = |at| {
            self.has_frames() && self.given_by_frames(&state, at, change.property).iter().any(|(_, priority)| *priority > BindingPriority::Animation)
        };
        let givers = || state.on_for(id).map(|(rule, place)| (rule, place, Place::of(&state, rule, place)));
        if at == Place::Here {
            // A look at this property alone. It goes past setters without a value, and a rule with several that turned has
            // it begin anew with every property.
            let Some(meets) = change.meets else { return HERE };
            let has_value = |rule, place| self.rule_entry(owner, &state, rule, place).is_some_and(|entry| entry.has_value());
            let is_given = by_frame(meets) || givers().take_while(|(_, _, place)| *place < meets).any(|(rule, place, _)| has_value(rule, place));
            let first = givers().next().filter(|_| !is_given);
            return first.map_or(HERE, |(_, _, place)| NextPlace::Later(place));
        }
        if let Some(before) = before_frame {
            let behind = if (before as usize) < state.set().rules.len() { Place::Of(before, 0) } else { Place::Lost(0) };
            if !self.given_by_frames(&state, behind, change.property).is_empty() {
                return HERE;
            }
        } else {
            // A place of a setter says which one it is.
            let Place::Of(from_strongest, place) = at else { return HERE };
            let rule = state.set().rules.len() as u32 - 1 - from_strongest;
            debug_assert!(state.on_for(id).any(|giver| giver == (rule, place)), "the setter gives the property a value");
            if by_frame(at) {
                return HERE;
            }
            if let Some(entry) = self.framed_rule_entry(owner, &state, rule, place).filter(|(entry, _)| entry.has_value()) {
                // One whose source ended now gives its value this once, and is not found any more.
                let is_first = change.place == at && !self.has_frames() || has_ended(&entry.0, &entry.1);
                return NextPlace::Here(is_first.then(|| Given { entry, priority: state.set().rules[rule as usize].priority, state: &*state }));
            }
            // The next one that gives a value may be the template.
            self.write_out_template_of(owner, change.property);
        }
        let next = givers().find(|(_, _, place)| *place > at).map_or(Place::Lost(u32::MAX - id), |(_, _, place)| place);
        let by_frame = self.rare.get().filter(|_| self.has_frames()).and_then(|rare| {
            let frames = rare.frames.borrow();
            let of_property = frames.iter().filter(|frame| frame.is_active() && frame.has_say_in(change.property));
            of_property.map(|frame| Self::place_of_frame(frame.base(), &state.set().rules)).filter(|place| *place > at).min()
        });
        NextPlace::Later(by_frame.map_or(next, |by_frame| by_frame.min(next)))
    }

    /// Tells the value of the setter at `at` for a property that has none, neither from before nor from anybody but the rules: what `next_place` and `tell`
    /// do for it, without a look at the places where there is nothing. `state`: the one `going` leads to. Whether it was told; the setter was not asked, or
    /// has no value, where it was not.
    fn tell_first(&self, owner: &FerroObject, going: &Going, state: &StateRef, change: &engine::Change, at: Place) -> bool {
        let Place::Of(from_strongest, place) = at else { return false };
        if !change.is_kept || change.old.is_some() || change.place != at || place == u32::MAX {
            return false;
        }
        let is_in = || self.style_now().is_some_and(|now| std::ptr::eq(now, &**state));
        let id = change.property.id();
        let is_bare = !self.has_frames() && self.find_inline_index(id).is_none() && !(self.has_template_part() && self.is_of_template(id));
        if !is_bare || !is_in() || self.has_rare_effective_value(change.property) {
            return false;
        }
        // Asking the setter runs code that may change the element: its frames, its values and its state are what they were where these are.
        let known = || (self.packed.get(), self.value_generation.get());
        let before = known();
        let rule = state.set().rules.len() as u32 - 1 - from_strongest;
        let Some(entry) = self.framed_rule_entry(owner, state, rule, place) else { return false };
        if !entry.0.has_value() {
            return false;
        }
        going.tells.set(change.property.id());
        let priority = state.set().rules[rule as usize].priority;
        if has_ended(&entry.0, &entry.1) || known() != before || !is_in() {
            self.tell(owner, change, Some(Given { entry, priority, state: &**state }));
            return true;
        }
        let _guard = self.evaluate();
        let value = self.add_effective_value_and_raise(owner, change.property, &entry.0, priority);
        if !value.is_settled() && going.met.borrow().is_none() {
            self.end_evaluation_of(owner, change.property, &value);
        }
        true
    }

    /// Each value that follows a resource is told by itself, whatever a handler of another one does: the changes from `next` on, where the way was left.
    #[cfg(feature = "language-binding")]
    fn look_at_rest_found(&self, owner: &FerroObject, going: &Going, edge: &Edge, next: usize, is_found: bool) {
        if is_found {
            let met = going.met.borrow().clone();
            self.look_at_each(owner, edge.changes[next..].iter().map(|change| change.property), met.as_ref());
        }
    }

    /// Makes the presence bits those of the state the element came to by `edge`, which is told already.
    #[cfg(feature = "language-binding")]
    fn has_presence_after(&self, edge: &Edge) {
        let presence = self.style_now().map_or(0, |state| state.presence);
        if edge.untold_old(0) & !presence == 0 {
            self.bloom_mask.set(self.bloom_mask.get() | presence);
        } else {
            self.rebuild_bloom_mask();
        }
    }

    /// `going` is told until the result is dropped.
    fn begin_going<'a>(&'a self, going: &'a Going) -> GoingEnds<'a> {
        going.outer.set(GOING.with(|all| all.replace(going)));
        let was_going = self.flag(FLAG_STYLE_GOING);
        self.set_flag(FLAG_STYLE_GOING, true);
        GoingEnds { store: self, going, was_going, ends_with: None }
    }

    /// The priority of a value that stays when the property is looked at again: a local value, or one that was set over
    /// that of a style.
    fn held(&self, id: u32) -> Option<BindingPriority> {
        if self.find_inline_index(id).is_some() {
            return Some(BindingPriority::LocalValue);
        }
        let rare = self.rare.get()?;
        let values = rare.effective_values.borrow();
        let value = &values[Self::find(&values, id)?].1;
        let stays = value.priority() == BindingPriority::LocalValue || value.is_overriden_current_value();
        stays.then(|| value.priority())
    }

    /// Tells a change. `given`: the strongest setter of the property that is on, where it was asked for this change and has a value.
    #[inline]
    fn tell(&self, owner: &FerroObject, change: &engine::Change, given: Option<Given>) {
        let id = change.property.id();
        if self.has_template_part() && self.is_of_template(id) {
            return self.tell_to_a_part(owner, change, given);
        }
        self.tell_beside_template(owner, change, given);
    }

    /// Tells a change of a property that no list of a template has.
    #[inline]
    fn tell_beside_template(&self, owner: &FerroObject, change: &engine::Change, given: Option<Given>) {
        let id = change.property.id();
        if self.inline_len() > 0 && self.find_inline_index(id).is_some() {
            return;
        }
        if change.is_kept || self.has_rare_effective_value(change.property) {
            self.tell_effective(owner, change, given);
        } else if change.is_other {
            let _guard = self.evaluate();
            owner.raise_property_changed_values(
                change.property,
                Some(change.old_value().as_any()),
                change.new_value().as_any(),
                change.priority(),
                true,
            );
        }
    }

    /// Tells a change of a property that has an effective value, or gets one.
    #[inline(never)]
    fn tell_effective(&self, owner: &FerroObject, change: &engine::Change, given: Option<Given>) {
        let known = self.get_rare_effective_value(change.property).or_else(|| change.old.as_ref().map(|old| self.keep_winner(owner, old)));
        if !self.tell_kept(owner, change, known.as_ref(), given) {
            self.reevaluate_effective_value(owner, change.property, known, None, false);
        }
    }

    /// Tells a change of a property that the list of the template has.
    #[inline(never)]
    fn tell_to_a_part(&self, owner: &FerroObject, change: &engine::Change, mut given: Option<Given>) {
        if !self.tell_over_template(owner, change, &mut given) {
            self.tell_beside_template(owner, change, given);
        }
    }

    /// The strongest rule that is on in `state` and gives the property a value, where that is stronger than a template.
    fn rule_over_template(state: &StyleState, id: u32) -> Option<(u32, u32, BindingPriority)> {
        let (rule, place) = state.on_for(id).next()?;
        let priority = state.set().rules[rule as usize].priority;
        (priority < BindingPriority::Template).then_some((rule, place, priority))
    }

    /// Tells a change of a property that the list of the template has a value for: a rule that is stronger stands over that value from now on, another one than
    /// before, or none any more. Whether it was told. Where it takes what only an entry has, the list is written out, and the change is told as to an element
    /// with frames.
    fn tell_over_template(&self, owner: &FerroObject, change: &engine::Change, given: &mut Option<Given>) -> bool {
        let property = change.property;
        let id = property.id();
        let state = self.rare.state();
        let rule = state.as_ref().and_then(|state| Some((state, Self::rule_over_template(state, id)?)));
        let is_local = self.inline_len() > 0 && self.find_inline_index(id).is_some();
        // The setter that has an entry for each element is asked first: that runs code that may change the element.
        let entry = match &rule {
            Some((state, (rule, place, _))) if !is_local && (change.is_kept || self.has_rare_value_for(id)) => {
                let known = given.take().filter(|given| std::ptr::eq(given.state, &***state)).map(|given| given.entry);
                known.or_else(|| self.framed_rule_entry(owner, state, *rule, *place)).filter(|(entry, _)| entry.has_value())
            }
            _ => None,
        };
        let is_in = || match (&state, self.style_now()) {
            (Some(state), Some(now)) => std::ptr::eq(now, &**state),
            (None, None) => true,
            _ => false,
        };
        let Some(GivenByTemplate { index, value, is_covered }) = self.given_by_template(id) else { return false };
        let known = self.get_rare_effective_value(property);
        // The value a rule gave until now, which no effective value holds.
        let old = change.old.as_ref().filter(|_| is_covered && known.is_none());
        let as_entries = || {
            old.iter().for_each(|old| { self.keep_winner(owner, old); });
            self.write_out_template(owner);
            false
        };
        let Some(value) = value.filter(|_| is_in()) else { return as_entries() };
        // Something else has a say too: a local value, an animation, or a value that was set over the one there is.
        if let Some(known) = known.as_ref().filter(|known| known.priority() != known.base_priority() || known.priority() == BindingPriority::LocalValue || known.changes_by_a_look()) {
            if !self.cover_template(index, rule.is_some()) {
                return as_entries();
            }
            if known.base_priority() != BindingPriority::LocalValue && !self.tell_base_of_a_part(owner, property, known, rule.map(|(_, (.., priority))| priority), entry, &value) {
                self.reevaluate_effective_value(owner, property, Some(known.clone()), None, false);
            }
            return true;
        }
        let raise = |old: &dyn crate::AnyValue, new: &dyn crate::AnyValue, priority| {
            if !old.value_eq(new) {
                let _guard = self.evaluate();
                owner.raise_property_changed_values(property, Some(old.as_any()), new.as_any(), priority, true);
            }
        };
        let Some((_, (.., priority))) = rule else {
            if !is_covered {
                // A weaker rule.
                return true;
            }
            if is_local {
                self.cover_template(index, false);
                return true;
            }
            match (known, old) {
                (Some(known), _) => {
                    self.cover_template(index, false);
                    known.begin_reevaluation(false, false);
                    known.unsubscribe_if_necessary();
                    let old = known.boxed_value();
                    self.rare.get().into_iter().for_each(|rare| { self.remove_rare_effective_value(owner, property, rare); });
                    raise(&*old, &*value, BindingPriority::Template);
                }
                (None, Some(old)) => {
                    self.cover_template(index, false);
                    raise(&*old.value, &*value, BindingPriority::Template);
                }
                _ => return as_entries(),
            }
            return true;
        };
        if is_local {
            return self.cover_template(index, true) || as_entries();
        }
        if !change.is_kept && known.is_none() {
            let Some(new) = change.new.as_ref().filter(|_| is_covered == old.is_some()) else { return as_entries() };
            if !self.cover_template(index, true) {
                return as_entries();
            }
            raise(old.map_or(&*value, |old| &*old.value), &*new.value, priority);
            return true;
        }
        let Some(entry) = entry else { return as_entries() };
        if !self.cover_template(index, true) {
            return as_entries();
        }
        let known = known.unwrap_or_else(|| match old {
            Some(old) => self.keep_winner(owner, old),
            None => self.keep_template_value(owner, property, &value),
        });
        self.tell_given(owner, property, Some(&known), priority, || Some(entry))
    }

    /// Tells what gives a property its value under the animation that goes on over it, where the list of the template has a value for it: the rule with the priority
    /// `rule`, whose setter is `entry`, or the list. Whether it was told.
    fn tell_base_of_a_part(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        known: &EffectiveValueRef,
        rule: Option<BindingPriority>,
        entry: Option<Framed>,
        value: &BoxedValue,
    ) -> bool {
        if known.priority() != BindingPriority::Animation {
            return false;
        }
        match (rule, entry) {
            (Some(priority), Some(entry)) => self.tell_given(owner, property, Some(known), priority, || Some(entry)),
            (None, _) if known.begin_base() => {
                let _guard = self.evaluate();
                known.take_from_list(owner, value);
                true
            }
            _ => false,
        }
    }

    /// Tells a change of a property with an effective value that is a part of a look at all: the setter at its place gives
    /// the value, and weaker ones are not asked before their turn. Whether it was told.
    fn tell_kept(&self, owner: &FerroObject, change: &engine::Change, known: Option<&EffectiveValueRef>, given: Option<Given>) -> bool {
        // What the setter runs when it is asked may give the element another state, or a frame.
        let is_given = |given: &Given| (!self.has_frames() || has_ended(&given.entry.0, &given.entry.1)) && self.style_now().is_some_and(|state| std::ptr::eq(state, given.state));
        if let Some(given) = given.filter(is_given) {
            return self.tell_given(owner, change.property, known, given.priority, || Some(given.entry));
        }
        let state = self.rare.state();
        let id = change.property.id();
        // A frame that gives the property too (the binding of a template to a part of it) has a rank of its own among
        // the rules: where it is weaker than the rule that gives the value, the change is told as without it; where it
        // is stronger, or no rule gives the property any more, the frame gives the value. Several frames, or one of the
        // rank of the rule, are left to a look at the property. An animation that goes on stands over them, and what is told
        // is the value under it. Frames that do not give the property have no say in its look.
        if self.has_frames() && self.frames_give(change.property) {
            let is_animated = known.is_some_and(|known| known.priority() == BindingPriority::Animation);
            let Some(giver) = self.single_frame_giver(change.property, is_animated) else { return false };
            if let Some((frame, given)) = giver {
                let at = frame.base().frame_priority();
                let rank = state.as_ref().and_then(|state| state.on_for(id).next().map(|(rule, _)| state.set().rules[rule as usize].rank));
                match rank {
                    Some(rank) if at > rank => {}
                    Some(rank) if at == rank => return false,
                    _ => return self.tell_frame_value(owner, change.property, known, &frame, &given),
                }
            }
        }
        // Also where the last rules of the element went, and it has no state any more.
        let on = state.as_ref().and_then(|state| state.on_for(id).next());
        let (Some(state), Some((rule, place))) = (state, on) else { return self.tell_lost_value(owner, change.property, known) };
        // A change with a place of a rule is told there only while that rule gives the value. One told where it stands takes
        // the strongest rule that is on, as a look at the property does.
        if change.place != Place::Here && Place::of(&state, rule, place) != change.place {
            return false;
        }
        let priority = state.set().rules[rule as usize].priority;
        self.tell_given(owner, change.property, known, priority, || self.framed_rule_entry(owner, &state, rule, place))
    }

    /// The value is asked anew, as at the beginning of a look: under an animation that goes on, what gives the value there. Whether it can be told without one.
    fn begin_telling(known: &EffectiveValueRef) -> bool {
        if known.priority() <= BindingPriority::Animation {
            return known.begin_base();
        }
        known.begin_reevaluation(false, false);
        true
    }

    /// Tells the value of `entry`, the strongest setter of the property that is on, where it has one and may give it. Whether it was told.
    fn tell_given(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        known: Option<&EffectiveValueRef>,
        priority: BindingPriority,
        entry: impl FnOnce() -> Option<Framed>,
    ) -> bool {
        let _guard = self.evaluate();
        if known.is_some_and(|known| !Self::begin_telling(known)) {
            return false;
        }
        // What is not asked is not made: an entry listens from then on.
        if !Self::may_give(priority, known.map(|known| &**known)) {
            return false;
        }
        let Some((entry, frame)) = entry() else { return false };
        if !Self::has_higher_priority(&entry, priority, known.map(|known| &**known), None) || !entry.has_value() {
            return false;
        }
        match known {
            Some(known) => known.set_and_raise(owner, &entry, priority),
            None => drop(self.add_effective_value_and_raise(owner, property, &entry, priority)),
        }
        // A handler that had the rest told by looks has the values ended by them.
        let is_diverted = self.going().is_some_and(|going| going.met.borrow().is_some());
        let value = self.get_rare_effective_value(property);
        if has_ended(&entry, &frame) {
            // The source gave a value and ended while it was asked: the frame that is gone has the look begin anew.
            self.reevaluate_effective_value(owner, property, value, None, false);
        } else if let Some(value) = value.filter(|_| !is_diverted) {
            self.end_evaluation(owner, property, &value);
        }
        true
    }

    /// Tells that a property has no value any more, where no rule of the state and no frame gives one: a look would begin,
    /// meet nothing and end. Whether it was told.
    fn tell_lost_value(&self, owner: &FerroObject, property: &'static FerroProperty, known: Option<&EffectiveValueRef>) -> bool {
        let Some(known) = known.filter(|_| self.styling_count() == 0) else { return false };
        let _guard = self.evaluate();
        if !Self::begin_telling(known) {
            return false;
        }
        if self.has_frames() {
            // Asking one whether it is on may have run a handler.
            self.end_evaluation_of(owner, property, known);
        } else {
            debug_assert!(self.is_held(property, known), "nothing ran since the value was asked for");
            self.end_evaluation(owner, property, known);
        }
        true
    }

    /// The one active frame of the element that has an entry for `property`, with the entry: `None` where that is left to a look, as several do or an animation
    /// does. Where the property has its value from an animation (`is_animated`), the one that gives what is under it, if there is one.
    fn single_frame_giver(&self, property: &FerroProperty, is_animated: bool) -> Option<Option<(Rc<dyn ValueFrame>, Rc<dyn IValueEntry>)>> {
        let rare = self.rare.get()?;
        let is_under = |frame: &&Rc<dyn ValueFrame>| !(is_animated && frame.base().priority() == BindingPriority::Animation);
        let frames: SmallVec<[Rc<dyn ValueFrame>; 4]> = rare.frames.borrow().iter().filter(|frame| frame.has_say_in(property)).filter(is_under).cloned().collect();
        let frame = match frames.as_slice() {
            [] if is_animated => return Some(None),
            [frame] if frame.base().priority() > BindingPriority::Animation && frame.is_active() => frame,
            _ => return None,
        };
        let (_, entry) = frame.base().entry_place(property)?;
        Some(Some((frame.clone(), entry)))
    }

    /// Tells the value a frame gives a property where no rule that is stronger does: what a look at the property does,
    /// for the one frame that gives it. Whether it was told; nothing is where the value has that entry already.
    fn tell_frame_value(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        known: Option<&EffectiveValueRef>,
        frame: &Rc<dyn ValueFrame>,
        given: &Rc<dyn IValueEntry>,
    ) -> bool {
        let Some(known) = known else { return false };
        if known.is_overriden_current_value() {
            return false;
        }
        let priority = frame.base().priority();
        if known.priority() == priority && known.value_entry().is_some_and(|held| entry_ptr_eq(&held, given)) {
            return true;
        }
        let _guard = self.evaluate();
        if !Self::begin_telling(known) {
            return false;
        }
        if !Self::has_higher_priority(given, priority, Some(&**known), None) || !given.has_value() {
            return false;
        }
        known.set_and_raise(owner, given, priority);
        let is_diverted = self.going().is_some_and(|going| going.met.borrow().is_some());
        if let Some(value) = self.get_rare_effective_value(property).filter(|_| !is_diverted) {
            self.end_evaluation(owner, property, &value);
        }
        true
    }

    /// A value set over that of a setter of a resource stays as long as that setter gives the element what is under it: the entry of the setter in the set the
    /// element comes to is in the place of the one before. Where the rule goes it is nobody's, so that the same rule replaces the value when it comes again,
    /// as one with a new expression does in the reference.
    #[cfg(feature = "language-binding")]
    fn keep_givers(&self, state: Option<&StateRef>, removed: u8) {
        let Some(before) = self.rare.state().filter(|before| self.has_rare_values() && before.set().has_found()) else { return };
        let Some(rare) = self.rare.get() else { return };
        for (_, value) in rare.effective_values.borrow().iter().filter(|(_, value)| value.is_overriden_current_value()) {
            let Some(entry) = value.value_entry() else { continue };
            let Some((rule, place, found)) = before.giver_of(&entry) else { continue };
            let next = state.filter(|_| removed >> rule.type_ as u8 & 1 == 0).and_then(|state| state.gives(rule, place));
            let next = next.map_or_else(|| Rc::new(engine::found::FoundEntry::clone(found)), |(_, next)| next.clone());
            value.give_instead(&entry, next);
        }
    }

    /// `next` gives the element from now on what `entry` gave it: a value set over that one stays as if nothing had changed.
    fn give_instead(&self, entry: &Rc<dyn IValueEntry>, next: Rc<dyn IValueEntry>) {
        if let Some(value) = self.get_rare_effective_value(entry.property()) {
            value.give_instead(entry, next);
        }
    }

    /// Whether an entry the element made for itself is what gives its property the value now, or the one under an animation. The value keeps the entry that was
    /// under one after it ended, also when another one gives the value by then.
    pub(crate) fn is_giving(&self, entry: &Rc<dyn IValueEntry>) -> bool {
        let is_it = |value: &EffectiveValueRef| {
            value.is_given_by(entry) || value.priority() <= BindingPriority::Animation && value.is_base_given_by(entry)
        };
        self.with_rare_effective_value(entry.property(), is_it) == Some(true)
    }

    /// Whether `entry` is of a rule that is off and goes on all the same, to have its value ready ([`OwnEntry::is_kept`]).
    pub(super) fn waits_for_its_rule(&self, entry: &Rc<dyn IValueEntry>) -> bool {
        let Some(rare) = self.rare.get() else { return false };
        let extra = rare.style_extra.borrow();
        let Some(extra) = extra.as_ref() else { return false };
        let of = extra.entries.iter().find(|own| own.is_kept && std::ptr::addr_eq(Rc::as_ptr(&own.entry), Rc::as_ptr(entry)));
        let Some(own) = of else { return false };
        let rule = &extra.set.rules[extra.set.own_entries[own.place as usize].0 as usize];
        // The entries may have the places of the set before still.
        let on = self.rare.state().and_then(|state| Some(is_on(&state.on, state.set().rules.iter().position(|other| Rc::ptr_eq(other, rule))?)));
        on != Some(true)
    }

    /// Whether a look would give the property the value of `entry`: a rule of the state that is on and the strongest of
    /// those with a value has it, and no frame of a style is there.
    pub(super) fn is_given_by_a_look(&self, property: &'static FerroProperty, entry: &Rc<dyn IValueEntry>) -> bool {
        let Some(state) = self.rare.state().filter(|_| !self.has_style_frames() && !self.flag(FLAG_STYLE_GOING)) else { return false };
        for (rule, place) in state.on_for(property.id()) {
            // One that is not made yet is not asked: making it begins a binding.
            let giver = match &state.set().rules[rule as usize].entries[place as usize].kind {
                EntryKind::Shared(given) => Some(given.entry.clone()),
                EntryKind::Own(_) => self.made_rule_entry(&state, rule, place),
            };
            match giver {
                Some(giver) if giver.has_value() => return std::ptr::addr_eq(Rc::as_ptr(&giver), Rc::as_ptr(entry)),
                Some(_) => {}
                None => return false,
            }
        }
        false
    }

    /// Whether a look at a property can change its value though its givers are the same: after `set_current_value`, where
    /// a value is coerced only when that is asked for, and where the expression of a setter was ended.
    #[inline]
    fn has_current_values(&self) -> bool {
        self.has_rare_values()
            && self.rare.get().is_some_and(|rare| {
                let values = rare.effective_values.borrow();
                rare.has_ended() || values.iter().any(|(_, value)| value.changes_by_a_look())
            })
    }

    /// An expression that a setter gave the element was ended by who had it. It tells its value to nobody from then on, but each look at its property
    /// asks it, and finds what it would give now: the element goes from state to state by looks.
    pub(crate) fn note_ended(&self) {
        if let Some(rare) = self.rare.get() {
            rare.set_has_ended(true);
        }
    }

    /// Whether a look at the element changes a value that `edge` does not tell: one that something else gives its property
    /// ([`is_changed_by_a_look`](Self::is_changed_by_a_look)), and any whose expression was ended. A look leaves the others as they are.
    #[inline(never)]
    fn looks_change_current_values(&self, edge: &Edge, to: Option<&StateRef>) -> bool {
        let Some(rare) = self.rare.get() else { return false };
        let values = rare.effective_values.borrow();
        let frames = rare.frames.borrow();
        rare.has_ended()
            || values.iter().any(|(id, value)| {
                value.changes_by_a_look()
                    && (edge.changes.iter().any(|change| change.property.id() == *id) || self.is_changed_by_a_look(value, &frames, to))
            })
    }

    /// Whether a look at the element in the state `to` changes a value that was set by `set_current_value` or took over from one, by the questions the look
    /// asks of each that gives the property a value, a frame or a rule that is on. One set over the value of a template or of a rule stays while that has the
    /// same entry, as it began over it; one that took over stays where a look finds the entry it has. Of an entry that was not asked yet the answer is yes.
    fn is_changed_by_a_look(&self, value: &EffectiveValueRef, frames: &[Rc<dyn ValueFrame>], to: Option<&StateRef>) -> bool {
        let property = value.property();
        let Some(is_begun_anew) = value.is_begun_anew_by_a_look() else { return true };
        let mut has_its_own = false;
        let mut is_replaced = |priority: BindingPriority, entry: Option<Rc<dyn IValueEntry>>| {
            let is_its_own = entry.as_ref().is_some_and(|entry| value.is_given_by(entry));
            has_its_own |= is_its_own;
            match &entry {
                _ if is_begun_anew => !is_its_own && priority <= value.priority(),
                Some(entry) => Self::has_higher_priority(entry, priority, Some(&**value), None),
                None => Self::may_give(priority, Some(&**value)),
            }
        };
        let by_frames = frames.iter().any(|frame| frame.has_say_in(property) && is_replaced(frame.base().priority(), frame.base().find_entry(property)));
        let mut by_rules = || {
            to.is_some_and(|to| {
                to.on_for(property.id()).any(|(rule, place)| {
                    let of = &to.set().rules[rule as usize];
                    let entry = match &of.entries[place as usize].kind {
                        EntryKind::Shared(given) => Some(given.entry.clone()),
                        EntryKind::Own(_) => self.made_rule_entry(to, rule, place),
                    };
                    is_replaced(of.priority, entry)
                })
            })
        };
        if by_frames || by_rules() {
            return true;
        }
        let of_list = if self.is_listed(property) { self.given_by_template(property.id()).and_then(|given| given.value) } else { None };
        let is_its_own = of_list.is_some() && value.is_of_list();
        let list_may_give = || if is_begun_anew { BindingPriority::Template <= value.priority() } else { Self::may_give(BindingPriority::Template, Some(&**value)) };
        let by_list = of_list.is_some() && !is_its_own && list_may_give();
        by_list || is_begun_anew && !has_its_own && !is_its_own
    }

    /// Goes to another state as an element with a frame for each style does: with an effective value for each property,
    /// and a look for each rule that turns. This is the way of an element that has styles with frames too, or values
    /// that a look has an effect on.
    fn go_by_looks(&self, owner: &FerroObject, from: Option<StateRef>, to: Option<StateRef>, turned: bool) {
        self.keep_style_winners(owner);
        #[cfg(feature = "language-binding")]
        let to = self.reached(from.as_ref(), to, turned, None, true);
        self.rare.set_state(to.clone());
        self.bump_frame_generation();
        self.advance_value_generation();
        let Some(to) = to else {
            self.rebuild_bloom_mask();
            return self.reevaluate_effective_values(owner, None);
        };
        // The values of the state are not told yet: until then they are not read from it.
        let going = Going::new(self, Rc::new(Edge::untold(&to)), None, false);
        let _end = self.begin_going(&going);
        self.rebuild_bloom_mask();
        let met = Met::all(&to);
        match from.clone().filter(|_| turned) {
            Some(from) => {
                *met.told.borrow_mut() = from.on.clone();
                *met.seen.borrow_mut() = from.on.clone();
                let met = Rc::new(met);
                *going.met.borrow_mut() = Some(met.clone());
                #[cfg(feature = "language-binding")]
                self.look_at_found(owner, &from, &to, &met);
                self.react(owner, &met, None);
            }
            None => {
                // Rules that are new are met by the look.
                for rule in 0..to.set().rules.len() {
                    if !from_rules(&from, &to.set().rules[rule]) {
                        met.is_new(rule);
                    }
                }
                let met = Rc::new(met);
                *going.met.borrow_mut() = Some(met.clone());
                self.look_at_every(owner, None, &met);
            }
        }
    }

    /// Makes every value of the state an effective value.
    pub(super) fn keep_style_winners(&self, owner: &FerroObject) {
        self.write_out_template(owner);
        let state = self.rare.state();
        let mut winners: Vec<Winner> = state.as_ref().map_or(Vec::new(), |state| state.winners().cloned().collect());
        if self.flag(FLAG_STYLE_GOING) {
            if let Some(going) = self.going() {
                let edge = going.edge();
                let untold = edge.changes.get(going.told.get()..).unwrap_or_default();
                winners.retain(|winner| !untold.iter().any(|change| change.property.id() == winner.property.id()));
                winners.extend(untold.iter().filter_map(|change| change.old.clone()));
            }
        }
        for winner in winners {
            let id = winner.property.id();
            if self.find_inline_index(id).is_none() && !self.has_rare_value_for(id) {
                self.keep_winner(owner, &winner);
            }
        }
    }

    // --- evaluation over frames and rules ---------------------------------------------------------------------------

    /// What can give the property a value, or (`None`) any value, weakest first.
    fn givers(&self, property: Option<&FerroProperty>, with_off: bool) -> SmallVec<[(FramePriority, Giver); 8]> {
        // Kept beside the store, without a heap block for the few frames an element has.
        let frames: SmallVec<[Rc<dyn ValueFrame>; 4]> = self.rare.get().map_or_else(SmallVec::new, |rare| rare.frames.borrow().iter().cloned().collect());
        let mut frames = frames.into_iter().peekable();
        let mut all = SmallVec::new();
        if let Some(state) = self.rare.state() {
            let set = state.set();
            let mut rule = |index: u32, place: u32| {
                let rank = set.rules[index as usize].rank;
                while let Some(frame) = frames.next_if(|frame| {
                    let of = frame.base().frame_priority();
                    of > rank || of == rank && !frame.base().is_after_styles()
                }) {
                    all.push((frame.base().frame_priority(), Giver::Frame(frame)));
                }
                if with_off || is_on(&state.on, index as usize) {
                    all.push((rank, Giver::Rule(index, place)));
                }
            };
            match property {
                Some(property) => set.of_property(property.id()).iter().for_each(|(_, index, place)| rule(*index, *place)),
                None => (0..set.rules.len() as u32).for_each(|index| rule(index, 0)),
            }
        }
        all.extend(frames.map(|frame| (frame.base().frame_priority(), Giver::Frame(frame))));
        if property.is_some_and(|property| self.is_listed(property)) {
            // The list is older than the styles, as the frame for the same values is.
            let at = FramePriority::new(BindingPriority::Template, FrameType::Style);
            all.insert(all.partition_point(|(rank, _)| *rank > at), (at, Giver::List));
        }
        all
    }

    /// What gives `property` its value once the local value in a slot is gone, where that is a plain setter of the state and nothing
    /// has to be looked at: the element has the value then as if the local one had never been there. No answer for a property that
    /// inherits, whose holders are counted, while the styles of the element change, and where a frame gives the property too.
    #[inline(never)]
    pub(super) fn style_under_local(&self, property: &'static FerroProperty) -> Option<(Rc<dyn IValueEntry>, crate::data::BindingPriority)> {
        if property.inherits() || self.styling_count() != 0 || self.flag(FLAG_STYLE_GOING) || self.has_frames() && self.frames_give(property) {
            return None;
        }
        if let Some(value) = self.template_value(property.id()) {
            return Some((Rc::new(crate::property_store::FixedValueEntry { property, value }), BindingPriority::Template));
        }
        #[cfg(feature = "language-binding")]
        if let Some((rule, place)) = self.style_now().filter(|state| state.set().has_found()).and_then(|state| state.on_for(property.id()).next()) {
            self.gives(rule, place);
        }
        self.with_style_winner(property.id(), |winner| (winner.entry.clone(), winner.priority))
    }

    /// The entry the shared state of the element gives `property`, where no effective value of the element holds it.
    pub(crate) fn state_winner_entry(&self, property: &FerroProperty) -> Option<Rc<dyn IValueEntry>> {
        self.with_style_winner(property.id(), |winner| winner.entry.clone())
    }

    /// Where what the state of the element gives `property` is.
    #[cfg(test)]
    pub(crate) fn state_winner_place(&self, property: &FerroProperty) -> Option<*const ()> {
        self.with_style_winner(property.id(), |winner| std::ptr::from_ref(winner).cast())
    }

    pub(super) fn all_givers(&self) -> SmallVec<[(FramePriority, Giver); 8]> {
        self.givers(None, true)
    }

    /// What gives `property` a value, the strongest first, as the trace of a value reads it: the frames that have an
    /// entry for it and the rules of the state, on or off. It begins no binding and asks no activator.
    pub(crate) fn value_givers(&self, owner: &FerroObject, property: &'static FerroProperty) -> Vec<ValueGiver> {
        self.write_out_template(owner);
        let state = self.rare.state();
        let mut all = Vec::new();
        for (_, giver) in self.givers(Some(property), true).into_iter().rev() {
            match giver {
                Giver::Frame(frame) => {
                    let Some(entry) = frame.base().find_entry(property) else { continue };
                    let style = frame.as_any().downcast_ref::<crate::styling::StyleInstance>();
                    let is_active = style.is_none_or(|style| !crate::styling::IStyleInstance::has_activator(style) || crate::styling::IStyleInstance::is_active(style));
                    let source = style.and_then(crate::styling::IStyleInstance::source);
                    all.push(ValueGiver { priority: frame.base().priority(), entry, source, is_active });
                }
                Giver::Rule(rule, place) => {
                    let Some(state) = state.as_ref() else { continue };
                    let Some(entry) = self.rule_entry(owner, state, rule, place) else { continue };
                    let of = &state.set().rules[rule as usize];
                    all.push(ValueGiver { priority: of.priority, entry, source: of.style.upgrade(), is_active: is_on(&state.on, rule as usize) });
                }
                Giver::List => {}
            }
        }
        all
    }

    /// A rule of the state as the developer tools read a frame.
    pub(super) fn rule_diagnostic(&self, rule: u32) -> Option<crate::diagnostics::StyleRuleDiagnostic> {
        let state = self.rare.state()?;
        let of = &state.set().rules[rule as usize];
        Some(crate::diagnostics::StyleRuleDiagnostic::new(of.style.upgrade()?, of.priority, is_on(&state.on, rule as usize)))
    }

    /// The expression that gives the property its value, from a frame or a rule, where no local binding does. `is_kept`: who asks for it keeps it.
    pub(super) fn style_expression(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        has_local: bool,
        is_kept: bool,
    ) -> Option<Option<Rc<dyn BindingExpressionBase>>> {
        let state = self.rare.state()?;
        for (rank, giver) in self.givers(Some(property), false).into_iter().rev() {
            if rank.to_binding_priority() > BindingPriority::LocalValue && has_local {
                return None;
            }
            match giver {
                Giver::Frame(frame) => {
                    if let (Some(entry), _) = frame.try_get_entry_if_active(property) {
                        return Some(entry.as_binding_expression());
                    }
                }
                Giver::Rule(rule, place) => {
                    let entry = self.rule_entry(owner, &state, rule, place);
                    let expression = entry.and_then(|entry| entry.as_binding_expression());
                    return Some(expression.or_else(|| self.expression_of_resource(owner, state, rule, place, is_kept)));
                }
                Giver::List => {}
            }
        }
        None
    }

    /// The expression of a setter that follows a resource. The element has the resource itself and no expression for it (`resource_entry`,
    /// `engine::found`), but for a setter whose expression somebody asks for and keeps: that one follows the resource with it from now on, as who
    /// has an expression may update or end it. Who only reads what it is gets one that was not started, and the element shares what it finds as before.
    fn expression_of_resource(&self, owner: &FerroObject, state: StateRef, rule: u32, place: u32, is_kept: bool) -> Option<Rc<dyn BindingExpressionBase>> {
        let of = state.set().rules[rule as usize].clone();
        let entry = &of.entries[place as usize];
        let made = SetterBindingEntry::new(owner, entry.property, entry.resource()?, of.priority);
        if !is_kept {
            return made.as_binding_expression();
        }
        #[cfg(feature = "language-binding")]
        let state = self.keep_found_alone(owner, state);
        let own = state.set().own_entry(rule, place)?;
        let before = self.rule_entry(owner, &state, rule, place)?;
        if self.is_giving(&before) {
            // It listens from when it is asked for a value.
            made.has_value();
            self.give_instead(&before, made.clone());
        }
        self.keep_entry(&state, OwnEntry { place: own as u32, is_resource: false, is_kept: false, entry: made.clone(), frame: None });
        made.as_binding_expression()
    }

    /// Whether the element keeps what its setters find by itself though it could share it (`keep_found_alone`).
    #[cfg(feature = "language-binding")]
    fn keeps_found_alone(&self) -> bool {
        if !self.style_now().is_some_and(|state| state.set().is_alone()) {
            return false;
        }
        let Some(rare) = self.rare.get() else { return false };
        let extra = rare.style_extra.borrow();
        extra.as_ref().and_then(|extra| extra.runs.as_ref()).is_some_and(|runs| runs.keeps_found)
    }

    /// Has the element keep by itself what it shared with others, the values its setters found, as long as it has rules: something happened to one of them at
    /// this element alone. Each goes on giving the same, and nothing is told.
    #[cfg(feature = "language-binding")]
    fn keep_found_alone(&self, owner: &FerroObject, state: StateRef) -> StateRef {
        if state.set().is_alone() {
            self.stay_alone(&state);
            return state;
        }
        // On its way to another state it goes on by looks, with what it knows of its rules.
        let going = self.going().filter(|_| self.flag(FLAG_STYLE_GOING)).map(|going| {
            let met = going.met.borrow().clone();
            (going, going.frames.get() == self.change_of_frames(), met.or_else(|| self.divert(owner, going)))
        });
        let next = engine::found::alone_state(&state);
        // What the state gave alone, for a property that some setter gives a resource, has an effective value from now on. On the way to another state what
        // was told has one, and the rest is told when a look comes to it.
        for winner in state.winners().filter(|winner| going.is_none() && next.set().is_kept(winner.property.id())) {
            let id = winner.property.id();
            let is_hidden = self.find_inline_index(id).is_some() || winner.priority > BindingPriority::Template && self.is_under_template(id);
            if !is_hidden && self.get_rare_effective_value(winner.property).is_none() {
                self.keep_winner(owner, winner);
            }
        }
        let next = self.with_found(owner, next, 0, &[]);
        self.stay_alone(&next);
        self.rare.set_state(Some(next.clone()));
        self.bump_frame_generation();
        self.advance_value_generation();
        if let Some((going, is_same, met)) = going {
            going.by_looks(Some(&next), met.map(|met| Rc::new(met.carried(&next))));
            if is_same {
                going.frames.set(self.change_of_frames());
            }
        }
        self.rebuild_bloom_mask();
        next
    }

    /// A value is set over the one there is, of the priority `over` (`set_current_value`). Over that of a style or a frame, a look may give the property the
    /// value of a weaker setter, and where that follows a resource it is heard then, as an expression listens while it gives the value. So an element
    /// whose rules have such a setter for the property, on or off, keeps what its setters find by itself from now on, and one that gets such rules later
    /// does it then ([`has_set_over`](Self::has_set_over)).
    #[cfg(feature = "language-binding")]
    pub(super) fn is_set_over(&self, owner: &FerroObject, property: &FerroProperty, over: BindingPriority) {
        // Nothing weaker takes over from a local value, nor from one that nothing gives.
        if over <= BindingPriority::LocalValue || over >= BindingPriority::Inherited {
            return;
        }
        self.rare().set_has_set_over(true);
        if let Some(state) = self.rare.state().filter(|state| state.set().may_find(property.id())) {
            self.keep_found_alone(owner, state);
        }
    }

    /// Whether the element has a value that was set over the one of a style or a frame, for a property that a setter of `set` gives a resource.
    #[cfg(feature = "language-binding")]
    fn has_set_over(&self, set: &StyleSet) -> bool {
        self.rare.get().filter(|rare| rare.has_set_over()).is_some_and(|rare| {
            rare.effective_values.borrow().iter().any(|(id, value)| value.is_overriden_current_value() && set.may_find(*id))
        })
    }

    #[cfg(feature = "language-binding")]
    fn stay_alone(&self, state: &StateRef) {
        self.fit_entries(state);
        let mut extra = self.rare().style_extra.borrow_mut();
        let extra = extra.get_or_insert_with(|| StyleExtra::of(state.set_rc()));
        extra.runs.get_or_insert_with(Box::default).keeps_found = true;
    }

    /// `reevaluate_effective_value` for an element with a state.
    pub(super) fn reevaluate_one_with_style(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        current: Option<EffectiveValueRef>,
        changed_value_entry: Option<&Rc<dyn IValueEntry>>,
        ignore_local_value: bool,
    ) {
        let met = self.going().and_then(|going| going.met.borrow().clone()).filter(|_| self.flag(FLAG_STYLE_GOING));
        self.look_at_one(owner, property, current, changed_value_entry, ignore_local_value, met.as_ref());
    }

    /// `met`: what the element knows of its rules, when it is on its way. Meeting one with several setters that turned
    /// since the last look has every property looked at.
    fn look_at_one(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        mut current: Option<EffectiveValueRef>,
        changed_value_entry: Option<&Rc<dyn IValueEntry>>,
        ignore_local_value: bool,
        met: Option<&Rc<Met>>,
    ) {
        'restart: loop {
            let generation = self.change_of_frames();
            crate::perf_count!(SingleValueReevaluations);
            if let Some(current) = &current {
                current.begin_reevaluation(ignore_local_value, changed_value_entry.is_some());
            }
            if !self.has_style() && !self.is_listed(property) {
                return self.reevaluate_effective_value(owner, property, current, changed_value_entry, ignore_local_value);
            }
            for (rank, giver) in self.givers(Some(property), met.is_some()).into_iter().rev() {
                let priority = rank.to_binding_priority();
                if let Some(current) = &current {
                    if current.priority() < priority && current.base_priority() < priority {
                        break;
                    }
                }
                #[cfg(feature = "language-binding")]
                let by_rule = if let Giver::Rule(rule, place) = &giver { Some((*rule, *place)) } else { None };
                let entry = match giver {
                    Giver::Frame(frame) => {
                        let (entry, active_changed) = frame.try_get_entry_if_active(property);
                        if active_changed && frame.base().entry_count() > 1 {
                            self.reevaluate_effective_values(owner, changed_value_entry);
                            return;
                        }
                        entry
                    }
                    Giver::List => {
                        let Some(given) = self.given_by_template(property.id()) else {
                            // A handler of a value before had the list written out.
                            current = self.get_rare_effective_value(property);
                            continue 'restart;
                        };
                        let takes = |value: &EffectiveValueRef| Self::may_give(priority, Some(&**value)) && !(value.is_overriden_current_value() && value.is_of_list());
                        if let Some(value) = given.value.filter(|_| current.as_ref().is_none_or(takes)) {
                            current.get_or_insert_with(|| self.create_and_add_effective_value(owner, property)).take_from_list(owner, &value);
                        }
                        None
                    }
                    Giver::Rule(rule, place) => {
                        // As it is now: a handler of a value before may have turned it.
                        let Some(state) = self.rare.state() else { continue 'restart };
                        let is_now = is_on(&state.on, rule as usize);
                        if let Some(met) = met.filter(|met| met.is_for(state.set())) {
                            if met.meet(rule as usize, is_now) && met.set.rules[rule as usize].entries.len() > 1 {
                                return self.look_at_every(owner, changed_value_entry, met);
                            }
                        }
                        if is_now && Self::may_give(priority, current.as_deref()) { self.rule_entry(owner, &state, rule, place) } else { None }
                    }
                };
                if let Some(entry) = entry {
                    if Self::has_higher_priority(&entry, priority, current.as_deref(), changed_value_entry) && entry.has_value() {
                        #[cfg(feature = "language-binding")]
                        if let Some((rule, place)) = by_rule {
                            self.gives(rule, place);
                        }
                        match &current {
                            Some(current) => current.set_and_raise(owner, &entry, priority),
                            None => current = Some(self.add_effective_value_and_raise(owner, property, &entry, priority)),
                        }
                    }
                }
                if generation != self.change_of_frames() {
                    current = self.get_rare_effective_value(property);
                    continue 'restart;
                }
            }
            if let Some(current) = &current {
                self.end_evaluation_of(owner, property, current);
            }
            return;
        }
    }

    fn end_evaluation_of(&self, owner: &FerroObject, property: &'static FerroProperty, value: &EffectiveValueRef) {
        // Deviation (DEVIATIONS.md, Styling): a handler may have ended this value and begun another one, which stays.
        if self.is_held(property, value) {
            self.end_evaluation(owner, property, value);
        }
    }

    /// [`end_evaluation_of`](Self::end_evaluation_of) the value that the property has.
    fn end_evaluation(&self, owner: &FerroObject, property: &'static FerroProperty, value: &EffectiveValueRef) {
        value.finish_reevaluation(owner);
        if value.can_remove() {
            if value.base_priority() == BindingPriority::Unset {
                self.advance_value_generation();
                if let Some(rare) = self.rare.get() {
                    self.remove_rare_effective_value(owner, property, rare);
                }
                value.dispose_and_raise_unset(owner);
            } else {
                value.remove_animation(owner);
            }
        }
        value.unsubscribe_if_necessary();
    }

    /// `reevaluate_effective_values` for an element with a state: every value becomes an effective value first.
    pub(super) fn reevaluate_all_with_style(&self, owner: &FerroObject, changed_value_entry: Option<&Rc<dyn IValueEntry>>) {
        self.keep_style_winners(owner);
        let Some(state) = self.rare.state() else { return };
        let on_the_way = self.going().filter(|_| self.flag(FLAG_STYLE_GOING));
        let met = on_the_way.as_ref().and_then(|going| going.met.borrow().clone());
        let met = met.filter(|met| met.is_for(state.set())).unwrap_or_else(|| Rc::new(Met::all(&state)));
        if let Some(going) = on_the_way {
            going.by_looks(Some(&state), Some(met.clone()));
        }
        self.look_at_every(owner, changed_value_entry, &met);
    }

    /// Looks at every property.
    fn look_at_every(&self, owner: &FerroObject, changed_value_entry: Option<&Rc<dyn IValueEntry>>, met: &Rc<Met>) {
        let _guard = self.evaluate();
        let Some(rare) = self.rare.get() else { return self.look_at_the_rest(owner, changed_value_entry, None, met) };
        for (_, value) in rare.effective_values.borrow().iter() {
            value.begin_reevaluation(false, changed_value_entry.is_some());
        }
        self.look_at_the_rest(owner, changed_value_entry, None, met);
    }

    /// The rest of a look at every property, behind `after`, for an element whose values are effective values. Whether
    /// a rule is on is asked when the look comes to it.
    fn look_at_the_rest(
        &self,
        owner: &FerroObject,
        changed_value_entry: Option<&Rc<dyn IValueEntry>>,
        after: Option<Place>,
        met: &Rc<Met>,
    ) {
        crate::perf_count!(FullValueReevaluations);
        if self.has_unasked() {
            self.rare().set_has_unasked(false);
        }
        let generation = self.change_of_frames();
        for (rank, giver) in self.givers(None, true).into_iter().rev() {
            let priority = rank.to_binding_priority();
            let state = self.rare.state();
            let is_same = generation == self.change_of_frames();
            if state.is_none() && !is_same {
                break;
            }
            if !is_same || state.as_ref().is_some_and(|state| !met.is_for(state.set())) {
                // Frames came or went, and the look at all that this caused is done.
                return self.reevaluate_all_with_style(owner, changed_value_entry);
            }
            let count = match &giver {
                Giver::Frame(frame) if !frame.is_active() => continue,
                // Also after a property that lost its value: a value that waits for the look may have its value from a frame,
                // as one that code gave at the priority of a style. Values that do not wait keep theirs (`has_higher_priority`).
                Giver::Frame(frame) => frame.base().entry_count(),
                // Written out before a look at every property.
                Giver::List => continue,
                Giver::Rule(rule, _) => {
                    let Some(state) = &state else { break };
                    if after.is_some_and(|after| Place::of(state, *rule, u32::MAX) < after) {
                        continue;
                    }
                    let is_now = is_on(&state.on, *rule as usize);
                    met.meet(*rule as usize, is_now);
                    if !is_now {
                        continue;
                    }
                    state.set().rules[*rule as usize].entries.len()
                }
            };
            for place in 0..count {
                let property = match (&giver, &state) {
                    (Giver::Frame(frame), _) if place >= frame.base().entry_count() => break,
                    (Giver::Frame(frame), _) => frame.base().get_entry(place).property(),
                    (Giver::Rule(rule, _), Some(state)) if after.is_some_and(|after| Place::of(state, *rule, place as u32) <= after) => continue,
                    (Giver::Rule(rule, _), Some(state)) => state.set().rules[*rule as usize].entries[place].property,
                    (Giver::Rule(..), None) | (Giver::List, _) => break,
                };
                let effective = if self.inline_len() > 0 && self.find_inline_index(property.id()).is_some() {
                    if priority > BindingPriority::LocalValue {
                        continue;
                    }
                    self.promote_inline_slot(owner, property)
                } else {
                    self.get_rare_effective_value(property)
                };
                let entry = match &giver {
                    Giver::Frame(frame) => Some(frame.base().get_entry(place)),
                    Giver::Rule(..) if !Self::may_give(priority, effective.as_deref()) => None,
                    Giver::Rule(rule, _) => state.as_ref().and_then(|state| self.rule_entry(owner, state, *rule, place as u32)),
                    Giver::List => None,
                };
                let Some(entry) = entry else { continue };
                if !Self::has_higher_priority(&entry, priority, effective.as_deref(), changed_value_entry) || !entry.has_value() {
                    continue;
                }
                #[cfg(feature = "language-binding")]
                if let Giver::Rule(rule, _) = &giver {
                    self.gives(*rule, place as u32);
                }
                match effective {
                    Some(effective) => effective.set_and_raise(owner, &entry, priority),
                    None => drop(self.add_effective_value_and_raise(owner, property, &entry, priority)),
                }
                if generation != self.change_of_frames() {
                    return self.reevaluate_all_with_style(owner, changed_value_entry);
                }
                // Deviation (DEVIATIONS.md, Styling): a handler of this value may have turned the style off, which then
                // gives no more values.
                let is_off = match &giver {
                    Giver::Frame(frame) => !frame.is_active(),
                    Giver::Rule(rule, _) => !self.style_now().is_some_and(|state| is_on(&state.on, *rule as usize)),
                    Giver::List => false,
                };
                if is_off {
                    break;
                }
            }
        }
        let values: Vec<EffectiveValueRef> =
            self.rare.get().map_or(Vec::new(), |rare| rare.effective_values.borrow().iter().map(|(_, value)| value.clone()).collect());
        for value in values.iter().rev() {
            self.end_evaluation_of(owner, value.property(), value);
        }
    }

    /// Moves when a frame comes or goes, and when the set of the element changes: not when a rule turns.
    fn change_of_frames(&self) -> (u32, *const StyleSet) {
        (self.rare.get().map_or(0, |rare| rare.frames_changed.get()), self.style_now().map_or(std::ptr::null(), |state| state.set().layout()))
    }
}

#[cfg(any(test, feature = "testing"))]
crate::ferro_thread_local! {
    static GOING_BY: [Cell<u32>; 5] = const { [const { Cell::new(0) }; 5] };
}

#[cfg(any(test, feature = "testing"))]
crate::ferro_thread_local! {
    static TURNS: Cell<u32> = const { Cell::new(0) };
    static BEGINNINGS: Cell<u32> = const { Cell::new(0) };
    static ACTIVATORS_ASKED: Cell<u32> = const { Cell::new(0) };
    static ENDINGS: Cell<u32> = const { Cell::new(0) };
}

#[cfg(test)]
crate::ferro_thread_local! {
    static ENTRIES_LENT: Cell<u32> = const { Cell::new(0) };
}

/// How often the entries that an element made for setters were lent; the count begins anew.
#[cfg(test)]
pub(crate) fn take_entries_lent() -> u32 {
    ENTRIES_LENT.with(|lent| lent.replace(0))
}

/// How often an element got the rules of a set another one had, in one step; the count begins anew.
#[cfg(test)]
pub(crate) fn take_beginnings() -> u32 {
    BEGINNINGS.with(|beginnings| beginnings.replace(0))
}

/// How often an activator was asked what it says; the count begins anew.
#[cfg(test)]
pub(crate) fn take_activators_asked() -> u32 {
    ACTIVATORS_ASKED.with(|asked| asked.replace(0))
}

/// How often the rules of a kind were taken off an element in one step; the count begins anew.
#[cfg(test)]
pub(crate) fn take_endings() -> u32 {
    ENDINGS.with(|endings| endings.replace(0))
}

/// How often an element took the way another one had found; the count begins anew.
#[cfg(test)]
pub(crate) fn take_turns() -> u32 {
    TURNS.with(|turns| turns.replace(0))
}

#[cfg(any(test, feature = "testing"))]
fn testing_note(reasons: [bool; 3]) {
    GOING_BY.with(|by| {
        by[0].set(by[0].get() + 1);
        if reasons != [false; 3] {
            by[1..].iter().zip(reasons).filter(|(_, is)| *is).for_each(|(by, _)| by.set(by.get() + 1));
        }
    });
}

/// How often an element went to another state, and how often by looks because it had frames of styles, values that a
/// look changes, setters with other values, or a frame (as of values given at a priority) with an entry for a property
/// that changes; the counts begin anew.
#[cfg(any(test, feature = "testing"))]
pub(crate) fn take_going_counts() -> [u32; 5] {
    GOING_BY.with(|by| std::array::from_fn(|at| by[at].replace(0)))
}

/// The frames of styles of an element, its other frames (values given at a priority) and the rules of its set.
#[cfg(any(test, feature = "testing"))]
pub(crate) fn frames_and_rules(store: &ValueStore) -> (usize, usize, usize) {
    let all = store.rare.get().map_or(0, |rare| rare.frames.borrow().len());
    let frames = store.rare.get().map_or(0, |rare| rare.frames.borrow().iter().filter(|frame| frame.is_of_style()).count());
    (frames, all - frames, store.style_now().map_or(0, |state| state.set().rules.len()))
}

/// Marks the frames that elements share as met, after the first look at all with a set.
struct SharedAreMet<'a>(&'a StyleSet);

impl Drop for SharedAreMet<'_> {
    fn drop(&mut self) {
        self.0.rules.iter().filter_map(|rule| rule.shared.as_ref()).for_each(|shared| shared.set_met());
    }
}

/// Whether the element had a rule before.
fn from_rules(from: &Option<StateRef>, rule: &Rc<engine::Rule>) -> bool {
    from.as_ref().is_some_and(|from| from.set().rules.iter().any(|known| Rc::ptr_eq(known, rule)))
}

/// How many changes of state are told now, each in a handler of the one before.
#[cfg(feature = "language-binding")]
pub(crate) fn states_going() -> usize {
    // SAFETY: they are only counted.
    unsafe { all_going() }.count()
}

/// Ends the change of state when its changes are told, also when a handler panics.
struct GoingEnds<'a> {
    store: &'a ValueStore,
    going: &'a Going,
    was_going: bool,
    /// The state with which the presence bits stay as they are: nothing that is told has a value from before that goes.
    ends_with: Option<*const StyleState>,
}

impl Drop for GoingEnds<'_> {
    fn drop(&mut self) {
        // Those that began in its handlers have ended.
        GOING.with(|all| {
            debug_assert!(std::ptr::eq(all.get(), self.going));
            all.set(self.going.outer.get());
        });
        self.store.set_flag(FLAG_STYLE_GOING, self.was_going);
        let is_made = self.ends_with.is_some_and(|end| self.store.style_now().is_some_and(|now| std::ptr::eq(now, end)));
        if !is_made {
            self.store.rebuild_bloom_mask();
        }
        #[cfg(feature = "language-binding")]
        crate::language_binding::state_told();
    }
}
