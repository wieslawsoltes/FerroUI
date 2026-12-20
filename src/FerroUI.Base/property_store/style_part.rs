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

use super::*;
use crate::controls::{Classes, IClassesChangedListener};
use crate::property_store::{BoxedBindingEntry, SetterBindingEntry, ValueFrameBase};
use crate::styling::engine::{self, is_on, Edge, EntryKind, Place, StateRef, StyleSet, StyleState, Winner};
use crate::styling::{PropertySetterTemplateInstance, SetterValue, StyleBase};
use crate::StyledElement;
use std::rc::Rc;

/// The element is going from one state to another: `Going` has what is told already.
const FLAG_STYLE_GOING: u64 = 1 << 29;
/// The set of the element changes at the end of the styling pass (`NEXT`).
const FLAG_STYLE_NEXT: u64 = 1 << 30;

/// What an element keeps beside its state, when its styles need it.
pub(super) struct StyleExtra {
    /// The set that `entries` belong to.
    set: Rc<StyleSet>,
    /// The entries the element made for itself, at their places in the set.
    entries: Vec<Option<OwnEntry>>,
    /// Listens to the classes of the templated parent.
    parent: Option<Rc<ParentClasses>>,
}

/// An entry of one element for a setter. A source of values has a frame to tell its values to, and the frame loses the
/// entry when the source ends.
#[derive(Clone)]
struct OwnEntry {
    entry: Rc<dyn IValueEntry>,
    frame: Option<Rc<dyn ValueFrame>>,
}

impl OwnEntry {
    fn get(&self) -> Option<Rc<dyn IValueEntry>> {
        let has_ended = self.frame.as_ref().is_some_and(|frame| frame.base().entry_count() == 0);
        (!has_ended).then(|| self.entry.clone())
    }
}

/// The frame of one entry. It is not among the frames of the element: its rule stands for it.
struct EntryFrame(ValueFrameBase);

impl ValueFrame for EntryFrame {
    fn base(&self) -> &ValueFrameBase {
        &self.0
    }

    fn get_is_active(&self) -> (bool, bool) {
        (true, false)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// Has a change of the classes of a templated parent restyle a part of its template.
pub(super) struct ParentClasses {
    element: WeakRef<FerroObject>,
    classes: Classes,
    token: Cell<u64>,
}

impl IClassesChangedListener for ParentClasses {
    fn changed(&self) {
        if let Some(element) = self.element.upgrade() {
            element.values().style_classes_changed(&element);
        }
    }
}

impl StyleExtra {
    fn stop_listening(&mut self) {
        if let Some(parent) = self.parent.take() {
            parent.classes.remove_listener(parent.token.get());
        }
    }
}

impl Drop for StyleExtra {
    fn drop(&mut self) {
        self.stop_listening();
    }
}

/// An element that goes to another state: the changes, and how many of them are told.
struct Going {
    owner: *const ValueStore,
    edge: Rc<Edge>,
    told: Cell<usize>,
}

crate::ferro_thread_local! {
    static GOING: RefCell<Vec<Rc<Going>>> = const { RefCell::new(Vec::new()) };
    /// The sets that elements get at the end of their styling pass.
    static NEXT: RefCell<Vec<(*const ValueStore, Option<Rc<StyleSet>>)>> = const { RefCell::new(Vec::new()) };
}

/// What can give a property a value, weakest first.
#[derive(Clone)]
pub(super) enum Giver {
    Frame(Rc<dyn ValueFrame>),
    Rule(u32, u32),
}

impl ValueStore {
    /// The state as it is, which a caller keeps no longer than it runs no code of others.
    #[inline(always)]
    fn style_now(&self) -> Option<&StyleState> {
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
    #[inline(never)]
    fn untold_presence(&self) -> u64 {
        let Some(going) = self.going() else { return 0 };
        let untold = going.edge.changes.get(going.told.get()..).unwrap_or_default();
        untold.iter().filter(|change| change.old.is_some()).fold(0, |bits, change| bits | bloom_bit(change.property.id()))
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
    #[inline(never)]
    fn with_told_winner<R>(&self, id: u32, read: impl FnOnce(&Winner) -> R) -> Option<R> {
        let going = self.going()?;
        let untold = going.edge.changes.get(going.told.get()..).unwrap_or_default();
        match untold.iter().find(|change| change.property.id() == id) {
            Some(change) => change.old.as_ref().map(read),
            None => self.rare.state()?.winner(id).map(read),
        }
    }

    fn going(&self) -> Option<Rc<Going>> {
        GOING.with(|going| going.borrow().iter().rev().find(|going| std::ptr::eq(going.owner, self)).cloned())
    }

    #[inline]
    pub(super) fn has_style_winner(&self, id: u32) -> bool {
        self.with_style_winner(id, |_| ()).is_some()
    }

    /// The value of a property as the store keeps values, from the state.
    #[inline(never)]
    pub(super) fn style_stored<S: StyledValue>(&self, id: u32) -> Option<S> {
        let entry = self.with_style_winner(id, |winner| winner.entry.clone())?;
        let mut out: Option<S> = None;
        entry.try_get_value(&mut out);
        out
    }

    /// Makes the value that a style gives a property an effective value with the same value, priority and entry.
    pub(super) fn promote_style_winner(&self, owner: &FerroObject, property: &'static FerroProperty) -> Option<EffectiveValueRef> {
        let winner = self.with_style_winner(property.id(), Winner::clone)?;
        Some(self.keep_winner(owner, &winner))
    }

    fn keep_winner(&self, owner: &FerroObject, winner: &Winner) -> EffectiveValueRef {
        let effective = winner.property.styled_codec().create_effective_value(owner);
        effective.adopt(&winner.value, &winner.entry, winner.priority);
        self.insert_rare_effective_value(owner, winner.property, effective.clone(), true);
        effective
    }

    // --- the set of the element --------------------------------------------------------------------------------------

    /// The set the element has, or will have at the end of its styling pass.
    pub(crate) fn style_set(&self) -> Option<Rc<StyleSet>> {
        if self.flag(FLAG_STYLE_NEXT) {
            let next = NEXT.with(|next| {
                let next = next.borrow();
                next.iter().rev().find(|(owner, _)| std::ptr::eq(*owner, self)).map(|(_, set)| set.clone())
            });
            if let Some(next) = next {
                return next;
            }
        }
        self.style_now().map(StyleState::set_rc)
    }

    /// Gives the element another set, at the end of the styling pass that runs.
    pub(crate) fn set_style_set(&self, set: Option<Rc<StyleSet>>) {
        debug_assert!(self.styling_count() > 0, "a set changes in a styling pass");
        NEXT.with(|next| {
            let mut next = next.borrow_mut();
            match next.iter_mut().rev().find(|(owner, _)| std::ptr::eq(*owner, self)) {
                Some((_, known)) => *known = set,
                None => next.push((self, set)),
            }
        });
        self.set_flag(FLAG_STYLE_NEXT, true);
    }

    fn take_next(&self) -> Option<Option<Rc<StyleSet>>> {
        if !self.flag(FLAG_STYLE_NEXT) {
            return None;
        }
        self.set_flag(FLAG_STYLE_NEXT, false);
        NEXT.with(|next| {
            let mut next = next.borrow_mut();
            next.iter().rposition(|(owner, _)| std::ptr::eq(*owner, self)).map(|index| next.remove(index).1)
        })
    }

    /// Takes the rules of a kind off.
    pub(super) fn remove_style_rules(&self, type_: FrameType) {
        if let Some(set) = self.style_set() {
            let rest = engine::without(&set, type_);
            if !rest.as_ref().is_some_and(|rest| Rc::ptr_eq(rest, &set)) {
                self.set_style_set(rest);
            }
        }
    }

    /// Takes the rules of some styles off.
    pub(crate) fn remove_styles(&self, styles: &[Ref<StyleBase>]) {
        if let Some(set) = self.style_set() {
            let rest = engine::without_styles(&set, styles);
            if !rest.as_ref().is_some_and(|rest| Rc::ptr_eq(rest, &set)) {
                self.set_style_set(rest);
            }
        }
    }

    /// Whether a style of the element has a frame of its own.
    fn has_style_frames(&self) -> bool {
        self.has_frames()
            && self.rare.get().is_some_and(|rare| {
                rare.frames.borrow().iter().any(|frame| !frame.as_any().is::<ImmediateValueFrame>())
            })
    }

    /// Whether the end of a styling pass is a matter of the styles of the element.
    #[inline]
    pub(super) fn ends_with_style(&self) -> bool {
        self.flag(FLAG_STYLE_NEXT) || self.has_style()
    }

    /// The end of a styling pass. `is_pending`: something other than the set changed, and every value is looked at.
    pub(super) fn end_style_pass(&self, owner: &FerroObject, is_pending: bool) {
        let Some(next) = self.take_next().or_else(|| is_pending.then(|| self.style_now().map(StyleState::set_rc))) else { return };
        self.go_to_set(owner, next, is_pending);
    }

    /// The frames and the rules of the element.
    #[cfg(test)]
    pub(crate) fn applied_styles(&self) -> usize {
        self.frames().len() + self.style_now().map_or(0, |state| state.set().rules.len())
    }

    fn go_to_set(&self, owner: &FerroObject, set: Option<Rc<StyleSet>>, is_pending: bool) {
        self.prepare_extra(owner, set.as_ref());
        let has_styles = |set: &StyleSet| set.rules.iter().any(|rule| rule.type_ == FrameType::Style);
        if self.has_frames() && set.as_ref().is_some_and(|set| has_styles(set)) && !self.style_now().is_some_and(|state| has_styles(state.set())) {
            // Frames of the same rank that are there already come before the styles.
            self.frames().iter().for_each(|frame| frame.base().set_after_styles(false));
        }
        let parent = self.parent_classes();
        let state = set.map(|set| engine::state(&set, owner, parent.as_ref()));
        if is_pending {
            return self.go_by_looks(owner, self.rare.state(), state, false);
        }
        self.go(owner, state, false);
    }

    fn parent_classes(&self) -> Option<Classes> {
        let extra = self.rare.get()?.style_extra.borrow();
        extra.as_ref().and_then(|extra| extra.parent.as_ref()).map(|parent| parent.classes.clone())
    }

    /// Makes what the element keeps beside its state fit the set: the entries of rules that stay go with them, those of
    /// the others end, and the classes the rules ask for are listened to.
    fn prepare_extra(&self, owner: &FerroObject, set: Option<&Rc<StyleSet>>) {
        let element = owner.downcast_ref::<StyledElement>();
        if let Some(element) = element {
            let asked = set.map_or(0, |set| if set.exact { engine::Mask::MAX } else { set.own });
            match element.classes_if_created() {
                Some(classes) => classes.set_styled(element, asked),
                None if asked != 0 => element.classes().set_styled(element, asked),
                None => {}
            }
        }
        let known = self.rare.get().is_some_and(|rare| rare.style_extra.borrow().is_some());
        let asks_parent = set.is_some_and(|set| {
            set.parent != 0 || set.exact && set.rules.iter().any(|rule| {
                let mut asks = false;
                rule.when.iter().for_each(|when| when.tests(&mut |is_parent, _| asks |= is_parent));
                asks
            })
        });
        let needs = set.filter(|set| asks_parent || set.own_entry_count != 0);
        if !known && needs.is_none() {
            return;
        }
        let mut extra = self.rare().style_extra.take();
        let fits = matches!((&extra, needs), (Some(extra), Some(needs)) if Rc::ptr_eq(&extra.set, needs) && extra.parent.is_some() == asks_parent);
        if fits {
            *self.rare().style_extra.borrow_mut() = extra;
            return;
        }
        let mut ended = Vec::new();
        let next = needs.map(|set| {
            let mut entries = vec![None; set.own_entry_count as usize];
            let mut parent = None;
            if let Some(extra) = &mut extra {
                for (rule, known) in extra.set.rules.iter().enumerate() {
                    let place = set.rules.iter().position(|other| Rc::ptr_eq(other, known));
                    for entry in 0..known.entries.len() as u32 {
                        let Some(own) = extra.entries[extra.set.own_entry(rule as u32, entry)].take() else { continue };
                        match place {
                            Some(place) => entries[set.own_entry(place as u32, entry)] = Some(own),
                            None => ended.push(own),
                        }
                    }
                }
                parent = extra.parent.take();
            }
            if asks_parent && parent.is_none() {
                parent = element.and_then(|element| element.templated_parent()).and_then(|parent| parent.cast::<StyledElement>()).map(|parent| {
                    let classes = parent.classes();
                    let listener = Rc::new(ParentClasses { element: owner.to_weak(), classes: classes.clone(), token: Cell::new(0) });
                    listener.token.set(classes.add_changed_listener(listener.clone()));
                    listener
                });
            }
            StyleExtra { set: set.clone(), entries, parent }
        });
        let next = match next {
            Some(mut next) if !asks_parent => {
                next.stop_listening();
                Some(next)
            }
            next => next,
        };
        *self.rare().style_extra.borrow_mut() = next;
        if let Some(mut extra) = extra {
            ended.extend(extra.entries.iter_mut().filter_map(Option::take));
        }
        ended.iter().for_each(|own: &OwnEntry| own.entry.unsubscribe());
    }

    /// The entry of a rule for this element, made when it is asked for.
    fn rule_entry(&self, owner: &FerroObject, state: &StateRef, rule: u32, place: u32) -> Option<Rc<dyn IValueEntry>> {
        let set = state.set();
        let of = &set.rules[rule as usize];
        let entry = &of.entries[place as usize];
        let setter = match &entry.kind {
            EntryKind::Shared { entry, .. } => return Some(entry.clone()),
            EntryKind::Own(setter) => setter,
        };
        let place = set.own_entry(rule, place);
        let rare = self.rare.get()?;
        if let Some(known) = rare.style_extra.borrow().as_ref()?.entries.get(place)? {
            return known.get();
        }
        let mut frame = None;
        let made: Rc<dyn IValueEntry> = match setter.value()? {
            SetterValue::Binding(source) => {
                let of_entry: Rc<dyn ValueFrame> = Rc::new(EntryFrame(ValueFrameBase::new(of.priority, of.type_)));
                of_entry.base().set_owner(Some(owner.to_weak()));
                let made = BoxedBindingEntry::new(owner, Rc::downgrade(&of_entry), entry.property, source);
                of_entry.base().add(made.clone());
                frame = Some(of_entry);
                made
            }
            SetterValue::BindingBase(binding) => SetterBindingEntry::new(owner, entry.property, binding, of.priority),
            SetterValue::Template(template) => Rc::new(PropertySetterTemplateInstance::new(
                entry.property,
                template,
                owner.downcast_ref::<StyledElement>()?,
            )),
            _ => return None,
        };
        rare.style_extra.borrow_mut().as_mut()?.entries[place] = Some(OwnEntry { entry: made.clone(), frame });
        Some(made)
    }

    /// The entries the element made for itself.
    pub(super) fn own_style_entries(&self) -> Vec<Rc<dyn IValueEntry>> {
        let Some(rare) = self.rare.get() else { return Vec::new() };
        let extra = rare.style_extra.borrow();
        extra.as_ref().map_or(Vec::new(), |extra| extra.entries.iter().flatten().map(|own| own.entry.clone()).collect())
    }

    // --- from state to state -----------------------------------------------------------------------------------------

    /// The classes of the element or of its templated parent changed.
    pub(crate) fn style_classes_changed(&self, owner: &FerroObject) {
        let Some(state) = self.rare.state() else { return };
        if self.styling_count() > 0 {
            self.set_flag(FLAG_REEVALUATION_PENDING, true);
            return;
        }
        let next = engine::state(&state.set_rc(), owner, self.parent_classes().as_ref());
        if next != state {
            self.go(owner, Some(next), true);
        }
    }

    /// Gives the element another state and tells what changes by it.
    fn go(&self, owner: &FerroObject, to: Option<StateRef>, turned: bool) {
        let from = self.rare.state();
        // A look has an effect on values that were set over the value of a style, and each look has one.
        // So it has where a setter was given another value since the state was made.
        let is_stale = |state: &Option<StateRef>| state.as_ref().is_some_and(|state| state.set().is_stale());
        // And so has a change that a handler makes while another one is told.
        let is_nested = self.flag(FLAG_STYLE_GOING);
        if is_nested || self.has_style_frames() || self.has_current_values() || is_stale(&from) || is_stale(&to) {
            return self.go_by_looks(owner, from, to, turned);
        }
        if from == to {
            return;
        }
        let edge = match (turned, &from, &to) {
            // Values the element holds on to decide how far a look goes.
            (true, Some(from), Some(to)) if to.set().uncertain.iter().any(|id| self.held(*id).is_some()) => {
                Rc::new(Edge::turned(from, to, &|id| self.held(id)))
            }
            _ => Edge::between(from.as_deref(), to.as_deref(), turned),
        };
        crate::perf_count!(FullValueReevaluations);
        self.rare.set_state(to);
        self.bump_frame_generation();
        self.advance_value_generation();
        self.rebuild_bloom_mask();

        if let [only] = &*edge.changes {
            return self.tell(owner, only);
        }
        if edge.changes.is_empty() {
            return;
        }
        let (going, _end) = self.begin_going(edge.clone());
        self.rebuild_bloom_mask();
        // Changes that wait for their place: the setter that would give the value has none (a binding without one).
        let mut waiting: SmallVec<[(Place, usize); 4]> = SmallVec::new();
        for (index, change) in edge.changes.iter().enumerate() {
            while let Some(next) = waiting.iter().position(|(place, _)| *place < change.place) {
                let (_, next) = waiting.remove(next);
                self.tell(owner, &edge.changes[next]);
                if going.told.get() > edge.changes.len() {
                    return;
                }
            }
            // A handler that changed the state of the element told the rest.
            if going.told.get() > index {
                return;
            }
            going.told.set(index + 1);
            match self.place_without_value(owner, change) {
                Some(place) => {
                    if self.get_rare_effective_value(change.property).is_none() {
                        change.old.iter().for_each(|old| { self.keep_winner(owner, old); });
                    }
                    let at = waiting.partition_point(|(known, _)| *known < place);
                    waiting.insert(at, (place, index));
                }
                None => self.tell(owner, change),
            }
        }
        for (_, index) in waiting {
            if going.told.get() > edge.changes.len() {
                return;
            }
            self.tell(owner, &edge.changes[index]);
        }
    }

    /// Where a change is told when the setter that would give the value has none now: with the next setter of the
    /// property that has one, or with the properties that lose theirs. `None` where it has one.
    fn place_without_value(&self, owner: &FerroObject, change: &engine::Change) -> Option<Place> {
        if !change.is_kept || !matches!(change.place, Place::Of(..)) {
            return None;
        }
        let state = self.rare.state()?;
        let id = change.property.id();
        for (index, (rule, place)) in state.on_for(id).enumerate() {
            if self.rule_entry(owner, &state, rule, place).is_some_and(|entry| entry.has_value()) {
                return (index > 0).then(|| Place::of(&state, rule, place));
            }
        }
        Some(Place::Lost(u32::MAX - id))
    }

    fn begin_going(&self, edge: Rc<Edge>) -> (Rc<Going>, GoingEnds<'_>) {
        let going = Rc::new(Going { owner: self, edge, told: Cell::new(0) });
        GOING.with(|all| all.borrow_mut().push(going.clone()));
        let was_going = self.flag(FLAG_STYLE_GOING);
        self.set_flag(FLAG_STYLE_GOING, true);
        (going.clone(), GoingEnds { store: self, going, was_going })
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

    fn tell(&self, owner: &FerroObject, change: &engine::Change) {
        let id = change.property.id();
        if self.inline_len() > 0 && self.find_inline_index(id).is_some() {
            return;
        }
        let known = self.get_rare_effective_value(change.property);
        if change.is_kept || known.is_some() {
            let known = known.or_else(|| change.old.as_ref().map(|old| self.keep_winner(owner, old)));
            self.reevaluate_effective_value(owner, change.property, known, None, false);
        } else if change.is_other {
            self.set_is_evaluating_count(self.is_evaluating_count() + 1);
            let _guard = EvaluatingGuard(self);
            owner.raise_property_changed_values(
                change.property,
                Some(change.old_value().as_any()),
                change.new_value().as_any(),
                change.priority(),
                true,
            );
        }
    }

    /// Whether a look at a property can change its value though its givers are the same: after `set_current_value`, and
    /// where a value is coerced only when that is asked for.
    fn has_current_values(&self) -> bool {
        self.has_rare_values()
            && self.rare.get().is_some_and(|rare| {
                let values = rare.effective_values.borrow();
                values.iter().any(|(_, value)| value.changes_by_a_look())
            })
    }

    /// Goes to another state as an element with a frame for each style does: with an effective value for each property,
    /// and a look for each rule that turns, the strongest first, at its only property or, with several, at all. This is
    /// the way of an element that has styles with frames too, or values that a look has an effect on.
    fn go_by_looks(&self, owner: &FerroObject, from: Option<StateRef>, to: Option<StateRef>, turned: bool) {
        self.keep_style_winners(owner);
        if let Some(going) = self.going().filter(|_| self.flag(FLAG_STYLE_GOING)) {
            going.told.set(usize::MAX);
        }
        self.rare.set_state(to.clone());
        self.bump_frame_generation();
        self.advance_value_generation();
        // The values of the state are not told yet: until then they are not read from it.
        let _end = to.as_ref().map(|to| self.begin_going(Rc::new(Edge::untold(to))).1);
        self.rebuild_bloom_mask();
        let (true, Some(from), Some(to)) = (turned, from, to) else {
            return self.reevaluate_told(owner, None);
        };
        let set = to.set();
        let turning: Vec<u32> =
            (0..set.rules.len()).rev().filter(|rule| is_on(&from.on, *rule) != is_on(&to.on, *rule)).map(|rule| rule as u32).collect();
        let unseen = RefCell::new(turning.clone());
        for rule in turning {
            if self.rare.state().as_ref() != Some(&to) {
                // A handler changed the state, and looked at what is left.
                return;
            }
            match &*set.rules[rule as usize].entries {
                [] => {}
                [entry] => {
                    if self.find_inline_index(entry.property.id()).is_none() {
                        let current = self.get_rare_effective_value(entry.property);
                        self.set_is_evaluating_count(self.is_evaluating_count() + 1);
                        let _guard = EvaluatingGuard(self);
                        self.look_at_one(owner, entry.property, current, None, false, &unseen);
                    }
                }
                _ => {
                    unseen.borrow_mut().clear();
                    self.reevaluate_told(owner, None);
                }
            }
        }
    }

    /// `reevaluate_effective_values` for an element whose values are all effective values.
    fn reevaluate_told(&self, owner: &FerroObject, changed_value_entry: Option<&Rc<dyn IValueEntry>>) {
        self.set_is_evaluating_count(self.is_evaluating_count() + 1);
        let _guard = EvaluatingGuard(self);
        if self.has_style() {
            self.look_at_all(owner, changed_value_entry);
        } else {
            self.reevaluate_effective_values(owner, changed_value_entry);
        }
    }

    /// Makes every value of the state an effective value.
    pub(super) fn keep_style_winners(&self, owner: &FerroObject) {
        let Some(state) = self.rare.state() else { return };
        let mut winners: Vec<Winner> = state.winners().to_vec();
        if self.flag(FLAG_STYLE_GOING) {
            if let Some(going) = self.going() {
                let untold = going.edge.changes.get(going.told.get()..).unwrap_or_default();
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
        let frames = self.rare.get().map_or(Vec::new(), |rare| rare.frames.borrow().clone());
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
        all
    }

    pub(super) fn all_givers(&self) -> SmallVec<[(FramePriority, Giver); 8]> {
        self.givers(None, true)
    }

    /// A rule of the state as the developer tools read a frame.
    pub(super) fn rule_diagnostic(&self, rule: u32) -> Option<crate::diagnostics::StyleRuleDiagnostic> {
        let state = self.rare.state()?;
        let of = &state.set().rules[rule as usize];
        Some(crate::diagnostics::StyleRuleDiagnostic::new(of.style.upgrade()?, of.priority, is_on(&state.on, rule as usize)))
    }

    /// The expression that gives the property its value, from a frame or a rule, where no local binding does.
    pub(super) fn style_expression(&self, owner: &FerroObject, property: &'static FerroProperty, has_local: bool) -> Option<Option<Rc<dyn BindingExpressionBase>>> {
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
                    return Some(self.rule_entry(owner, &state, rule, place).and_then(|entry| entry.as_binding_expression()));
                }
            }
        }
        None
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
        self.look_at_one(owner, property, current, changed_value_entry, ignore_local_value, &RefCell::default());
    }

    /// `unseen`: the rules with several setters that turned and were not met by a look since. Meeting one has every
    /// property looked at.
    fn look_at_one(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        mut current: Option<EffectiveValueRef>,
        changed_value_entry: Option<&Rc<dyn IValueEntry>>,
        ignore_local_value: bool,
        unseen: &RefCell<Vec<u32>>,
    ) {
        'restart: loop {
            let generation = self.frame_generation();
            crate::perf_count!(SingleValueReevaluations);
            if let Some(current) = &current {
                current.begin_reevaluation(ignore_local_value, changed_value_entry.is_some());
            }
            let Some(state) = self.rare.state() else {
                return self.reevaluate_effective_value(owner, property, current, changed_value_entry, ignore_local_value);
            };
            let meets_off = !unseen.borrow().is_empty();
            for (rank, giver) in self.givers(Some(property), meets_off).into_iter().rev() {
                let priority = rank.to_binding_priority();
                if let Some(current) = &current {
                    if current.priority() < priority && current.base_priority() < priority {
                        break;
                    }
                }
                let entry = match giver {
                    Giver::Frame(frame) => {
                        let (entry, active_changed) = frame.try_get_entry_if_active(property);
                        if active_changed && frame.base().entry_count() > 1 {
                            self.reevaluate_effective_values(owner, changed_value_entry);
                            return;
                        }
                        entry
                    }
                    Giver::Rule(rule, _) if state.set().rules[rule as usize].entries.len() > 1 && unseen.borrow().contains(&rule) => {
                        unseen.borrow_mut().clear();
                        return self.reevaluate_told(owner, changed_value_entry);
                    }
                    Giver::Rule(rule, _) if !is_on(&state.on, rule as usize) => None,
                    Giver::Rule(rule, place) => self.rule_entry(owner, &state, rule, place),
                };
                if let Some(entry) = entry {
                    if Self::has_higher_priority(&entry, priority, current.as_deref(), changed_value_entry) && entry.has_value() {
                        match &current {
                            Some(current) => current.set_and_raise(owner, &entry, priority),
                            None => {
                                let created = self.create_and_add_effective_value(owner, property);
                                created.set_and_raise(owner, &entry, priority);
                                current = Some(created);
                            }
                        }
                    }
                }
                if generation != self.frame_generation() {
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
        self.look_at_all(owner, changed_value_entry);
    }

    fn look_at_all(&self, owner: &FerroObject, changed_value_entry: Option<&Rc<dyn IValueEntry>>) {
        let mut looked_at = self.rare.state();
        'restart: loop {
            if self.rare.state() != looked_at {
                // A handler gave the element another state and told its values.
                self.keep_style_winners(owner);
                looked_at = self.rare.state();
            }
            let Some(state) = self.rare.state() else { return self.reevaluate_effective_values(owner, changed_value_entry) };
            let rare = self.rare();
            let generation = self.frame_generation();
            crate::perf_count!(FullValueReevaluations);
            for (_, value) in rare.effective_values.borrow().iter() {
                value.begin_reevaluation(false, changed_value_entry.is_some());
            }
            for (rank, giver) in self.givers(None, false).into_iter().rev() {
                let priority = rank.to_binding_priority();
                let count = match &giver {
                    Giver::Frame(frame) if !frame.is_active() => continue,
                    Giver::Frame(frame) => frame.base().entry_count(),
                    Giver::Rule(rule, _) => state.set().rules[*rule as usize].entries.len(),
                };
                for place in 0..count {
                    let property = match &giver {
                        Giver::Frame(frame) if place >= frame.base().entry_count() => break,
                        Giver::Frame(frame) => frame.base().get_entry(place).property(),
                        Giver::Rule(rule, _) => state.set().rules[*rule as usize].entries[place].property,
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
                        Giver::Rule(rule, _) => self.rule_entry(owner, &state, *rule, place as u32),
                    };
                    let Some(entry) = entry else { continue };
                    if !Self::has_higher_priority(&entry, priority, effective.as_deref(), changed_value_entry) || !entry.has_value() {
                        continue;
                    }
                    match effective {
                        Some(effective) => effective.set_and_raise(owner, &entry, priority),
                        None => self.add_effective_value_and_raise(owner, property, &entry, priority),
                    }
                    if generation != self.frame_generation() {
                        continue 'restart;
                    }
                }
            }
            let values: Vec<EffectiveValueRef> = rare.effective_values.borrow().iter().map(|(_, value)| value.clone()).collect();
            for value in values.iter().rev() {
                self.end_evaluation_of(owner, value.property(), value);
            }
            return;
        }
    }
}

/// Ends the change of state when its changes are told, also when a handler panics.
struct GoingEnds<'a> {
    store: &'a ValueStore,
    going: Rc<Going>,
    was_going: bool,
}

impl Drop for GoingEnds<'_> {
    fn drop(&mut self) {
        GOING.with(|all| {
            let mut all = all.borrow_mut();
            if let Some(index) = all.iter().rposition(|known| Rc::ptr_eq(known, &self.going)) {
                all.remove(index);
            }
        });
        self.store.set_flag(FLAG_STYLE_GOING, self.was_going);
        self.store.rebuild_bloom_mask();
    }
}
