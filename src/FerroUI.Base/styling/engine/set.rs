//! What elements share: rules, the sets of rules that elements match, the states of a set, and the edges between states.

use super::compile::{ClassTest, When};
use super::names::Mask;
use crate::controls::shared_lookups;
use crate::data::core::ValueTypes;
use crate::data::{BindingPriority, ResourceFound};
use crate::property_store::{FramePriority, FrameType, IValueEntry, FixedValueEntry};
use crate::styling::{Setter, SetterBase, SetterValue, StyleBase, StyleInstance};
use crate::{AnyValue, BoxedValue, FerroProperty, StyledElement, TypeInfo, UnsetValueType, WeakRef};
use smallvec::SmallVec;
use std::cell::{Cell, OnceCell, RefCell};
use std::ptr::NonNull;
use std::rc::{Rc, Weak};

/// The bits of the rules of a set that are on.
pub(crate) type On = SmallVec<[u64; 1]>;

#[inline]
pub(crate) fn is_on(on: &On, rule: usize) -> bool {
    on[rule / 64] >> (rule % 64) & 1 != 0
}

pub(crate) fn set_on(on: &mut On, rule: usize, value: bool) {
    let bit = 1 << (rule % 64);
    if value { on[rule / 64] |= bit } else { on[rule / 64] &= !bit }
}

/// A setter of a rule.
pub(crate) struct RuleEntry {
    pub property: &'static FerroProperty,
    pub kind: EntryKind,
}

pub(crate) enum EntryKind {
    /// The setter is the entry of every element. `plain`: an element can have the value without an effective value.
    Shared { entry: Rc<dyn IValueEntry>, value: BoxedValue, plain: bool },
    /// A binding or a template: every element has an entry of its own, made when its value is asked for.
    Own(Rc<Setter>),
    /// A binding that only looks a resource up: as [`EntryKind::Own`], and a value that elements share in the forms the set
    /// has for the resources of the elements ([`Resources`]).
    Resource(Rc<Setter>),
}

/// The value that a setter of a resource gives the elements that find the same resources.
#[derive(Clone)]
pub(crate) struct Given {
    pub entry: Rc<dyn IValueEntry>,
    pub value: BoxedValue,
    /// There is no such resource: the value is the default one of the class.
    is_unset: bool,
}

impl Given {
    fn is_same(&self, other: &Given) -> bool {
        self.is_unset == other.is_unset && (self.is_unset || ValueTypes::identity_equals(Some(&self.value), Some(&other.value)))
    }
}

/// What the form of a set for some elements has beside the set: the values of the setters of resources, each looked up when
/// a state first asks for it, for all that find the same.
struct Resources {
    of: Rc<StyleSet>,
    values: Box<[OnceCell<Given>]>,
    known: Cell<u32>,
    /// The number of the scope that has the form, [`MANY`] for more than one, and the number of changes of resources when it was
    /// last seen to be right there.
    right: Cell<(u64, u64)>,
    /// The sets with states that keep an edge to a state of this form, which has its values.
    led_to_by: RefCell<SmallVec<[Weak<StyleSet>; 2]>>,
}

/// More than one scope has the form.
const MANY: u64 = u64::MAX;

/// The values of a form end with it: an edge to one of its states has them too.
impl Drop for StyleSet {
    fn drop(&mut self) {
        let Some(resources) = self.resources.take() else { return };
        let serials: SmallVec<[u64; 8]> = self.all.borrow().iter().map(|state| state.serial).collect();
        let mut gone: Vec<(u64, bool, Rc<Edge>)> = Vec::new();
        for set in resources.led_to_by.take().iter().filter_map(Weak::upgrade) {
            for state in set.all.borrow().iter() {
                let Ok(mut edges) = state.edges.try_borrow_mut() else { continue };
                edges.retain(|edge| {
                    let stays = !serials.contains(&edge.0);
                    if !stays {
                        gone.push(edge.clone());
                    }
                    stays
                });
            }
        }
        // Here, where nothing is borrowed.
        drop(gone);
    }
}

/// A style as it applies to elements: where it comes from, when it is on, and what it gives.
pub(crate) struct Rule {
    pub style: WeakRef<StyleBase>,
    pub type_: FrameType,
    pub priority: BindingPriority,
    pub rank: FramePriority,
    pub when: Option<When>,
    pub entries: Box<[RuleEntry]>,
    /// The setters of the style when the rule was made.
    pub setters: Rc<Vec<Rc<dyn SetterBase>>>,
    /// What held when the rule was made: the versions of all setters and of the metadata.
    pub generation: (u32, u32),
    /// The instance that the style gives every element it always matches.
    pub shared: Option<Rc<StyleInstance>>,
    /// The animations of the style, which run at each element while the rule is on there.
    pub animations: Option<Rc<[Rc<dyn crate::animation::IAnimation>]>>,
}

/// The value of a property that a state gives to every element that is in it.
#[derive(Clone)]
pub(crate) struct Winner {
    pub property: &'static FerroProperty,
    pub priority: BindingPriority,
    pub entry: Rc<dyn IValueEntry>,
    pub value: BoxedValue,
    /// The value itself, of the value type of the property.
    data: *const (),
}

impl Winner {
    /// Where the value is, of the value type of the property. The box of the winner keeps it there.
    #[inline(always)]
    pub fn data(&self) -> *const () {
        self.data
    }

    /// The value as the value type of the property.
    ///
    /// # Safety
    /// `T` is the value type of the property.
    #[inline]
    pub unsafe fn typed<T>(&self) -> &T {
        // SAFETY: an entry is plain only when its value is of the value type of the property (`RuleEntry` is made so),
        // and the box beside the pointer keeps the value.
        unsafe { &*(self.data as *const T) }
    }
}

/// What decides which rules of a set are on: the classes of the element and of its templated parent that the rules test,
/// and what the activators of the element say.
#[derive(Clone, PartialEq, Eq, Default)]
pub(crate) struct Key {
    pub own: Mask,
    pub parent: Mask,
    /// The classes without a bit, as in `StyleSet::high`.
    pub high: SmallVec<[u32; 2]>,
    /// A bit for each open rule.
    pub open: SmallVec<[u64; 1]>,
}

/// The mark of a class of the templated parent among those without a bit.
const OF_PARENT: u32 = 1 << 31;

/// The rules an element matches by its structure, weakest first. What is on is said by its states.
pub(crate) struct StyleSet {
    pub rules: Box<[Rc<Rule>]>,
    /// The classes of the element that turn a rule on or off, and those of the templated parent.
    pub own: Mask,
    pub parent: Mask,
    /// The classes the rules test that have no bit, by number; those of the templated parent have [`OF_PARENT`].
    high: Box<[u32]>,
    /// The rules that an activator of the element tells of.
    pub open: Box<[u32]>,
    /// Some rule has animations.
    pub animated: bool,
    /// The class of the elements, whose default values the edges have.
    pub class: &'static TypeInfo,
    /// Property numbers with the rule and the entry, by property and then from the weakest rule to the strongest.
    by_property: Box<[(u32, u32, u32)]>,
    /// The properties that go through an effective value at the elements: those of which some entry is not plain.
    kept: Box<[u32]>,
    /// The entries an element makes for itself: the rule, and the place in it.
    pub own_entries: Box<[(u32, u32)]>,
    /// The entries that look up a resource, in the same order.
    looked_up: Box<[(u32, u32)]>,
    /// The values of these, in a form of a set for elements that find the same.
    resources: Option<Resources>,
    /// The forms of the set.
    forms: RefCell<SmallVec<[Weak<StyleSet>; 2]>>,
    /// Some resource is one that elements do not share, as one that is made for each question.
    has_unshared: Cell<bool>,
    /// The properties of which one look can become a look at all: a rule that turns has only this one, and another that
    /// turns has more.
    pub uncertain: Box<[u32]>,
    states: RefCell<Vec<(Key, NonNull<StyleState>)>>,
    all: RefCell<Vec<Box<StyleState>>>,
    /// The version of the setters that was looked at last, and whether one gives another value than the states have.
    looked_at: Cell<(u32, bool)>,
    /// An element was told the values of the set.
    pub is_met: Cell<bool>,
    /// Some of the rules come from the styles of one element.
    pub is_single: Cell<bool>,
    /// The kinds of rules there are, a bit for each.
    pub kinds: u8,
    /// When the kinds of rules came, two bits for each: those of a lower number are told of a change of classes first.
    /// And the order in which the rules are told, where it is not from the strongest down.
    pub batches: u8,
    told_order: Option<Box<[u32]>>,
    /// The sets with the same rules in other batches.
    batched: RefCell<SmallVec<[Rc<StyleSet>; 1]>>,
    /// The set without the rules of a kind.
    without: RefCell<SmallVec<[(FrameType, Option<Rc<StyleSet>>); 1]>>,
    /// The set with the rules of another one as well.
    with: RefCell<SmallVec<[(*const StyleSet, Rc<StyleSet>, Rc<StyleSet>); 1]>>,
}

/// A set with some of its rules on: what every element in this state has.
pub(crate) struct StyleState {
    set: *const StyleSet,
    pub serial: u64,
    pub on: On,
    /// The presence bits of all properties the state has a value for.
    pub presence: u64,
    ids: Box<[u32]>,
    winners: Box<[Winner]>,
    edges: RefCell<Vec<(u64, bool, Rc<Edge>)>>,
}

crate::ferro_thread_local! {
    static SERIAL: Cell<u64> = const { Cell::new(1) };
}

#[inline]
fn presence(id: u32) -> u64 {
    1 << (id & 63)
}

/// The batch of a kind of rules.
pub(crate) fn batch_of(batches: u8, type_: FrameType) -> u8 {
    batches >> (2 * type_ as u8) & 3
}

impl StyleSet {
    #[inline]
    pub fn has_kind(&self, type_: FrameType) -> bool {
        self.kinds >> type_ as u8 & 1 != 0
    }

    /// The rules in the order in which they are told of a change of classes: the strongest first.
    pub fn in_told_order(&self) -> impl Iterator<Item = usize> + '_ {
        let count = self.rules.len();
        (0..count).map(move |at| self.told_order.as_ref().map_or(count - 1 - at, |order| order[at] as usize))
    }

    /// The set with the same rules that came in other batches.
    pub fn in_batches(self: &Rc<Self>, batches: u8) -> Rc<Self> {
        if self.batches == batches {
            return self.clone();
        }
        let mut batched = self.batched.borrow_mut();
        if let Some(set) = batched.iter().find(|set| set.batches == batches) {
            return set.clone();
        }
        let set = Self::new(self.rules.to_vec(), self.class, batches);
        set.is_single.set(self.is_single.get());
        batched.push(set.clone());
        set
    }

    pub fn new(rules: Vec<Rc<Rule>>, class: &'static TypeInfo, batches: u8) -> Rc<Self> {
        Self::make(rules, class, batches, None)
    }

    /// The set with these rules, or (`of`) a form of a set with the same rules.
    fn make(mut rules: Vec<Rc<Rule>>, class: &'static TypeInfo, batches: u8, of: Option<&Rc<StyleSet>>) -> Rc<Self> {
        // The order of `ValueStore::insert_frame`: behind all that are weaker or equal.
        rules.sort_by_key(|rule| std::cmp::Reverse(rule.rank));
        let (mut own, mut parent, mut high, mut open) = (0, 0, Vec::new(), Vec::new());
        let mut by_property = Vec::with_capacity(rules.iter().map(|rule| rule.entries.len()).sum());
        let mut own_entries = Vec::new();
        let mut looked_up = Vec::new();
        let mut kept = Vec::new();
        for (index, rule) in rules.iter().enumerate() {
            if let Some(when) = &rule.when {
                when.tests(&mut |is_parent, test| {
                    *(if is_parent { &mut parent } else { &mut own }) |= test.mask;
                    high.extend(test.high.iter().map(|class| if is_parent { class | OF_PARENT } else { *class }));
                });
                if *when == When::Open {
                    open.push(index as u32);
                }
            }
            for (place, entry) in rule.entries.iter().enumerate() {
                let id = entry.property.id();
                by_property.push((id, index as u32, place as u32));
                match &entry.kind {
                    EntryKind::Shared { plain, .. } if *plain => {}
                    EntryKind::Shared { .. } => kept.push(id),
                    EntryKind::Own(_) => {
                        kept.push(id);
                        own_entries.push((index as u32, place as u32));
                    }
                    EntryKind::Resource(_) => {
                        looked_up.push((index as u32, place as u32));
                        if of.is_none() {
                            own_entries.push((index as u32, place as u32));
                        }
                        if of.is_none() || !can_be_plain(entry.property) {
                            kept.push(id);
                        }
                    }
                }
            }
        }
        high.sort_unstable();
        high.dedup();
        by_property.sort();
        let turning = |count: fn(usize) -> bool| -> Vec<u32> {
            let of = rules.iter().filter(|rule| rule.when.is_some() && count(rule.entries.len()));
            of.flat_map(|rule| rule.entries.iter().map(|entry| entry.property.id())).collect()
        };
        let among_others = turning(|count| count > 1);
        let mut uncertain = turning(|count| count == 1);
        uncertain.retain(|id| among_others.contains(id));
        kept.sort_unstable();
        kept.dedup();
        let told_order = (batches != 0).then(|| {
            let mut order: Vec<u32> = (0..rules.len() as u32).rev().collect();
            order.sort_by_key(|rule| batch_of(batches, rules[*rule as usize].type_));
            order.into()
        });
        let animated = rules.iter().any(|rule| rule.animations.is_some());
        Rc::new(Self {
            kinds: rules.iter().fold(0, |kinds, rule| kinds | 1 << rule.type_ as u8),
            batches,
            told_order,
            batched: RefCell::default(),
            rules: rules.into(),
            own,
            parent,
            high: high.into(),
            open: open.into(),
            animated,
            class,
            by_property: by_property.into(),
            kept: kept.into(),
            own_entries: own_entries.into(),
            resources: of.map(|of| Resources {
                of: of.clone(),
                values: looked_up.iter().map(|_| OnceCell::new()).collect(),
                known: Cell::new(0),
                right: Cell::new((0, 0)),
                led_to_by: RefCell::default(),
            }),
            looked_up: looked_up.into(),
            forms: RefCell::default(),
            has_unshared: Cell::new(false),
            uncertain: uncertain.into(),
            states: RefCell::default(),
            all: RefCell::default(),
            looked_at: Cell::new((crate::styling::setter::setters_version(), false)),
            is_met: Cell::new(false),
            is_single: Cell::new(false),
            without: RefCell::default(),
            with: RefCell::default(),
        })
    }

    /// Whether a setter was given another value since the set was made. Elements have the value they were told; one that
    /// looks at a property again gets the new one, as from a frame, whose entry is the setter.
    #[inline]
    pub fn is_stale(&self) -> bool {
        let version = crate::styling::setter::setters_version();
        let (known, is_stale) = self.looked_at.get();
        if known == version {
            return is_stale;
        }
        let is_stale = self.rules.iter().flat_map(|rule| rule.entries.iter()).any(|entry| match &entry.kind {
            EntryKind::Shared { entry, value, .. } => !entry.get_value_boxed().is_some_and(|now| Rc::ptr_eq(&now, value)),
            EntryKind::Own(_) | EntryKind::Resource(_) => false,
        });
        self.looked_at.set((version, is_stale));
        is_stale
    }

    /// Whether the two have the same rules in the same order.
    pub fn same_rules(&self, rules: &[Rc<Rule>]) -> bool {
        self.rules.len() == rules.len() && self.rules.iter().zip(rules).all(|(a, b)| Rc::ptr_eq(a, b))
    }

    /// The rules and entries that have the property, from the weakest to the strongest.
    pub fn of_property(&self, id: u32) -> &[(u32, u32, u32)] {
        let first = self.by_property.partition_point(|entry| entry.0 < id);
        let count = self.by_property[first..].partition_point(|entry| entry.0 == id);
        &self.by_property[first..first + count]
    }

    /// Whether the elements have the property in an effective value.
    pub fn is_kept(&self, id: u32) -> bool {
        self.kept.binary_search(&id).is_ok()
    }

    /// The place of an entry among those the element makes for itself.
    pub fn own_entry(&self, rule: u32, place: u32) -> Option<usize> {
        self.own_entries.binary_search(&(rule, place)).ok()
    }

    /// The set for elements in any scope of resources: itself, or the one it is a form of.
    #[inline]
    pub fn of_every_scope(self: &Rc<Self>) -> &Rc<Self> {
        self.resources.as_ref().map_or(self, |resources| &resources.of)
    }

    /// Whether elements can share the resources the setters look up, where there are some.
    #[inline]
    pub fn looks_up(&self) -> bool {
        !self.looked_up.is_empty() && !self.has_unshared.get()
    }

    /// Whether the set is a form with values of resources.
    #[inline]
    pub fn is_form(&self) -> bool {
        self.resources.is_some()
    }

    /// A state of another set keeps an edge to one of this set.
    fn is_led_to_by(&self, other: &StyleState) {
        let Some(resources) = self.resources.as_ref().filter(|_| !std::ptr::eq(self, other.set())) else { return };
        let mut sets = resources.led_to_by.borrow_mut();
        if !sets.iter().any(|known| std::ptr::eq(known.as_ptr(), other.set())) {
            sets.retain(|set| set.strong_count() > 0);
            sets.push(Rc::downgrade(&other.set_rc()));
        }
    }

    /// The number of values of resources the form has so far.
    pub fn known_values(&self) -> u32 {
        self.resources.as_ref().map_or(0, |resources| resources.known.get())
    }

    /// The elements of a scope find what the form has.
    pub(super) fn is_right_in(&self, scope: u64, changes: u64) {
        let Some(resources) = &self.resources else { return };
        let (known, _) = resources.right.get();
        resources.right.set((if known == 0 || known == scope { scope } else { MANY }, changes));
    }

    /// Whether the elements of the only scope that has the form found what it has after so many changes of resources.
    pub(super) fn is_right_at(&self, changes: u64) -> bool {
        self.resources.as_ref().is_some_and(|resources| {
            let (scope, seen) = resources.right.get();
            scope != 0 && scope != MANY && seen == changes
        })
    }

    /// The form of the set for `element`: the first one all of whose values are those the element finds, or a new one.
    /// `before`: the one that elements like it had. `None` where each element finds values of its own.
    pub fn in_scope_of(self: &Rc<Self>, element: &StyledElement, before: Option<Rc<StyleSet>>) -> Option<Rc<StyleSet>> {
        /// Of the forms that elements have at a time. With more of them few would share one.
        const MOST: usize = 8;
        let forms: SmallVec<[Rc<StyleSet>; 4]> = before.into_iter().chain(self.forms.borrow().iter().filter_map(Weak::upgrade)).collect();
        let mut found: SmallVec<[Option<Given>; 8]> = smallvec::smallvec![None; self.looked_up.len()];
        for form in &forms {
            if form.has_what(element, &mut found)? {
                return Some(form.clone());
            }
        }
        let mut forms = self.forms.borrow_mut();
        forms.retain(|form| form.strong_count() > 0);
        if forms.len() >= MOST {
            return None;
        }
        let form = Self::make(self.rules.to_vec(), self.class, self.batches, Some(self));
        form.is_single.set(self.is_single.get());
        for (place, given) in found.into_iter().enumerate() {
            given.into_iter().for_each(|given| form.give(place, given));
        }
        forms.push(Rc::downgrade(&form));
        Some(form)
    }

    /// Whether every value the form has is what `element` finds. `found`: what it is known to find. `None` where something it
    /// finds is not for others.
    fn has_what(&self, element: &StyledElement, found: &mut [Option<Given>]) -> Option<bool> {
        let resources = self.resources.as_ref()?;
        for (place, known) in resources.values.iter().enumerate() {
            let Some(known) = known.get() else { continue };
            let is_same = match &found[place] {
                Some(found) => found.is_same(known),
                None => {
                    let Some(looked_up) = self.look_up(place, element) else {
                        self.of_no_scope();
                        return None;
                    };
                    let is_same = looked_up.is_same(known);
                    // Equal values have one entry, whichever form gives them: between two such forms nothing changes.
                    found[place] = Some(if is_same { known.clone() } else { looked_up });
                    is_same
                }
            };
            if !is_same {
                return Some(false);
            }
        }
        Some(true)
    }

    fn give(&self, place: usize, given: Given) {
        if let Some(resources) = &self.resources {
            if resources.values[place].set(given).is_ok() {
                resources.known.set(resources.known.get() + 1);
            }
        }
    }

    /// What `element` finds for a setter of a resource, as the entry of an element gives it (`ResourceEntry`); `None` where
    /// it is not a value for others too.
    fn look_up(&self, place: usize, element: &StyledElement) -> Option<Given> {
        let (rule, entry) = self.looked_up[place];
        let entry = &self.rules[rule as usize].entries[entry as usize];
        let EntryKind::Resource(setter) = &entry.kind else { return None };
        let SetterValue::BindingBase(binding) = setter.value()? else { return None };
        let look = || {
            let before = shared_lookups::stamp();
            let found = (*binding).resolve_resource(element, entry.property, &mut ResourceFound::default());
            (shared_lookups::stamp() == before).then_some(found)
        };
        // A resource that is made the first time it is asked for may change others by that; the second time it is there. One
        // that is made for each question is no value for others.
        let value = look().or_else(look)???;
        let is_unset = value.is::<UnsetValueType>();
        let value = if is_unset { entry.property.routes().route_get_default_value(self.class) } else { value };
        let is_value = value.value_type_id() == entry.property.property_type() && entry.property.is_valid_value((*value).as_any());
        is_value.then(|| Given { entry: Rc::new(FixedValueEntry { property: entry.property, value: value.clone() }), value, is_unset })
    }

    /// Something is not for others: from now on each element looks up its own values.
    fn of_no_scope(&self) {
        self.has_unshared.set(true);
        if let Some(resources) = &self.resources {
            resources.of.has_unshared.set(true);
        }
    }

    /// Looks up the resources that a state with the rules in `on` can be asked for: for each property those of the strongest
    /// rules down to the first with a value. Whether elements share them.
    fn look_up_for(&self, on: &On, element: Option<&StyledElement>) -> bool {
        let Some(resources) = &self.resources else { return true };
        if resources.known.get() as usize == resources.values.len() {
            return true;
        }
        let Some(element) = element else { return false };
        let mut index = 0;
        while index < self.by_property.len() {
            let group = self.of_property(self.by_property[index].0);
            index += group.len();
            for (_, rule, entry) in group.iter().rev().filter(|(_, rule, _)| is_on(on, *rule as usize)) {
                match &self.rules[*rule as usize].entries[*entry as usize].kind {
                    EntryKind::Shared { .. } => break,
                    EntryKind::Own(_) => {}
                    EntryKind::Resource(_) => {
                        let Ok(place) = self.looked_up.binary_search(&(*rule, *entry)) else { return false };
                        if resources.values[place].get().is_none() {
                            let Some(given) = self.look_up(place, element) else {
                                self.of_no_scope();
                                return false;
                            };
                            self.give(place, given);
                        }
                        break;
                    }
                }
            }
        }
        true
    }

    /// The value a setter of a resource gives in this form, if a state asked for it.
    pub fn given(&self, rule: u32, place: u32) -> Option<&Given> {
        let resources = self.resources.as_ref()?;
        resources.values[self.looked_up.binary_search(&(rule, place)).ok()?].get()
    }

    /// Whether the rules test a class of the templated parent.
    pub fn asks_parent(&self) -> bool {
        self.parent != 0 || self.high.last().is_some_and(|class| class & OF_PARENT != 0)
    }

    /// The classes of the element that the rules test, all bits when some have none.
    pub fn asked(&self) -> Mask {
        if self.high.first().is_some_and(|class| class & OF_PARENT == 0) { Mask::MAX } else { self.own }
    }

    /// Adds classes to the key of a state: those of the element, or of its templated parent.
    pub fn add_classes(&self, key: &mut Key, is_parent: bool, mask: Mask, high: &[u32]) {
        let (asked, to) = if is_parent { (self.parent, &mut key.parent) } else { (self.own, &mut key.own) };
        *to = mask & asked;
        if !self.high.is_empty() && !high.is_empty() {
            let of = |class: &u32| if is_parent { class | OF_PARENT } else { *class };
            key.high.extend(high.iter().map(of).filter(|class| self.high.binary_search(class).is_ok()));
            key.high.sort_unstable();
        }
    }

    /// The state for a key. `None` in a form of a set, where `element` finds a resource that is not for others.
    pub fn state(self: &Rc<Self>, key: Key, element: Option<&StyledElement>) -> Option<StateRef> {
        if let Some((_, state)) = self.states.borrow().iter().find(|(known, _)| *known == key) {
            return Some(StateRef::new(self, *state));
        }
        let has = |is_parent: bool, test: &ClassTest| {
            let (mask, of) = if is_parent { (key.parent, OF_PARENT) } else { (key.own, 0) };
            !test.is_twice && mask & test.mask == test.mask && test.high.iter().all(|class| key.high.contains(&(class | of)))
        };
        let state = self.state_where(&key.open, &has, element)?;
        self.states.borrow_mut().push((key, state));
        Some(StateRef::new(self, state))
    }

    /// The state where `has` tells of the classes, one test after the other: for lists that have a class twice.
    pub fn state_by_tests(self: &Rc<Self>, open: &[u64], has: &dyn Fn(bool, &ClassTest) -> bool, element: Option<&StyledElement>) -> Option<StateRef> {
        Some(StateRef::new(self, self.state_where(open, has, element)?))
    }

    fn state_where(self: &Rc<Self>, open: &[u64], has: &dyn Fn(bool, &ClassTest) -> bool, element: Option<&StyledElement>) -> Option<NonNull<StyleState>> {
        let mut on: On = smallvec::smallvec![0; self.rules.len().div_ceil(64).max(1)];
        for (index, rule) in self.rules.iter().enumerate() {
            let is = match &rule.when {
                None => true,
                Some(When::Open) => {
                    let place = self.open.binary_search(&(index as u32)).expect("the rule is open");
                    open[place / 64] >> (place % 64) & 1 != 0
                }
                Some(when) => when.holds(has),
            };
            if is {
                set_on(&mut on, index, true);
            }
        }
        // Before anything is borrowed: a resource may be made for it.
        self.look_up_for(&on, element).then(|| self.state_with(on))
    }

    fn state_with(self: &Rc<Self>, on: On) -> NonNull<StyleState> {
        let mut all = self.all.borrow_mut();
        if let Some(state) = all.iter().find(|state| state.on == on) {
            return NonNull::from(&**state);
        }
        let mut winners: Vec<Winner> = Vec::new();
        let mut bits = 0;
        let mut index = 0;
        while index < self.by_property.len() {
            let id = self.by_property[index].0;
            let group = self.of_property(id);
            index += group.len();
            let Some((_, rule, place)) = group.iter().rev().find(|(_, rule, _)| is_on(&on, *rule as usize)) else { continue };
            if self.is_kept(id) {
                continue;
            }
            let index_of_rule = *rule;
            let rule = &self.rules[index_of_rule as usize];
            let given = self.given(index_of_rule, *place);
            let entry = &rule.entries[*place as usize];
            let (shared, value) = match (&entry.kind, given) {
                (EntryKind::Shared { entry, value, .. }, _) => (entry, value),
                (_, Some(given)) => (&given.entry, &given.value),
                _ => continue,
            };
            bits |= presence(id);
            let data: &dyn AnyValue = &**value;
            winners.push(Winner {
                property: entry.property,
                priority: rule.priority,
                entry: shared.clone(),
                value: value.clone(),
                data: data.as_any() as *const dyn std::any::Any as *const (),
            });
        }
        let serial = SERIAL.with(|serial| serial.replace(serial.get() + 1));
        all.push(Box::new(StyleState {
            set: Rc::as_ptr(self),
            serial,
            on,
            presence: bits,
            ids: winners.iter().map(|winner| winner.property.id()).collect(),
            winners: winners.into(),
            edges: RefCell::default(),
        }));
        NonNull::from(&**all.last().expect("a state was added"))
    }

    pub(super) fn known_without(&self, type_: FrameType) -> Option<Option<Rc<StyleSet>>> {
        self.without.borrow().iter().find(|(known, _)| *known == type_).map(|(_, set)| set.clone())
    }

    pub(super) fn remember_without(&self, type_: FrameType, set: Option<Rc<StyleSet>>) {
        self.without.borrow_mut().push((type_, set));
    }

    pub(super) fn known_with(&self, other: &Rc<StyleSet>) -> Option<Rc<StyleSet>> {
        let with = self.with.borrow();
        with.iter().find(|(known, _, _)| *known == Rc::as_ptr(other)).map(|(_, _, set)| set.clone())
    }

    pub(super) fn remember_with(&self, other: &Rc<StyleSet>, set: Rc<StyleSet>) {
        let mut with = self.with.borrow_mut();
        if with.len() >= 16 {
            with.clear();
        }
        with.push((Rc::as_ptr(other), other.clone(), set));
    }

    pub(super) fn has_links(&self) -> bool {
        !self.without.borrow().is_empty() || !self.with.borrow().is_empty() || !self.batched.borrow().is_empty()
    }

    /// Lets go of other sets, which may hold this one.
    pub(super) fn forget(&self) {
        self.without.borrow_mut().clear();
        self.with.borrow_mut().clear();
        self.batched.borrow_mut().clear();
    }
}

impl StyleState {
    /// The set, held.
    pub fn set_rc(&self) -> Rc<StyleSet> {
        // SAFETY: the pointer came from `Rc::as_ptr`, and who has the state holds the set.
        unsafe {
            Rc::increment_strong_count(self.set);
            Rc::from_raw(self.set)
        }
    }

    /// A hold on the state.
    #[inline]
    pub fn hold(&self) -> StateRef {
        // SAFETY: as in `set_rc`.
        unsafe { Rc::increment_strong_count(self.set) };
        StateRef(NonNull::from(self))
    }

    #[inline]
    pub fn set(&self) -> &StyleSet {
        // SAFETY: a state is a part of its set, and who has the state (`StateRef`) holds the set.
        unsafe { &*self.set }
    }

    /// The value the state has for a property, if elements have it without an effective value.
    #[inline]
    pub fn winner(&self, id: u32) -> Option<&Winner> {
        if self.presence & presence(id) == 0 {
            return None;
        }
        self.ids.iter().position(|known| *known == id).map(|index| &self.winners[index])
    }

    pub fn winners(&self) -> &[Winner] {
        &self.winners
    }

    /// Whether the value of a resource in the set is one the elements in this state were found to share: no stronger rule that
    /// is on has a value of its own for the property (`StyleSet::look_up_for`).
    pub fn asks(&self, rule: u32, place: u32) -> bool {
        let set = self.set();
        if !set.is_form() || !is_on(&self.on, rule as usize) {
            return false;
        }
        let id = set.rules[rule as usize].entries[place as usize].property.id();
        let mut stronger = self.on_for(id).take_while(|giver| *giver != (rule, place));
        !stronger.any(|(rule, place)| !matches!(set.rules[rule as usize].entries[place as usize].kind, EntryKind::Own(_)))
    }

    /// The rules that are on and have the property, from the strongest to the weakest.
    pub fn on_for(&self, id: u32) -> impl Iterator<Item = (u32, u32)> + '_ {
        let of = self.set().of_property(id).iter().rev();
        of.filter(|(_, rule, _)| is_on(&self.on, *rule as usize)).map(|(_, rule, place)| (*rule, *place))
    }
}

/// An element's hold on its state: the state and, through it, the set.
pub(crate) struct StateRef(NonNull<StyleState>);

impl StateRef {
    fn new(set: &Rc<StyleSet>, state: NonNull<StyleState>) -> Self {
        std::mem::forget(set.clone());
        Self(state)
    }

    /// Gives the hold away as the address of the state.
    pub fn into_raw(self) -> *const StyleState {
        let state = self.0.as_ptr() as *const StyleState;
        std::mem::forget(self);
        state
    }

    /// # Safety
    /// `state` came from [`into_raw`](Self::into_raw), whose hold this takes.
    pub unsafe fn from_raw(state: *const StyleState) -> Self {
        // SAFETY: the address of a state.
        Self(unsafe { NonNull::new_unchecked(state as *mut StyleState) })
    }
}

impl Clone for StateRef {
    fn clone(&self) -> Self {
        self.hold()
    }
}

impl Drop for StateRef {
    fn drop(&mut self) {
        // SAFETY: the count this hold has.
        unsafe { Rc::decrement_strong_count(self.set) };
    }
}

impl std::ops::Deref for StateRef {
    type Target = StyleState;

    #[inline]
    fn deref(&self) -> &StyleState {
        // SAFETY: the set is held, and it keeps its states where they are for as long as it lives.
        unsafe { self.0.as_ref() }
    }
}

impl PartialEq for StateRef {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

/// Where a change is told among the others: what gives the new value comes first from the strongest rule, then the
/// properties that have none any more, by number downwards.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Place {
    /// Where it stands.
    Here,
    /// Of a setter: the rule, as its distance from the strongest, and the setter in it.
    Of(u32, u32),
    /// Of a property without a value: its number, as the distance from the largest.
    Lost(u32),
}

impl Place {
    pub fn of(state: &StyleState, rule: u32, place: u32) -> Self {
        Place::Of(state.set().rules.len() as u32 - 1 - rule, place)
    }

    /// The end of the rule it is in.
    pub fn end_of_rule(self) -> Self {
        if let Place::Of(rule, _) = self { Place::Of(rule, u32::MAX) } else { self }
    }
}

/// A change of a property: the values before and after, or the default where the state has none.
#[derive(Clone)]
pub(crate) struct Change {
    pub property: &'static FerroProperty,
    /// The values before and after, `None` where the property has no value from the state there.
    pub old: Option<Winner>,
    pub new: Option<Winner>,
    /// The value is another one. Where it is not, only who gives it changed.
    pub is_other: bool,
    /// The default value, for a property that has no value on one side.
    default: Option<BoxedValue>,
    /// The property has an effective value at the elements, before or after.
    pub is_kept: bool,
    pub place: Place,
    /// The rule that turned and whose look tells it, after a change of classes.
    pub by: u32,
    /// The first rule with several properties that turned and that the look at this property alone comes to where no setter
    /// before it has a value.
    pub meets: Option<Place>,
}

impl Change {
    fn side<'a>(&'a self, side: &'a Option<Winner>) -> &'a dyn AnyValue {
        match side {
            Some(winner) => &*winner.value,
            None => &**self.default.as_ref().expect("a side without a value has the default"),
        }
    }

    pub fn old_value(&self) -> &dyn AnyValue {
        self.side(&self.old)
    }

    pub fn new_value(&self) -> &dyn AnyValue {
        self.side(&self.new)
    }

    pub fn priority(&self) -> BindingPriority {
        self.new.as_ref().map_or(BindingPriority::Unset, |new| new.priority)
    }
}

/// What changes when an element goes from one state to another, in the order in which it is told.
pub(crate) struct Edge {
    pub changes: Box<[Change]>,
    /// The changes from here on are told by one look at every property; those before by a look at each.
    pub all_from: usize,
    /// The reference looks at every property on this edge (a rule with several setters turns, or the rules change): a
    /// value that a look changes (a current value, an explicit coercion) may change too.
    pub looks_at_all: bool,
    /// For each place in `changes`, the presence bits of the properties from there on that had a value before: what an
    /// element that has told the changes before that place still reads from its old state. Made the first time asked.
    untold_old: std::cell::OnceCell<Box<[u64]>>,
}

fn change(
    property: &'static FerroProperty,
    class: &'static TypeInfo,
    old: Option<Winner>,
    new: Option<Winner>,
    is_kept: bool,
) -> Change {
    let default = (!is_kept && (old.is_none() || new.is_none())).then(|| property.routes().route_get_default_value(class));
    let mut change = Change { property, old, new, is_other: true, default, is_kept, place: Place::Here, by: 0, meets: None };
    if !is_kept {
        change.is_other = !change.old_value().value_eq(change.new_value());
    }
    change
}

/// The properties a state gives values for, the strongest rule first, each once.
fn in_order(state: &StyleState) -> Vec<&'static FerroProperty> {
    let mut order: Vec<&'static FerroProperty> = Vec::new();
    let set = state.set();
    for index in (0..set.rules.len()).rev().filter(|index| is_on(&state.on, *index)) {
        for entry in set.rules[index].entries.iter() {
            if !order.iter().any(|known| known.id() == entry.property.id()) {
                order.push(entry.property);
            }
        }
    }
    order
}

/// What gives a kept property its value, for comparing two states: the rules that are on, or the values of their resources.
fn givers(state: Option<&StyleState>, id: u32) -> Vec<(*const (), u32)> {
    state.map_or(Vec::new(), |state| {
        let set = state.set();
        let of = |(rule, place)| match set.given(rule, place) {
            Some(given) => (Rc::as_ptr(&given.entry) as *const (), u32::MAX),
            None => (Rc::as_ptr(&set.rules[rule as usize]) as *const (), place),
        };
        state.on_for(id).map(of).collect()
    })
}

/// Whether elements can have a value of the property without an effective value.
pub(super) fn can_be_plain(property: &'static FerroProperty) -> bool {
    !property.inherits() && property.notifying().is_none() && !property.styled_codec().has_coercion()
}

impl Edge {
    pub fn new(changes: Box<[Change]>, all_from: usize, looks_at_all: bool) -> Edge {
        Edge { changes, all_from, looks_at_all, untold_old: std::cell::OnceCell::new() }
    }

    /// The presence bits of the properties that change at `told` and after and had a value before.
    pub fn untold_old(&self, told: usize) -> u64 {
        let bits = self.untold_old.get_or_init(|| {
            let mut bits = vec![0u64; self.changes.len() + 1];
            for (at, change) in self.changes.iter().enumerate().rev() {
                let own = if change.old.is_some() { crate::property_store::bloom_bit(change.property.id()) } else { 0 };
                bits[at] = bits[at + 1] | own;
            }
            bits.into()
        });
        bits.get(told).copied().unwrap_or(0)
    }

    /// All that differs, as one evaluation of every property tells it: the winners, the strongest rule first, and then
    /// the properties without a value any more, by number downwards.
    fn full(from: Option<&StyleState>, to: Option<&StyleState>, class: &'static TypeInfo) -> Edge {
        let mut order = to.map_or(Vec::new(), in_order);
        let mut lost: Vec<_> = from.map_or(Vec::new(), in_order);
        lost.retain(|property| !order.iter().any(|known| known.id() == property.id()));
        lost.sort_by_key(|property| std::cmp::Reverse(property.id()));
        order.extend(lost);
        let of = |property: &'static FerroProperty| {
            let mut change = Self::of(property, from, to, class)?;
            let giver = to.and_then(|to| to.on_for(property.id()).next().map(|(rule, place)| Place::of(to, rule, place)));
            change.place = giver.unwrap_or(Place::Lost(u32::MAX - property.id()));
            Some(change)
        };
        Edge::new(order.into_iter().filter_map(of).collect(), 0, true)
    }

    fn of(
        property: &'static FerroProperty,
        from: Option<&StyleState>,
        to: Option<&StyleState>,
        class: &'static TypeInfo,
    ) -> Option<Change> {
        let id = property.id();
        let is_kept = |state: Option<&StyleState>| state.is_some_and(|state| state.set().is_kept(id));
        let old = from.and_then(|state| state.winner(id)).cloned();
        let new = to.and_then(|state| state.winner(id)).cloned();
        if is_kept(from) || is_kept(to) {
            // A value that no effective value has yet gets one, also when who gives it stays.
            let moves = old.is_some() && is_kept(to) || givers(from, id) != givers(to, id);
            return moves.then(|| change(property, class, old, new, true));
        }
        let is_same = match (&old, &new) {
            (Some(old), Some(new)) => old.priority == new.priority && Rc::ptr_eq(&old.entry, &new.entry),
            (None, None) => true,
            _ => false,
        };
        (!is_same).then(|| change(property, class, old, new, false))
    }

    /// What a change of classes tells: each rule that turns, the strongest first, has its only property looked at, or,
    /// with several, every property. The look at one property goes from the strongest rule down to the one that gives
    /// the value; where it meets a rule with several that turns, every property is looked at. `held`: the priority of a
    /// value that the property keeps whatever the rules say (a local one, or one set over that of a style).
    pub fn turned(from: &StyleState, to: &StyleState, held: &dyn Fn(u32) -> Option<BindingPriority>) -> Edge {
        let set = to.set();
        let turns = |index: usize| is_on(&from.on, index) != is_on(&to.on, index);
        let mut changes: Vec<Change> = Vec::new();
        let mut all_from = None;
        for index in set.in_told_order().filter(|index| turns(*index)) {
            match &*set.rules[index].entries {
                [] => continue,
                [entry] => {
                    let id = entry.property.id();
                    let mut found = held(id);
                    let mut is_given = false;
                    // The rule with several properties that turns and that the look met: then every property is looked at.
                    let mut meets = None;
                    for (_, rule, _) in set.of_property(id).iter().rev() {
                        let rule = *rule as usize;
                        let priority = set.rules[rule].priority;
                        if found.is_some_and(|found| found < priority) {
                            break;
                        }
                        if turns(rule) && set.rules[rule].entries.len() > 1 {
                            meets = Some(Place::of(to, rule as u32, 0));
                            break;
                        }
                        if is_on(&to.on, rule) && found.is_none_or(|found| priority < found) {
                            found = Some(priority);
                            is_given = true;
                        }
                    }
                    // The look gave the value before it met the other rule.
                    if meets.is_none() || is_given {
                        if !changes.iter().any(|change| change.property.id() == id) {
                            let change = Self::of(entry.property, Some(from), Some(to), set.class);
                            changes.extend(change.map(|change| Change { by: index as u32, meets, ..change }));
                        }
                    }
                    if meets.is_none() {
                        continue;
                    }
                }
                // A rule with several properties: every property is looked at.
                _ => {}
            }
            all_from = Some(changes.len());
            for change in Self::full(Some(from), Some(to), set.class).changes.into_vec() {
                if !changes.iter().any(|known| known.property.id() == change.property.id()) {
                    changes.push(Change { by: index as u32, ..change });
                }
            }
            break;
        }
        let count = changes.len();
        Edge::new(changes.into(), all_from.unwrap_or(count), all_from.is_some())
    }

    pub fn nothing() -> Edge {
        Edge::new(Box::default(), 0, false)
    }

    /// The values of a state, all of them untold.
    pub fn untold(to: &StyleState) -> Edge {
        let class = to.set().class;
        let of = |winner: &Winner| change(winner.property, class, None, Some(winner.clone()), false);
        Edge::new(to.winners.iter().map(of).collect(), 0, true)
    }

    /// The edge between two states. `turned`: the classes changed, the rules are the same.
    pub fn between(from: Option<&StyleState>, to: Option<&StyleState>, turned: bool) -> Rc<Edge> {
        let (keeper, other) = match (from, to) {
            (Some(from), to) => (from, to.map_or(0, |to| to.serial)),
            (None, Some(to)) => (to, 0),
            (None, None) => return Rc::new(Edge::new(Box::default(), 0, false)),
        };
        // To the keeper itself is from nothing.
        let other = if from.is_none() { keeper.serial } else { other };
        if let Some((_, _, edge)) = keeper.edges.borrow().iter().find(|(serial, kind, _)| *serial == other && *kind == turned) {
            return edge.clone();
        }
        let class = keeper.set().class;
        let edge = Rc::new(match (turned, from, to) {
            (true, Some(from), Some(to)) => Edge::turned(from, to, &|_| None),
            _ => Edge::full(from, to, class),
        });
        if let (Some(from), Some(to)) = (from, to) {
            to.set().is_led_to_by(from);
        }
        let mut edges = keeper.edges.borrow_mut();
        let old = if edges.len() >= 64 { std::mem::take(&mut *edges) } else { Vec::new() };
        edges.push((other, turned, edge.clone()));
        drop(edges);
        // Not while the edges are borrowed: a value may be the last that holds an element with a state of its own.
        drop(old);
        edge
    }
}
