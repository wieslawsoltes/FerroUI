//! The setters of rules that follow a resource, as values that elements share.
//!
//! What such a setter gives is the same for all elements that find the same resource, and on a page nearly all do. An element therefore has the state of
//! a set with the resources it found ([`Found`]): there the setter is a value like any other, which the states and the edges have, and a change of the
//! resources or of the theme variant is an edge to the state of the set with the others. A resource is looked up when its rule is on for the first time,
//! as an expression of the reference is made then, so a set has those of the rules that were.
//!
//! Elements that look for resources at the same place ([`place_of`]) for the same theme variant get the same state, without a look-up, until a
//! resource changes. What each of them finds is what it would have found by itself.

use super::set::{is_on, EntryKind, RuleEntry, StateRef, StyleSet, StyleState};
use crate::controls::shared_lookups::{is_same_place, place_of, versions};
use crate::controls::{resource_preview, WeakResourceHost};
use crate::data::{BindingBase, ResourceFound};
use crate::media::IBrush;
use crate::property_store::IValueEntry;
use crate::styling::{SetterValue, ThemeVariant};
use crate::{BoxedValue, FerroObject, FerroProperty, StyledElement};
use std::any::Any;
use std::cell::RefCell;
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
    binding: Rc<dyn BindingBase>,
}

impl Resource {
    pub(super) fn of(rule: u32, place: u32, entry: &RuleEntry) -> Option<Self> {
        let EntryKind::Own(setter) = &entry.kind else { return None };
        match setter.value()? {
            SetterValue::BindingBase(binding) if binding.is_resource_reference() => Some(Self { rule, place, property: entry.property, binding }),
            _ => None,
        }
    }

    /// What the setter gives an element: the resource it finds, converted for the property, or the default value where it finds none.
    fn look_up(&self, element: &StyledElement) -> BoxedValue {
        let found = self.binding.resolve_resource(element, self.property, &mut ResourceFound::default()).flatten();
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

/// What a set has beside its rules.
pub(crate) enum Found {
    /// The resources found so far, beside [`StyleSet::resources`]: none for a setter whose rule was not on yet.
    Shared(Rc<StyleSet>, Box<[Option<Rc<FoundEntry>>]>),
    /// Each element keeps what its setters find.
    Alone(Rc<StyleSet>),
}

impl Found {
    pub(super) fn base(&self) -> &Rc<StyleSet> {
        let (Found::Shared(base, _) | Found::Alone(base)) = self;
        base
    }
}

/// What a state without all of its resources was completed to, for elements at a place.
pub(super) struct Asked {
    place: Option<WeakResourceHost>,
    theme: Option<ThemeVariant>,
    versions: (u64, u64),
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

    fn found_at(&self, at: usize) -> Option<&Rc<FoundEntry>> {
        match &self.found {
            Some(Found::Shared(_, entries)) => entries[at].as_ref(),
            _ => None,
        }
    }

    /// The value found for the setter of a rule.
    pub fn found_entry(&self, rule: u32, place: u32) -> Option<&Rc<FoundEntry>> {
        if self.resources.is_empty() {
            return None;
        }
        self.resource(rule, place).and_then(|(at, _)| self.found_at(at))
    }

    /// Whether the elements share what they found.
    pub fn has_found(&self) -> bool {
        matches!(self.found, Some(Found::Shared(..)))
    }

    /// The properties whose setters are on in both states of the same rules and found other resources, as a look meets them: those of the strongest
    /// rule first, and in each as they are written.
    pub(crate) fn found_others(from: &StyleState, to: &StyleState) -> Vec<&'static FerroProperty> {
        if std::ptr::eq(from.set(), to.set()) {
            return Vec::new();
        }
        let resources = to.set().resources.iter().enumerate();
        let mut others: Vec<&Resource> = resources
            .filter(|(at, resource)| {
                let found = (from.set().found_at(*at), to.set().found_at(*at));
                is_on(&to.on, resource.rule as usize) && matches!(found, (Some(from), Some(to)) if !Rc::ptr_eq(from, to))
            })
            .map(|(_, resource)| resource)
            .collect();
        others.sort_by_key(|resource| (std::cmp::Reverse(resource.rule), resource.place));
        others.into_iter().map(|resource| resource.property).collect()
    }

    /// Whether the resources of the rules that are on are not all found.
    pub(super) fn misses(&self, on: &super::On) -> bool {
        self.resources.iter().enumerate().any(|(at, resource)| is_on(on, resource.rule as usize) && self.found_at(at).is_none())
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
        let entry = |(at, wanted): (usize, Wanted)| match wanted {
            Wanted::Nothing => None,
            Wanted::Known(known) => Some(known),
            Wanted::Value(value) => {
                let known = self.alive().find_map(|set| set.found_at(at).filter(|entry| is_same(&entry.value, &value)).cloned());
                Some(known.unwrap_or_else(|| Rc::new(FoundEntry { property: self.resources[at].property, value })))
            }
        };
        let entries = wanted.into_iter().enumerate().map(entry).collect();
        let set = self.make_with(Found::Shared(self.clone(), entries));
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

/// The set for an element that gets these rules now.
pub(crate) fn for_element(set: Rc<StyleSet>) -> Rc<StyleSet> {
    let is_crowded = !set.resources.is_empty() && set.made.borrow().len() >= MOST_SETS && {
        let mut made = set.made.borrow_mut();
        made.retain(|set| set.strong_count() > 0);
        made.len() >= MOST_SETS
    };
    #[cfg(test)]
    let is_crowded = is_crowded || ALONE.with(std::cell::Cell::get);
    if !is_crowded || set.resources.is_empty() {
        return set;
    }
    let known = set.alone.borrow().upgrade();
    known.unwrap_or_else(|| {
        let alone = set.make_with(Found::Alone(set.clone()));
        *set.alone.borrow_mut() = Rc::downgrade(&alone);
        alone
    })
}

/// The state with the resources the element finds, for one whose rules are on and whose resources are not all found.
pub(super) fn complete(state: StateRef, owner: &FerroObject) -> StateRef {
    if !state.misses_some {
        return state;
    }
    let Some(element) = owner.downcast_ref::<StyledElement>() else { return state };
    element.hear_resources();
    let is_kept = !resource_preview::is_active();
    let (place, theme, now) = (place_of(element), element.actual_theme_variant(), versions());
    if is_kept {
        let asked = state.asked.borrow();
        let known = asked.iter().find(|asked| asked.versions == now && asked.theme == theme && is_same_place(&asked.place, &place));
        if let Some((known, set)) = known.and_then(|known| Some((known, known.set.upgrade()?))) {
            // The state is one of the set.
            return StateRef::new(&set, known.state);
        }
    }
    let set = state.set_rc();
    let wanted = set.resources.iter().enumerate().map(|(at, resource)| match set.found_at(at) {
        Some(known) => Wanted::Known(known.clone()),
        None if is_on(&state.on, resource.rule as usize) => Wanted::Value(resource.look_up(element)),
        None => Wanted::Nothing,
    });
    let found = set.base().having(wanted.collect());
    let next = found.state_with(state.on.clone());
    // Not where the look-up itself changed what is found.
    if is_kept && versions() == now {
        let mut asked = state.asked.borrow_mut();
        asked.retain(|asked| asked.versions == now && asked.set.strong_count() > 0);
        if asked.len() >= MOST_ASKED {
            asked.remove(0);
        }
        asked.push(Asked { place, theme, versions: now, set: Rc::downgrade(&found), state: next });
    }
    StateRef::new(&found, next)
}

/// The state with the same rules on, and the resources the element finds now.
pub(crate) fn find_anew(state: &StateRef, element: &StyledElement) -> StateRef {
    let base = state.set_rc().base();
    let next = base.state_with(state.on.clone());
    complete(StateRef::new(&base, next), element)
}

#[cfg(test)]
crate::ferro_thread_local! {
    /// Every element keeps what its setters find by itself.
    pub(crate) static ALONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
