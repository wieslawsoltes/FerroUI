//! What elements share: rules, the sets of rules that elements match, the states of a set, and the edges between states.

use super::compile::{ClassTest, When};
use super::names::Mask;
use crate::controls::Classes;
use crate::data::BindingPriority;
use crate::property_store::{FramePriority, FrameType, IValueEntry, TemplateShape};
use crate::styling::{Setter, SetterBase, StyleBase, StyleInstance};
use crate::{AnyValue, BoxedValue, FerroProperty, TypeInfo, WeakRef};
use ferroui_system::collections::SharedSort;
use smallvec::SmallVec;
use std::cell::{Cell, RefCell};
use std::ptr::NonNull;
use std::rc::Rc;

#[cfg(feature = "language-binding")]
use super::found::{Asked, Found, Resource};
#[cfg(feature = "language-binding")]
use std::rc::Weak;

/// Without a language binding no set has more than its rules.
#[cfg(not(feature = "language-binding"))]
enum Found {}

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
    /// The setter is the entry of every element.
    Shared(Winner),
    /// A binding or a template: every element has an entry of its own, made when its value is asked for.
    Own(Rc<Setter>),
}

impl RuleEntry {
    /// Whether the setter follows a resource.
    pub fn follows_resource(&self) -> bool {
        matches!(&self.kind, EntryKind::Own(setter) if setter.resource().is_some())
    }

    /// The binding of a setter that follows a resource.
    pub fn resource(&self) -> Option<Rc<dyn crate::data::BindingBase>> {
        let EntryKind::Own(setter) = &self.kind else { return None };
        match setter.value()? {
            crate::styling::SetterValue::BindingBase(binding) if binding.is_resource_reference() => Some(binding),
            _ => None,
        }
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

/// What a setter gives every element for which it wins. It is made once, with the rule or with the resource that was found, and all states where the setter
/// wins point to it: two states of one set have the same values but for a few.
#[derive(Clone)]
pub(crate) struct Winner {
    pub property: &'static FerroProperty,
    pub entry: Rc<dyn IValueEntry>,
    pub value: BoxedValue,
    /// The value itself, of the value type of the property.
    data: *const (),
    pub priority: BindingPriority,
    /// An element can have the value without an effective value.
    pub is_plain: bool,
}

impl Winner {
    pub fn new(property: &'static FerroProperty, entry: Rc<dyn IValueEntry>, value: BoxedValue, priority: BindingPriority, is_plain: bool) -> Self {
        let given: &dyn AnyValue = &*value;
        let data = given.as_any() as *const dyn std::any::Any as *const ();
        Self { property, entry, value, data, priority, is_plain }
    }

    /// Where the value is, of the value type of the property. The box of the winner keeps it there.
    #[inline(always)]
    pub fn data(&self) -> *const () {
        self.data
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

/// What a [`Key`] says of an element whose set goes by classes ([`StyleSet::goes_by_classes`]): the classes that the rules ask for, a bit for each of
/// [`StyleSet::high`] and a bit for each open rule.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct By {
    own: Mask,
    parent: Mask,
    high: u64,
    open: u64,
}

/// The classes of an element that the rules of a set ask for.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct AskedClasses {
    /// Their bits, all bits when some have none.
    pub bits: Mask,
    /// The [marks](super::names::text_mark) of their texts.
    pub marks: u64,
}

impl AskedClasses {
    #[inline]
    pub fn is_none(&self) -> bool {
        self.bits == 0
    }
}

/// The states of a set by what decides them. Nearly every set is [plain](StyleSet::is_plain): its states are looked for by one number, and a list of them is
/// a sixth as long as one with whole keys.
enum States {
    ByOwn(Vec<(Mask, NonNull<StyleState>)>),
    ByKey(Vec<(Key, NonNull<StyleState>)>),
}

/// The rules an element matches by its structure, weakest first. What is on is said by its states.
pub(crate) struct StyleSet {
    pub rules: Box<[Rc<Rule>]>,
    /// The classes of the element that turn a rule on or off, and those of the templated parent.
    pub own: Mask,
    pub parent: Mask,
    /// The [marks](super::names::text_mark) of all classes of the element that turn a rule on or off.
    marks: u64,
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
    /// Where those of each rule begin.
    own_starts: Box<[u32]>,
    /// The properties of which one look can become a look at all: a rule that turns has only this one, and another that
    /// turns has more.
    pub uncertain: Box<[u32]>,
    states: RefCell<States>,
    all: RefCell<Vec<Box<StyleState>>>,
    /// The version of the setters that was looked at last, and whether one gives another value than the states have.
    looked_at: Cell<(u32, bool)>,
    /// An element was told the values of the set.
    pub is_met: Cell<bool>,
    /// Some of the rules come from the styles of one element.
    pub is_single: Cell<bool>,
    /// The kinds of rules there are, a bit for each.
    pub kinds: u8,
    /// The kinds of rules of which a setter names a resource, a bit for each.
    pub naming: u8,
    /// When the kinds of rules came, two bits for each: those of a lower number are told of a change of classes first.
    /// And the order in which the rules are told, where it is not from the strongest down.
    pub batches: u8,
    /// The classes of the element and of its templated parent and what its activators say decide which rules are on, few enough to compare in one step
    /// ([`By`]): where a change of them leads is the same for every element in a state ([`StyleState::turn`]), but for one that holds a value of a property
    /// of `uncertain`.
    pub goes_by_classes: bool,
    /// The classes of the element alone decide which rules are on, and nothing runs at an element beside its values: no animations, and nobody who
    /// tells it of a rule. Entries of its own it makes when it is asked for them.
    pub is_plain: bool,
    told_order: Option<Box<[u32]>>,
    /// The sets with the same rules in other batches.
    batched: RefCell<SmallVec<[Rc<StyleSet>; 1]>>,
    /// The set without the rules of a kind.
    without: RefCell<SmallVec<[(FrameType, Option<Rc<StyleSet>>); 1]>>,
    /// The set with the rules of another one as well.
    with: RefCell<SmallVec<[(*const StyleSet, Rc<StyleSet>, Rc<StyleSet>); 1]>>,
    /// The setters that follow a resource, by rule and place, but for a set whose elements keep what they find.
    #[cfg(feature = "language-binding")]
    pub resources: Rc<[Resource]>,
    /// A property has a setter that follows a resource and one with a binding, whose value may be none: which of them gives the value is known by the
    /// element alone.
    #[cfg(feature = "language-binding")]
    pub(super) mixes: bool,
    /// The set with the rules alone, and what was found, for a set that has some.
    #[cfg(feature = "language-binding")]
    pub(super) found: Option<Found>,
    /// The sets with these rules and what was found, or, for one of those, the sets that were told it in another order; and the one whose elements keep
    /// what they find.
    #[cfg(feature = "language-binding")]
    pub(super) made: RefCell<Vec<Weak<StyleSet>>>,
    #[cfg(feature = "language-binding")]
    pub(super) alone: RefCell<Weak<StyleSet>>,
}

/// Where an element went from a state.
struct Turn {
    /// The classes it had then and what its activators said.
    by: By,
    to: NonNull<StyleState>,
    /// What changed, none where it stayed.
    edge: Option<Rc<Edge>>,
}

/// A set with some of its rules on: what every element in this state has.
pub(crate) struct StyleState {
    set: *const StyleSet,
    pub serial: u64,
    pub on: On,
    /// The presence bits of all properties the state has a value for.
    pub presence: u64,
    /// The properties the state has a value for, by number, and what gives it: of a rule or of a found resource of the set.
    winners: Box<[(u32, NonNull<Winner>)]>,
    /// Where elements go from here, by the number of the state and whether their classes changed. Most states have one or two edges.
    edges: RefCell<Vec<(u64, Rc<Edge>)>>,
    /// The properties that have their value from an entry an element makes for itself: so many entries it makes, nearly always.
    pub own_givers: u32,
    /// Where elements went from here. The states are of the same set.
    turns: RefCell<Vec<Turn>>,
    /// A resource of a rule that is on is not found yet: no element has the state, but one with more (`found::complete`), of which it knows some.
    #[cfg(feature = "language-binding")]
    pub(super) misses_some: bool,
    /// A bit for each setter of a resource that gives its property the value, by its number, and the presence bits of those properties.
    #[cfg(feature = "language-binding")]
    pub(super) follows: (On, u64),
    #[cfg(feature = "language-binding")]
    pub(super) asked: RefCell<Vec<Asked>>,
    /// For which elements all resources of the state were looked for last ([`found::find_anew`](super::found::find_anew)).
    #[cfg(feature = "language-binding")]
    pub(super) looked: RefCell<Option<Rc<crate::controls::shared_lookups::Looked>>>,
}

crate::ferro_thread_local! {
    static SERIAL: Cell<u64> = const { Cell::new(1) };
}

#[cfg(test)]
crate::ferro_thread_local! {
    /// How many sets were made.
    pub(super) static SETS_MADE: Cell<u32> = const { Cell::new(0) };
    /// How many edges were put in the order in which a template has them told.
    pub(crate) static EDGES_OF_TEMPLATES: Cell<u32> = const { Cell::new(0) };
}

#[inline]
fn presence(id: u32) -> u64 {
    1 << (id & 63)
}

/// Whether an element can have a value of the property without an effective value: nobody but the element has it, and no class changes it.
pub(super) fn can_be_plain(property: &'static FerroProperty) -> bool {
    !property.inherits() && property.notifying().is_none() && !property.has_coercion()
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

    /// The set with the same rules and what was found.
    #[cfg(feature = "language-binding")]
    pub(super) fn make_with(&self, found: Found) -> Rc<Self> {
        let set = Self::make(self.rules.to_vec(), self.class, self.batches, Some(found));
        set.is_single.set(self.is_single.get());
        set.is_met.set(self.is_met.get());
        set
    }

    /// The set as the styles gave it, which others are made from.
    pub fn base(self: &Rc<Self>) -> Rc<Self> {
        #[cfg(feature = "language-binding")]
        if let Some(found) = &self.found {
            return found.base().clone();
        }
        self.clone()
    }

    /// The set whose places the elements keep their own entries at: the same one whatever they found.
    pub fn layout(&self) -> *const StyleSet {
        #[cfg(feature = "language-binding")]
        if let Some(Found::Shared(base, ..)) = &self.found {
            return Rc::as_ptr(base);
        }
        self
    }

    fn make(mut rules: Vec<Rc<Rule>>, class: &'static TypeInfo, batches: u8, found: Option<Found>) -> Rc<Self> {
        #[cfg(test)]
        SETS_MADE.set(SETS_MADE.get() + 1);
        // The order of `ValueStore::insert_frame`: behind all that are weaker or equal.
        rules.sort_shared_by_key(|rule| std::cmp::Reverse(rule.rank));
        #[cfg(feature = "language-binding")]
        let resources: Rc<[Resource]> = match &found {
            Some(Found::Alone(_)) => Rc::default(),
            Some(Found::Shared(base, ..)) => base.resources.clone(),
            None => {
                let of = rules.iter().enumerate().flat_map(|(index, rule)| rule.entries.iter().enumerate().map(move |(place, entry)| (index, place, entry)));
                of.filter_map(|(index, place, entry)| Resource::of(index as u32, place as u32, entry)).collect()
            }
        };
        #[cfg(feature = "language-binding")]
        let follows_resource = |index: usize, place: usize| resources.iter().any(|resource| (resource.rule, resource.place) == (index as u32, place as u32));
        #[cfg(not(feature = "language-binding"))]
        let follows_resource = |_, _| {
            let _ = &found;
            false
        };
        let (mut own, mut parent, mut marks, mut high, mut open) = (0, 0, 0, Vec::new(), Vec::new());
        let mut by_property = Vec::with_capacity(rules.iter().map(|rule| rule.entries.len()).sum());
        let mut own_entries = Vec::new();
        let mut own_starts = Vec::with_capacity(rules.len());
        let mut kept = Vec::new();
        let mut naming = 0;
        for (index, rule) in rules.iter().enumerate() {
            if let Some(when) = &rule.when {
                when.tests(&mut |is_parent, test| {
                    *(if is_parent { &mut parent } else { &mut own }) |= test.mask;
                    marks |= if is_parent { 0 } else { test.marks };
                    high.extend(test.high.iter().map(|class| if is_parent { class | OF_PARENT } else { *class }));
                });
                if when.is_open() {
                    open.push(index as u32);
                }
            }
            own_starts.push(own_entries.len() as u32);
            for (place, entry) in rule.entries.iter().enumerate() {
                let id = entry.property.id();
                by_property.push((id, index as u32, place as u32));
                match &entry.kind {
                    EntryKind::Shared(given) if given.is_plain => {}
                    EntryKind::Shared(_) => kept.push(id),
                    EntryKind::Own(_) if follows_resource(index, place) => {
                        naming |= 1 << rule.type_ as u8;
                        if !can_be_plain(entry.property) {
                            kept.push(id);
                        }
                    }
                    EntryKind::Own(_) => {
                        naming |= u8::from(entry.follows_resource()) << rule.type_ as u8;
                        kept.push(id);
                        own_entries.push((index as u32, place as u32));
                    }
                }
            }
        }
        #[cfg(feature = "language-binding")]
        let mixes = {
            let has_own = |id: u32| own_entries.iter().any(|(rule, place)| rules[*rule as usize].entries[*place as usize].property.id() == id);
            resources.iter().any(|resource| has_own(resource.property.id()))
        };
        high.sort_unstable();
        high.dedup();
        by_property.sort_shared_by(Ord::cmp);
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
            order.sort_shared_by_key(|rule| batch_of(batches, rules[*rule as usize].type_));
            order.into()
        });
        let animated = rules.iter().any(|rule| rule.animations.is_some());
        let is_plain = parent == 0 && high.is_empty() && open.is_empty() && !animated;
        Rc::new(Self {
            is_plain,
            goes_by_classes: (own != 0 || parent != 0 || !open.is_empty() || !high.is_empty()) && open.len() <= 64 && high.len() <= 64 && !animated,
            kinds: rules.iter().fold(0, |kinds, rule| kinds | 1 << rule.type_ as u8),
            naming,
            batches,
            told_order,
            batched: RefCell::default(),
            rules: rules.into(),
            own,
            parent,
            marks,
            high: high.into(),
            open: open.into(),
            animated,
            class,
            by_property: by_property.into(),
            kept: kept.into(),
            own_entries: own_entries.into(),
            own_starts: own_starts.into(),
            uncertain: uncertain.into(),
            states: RefCell::new(if is_plain { States::ByOwn(Vec::new()) } else { States::ByKey(Vec::new()) }),
            all: RefCell::default(),
            looked_at: Cell::new((crate::styling::setter::setters_version(), false)),
            is_met: Cell::new(false),
            is_single: Cell::new(false),
            without: RefCell::default(),
            with: RefCell::default(),
            #[cfg(feature = "language-binding")]
            resources,
            #[cfg(feature = "language-binding")]
            mixes,
            #[cfg(feature = "language-binding")]
            found,
            #[cfg(feature = "language-binding")]
            made: RefCell::default(),
            #[cfg(feature = "language-binding")]
            alone: RefCell::default(),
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
            EntryKind::Shared(given) => !given.entry.get_value_boxed().is_some_and(|now| Rc::ptr_eq(&now, &given.value)),
            EntryKind::Own(_) => false,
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

    /// [`layout`](Self::layout), held.
    pub fn layout_rc(self: &Rc<Self>) -> Rc<Self> {
        #[cfg(feature = "language-binding")]
        if let Some(Found::Shared(base, ..)) = &self.found {
            return base.clone();
        }
        self.clone()
    }

    /// The place of an entry among those the element makes for itself.
    #[inline]
    pub fn own_entry(&self, rule: u32, place: u32) -> Option<usize> {
        // Where the element makes all of those of the rule, or none, the place says where it is.
        let at = (self.own_starts[rule as usize] + place) as usize;
        if self.own_entries.get(at) == Some(&(rule, place)) {
            return Some(at);
        }
        self.own_entries.binary_search(&(rule, place)).ok()
    }

    /// Whether the rules test a class of the templated parent.
    pub fn asks_parent(&self) -> bool {
        self.parent != 0 || self.high.last().is_some_and(|class| class & OF_PARENT != 0)
    }

    /// The classes of the element that the rules test.
    pub fn asked(&self) -> AskedClasses {
        let has_high = self.high.first().is_some_and(|class| class & OF_PARENT == 0);
        AskedClasses { bits: if has_high { Mask::MAX } else { self.own }, marks: self.marks }
    }

    /// Whether a rule tests a class of the element, or of its templated parent, by its number.
    #[inline]
    pub fn asks_for(&self, class: u32, is_parent: bool) -> bool {
        let (asked, of) = if is_parent { (self.parent, OF_PARENT) } else { (self.own, 0) };
        match super::bit(class) {
            0 => self.high.binary_search(&(class | of)).is_ok(),
            bit => asked & bit != 0,
        }
    }

    /// The classes of the templated parent that the rules test, all bits where some have none, or where a rule is open: its activator is asked anew with
    /// every change that the element hears of.
    pub fn asked_of_parent(&self) -> Mask {
        let has_high = self.high.last().is_some_and(|class| class & OF_PARENT != 0);
        if has_high || !self.open.is_empty() { Mask::MAX } else { self.parent }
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

    /// What the classes of the element and its activators are to the rules. `None` where the list has a class twice.
    #[inline]
    pub fn by(&self, own: Option<&Classes>, open: u64) -> Option<By> {
        let mut by = By { own: 0, parent: 0, high: 0, open };
        if let Some(own) = own {
            by.own = self.asked_of(own, &mut by.high, 0)? & self.own;
        }
        Some(by)
    }

    /// Adds what the classes of the templated parent are to the rules. `None` where the list has a class twice.
    #[inline]
    pub fn add_parent(&self, by: &mut By, parent: &Classes) -> Option<()> {
        by.parent = self.asked_of(parent, &mut by.high, OF_PARENT)? & self.parent;
        Some(())
    }

    /// The classes of a list that have a bit; those without one that the rules ask for are added to `high`. `None` where the list has a class twice.
    #[inline]
    fn asked_of(&self, classes: &Classes, high: &mut u64, of: u32) -> Option<Mask> {
        let (mask, is_twice) = classes.mask_for(if of == OF_PARENT { u64::MAX } else { self.marks });
        if is_twice {
            return None;
        }
        if !self.high.is_empty() {
            *high |= self.places_in_high(classes, of);
        }
        Some(mask)
    }

    #[inline(never)]
    fn places_in_high(&self, classes: &Classes, of: u32) -> u64 {
        classes.high().iter().filter_map(|class| self.high.binary_search(&(class | of)).ok()).fold(0, |all, at| all | 1 << at)
    }

    /// The state for a key.
    pub fn state(self: &Rc<Self>, key: Key) -> StateRef {
        let known = match &*self.states.borrow() {
            States::ByOwn(states) => states.iter().find(|(known, _)| *known == key.own).map(|(_, state)| *state),
            States::ByKey(states) => states.iter().find(|(known, _)| *known == key).map(|(_, state)| *state),
        };
        StateRef::new(self, known.unwrap_or_else(|| self.state_of_new(key)))
    }

    #[inline(never)]
    fn state_of_new(self: &Rc<Self>, key: Key) -> NonNull<StyleState> {
        let has = |_: &Rule, is_parent: bool, test: &ClassTest| {
            let (mask, of) = if is_parent { (key.parent, OF_PARENT) } else { (key.own, 0) };
            !test.is_twice && mask & test.mask == test.mask && test.high.iter().all(|class| key.high.contains(&(class | of)))
        };
        let state = self.state_where(&key.open, &has);
        match &mut *self.states.borrow_mut() {
            States::ByOwn(states) => states.push((key.own, state)),
            States::ByKey(states) => states.push((key, state)),
        }
        state
    }

    /// The state of an element with these classes, whose set is plain, with the resources it finds.
    pub fn plain_state(self: &Rc<Self>, own: Mask, owner: &crate::FerroObject) -> StateRef {
        debug_assert!(self.is_plain);
        let own = own & self.own;
        let known = match &*self.states.borrow() {
            States::ByOwn(states) => states.iter().find(|(known, _)| *known == own).map(|(_, state)| *state),
            States::ByKey(_) => None,
        };
        let state = StateRef::new(self, known.unwrap_or_else(|| self.state_of_new(Key { own, ..Key::default() })));
        #[cfg(feature = "language-binding")]
        let state = super::found::complete(state, owner);
        #[cfg(not(feature = "language-binding"))]
        let _ = owner;
        state
    }

    /// The state where `has` tells of the classes, one test after the other: for lists that have a class twice.
    pub fn state_by_tests(self: &Rc<Self>, open: &[u64], has: &dyn Fn(&Rule, bool, &ClassTest) -> bool) -> StateRef {
        StateRef::new(self, self.state_where(open, has))
    }

    fn state_where(self: &Rc<Self>, open: &[u64], has: &dyn Fn(&Rule, bool, &ClassTest) -> bool) -> NonNull<StyleState> {
        let mut on: On = smallvec::smallvec![0; self.rules.len().div_ceil(64).max(1)];
        for (index, rule) in self.rules.iter().enumerate() {
            let is = match &rule.when {
                None => true,
                Some(when) => {
                    let place = if self.open.is_empty() { None } else { self.open.binary_search(&(index as u32)).ok() };
                    let is_open = place.is_some_and(|place| open[place / 64] >> (place % 64) & 1 != 0);
                    when.holds(is_open, &|is_parent, test| has(rule, is_parent, test))
                }
            };
            if is {
                set_on(&mut on, index, true);
            }
        }
        self.state_with(on)
    }

    pub(super) fn state_with(self: &Rc<Self>, on: On) -> NonNull<StyleState> {
        let mut all = self.all.borrow_mut();
        if let Some(state) = all.iter().find(|state| state.on == on) {
            return NonNull::from(&**state);
        }
        // As many as nearly every state has: the list of the state is made once, in its length.
        let mut winners: SmallVec<[(u32, NonNull<Winner>); 16]> = SmallVec::new();
        let (mut bits, mut own_givers) = (0, 0);
        let mut index = 0;
        while index < self.by_property.len() {
            let id = self.by_property[index].0;
            let group = self.of_property(id);
            index += group.len();
            let Some((_, rule, place)) = group.iter().rev().find(|(_, rule, _)| is_on(&on, *rule as usize)) else { continue };
            if self.is_kept(id) {
                own_givers += u32::from(self.own_entry(*rule, *place).is_some());
                continue;
            }
            let given = match &self.rules[*rule as usize].entries[*place as usize].kind {
                EntryKind::Shared(given) => given,
                #[cfg(feature = "language-binding")]
                EntryKind::Own(_) => match self.found_winner(*rule, *place) {
                    Some(given) => given,
                    None => continue,
                },
                #[cfg(not(feature = "language-binding"))]
                EntryKind::Own(_) => continue,
            };
            bits |= presence(id);
            winners.push((id, NonNull::from(given)));
        }
        let serial = SERIAL.with(|serial| serial.replace(serial.get() + 1));
        #[cfg(feature = "language-binding")]
        let follows = self.follows(&on);
        #[cfg(feature = "language-binding")]
        let misses_some = self.misses(&follows.0);
        all.push(Box::new(StyleState {
            set: Rc::as_ptr(self),
            serial,
            on,
            presence: bits,
            winners: winners.into_boxed_slice(),
            edges: RefCell::default(),
            own_givers,
            turns: RefCell::default(),
            #[cfg(feature = "language-binding")]
            misses_some,
            #[cfg(feature = "language-binding")]
            follows,
            #[cfg(feature = "language-binding")]
            asked: RefCell::default(),
            #[cfg(feature = "language-binding")]
            looked: RefCell::default(),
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

    /// Stays until it is told to [`forget`](Self::forget): it knows itself.
    pub(super) fn stay(self: &Rc<Self>) {
        self.batched.borrow_mut().push(self.clone());
    }

    /// Lets go of other sets, which may hold this one, and of itself.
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
        let winners = &self.winners;
        debug_assert!(!winners.is_empty());
        let mut at = winners.as_ptr();
        // SAFETY: `presence` only has bits set for entries in `winners`, so `winners` is non-empty.
        let first = unsafe { &*at };
        if first.0 == id {
            // SAFETY: it is a part of a rule or of a found resource that the set of the state holds for as long as it lives, and who has the state holds the set.
            return Some(unsafe { first.1.as_ref() });
        }
        let end = unsafe { at.add(winners.len()) };
        at = unsafe { at.add(1) };
        while at != end {
            // SAFETY: `at < end`.
            let entry = unsafe { &*at };
            if entry.0 == id {
                // SAFETY: as above.
                return Some(unsafe { entry.1.as_ref() });
            }
            at = unsafe { at.add(1) };
        }
        None
    }

    /// What gives each property the state has a value for.
    pub fn winners(&self) -> impl Iterator<Item = &Winner> {
        // SAFETY: as in `winner`.
        self.winners.iter().map(|(_, winner)| unsafe { winner.as_ref() })
    }

    /// Where an element of this state goes with the classes and activators that are `by` now, and what changes by it, none where it stays: what an element
    /// before it found ([`remember_turn`](Self::remember_turn)). The state is one of the same set, which lives as long as this one.
    #[inline]
    pub fn turn(&self, by: By) -> Option<(NonNull<StyleState>, Option<Rc<Edge>>)> {
        self.turns.borrow().iter().find(|turn| turn.by == by).map(|turn| (turn.to, turn.edge.clone()))
    }

    /// Notes where an element of this state went when its classes and activators became `by`. Only a state of the same set is noted: one of another set was
    /// found by what is around the element. Nor is one where a setter of a resource gives its first value: the element gets a set that knows so.
    pub fn remember_turn(&self, by: By, to: &StateRef) {
        if !self.set().goes_by_classes || !std::ptr::eq(self.set, to.set) || self.turn(by).is_some() {
            return;
        }
        #[cfg(feature = "language-binding")]
        if !self.keeps_order(to) {
            return;
        }
        let edge = (to.0 != NonNull::from(self)).then(|| Edge::between(Some(self), Some(to), true));
        let mut turns = self.turns.borrow_mut();
        // More are those of a program that makes up classes.
        if turns.len() >= 16 {
            turns.clear();
        }
        push_one(&mut turns, Turn { by, to: to.0, edge });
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
    /// `state` is one of the set.
    pub(super) fn new(set: &Rc<StyleSet>, state: NonNull<StyleState>) -> Self {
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
    /// Before every setter: of a value that the element has beside its rules.
    Front,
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

    /// The presence bit of the property, if it had a value before.
    fn had(&self) -> u64 {
        if self.old.is_some() { crate::property_store::bloom_bit(self.property.id()) } else { 0 }
    }
}

/// What changes when an element goes from one state to another, in the order in which it is told.
pub(crate) struct Edge {
    pub changes: Box<[Change]>,
    /// [`all_from`](Self::all_from).
    all_from: u32,
    /// The reference looks at every property on this edge (a rule with several setters turns, or the rules change): a
    /// value that a look changes (a current value, an explicit coercion) may change too.
    pub looks_at_all: bool,
    /// The presence bits of the properties that had a value before.
    had: u64,
    /// The same for each place in `changes` and the properties from there on: what an element that has told the changes before that place still reads from
    /// its old state. Made the first time asked for a place between the first and the last.
    untold_old: std::cell::OnceCell<Box<[u64]>>,
    /// The changes as an element is told them whose template gives some of the properties, by the list of its values and how many items of that it has:
    /// `None` where that is as they are here.
    of_templates: RefCell<Vec<(Rc<TemplateShape>, usize, Option<Rc<Edge>>)>>,
    /// Which of the changes nobody hears.
    #[cfg(feature = "language-binding")]
    quiet: crate::language_binding::KnownQuiet,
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

/// Adds to a list that nearly always has one item, and room for that alone then.
fn push_one<T>(list: &mut Vec<T>, item: T) {
    if list.capacity() == 0 {
        list.reserve_exact(1);
    }
    list.push(item);
}

/// The properties of an edge that is made.
type Properties = SmallVec<[&'static FerroProperty; 16]>;

/// The properties a state gives values for, the strongest rule first, each once.
fn in_order(state: &StyleState) -> Properties {
    let mut order = Properties::new();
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

/// The rules that are on for a kept property, for comparing two states.
fn givers(state: Option<&StyleState>, id: u32) -> impl Iterator<Item = (*const Rule, u32)> + '_ {
    let of = |state: &StyleState, rule: u32| Rc::as_ptr(&state.set().rules[rule as usize]);
    state.into_iter().flat_map(move |state| state.on_for(id).map(move |(rule, place)| (of(state, rule), place)))
}

/// Whether the setters of a property that are on found other resources, where the same ones are on.
#[cfg(feature = "language-binding")]
fn found_differs(from: Option<&StyleState>, to: Option<&StyleState>, id: u32) -> bool {
    fn found(state: &StyleState, id: u32) -> impl Iterator<Item = Option<*const super::found::FoundEntry>> + '_ {
        state.on_for(id).map(|(rule, place)| state.set().found_entry(rule, place).map(Rc::as_ptr))
    }
    matches!((from, to), (Some(from), Some(to)) if !std::ptr::eq(from.set, to.set) && found(from, id).ne(found(to, id)))
}

#[cfg(not(feature = "language-binding"))]
const fn found_differs(_: Option<&StyleState>, _: Option<&StyleState>, _: u32) -> bool {
    false
}

impl Edge {
    pub fn new(changes: Box<[Change]>, all_from: usize, looks_at_all: bool) -> Edge {
        let had = changes.iter().fold(0, |had, change| had | change.had());
        Edge {
            changes,
            all_from: all_from as u32,
            looks_at_all,
            had,
            untold_old: std::cell::OnceCell::new(),
            of_templates: RefCell::default(),
            #[cfg(feature = "language-binding")]
            quiet: Default::default(),
        }
    }

    /// Which of the changes nobody hears on an element of the class of its set, if any, but for the properties that are heard on the element itself.
    #[cfg(feature = "language-binding")]
    pub fn quiet(&self, element: &crate::FerroObject) -> Option<(Rc<crate::language_binding::Quiet>, crate::language_binding::Marks)> {
        self.quiet.on(element, element.get_type(), &self.changes)
    }

    /// This edge as an element with the first `count` items of a list of a template goes it, which `make` says for the first one: `None` where it is the same.
    pub fn of_template(self: Rc<Self>, shape: &Rc<TemplateShape>, count: usize, make: impl FnOnce(&Edge) -> Option<Edge>) -> Rc<Edge> {
        let known = self.of_templates.borrow().iter().find(|(of, items, _)| Rc::ptr_eq(of, shape) && *items == count).map(|(.., edge)| edge.clone());
        let edge = known.unwrap_or_else(|| {
            #[cfg(test)]
            EDGES_OF_TEMPLATES.with(|made| made.set(made.get() + 1));
            let edge = make(&self).map(Rc::new);
            let mut all = self.of_templates.borrow_mut();
            // The parts of one step of a template go an edge; more are those of a program that makes up templates.
            if all.len() >= 8 {
                all.clear();
            }
            push_one(&mut all, (shape.clone(), count, edge.clone()));
            edge
        });
        edge.unwrap_or(self)
    }

    /// The changes from here on are told by one look at every property; those before by a look at each.
    pub fn all_from(&self) -> usize {
        self.all_from as usize
    }

    /// The presence bits of the properties that change at `told` and after and had a value before.
    #[inline]
    pub fn untold_old(&self, told: usize) -> u64 {
        // Most are asked before the first is told, and an edge of one property has nothing to keep for later.
        if told == 0 {
            return self.had;
        }
        if told >= self.changes.len() {
            return 0;
        }
        self.untold_old.get_or_init(|| self.had_from_each())[told]
    }

    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn had_from_each(&self) -> Box<[u64]> {
        let mut had = 0;
        let mut from_each: Box<[u64]> = self.changes.iter().rev().map(|change| { had |= change.had(); had }).collect();
        from_each.reverse();
        from_each
    }

    /// All that differs, as one evaluation of every property tells it: the winners, the strongest rule first, and then
    /// the properties without a value any more, by number downwards.
    fn full(from: Option<&StyleState>, to: Option<&StyleState>, class: &'static TypeInfo) -> Edge {
        let mut order = to.map_or_else(Properties::new, in_order);
        let mut lost = from.map_or_else(Properties::new, in_order);
        lost.retain(|property| !order.iter().any(|known| known.id() == property.id()));
        lost.sort_shared_by_key(|property| std::cmp::Reverse(property.id()));
        order.extend(lost);
        let of = |property: &'static FerroProperty| {
            let mut change = Self::of(property, from, to, class)?;
            let giver = to.and_then(|to| to.on_for(property.id()).next().map(|(rule, place)| Place::of(to, rule, place)));
            change.place = giver.unwrap_or(Place::Lost(u32::MAX - property.id()));
            Some(change)
        };
        // An element that leaves goes from the styles of a panel, which go too: its edge is made each time, of few changes, and has the room they need.
        let changes: SmallVec<[Change; 4]> = order.into_iter().filter_map(of).collect();
        Edge::new(changes.into_boxed_slice(), 0, true)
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
            let moves = old.is_some() && is_kept(to) || givers(from, id).ne(givers(to, id)) || found_differs(from, to, id);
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
        #[cfg(feature = "language-binding")]
        if from.on == to.on {
            return Self::found(from, to);
        }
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

    /// What tells that other resources were found while the rules stay: each property whose setter found one is looked at, in the order in which the
    /// setters gave their first value.
    #[cfg(feature = "language-binding")]
    fn found(from: &StyleState, to: &StyleState) -> Edge {
        let others = StyleSet::found_others(from, to).into_iter();
        let changes: Vec<Change> = others.filter_map(|property| Self::of(property, Some(from), Some(to), to.set().class)).collect();
        let count = changes.len();
        Edge::new(changes.into(), count, false)
    }

    pub fn nothing() -> Edge {
        Edge::new(Box::default(), 0, false)
    }

    /// The values of a state, all of them untold.
    pub fn untold(to: &StyleState) -> Edge {
        let class = to.set().class;
        let of = |winner: &Winner| change(winner.property, class, None, Some(winner.clone()), false);
        Edge::new(to.winners().map(of).collect(), 0, true)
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
        let key = other << 1 | u64::from(turned);
        if let Some((_, edge)) = keeper.edges.borrow().iter().find(|(known, _)| *known == key) {
            return edge.clone();
        }
        let class = keeper.set().class;
        let edge = Rc::new(match (turned, from, to) {
            (true, Some(from), Some(to)) => Edge::turned(from, to, &|_| None),
            _ => Edge::full(from, to, class),
        });
        let mut edges = keeper.edges.borrow_mut();
        if edges.len() >= 64 {
            edges.clear();
        }
        push_one(&mut edges, (key, edge.clone()));
        edge
    }
}
