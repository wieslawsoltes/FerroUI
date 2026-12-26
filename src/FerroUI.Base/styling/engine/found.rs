//! The setters of rules that follow a resource, as values that elements share.
//!
//! What such a setter gives is the same for all elements that find the same resource, and on a page nearly all do. An element therefore has the state of
//! a set with the resources it found ([`Found`]): there the setter is a value like any other, which the states and the edges have, and a change of the
//! resources or of the theme variant is an edge to the state of the set with the others. A resource is looked up when its setter gives the property its
//! value for the first time, as in the reference: one that a stronger rule covers is not, so nothing is made for it.
//!
//! Elements that look for resources at the same place ([`Place`]) for the same theme variant get the same state, without a look-up, until a
//! resource changes. What each of them finds is what it would have found by itself.
//!
//! A change of resources is told in the order in which the setters first gave the element a value, as the expressions of the reference are told, which
//! listen from then on. Mostly that is the order of a look, and nothing is written down. An element whose classes turned since, or whose template or local
//! value hid one of the setters, has the state of a set that knows the order ([`History`]), which it shares with those that came the same way.

use super::set::{is_on, set_on, Edge, EntryKind, On, Rule, RuleEntry, StateRef, StyleSet, StyleState, Winner};
use crate::controls::resource_preview;
use crate::controls::shared_lookups::{version, Looked};
use crate::data::{BindingBase, ResourceFound};
use crate::media::IBrush;
use crate::property_store::IValueEntry;
use crate::{BoxedValue, FerroObject, FerroProperty, StyledElement};
use ferroui_system::collections::SharedSort;
use std::any::Any;
use crate::styling::setter::ResourceReference;
use std::cell::{OnceCell, RefCell};
use std::ptr::NonNull;
use std::rc::{Rc, Weak};

/// So many sets with other resources a set may have. An element that gets the rules while there are more keeps what its setters find by itself
/// (`property_store::resource_entry`): what differs from element to element is not worth a set for each.
const MOST_SETS: usize = 64;

/// So many are kept while no element has them: a page that goes and comes finds its own again.
const MOST_KEPT: usize = 32;

/// So many places and theme variants a state remembers.
const MOST_ASKED: usize = 4;

/// A setter of a set that follows a resource.
pub(crate) struct Resource {
    pub rule: u32,
    /// Its place in the rule.
    pub place: u32,
    pub property: &'static FerroProperty,
    /// What the setter had when the rule was made: the binding, or the reference it is made of when the resource is looked up first.
    binding: Result<Rc<dyn BindingBase>, (ResourceReference, OnceCell<Rc<dyn BindingBase>>)>,
}

impl Resource {
    pub(super) fn of(rule: u32, place: u32, entry: &RuleEntry) -> Option<Self> {
        let EntryKind::Own(setter) = &entry.kind else { return None };
        let binding = setter.resource()?.map_err(|reference| (reference, OnceCell::new()));
        Some(Self { rule, place, property: entry.property, binding })
    }

    fn binding(&self) -> &Rc<dyn BindingBase> {
        self.binding.as_ref().unwrap_or_else(|(reference, made)| made.get_or_init(|| reference.binding()))
    }

    /// What the setter gives an element: the resource it finds, converted for the property, or the default value where it finds none.
    fn look_up(&self, element: &StyledElement) -> BoxedValue {
        let found = self.binding().resolve_resource(element, self.property, &mut ResourceFound::default()).flatten();
        // Neither the unset value nor one that could not be converted.
        let found = found.filter(|value| value.value_type_id() == self.property.property_type());
        found.unwrap_or_else(|| self.property.routes().route_get_default_value(element.get_type()))
    }

    /// The value for one element alone, for who asks for a setter whose rule is off.
    pub fn alone(&self, element: &StyledElement) -> Rc<dyn IValueEntry> {
        Rc::new(FoundEntry { property: self.property, value: self.look_up(element) })
    }
}

/// The value a setter of a resource gives all elements that found it.
#[derive(Clone)]
pub(crate) struct FoundEntry {
    property: &'static FerroProperty,
    pub value: BoxedValue,
}

impl IValueEntry for FoundEntry {
    fn property(&self) -> &'static FerroProperty {
        self.property
    }

    fn has_value(&self) -> bool {
        true
    }

    fn try_get_value(&self, out: &mut dyn Any) -> bool {
        self.property.routes().route_copy_value(self.value.as_any(), out)
    }

    fn get_value_boxed(&self) -> Option<BoxedValue> {
        Some(self.value.clone())
    }

    fn unsubscribe(&self) {}
}

/// A found resource of a set, and what the states of the set have of it.
pub(crate) struct FoundValue {
    entry: Rc<FoundEntry>,
    given: Winner,
}

/// The order in which the setters of resources first gave the elements of a set a value.
pub(crate) struct History {
    /// The numbers of the setters.
    told: Box<[u32]>,
    /// A bit for each of them.
    has: On,
    /// The set with the same resources whose elements were told them in the order of a look.
    plain: Rc<StyleSet>,
}

/// What a set has beside its rules.
pub(crate) enum Found {
    /// The resources found so far, beside [`StyleSet::resources`]: none for a setter that gave no value yet. And the order in which they were told:
    /// none where those that give a value now are all that ever did, in the order of a look.
    Shared(Rc<StyleSet>, Rc<[Option<FoundValue>]>, Option<History>),
    /// Each element keeps what its setters find.
    Alone(Rc<StyleSet>),
}

impl Found {
    pub(super) fn base(&self) -> &Rc<StyleSet> {
        let (Found::Shared(base, ..) | Found::Alone(base)) = self;
        base
    }
}

/// What a state without all of its resources was completed to, for elements at a place.
pub(super) struct Asked {
    looked: Rc<Looked>,
    set: Weak<StyleSet>,
    /// A state of the set.
    state: NonNull<StyleState>,
}

/// The sets with resources that were made last.
struct Kept {
    sets: Vec<Rc<StyleSet>>,
    next: usize,
}

crate::ferro_thread_local! {
    static KEPT: RefCell<Kept> = const { RefCell::new(Kept { sets: Vec::new(), next: 0 }) };
}

/// A resource changed: what no element has any more goes.
pub(crate) fn forget_found() {
    // Dropped outside the borrow: a value may have anything in it.
    drop(KEPT.with(|kept| kept.try_borrow_mut().map(|mut kept| std::mem::take(&mut kept.sets))));
}

/// Whether two answers are one: the same object, or equal values. Brushes that are equal are still two objects for who reads them.
fn is_same(a: &BoxedValue, b: &BoxedValue) -> bool {
    fn brush(value: &BoxedValue) -> Option<&Rc<dyn IBrush>> {
        value.downcast_ref::<Option<Rc<dyn IBrush>>>().map_or_else(|| value.downcast_ref(), Option::as_ref)
    }
    Rc::ptr_eq(a, b)
        || match (brush(a), brush(b)) {
            (Some(a), Some(b)) => a.reference_id() == b.reference_id(),
            _ => (**a).value_eq(&**b),
        }
}

/// What a set has to have at the place of a setter.
enum Wanted {
    Nothing,
    Known(Rc<FoundEntry>),
    Value(BoxedValue),
}

impl Wanted {
    fn is(&self, entry: Option<&Rc<FoundEntry>>) -> bool {
        match (self, entry) {
            (Wanted::Nothing, None) => true,
            (Wanted::Known(known), Some(entry)) => Rc::ptr_eq(known, entry),
            (Wanted::Value(value), Some(entry)) => is_same(value, &entry.value),
            _ => false,
        }
    }
}

impl StyleSet {
    /// The setter of a rule that follows a resource, and its number.
    pub fn resource(&self, rule: u32, place: u32) -> Option<(usize, &Resource)> {
        let at = self.resources.binary_search_by_key(&(rule, place), |resource| (resource.rule, resource.place)).ok()?;
        Some((at, &self.resources[at]))
    }

    fn found_value(&self, at: usize) -> Option<&FoundValue> {
        match &self.found {
            Some(Found::Shared(_, entries, _)) => entries[at].as_ref(),
            _ => None,
        }
    }

    fn found_at(&self, at: usize) -> Option<&Rc<FoundEntry>> {
        self.found_value(at).map(|found| &found.entry)
    }

    /// What the setter of a rule gives with the resource that was found.
    pub(super) fn found_winner(&self, rule: u32, place: u32) -> Option<&Winner> {
        let (at, _) = self.resource(rule, place)?;
        self.found_value(at).map(|found| &found.given)
    }

    /// The value found for the setter of a rule.
    pub fn found_entry(&self, rule: u32, place: u32) -> Option<&Rc<FoundEntry>> {
        if self.resources.is_empty() {
            return None;
        }
        self.resource(rule, place).and_then(|(at, _)| self.found_at(at))
    }

    /// Whether each element keeps what the setters find.
    pub fn is_alone(&self) -> bool {
        matches!(self.found, Some(Found::Alone(_)))
    }

    /// Whether a rule, on or off, has a setter of a resource for the property, where the elements share what they find.
    pub fn may_find(&self, id: u32) -> bool {
        self.resources.iter().any(|resource| resource.property.id() == id)
    }

    /// Whether the elements share what they found.
    pub fn has_found(&self) -> bool {
        matches!(self.found, Some(Found::Shared(..)))
    }

    /// The properties that have their value from a setter that found another resource in one state than in the other of the same rules, in the order in
    /// which the setters gave their first value. Those that gave none yet, as something hides them, come last.
    pub(crate) fn found_others(from: &StyleState, to: &StyleState) -> Vec<&'static FerroProperty> {
        if std::ptr::eq(from.set(), to.set()) {
            return Vec::new();
        }
        let is_other = |at: &u32| {
            let at = *at as usize;
            matches!((from.set().found_at(at), to.set().found_at(at)), (Some(from), Some(to)) if !Rc::ptr_eq(from, to))
        };
        let mut others = to.followed();
        others.retain(is_other);
        if let Some(history) = to.set().history() {
            others.sort_shared_by_key(|at| history.told.iter().position(|told| told == at).unwrap_or(usize::MAX));
        }
        others.into_iter().map(|at| to.set().resources[at as usize].property).collect()
    }

    /// The setters of resources that give their property the value with these rules on, a bit for each by its number, and the presence bits of the
    /// properties.
    pub(super) fn follows(&self, on: &On) -> (On, u64) {
        let (mut follows, mut presence) = (On::from_elem(0, self.resources.len().div_ceil(64)), 0);
        for (at, resource) in self.resources.iter().enumerate() {
            let giver = self.of_property(resource.property.id()).iter().rev().find(|(_, rule, _)| is_on(on, *rule as usize));
            if giver.is_some_and(|(_, rule, place)| (*rule, *place) == (resource.rule, resource.place)) {
                set_on(&mut follows, at, true);
                presence |= crate::property_store::bloom_bit(resource.property.id());
            }
        }
        (follows, presence)
    }

    fn history(&self) -> Option<&History> {
        match &self.found {
            Some(Found::Shared(_, _, history)) => history.as_ref(),
            _ => None,
        }
    }

    /// The set with the same resources, told in the order `told`.
    fn told_as(self: &Rc<Self>, told: &[u32]) -> Rc<StyleSet> {
        let plain = self.history().map_or(self, |history| &history.plain);
        if let Some(set) = plain.alive().find(|set| set.history().is_some_and(|history| *history.told == *told)) {
            return set;
        }
        let Some(Found::Shared(base, entries, _)) = &plain.found else { return self.clone() };
        let mut has = On::from_elem(0, self.resources.len().div_ceil(64));
        told.iter().for_each(|at| set_on(&mut has, *at as usize, true));
        let set = plain.make_with(Found::Shared(base.clone(), entries.clone(), Some(History { told: told.into(), has, plain: plain.clone() })));
        let mut made = plain.made.borrow_mut();
        made.retain(|set| set.strong_count() > 0);
        made.push(Rc::downgrade(&set));
        drop(made);
        set
    }

    /// Whether the resource of a setter that gives its property the value is not found yet. One that a stronger rule covers is not looked for.
    pub(super) fn misses(&self, follows: &On) -> bool {
        (0..self.resources.len()).any(|at| is_on(follows, at) && self.found_at(at).is_none())
    }

    /// The sets with resources that are alive, with those made last first.
    fn alive(&self) -> impl Iterator<Item = Rc<StyleSet>> + '_ {
        let made: Vec<Weak<StyleSet>> = self.made.borrow().iter().rev().cloned().collect();
        made.into_iter().filter_map(|set| set.upgrade())
    }

    /// The set with these rules and resources.
    fn having(self: &Rc<Self>, wanted: Vec<Wanted>) -> Rc<StyleSet> {
        let has = |set: &Rc<StyleSet>| wanted.iter().enumerate().all(|(at, wanted)| wanted.is(set.found_at(at)));
        if let Some(set) = self.alive().find(has) {
            return set;
        }
        // One value has one entry, by which two states are compared.
        let entry = |(at, wanted): (usize, Wanted)| {
            let entry = match wanted {
                Wanted::Nothing => return None,
                Wanted::Known(known) => known,
                Wanted::Value(value) => {
                    let known = self.alive().find_map(|set| set.found_at(at).filter(|entry| is_same(&entry.value, &value)).cloned());
                    known.unwrap_or_else(|| Rc::new(FoundEntry { property: self.resources[at].property, value }))
                }
            };
            let priority = self.rules[self.resources[at].rule as usize].priority;
            Some(FoundValue { given: Winner::new(entry.property, entry.clone(), entry.value.clone(), priority, true), entry })
        };
        let entries = wanted.into_iter().enumerate().map(entry).collect();
        let set = self.make_with(Found::Shared(self.clone(), entries, None));
        let mut made = self.made.borrow_mut();
        made.retain(|set| set.strong_count() > 0);
        made.push(Rc::downgrade(&set));
        drop(made);
        let old = KEPT.with(|kept| {
            let mut kept = kept.borrow_mut();
            if kept.sets.len() < MOST_KEPT {
                kept.sets.push(set.clone());
                return None;
            }
            let next = kept.next % MOST_KEPT;
            kept.next = next + 1;
            Some(std::mem::replace(&mut kept.sets[next], set.clone()))
        });
        drop(old);
        set
    }
}

impl StyleState {
    /// The numbers of the setters of resources that give their property the value, in the order of a look: those of the strongest rule first, and in each
    /// as they are written.
    fn followed(&self) -> Vec<u32> {
        let resources = &self.set().resources;
        let mut all: Vec<u32> = (0..resources.len() as u32).filter(|at| is_on(&self.follows.0, *at as usize)).collect();
        all.sort_shared_by_key(|at| (std::cmp::Reverse(resources[*at as usize].rule), resources[*at as usize].place));
        all
    }

    /// The setter of a resource that gives a property its value.
    fn giver(&self, id: u32) -> Option<u32> {
        let resources = self.set().resources.iter().enumerate();
        resources.filter(|(at, _)| is_on(&self.follows.0, *at)).find(|(_, resource)| resource.property.id() == id).map(|(at, _)| at as u32)
    }

    /// The setters that gave the element of this state a value so far, in that order, by their numbers in another set.
    fn told_in(&self, set: &StyleSet) -> Vec<u32> {
        let told = self.set().history().map_or_else(|| self.followed(), |history| history.told.to_vec());
        if std::ptr::eq(self.set().layout(), set.layout()) {
            return told;
        }
        let same = |at: u32| {
            let resource = &self.set().resources[at as usize];
            let rule = &self.set().rules[resource.rule as usize];
            set.resources.iter().position(|other| other.place == resource.place && Rc::ptr_eq(&set.rules[other.rule as usize], rule))
        };
        told.into_iter().filter_map(same).map(|at| at as u32).collect()
    }

    /// The same state for an element that was told the setters in the order `told`.
    fn told_as(&self, told: &[u32]) -> StateRef {
        let set = self.set_rc();
        let set = if *told == *self.followed() { set.history().map_or_else(|| set.clone(), |history| history.plain.clone()) } else { set.told_as(told) };
        let state = set.state_with(self.on.clone());
        StateRef::new(&set, state)
    }

    /// The setter of a rule, for a set that has the rule too, and what it gives, where it gives its property the value.
    pub fn gives(&self, rule: &Rc<Rule>, place: u32) -> Option<(&Resource, &Rc<FoundEntry>)> {
        let set = self.set();
        let rule = set.rules.iter().position(|other| Rc::ptr_eq(other, rule))?;
        let (at, resource) = set.resource(rule as u32, place)?;
        is_on(&self.follows.0, at).then_some(())?;
        Some((resource, set.found_at(at)?))
    }

    /// Whether a setter gave the element of this state a value that it goes on with: not one that is to be asked anew.
    pub fn was_told(&self, resource: &Resource) -> bool {
        let Some(history) = self.set().history() else { return true };
        self.set().resource(resource.rule, resource.place).is_some_and(|(at, _)| is_on(&history.has, at))
    }

    /// The rule and the place of the setter of a resource that has this entry and gives its property the value.
    pub fn giver_of(&self, entry: &Rc<dyn IValueEntry>) -> Option<(&Rc<Rule>, u32, &Rc<FoundEntry>)> {
        let resource = &self.set().resources[self.giver(entry.property().id())? as usize];
        let found = self.set().found_entry(resource.rule, resource.place).filter(|found| std::ptr::addr_eq(Rc::as_ptr(found), Rc::as_ptr(entry)))?;
        Some((&self.set().rules[resource.rule as usize], resource.place, found))
    }

    /// The setters that give their property the value, in the order in which they first did, and what they give.
    pub fn givers(&self) -> Vec<(&Resource, Gave)> {
        let set = self.set();
        let gave = |at: u32| {
            let resource = &set.resources[at as usize];
            let found = set.found_at(at as usize)?;
            let gave = Gave { rule: set.rules[resource.rule as usize].clone(), place: resource.place, value: found.value.clone(), entry: found.clone() };
            is_on(&self.follows.0, at as usize).then_some((resource, gave))
        };
        self.told_in(set).into_iter().filter_map(gave).collect()
    }

    /// All resources of the state were looked for, for the elements `looked` says.
    fn was_looked_for(&self, looked: &Rc<Looked>) {
        let is_known = self.looked.borrow().as_ref().is_some_and(|known| Rc::ptr_eq(known, looked));
        if !is_known {
            let before = self.looked.replace(Some(looked.clone()));
            drop(before);
        }
    }

    /// Whether every element that goes from here to `to`, a state of the same rules, by its classes keeps the order it knows: no setter of a resource gives
    /// it its first value there.
    pub(super) fn keeps_order(&self, to: &StyleState) -> bool {
        if !to.set().has_found() {
            return true;
        }
        match to.set().history() {
            None => self.follows.0 == to.follows.0,
            Some(history) => {
                let mut words = to.follows.0.iter().zip(&self.follows.0).zip(&history.has);
                words.all(|((now, before), told)| now & !before & !told == 0)
            }
        }
    }

    /// The state `to` as an element has it that goes there from here: it knows which setters of resources gave the element a value, and in which order.
    /// `edge`: what tells the change of classes that leads there; none for other rules, which are told by a look at every property. `is_covered`: something
    /// of the element is before all rules for some property. `is_hidden`: whether it is for the property of a setter. `by_looks`: a look follows, which says
    /// of each setter when it gives its value ([`with_told`](Self::with_told)).
    pub fn reached(
        from: Option<&StyleState>,
        to: StateRef,
        edge: Option<&Edge>,
        by_looks: bool,
        is_covered: impl FnOnce(u64) -> bool,
        is_hidden: impl Fn(&Resource) -> bool,
    ) -> StateRef {
        if !to.set().has_found() {
            return to;
        }
        let from = from.filter(|from| from.set().has_found());
        let is_known = match (from, edge) {
            (None, None) if to.set().history().is_none() => {
                let mut all = to.set().resources.iter().enumerate().filter(|(at, _)| is_on(&to.follows.0, *at));
                !is_covered(to.follows.1) || !all.any(|(_, resource)| is_hidden(resource))
            }
            (None, _) => false,
            // The rules are as they were, and all that give a value were told before.
            (Some(from), None) => std::ptr::eq(from.set().layout(), to.set().layout()) && from.set().history().is_none() && from.follows.0 == to.follows.0,
            (Some(from), Some(_)) => from.keeps_order(&to),
        };
        if is_known {
            return to;
        }
        // One that kept them by itself brings the order along.
        let mut told = match from {
            Some(from) => from.told_in(to.set()),
            None => to.set().history().map_or(Vec::new(), |history| history.told.to_vec()),
        };
        // With other rules a setter that gives nothing begins anew when it is asked again.
        if let Some(from) = from.filter(|from| !std::ptr::eq(from.set().layout(), to.set().layout())) {
            told.retain(|at| {
                let resource = &to.set().resources[*at as usize];
                from.gives(&to.set().rules[resource.rule as usize], resource.place).is_some()
            });
        }
        let next: Vec<u32> = match edge {
            _ if by_looks => Vec::new(),
            Some(edge) => edge.changes.iter().filter_map(|change| to.giver(change.property.id())).collect(),
            None => to.followed(),
        };
        for at in next {
            if !told.contains(&at) && !is_hidden(&to.set().resources[at as usize]) {
                told.push(at);
            }
        }
        to.told_as(&told)
    }

    /// The state for an element that a setter which was hidden gives a value now, if there is one.
    pub fn with_told(&self, rule: u32, place: u32) -> Option<StateRef> {
        let history = self.set().history()?;
        let (at, _) = self.set().resource(rule, place)?;
        if is_on(&history.has, at) {
            return None;
        }
        let mut told = history.told.to_vec();
        told.push(at as u32);
        Some(self.told_as(&told))
    }

    /// The state for an element on its way here from `from` that was not told yet what gives the properties of which `waits` is true.
    pub fn without_waiting(&self, from: Option<&StyleState>, waits: impl Fn(&FerroProperty) -> bool) -> Option<StateRef> {
        if !self.set().has_found() {
            return None;
        }
        let set = self.set();
        let known = from.filter(|from| from.set().has_found()).map_or(Vec::new(), |from| from.told_in(set));
        let mut told = self.told_in(set);
        let before = told.len();
        told.retain(|at| known.contains(at) || !waits(set.resources[*at as usize].property));
        (told.len() != before).then(|| self.told_as(&told))
    }

    /// The state for an element whose rules of some kinds, a bit for each, went and came back: what their setters give is told anew. So is what a setter
    /// gives where the element notes something else as what gives the property its value (`is_idle`), as a weaker value that came later.
    pub fn without_told(&self, kinds: u8, is_idle: impl Fn(&Rc<FoundEntry>) -> bool) -> Option<StateRef> {
        if !self.set().has_found() {
            return None;
        }
        let set = self.set();
        let mut told = self.told_in(set);
        let before = told.len();
        told.retain(|at| {
            let stays = kinds >> set.rules[set.resources[*at as usize].rule as usize].type_ as u8 & 1 == 0;
            stays && !set.found_at(*at as usize).is_some_and(|found| is_on(&self.follows.0, *at as usize) && is_idle(found))
        });
        (told.len() != before).then(|| self.told_as(&told))
    }
}

/// The set for an element that gets these rules now. `is_alone`: it keeps what its setters find by itself, whatever others do.
pub(crate) fn for_element(set: Rc<StyleSet>, is_alone: bool) -> Rc<StyleSet> {
    let is_crowded = set.mixes || !set.resources.is_empty() && set.made.borrow().len() >= MOST_SETS && {
        let mut made = set.made.borrow_mut();
        made.retain(|set| set.strong_count() > 0);
        made.len() >= MOST_SETS
    };
    #[cfg(test)]
    let is_crowded = is_crowded || ALONE.with(std::cell::Cell::get);
    if !is_alone && !is_crowded || set.resources.is_empty() { set } else { alone(&set) }
}

/// The set with these rules whose elements keep what their setters find by themselves.
fn alone(set: &Rc<StyleSet>) -> Rc<StyleSet> {
    let known = set.alone.borrow().upgrade();
    known.unwrap_or_else(|| {
        let alone = set.make_with(Found::Alone(set.clone()));
        *set.alone.borrow_mut() = Rc::downgrade(&alone);
        alone
    })
}

/// The state with the same rules on, for an element that keeps what its setters find by itself.
pub(crate) fn alone_state(state: &StateRef) -> StateRef {
    let set = alone(&state.set_rc().base());
    let alone = set.state_with(state.on.clone());
    StateRef::new(&set, alone)
}

/// The state with the resources the element finds, for one whose rules are on and whose resources are not all found.
pub(super) fn complete(state: StateRef, owner: &FerroObject) -> StateRef {
    if !state.misses_some {
        return state;
    }
    let Some(element) = owner.downcast_ref::<StyledElement>() else { return state };
    element.hear_resources();
    let is_kept = !resource_preview::is_active();
    let (theme, now) = (element.actual_theme_variant(), version());
    if is_kept {
        let asked = state.asked.borrow();
        let known = asked.iter().find(|asked| asked.looked.is_for(element, theme.as_ref(), now));
        if let Some((known, set)) = known.and_then(|known| Some((known, known.set.upgrade()?))) {
            // The state is one of the set.
            let found = StateRef::new(&set, known.state);
            if !state.set().has_found() {
                found.was_looked_for(&known.looked);
            }
            return found;
        }
    }
    // Before the look-up, which may have the element moved.
    let looked = Rc::new(Looked::at(element, theme, now));
    let set = state.set_rc();
    let wanted = set.resources.iter().enumerate().map(|(at, resource)| match set.found_at(at) {
        Some(known) => Wanted::Known(known.clone()),
        None if is_on(&state.follows.0, at) => Wanted::Value(resource.look_up(element)),
        None => Wanted::Nothing,
    });
    let found = set.base().having(wanted.collect());
    let found = set.history().map_or_else(|| found.clone(), |history| found.told_as(&history.told));
    let next = found.state_with(state.on.clone());
    let result = StateRef::new(&found, next);
    // Not where the look-up itself changed what is found.
    if is_kept && version() == now {
        // What was known before was found when the element was elsewhere, for all that is known here.
        if !set.has_found() {
            result.was_looked_for(&looked);
        }
        let mut asked = state.asked.borrow_mut();
        asked.retain(|asked| !asked.looked.is_old(now) && asked.set.strong_count() > 0);
        if asked.len() >= MOST_ASKED {
            asked.remove(0);
        }
        asked.push(Asked { looked, set: Rc::downgrade(&found), state: next });
    }
    result
}

/// What a setter of a rule found in the resources for an element that has it still.
pub(crate) struct Gave {
    pub rule: Rc<Rule>,
    /// Its place in the rule.
    pub place: u32,
    pub value: BoxedValue,
    /// What gives the element the value.
    pub entry: Rc<dyn IValueEntry>,
}

/// `state`, as an element has it that comes there with other rules from one where the setters gave it what `known` says: the setter of a rule that stays
/// gives that until the element is told of a change of the resources, as the expression of the reference goes on. An element that leaves its tree loses the
/// styles from there first, and is told of the resources then.
pub(crate) fn kept_from(state: StateRef, known: impl Fn(&Rc<Rule>, u32) -> Option<BoxedValue>) -> StateRef {
    if !state.set().has_found() {
        return state;
    }
    let set = state.set_rc();
    let mut is_other = false;
    let wanted = set.resources.iter().enumerate().map(|(at, resource)| {
        let Some(now) = set.found_at(at) else { return Wanted::Nothing };
        match known(&set.rules[resource.rule as usize], resource.place) {
            Some(value) if !is_same(&value, &now.value) => {
                is_other = true;
                Wanted::Value(value)
            }
            _ => Wanted::Known(now.clone()),
        }
    });
    let wanted = wanted.collect();
    if !is_other {
        return state;
    }
    let found = set.base().having(wanted);
    let state = found.state_with(state.on.clone());
    StateRef::new(&found, state)
}

/// `state`, as an element has it that kept what its setters found by itself, in this order.
pub(crate) fn shared_from(state: StateRef, gave: &[Gave]) -> StateRef {
    if !state.set().has_found() {
        return state;
    }
    let state = kept_from(state, |rule, place| gave.iter().find(|gave| gave.place == place && Rc::ptr_eq(&gave.rule, rule)).map(|gave| gave.value.clone()));
    let set = state.set_rc();
    let number = |gave: &Gave| set.resources.iter().position(|resource| resource.place == gave.place && Rc::ptr_eq(&set.rules[resource.rule as usize], &gave.rule));
    // Those that give their first value here follow when the element is there.
    let told: Vec<u32> = gave.iter().filter_map(number).map(|at| at as u32).collect();
    state.told_as(&told)
}

/// The state with the same rules on, and the resources the element finds now, `None` where that is the one it has.
///
/// An element that leaves a tree or comes into one asks twice, for the theme variant and for the resources, and the second answer is the first. A state
/// knows for which elements all of its resources were looked for last, which is enough for those that ask one after the other.
pub(crate) fn find_anew(state: &StateRef, element: &StyledElement) -> Option<StateRef> {
    let is_known = || state.looked.borrow().as_ref().is_some_and(|looked| looked.is_for(element, element.actual_theme_variant().as_ref(), version()));
    if !resource_preview::is_active() && is_known() {
        element.hear_resources();
        debug_assert!(search_anew(state, element) == *state, "what a state has is what is found");
        return None;
    }
    #[cfg(test)]
    SEARCHES.with(|searches| searches.set(searches.get() + 1));
    let next = search_anew(state, element);
    (next != *state).then_some(next)
}

fn search_anew(state: &StateRef, element: &StyledElement) -> StateRef {
    let base = state.set_rc().base();
    let next = base.state_with(state.on.clone());
    let next = complete(StateRef::new(&base, next), element);
    match state.set().history() {
        Some(history) => {
            let set = next.set_rc();
            // Where no rule with a resource is on, the order is still that of those that were.
            let set = if set.has_found() { set } else { base.having(base.resources.iter().map(|_| Wanted::Nothing).collect()) };
            let set = set.told_as(&history.told);
            let state = set.state_with(state.on.clone());
            let state = StateRef::new(&set, state);
            let looked = next.looked.borrow().clone();
            if let Some(looked) = looked {
                state.was_looked_for(&looked);
            }
            state
        }
        None => next,
    }
}

#[cfg(test)]
crate::ferro_thread_local! {
    /// Every element keeps what its setters find by itself.
    pub(crate) static ALONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// So many questions for the resources of now were not answered by the state.
    pub(crate) static SEARCHES: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}
