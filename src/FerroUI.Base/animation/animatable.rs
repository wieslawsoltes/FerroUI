use crate::animation::transition_row::TransitionRow;
use crate::animation::{Clock, IClock, ITransition, TransitionInstance, Transitions};
use crate::collections::{CollectionChangedHandler, NotifyCollectionChangedAction, NotifyCollectionChangedEventArgs};
use crate::data::BindingPriority;
use crate::reactive::Subscription;
use crate::utilities::RareCell;
use crate::{
    ferro_class, ferro_property, instantiate, BoxedValue, FerroObject, FerroObjectExtensions, FerroObjectImpl,
    FerroObjectImplExt, FerroProperty, FerroPropertyChangedEventArgs, PropertyChangeHandler, Ref, StyledProperty,
    StyledPropertyOptions, UnsetValueType,
};
use smallvec::SmallVec;
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Base class for all animatable objects.
#[repr(C)]
pub struct Animatable {
    base: FerroObject,
    transitions_enabled: Cell<bool>,
    /// What the transitions of the object need, made with the first transitions the object is
    /// given: most objects are never given any, and keep one word for it.
    transition_data: RareCell<TransitionData>,
}

/// The state of the transitions of an object.
#[derive(Default)]
struct TransitionData {
    /// The transitions of the object, while they are enabled. The one a control theme gives most of its controls stays inline.
    known: RefCell<SmallVec<[KnownTransition; 1]>>,
    /// The collections whose changes are being listened to, with the tokens
    /// of the subscriptions: one, and a second one while it takes the place of the first.
    collection_subscriptions: RefCell<SmallVec<[(Transitions, u64); 1]>>,
    /// The progress of the transition that is being applied right now, as
    /// reported by the transition while it binds its values.
    applying_transition_instance: RefCell<Option<Rc<TransitionInstance>>>,
    /// Per-application context, kept separate from the shared transition definition.
    /// A scoped guard permits nested transition applications without heap allocation.
    transition_context: RefCell<TransitionContextState>,
}

/// A transition of an object.
struct KnownTransition {
    transition: Rc<dyn ITransition>,
    /// Made when the property changes for the first time: until then its base value is the one it has, which the change says
    /// ([`Animatable::keep_base_value`]). Most objects of a page come and go without one.
    state: Option<TransitionState>,
}

impl Drop for KnownTransition {
    fn drop(&mut self) {
        // The table of the clock and the store of the object have the row too. What was applied ends with its subscription.
        if let Some(TransitionState::Row(row)) = &self.state {
            row.leave();
        }
    }
}

impl TransitionData {
    /// Whether `is_one` is true for the property of one of the transitions of the object.
    fn any_property(&self, mut is_one: impl FnMut(&FerroProperty) -> bool) -> bool {
        self.known.borrow().iter().any(|known| is_one(known.transition.property()))
    }

    /// Whether one of the transitions of the object is for `property`. Out of line: most objects have no transition, and the question to those is
    /// asked for every change.
    #[inline(never)]
    fn has_property(&self, property: &FerroProperty) -> bool {
        self.any_property(|known| known == property)
    }

    /// Whether one of the transitions for `property` does not know its base value yet, `None` where there is none for it. In one walk: each tick of a
    /// transition is a change of its property.
    #[inline(never)]
    fn is_new_for(&self, property: &FerroProperty) -> Option<bool> {
        let mut found = None;
        for known in self.known.borrow().iter().filter(|known| known.transition.property() == property) {
            let is_new = known.state.as_ref().is_none_or(|state| !state.is_for(property));
            found = Some(is_new || found == Some(true));
        }
        found
    }
}

/// What an object keeps of a transition: the base value of its property, and what runs.
#[derive(Clone)]
enum TransitionState {
    /// The transition is a row of the table of its clock.
    Row(Rc<TransitionRow>),
    /// It is applied for each run, and says how that ends.
    Applied(Rc<AppliedTransition>),
}

struct AppliedTransition {
    instance: RefCell<Option<Subscription>>,
    /// The progress behind `instance`, when the transition reported one.
    progress: RefCell<Option<Rc<TransitionInstance>>>,
    base_value: RefCell<BoxedValue>,
    interruption_state: RefCell<Option<Rc<dyn Any>>>,
}

impl TransitionState {
    /// The state of `transition` for `property` of an object, whose base value is the one before `change`, or the one it has.
    fn new(object: &Animatable, transition: &dyn ITransition, property: &'static FerroProperty, change: Option<&FerroPropertyChangedEventArgs<'_>>) -> Self {
        if let Some(row) = transition.new_row().filter(|row| row.animates(property)) {
            row.keep_base(object, change);
            return Self::Row(row);
        }
        let base_value = match change {
            // A base value that changes under an animation is told without the old one: had the animation given the property another value, that
            // change would have come first.
            Some(change) => change.old_value().and_then(|old| property.routes().route_box_value(old)).unwrap_or_else(|| object.get_value_untyped(property)),
            None => object.get_animation_base_value(property),
        };
        Self::Applied(Rc::new(AppliedTransition {
            instance: RefCell::new(None),
            progress: RefCell::new(None),
            base_value: RefCell::new(base_value),
            interruption_state: RefCell::new(None),
        }))
    }

    /// A row animates the property it was made for. What is applied is asked for each run.
    fn is_for(&self, property: &FerroProperty) -> bool {
        match self {
            Self::Row(row) => row.animates(property),
            Self::Applied(_) => true,
        }
    }

    /// Ends what runs: the object has the transition no more, or for another property.
    fn end(&self) {
        match self {
            Self::Row(row) => row.leave(),
            Self::Applied(applied) => {
                let instance = applied.instance.borrow_mut().take();
                *applied.progress.borrow_mut() = None;
                *applied.interruption_state.borrow_mut() = None;
                if let Some(instance) = instance {
                    instance.dispose();
                }
            }
        }
    }
}

#[derive(Default)]
struct TransitionContextState {
    applying: bool,
    interruption: Option<Rc<dyn Any>>,
}

/// Restores the surrounding application even if user transition code unwinds.
struct TransitionContext<'a> {
    context: &'a RefCell<TransitionContextState>,
    previous: Option<TransitionContextState>,
}

impl<'a> TransitionContext<'a> {
    fn enter(context: &'a RefCell<TransitionContextState>, state: Option<Rc<dyn Any>>) -> Self {
        let previous = context.replace(TransitionContextState { applying: true, interruption: state });
        Self { context, previous: Some(previous) }
    }

    fn finish(mut self) -> Option<Rc<dyn Any>> {
        self.context.replace(self.previous.take().expect("active transition context")).interruption
    }
}

impl Drop for TransitionContext<'_> {
    fn drop(&mut self) {
        if let Some(previous) = self.previous.take() {
            self.context.replace(previous);
        }
    }
}

#[cfg(test)]
crate::ferro_thread_local! {
    /// Every transition keeps the base value of its property from the start.
    pub(crate) static KEEPS_AT_ONCE: Cell<bool> = const { Cell::new(false) };
}

ferro_class!(Animatable: FerroObject);
crate::ferro_class_info!(Animatable { new: Animatable::new });

crate::ferro_overrides! { impl FerroObjectImpl for Animatable {
    // The handler compares with the transitions collection, and follows every value while
    // the object has transitions under way or waiting.
    inherited_reactions: crate::InheritedReactions::to(|property| {
        if property.has_change_handler(PropertyChangeHandler::Animatable) {
            crate::InheritedReaction::Always
        } else {
            crate::InheritedReaction::While(Animatable::FOLLOWS)
        }
    })
    .for_every_property();

    /// Starts transitions when the base value of a property with a
    /// transition changes, and tracks the transitions collection.
    ///
    /// Classes deriving from `Animatable` must not override this member;
    /// override `on_property_changed` instead.
    fn on_property_changed_core(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        // Few objects have transitions, and one property gives them: any other change goes on to the handlers of the classes.
        if change.reaches(PropertyChangeHandler::Animatable) || this.transition_data().is_some() {
            return this.change_with_transitions(change);
        }
        Self::parent_on_property_changed_core(this, change);
    }
} }

crate::ferro_properties! { impl Animatable {
    ferro_property!(
        /// Defines the `Clock` property.
        pub fn clock_property() -> StyledProperty<Option<Rc<dyn IClock>>> {
            FerroProperty::register_with::<Animatable, _>("Clock", StyledPropertyOptions::new(None).inherits(true))
        }
    );

    ferro_property!(
        /// Defines the `Transitions` property.
        pub fn transitions_property() -> StyledProperty<Option<Transitions>> {
            FerroProperty::register::<Animatable, _>("Transitions", None)
        }
    );
} }

impl Animatable {
    fn static_constructor() {
        PropertyChangeHandler::Animatable.reacts_to(&[Self::transitions_property().as_property()]);
    }

    crate::ferro_construct!(Animatable {
        base: FerroObject::construct(),
        transitions_enabled: Cell::new(true),
        transition_data: RareCell::new(),
    });

    /// A change of an object that has transitions, or that is given some. The handlers of the classes hear of it, but for one that starts a transition:
    /// they hear the values of that.
    #[inline(never)]
    fn change_with_transitions(&self, change: &FerroPropertyChangedEventArgs<'_>) {
        // The transitions collection is the one property this handler compares with; every
        // other change goes on to the transitions of the property that changed.
        if change.reaches(PropertyChangeHandler::Animatable)
            && change.is_for(PropertyChangeHandler::Animatable, Self::transitions_property().as_property())
            && change.is_effective_value_change()
        {
            self.replace_transitions(change);
        } else if !change.property().is_direct() && self.transitions_enabled.get() {
            if let Some(is_new) = self.transition_data().and_then(|data| data.is_new_for(change.property())) {
                if is_new {
                    self.keep_base_value(change);
                }
                if change.priority() > BindingPriority::Animation && self.start_transition(change.property()) {
                    return;
                }
            }
        }

        Self::parent_on_property_changed_core(self, change);
    }

    /// The object is given another collection of transitions.
    #[inline(never)]
    fn replace_transitions(&self, change: &FerroPropertyChangedEventArgs<'_>) {
        let (old_transitions, new_transitions) = change.get_old_and_new_value::<Option<Transitions>>();

        // When transitions are replaced, we add the new transitions before removing the old
        // transitions, so that when the old transition being disposed causes the value to
        // change, there is a corresponding entry in the transition states. This means that we
        // need to account for any transitions present in both the old and new transitions
        // collections.
        if let Some(new_transitions) = &new_transitions {
            let mut to_add = new_transitions.snapshot();

            if let Some(old_transitions) = &old_transitions {
                if new_transitions.count() > 0 && old_transitions.count() > 0 {
                    to_add = Rc::new(Self::except(&to_add, &old_transitions.snapshot()));
                }
            }

            // Subscribe to collection changes only if transitions are already enabled,
            // i.e. control is attached to the visual tree
            if self.transitions_enabled.get() {
                self.subscribe_to_collection(new_transitions);
            }

            self.add_transitions(&to_add);
        }

        if let Some(old_transitions) = &old_transitions {
            let mut to_remove = old_transitions.snapshot();

            if let Some(new_transitions) = &new_transitions {
                if old_transitions.count() > 0 && new_transitions.count() > 0 {
                    to_remove = Rc::new(Self::except(&to_remove, &new_transitions.snapshot()));
                }
            }

            self.unsubscribe_from_collection(old_transitions);
            self.remove_transitions(&to_remove);
        }
    }

    /// The state of the transitions of the object, when it was given transitions.
    #[inline]
    fn transition_data(&self) -> Option<&TransitionData> {
        self.transition_data.get().map(|data| &**data)
    }

    fn transition_data_or_new(&self) -> &TransitionData {
        self.transition_data.get_or_init(Box::default)
    }

    /// [`follows_changes`](Self::follows_changes), as what the class states has it.
    pub(crate) const FOLLOWS: fn(&FerroObject, &'static FerroProperty) -> bool = Self::follows_changes;

    /// Whether a change of `property` on `object` may start a transition: what the change
    /// handler asks before it looks for one.
    fn follows_changes(object: &FerroObject, property: &'static FerroProperty) -> bool {
        // SAFETY: the question of the class is only asked for its objects
        // (`InheritedReaction::While`), which have an `Animatable` at offset zero.
        unsafe { crate::cast_this::<FerroObject, Animatable>(object) }.starts_transition(property)
    }

    /// Whether a change of `property` may start a transition: one of the object that is for this
    /// property. Asked for every change of a styled property, of which most have none: a button
    /// of a theme has one, for its transform.
    #[inline]
    pub(crate) fn starts_transition(&self, property: &FerroProperty) -> bool {
        self.transitions_enabled.get() && self.transition_data().is_some_and(|data| data.has_property(property))
    }

    /// The properties whose changes may start a transition (`language_binding`).
    #[cfg(feature = "language-binding")]
    pub(crate) fn transition_marks(&self) -> crate::language_binding::Marks {
        let mut marks = crate::language_binding::Marks::default();
        if let Some(data) = self.transition_data().filter(|_| self.transitions_enabled.get()) {
            data.any_property(|property| {
                marks = marks.and(crate::language_binding::Marks::of(property.id()));
                false
            });
        }
        marks
    }

    /// Notes what the base value of a property was before the change that is told now, the first one since the object has a transition for it: also one
    /// that was for another property before.
    fn keep_base_value(&self, change: &FerroPropertyChangedEventArgs<'_>) {
        let Some(data) = self.transition_data() else { return };
        let property = change.property();
        // The property had its base value until now (`add_transitions`), so that is the old value of the change.
        loop {
            let is_new = |known: &&KnownTransition| known.transition.property() == property && known.state.as_ref().is_none_or(|state| !state.is_for(property));
            let new = data.known.borrow().iter().find(is_new).map(|known| (known.transition.clone(), known.state.clone()));
            let Some((transition, before)) = new else { return };
            if let Some(before) = before {
                before.end();
            }
            let state = TransitionState::new(self, &*transition, property, Some(change));
            if let Some(known) = data.known.borrow_mut().iter_mut().find(|known| Rc::ptr_eq(&known.transition, &transition)) {
                known.state = Some(state);
            }
        }
    }

    /// Starts the last transition of the object for `property`, where its base value is another one now. Whether that was done.
    fn start_transition(&self, property: &'static FerroProperty) -> bool {
        let Some(data) = self.transition_data() else { return false };
        let only = {
            let known = data.known.borrow();
            let mut of_property = known.iter().filter(|known| known.transition.property() == property);
            let first = of_property.next();
            // Several are asked in the order of the collection, which is not the one they came in.
            first.filter(|_| of_property.next().is_none()).and_then(|known| Some((known.transition.clone(), known.state.clone()?)))
        };
        if let Some((transition, state)) = only {
            return self.start_from(data, &transition, &state, property);
        }
        let Some(transitions) = self.transitions() else { return false };
        for transition in transitions.snapshot().iter().rev().filter(|transition| transition.property() == property) {
            let Some(state) = self.try_get_state(transition) else { continue };
            if self.start_from(data, transition, &state, property) {
                return true;
            }
        }
        false
    }

    /// Starts `transition` where the property has another base value than the one it knows.
    fn start_from(&self, data: &TransitionData, transition: &Rc<dyn ITransition>, state: &TransitionState, property: &'static FerroProperty) -> bool {
        let clock = || self.clock().unwrap_or_else(Clock::global_clock);
        let applied = match state {
            TransitionState::Row(row) => {
                if !row.takes_base(self) {
                    return false;
                }
                match transition.time() {
                    Some(time) => row.start(self, clock(), time),
                    None => row.end(),
                }
                return true;
            }
            TransitionState::Applied(applied) => applied,
        };

        let mut old_value = applied.base_value.borrow().clone();
        let new_value = self.get_animation_base_value(property);
        if *old_value == *new_value {
            return false;
        }
        *applied.base_value.borrow_mut() = new_value.clone();

        // We need to transition from the current animated value if present,
        // instead of the old base value.
        let animated_value = self.get_value_untyped(property);
        if *new_value != *animated_value {
            old_value = animated_value;
        }

        let clock = clock();
        let interruption_state = applied.interruption_state.borrow_mut().take();
        let instance = applied.instance.borrow_mut().take();
        *applied.progress.borrow_mut() = None;
        if let Some(instance) = instance {
            instance.dispose();
        }
        *data.applying_transition_instance.borrow_mut() = None;
        let context = TransitionContext::enter(&data.transition_context, interruption_state);
        let instance = transition.apply(self, clock, &old_value, &new_value);
        *applied.interruption_state.borrow_mut() = context.finish();
        *applied.progress.borrow_mut() = data.applying_transition_instance.borrow_mut().take();
        *applied.instance.borrow_mut() = Some(Subscription::new(instance));
        true
    }

    /// Whether the object keeps state for transitions.
    #[cfg(test)]
    pub(crate) fn has_transition_data(&self) -> bool {
        self.transition_data.get().is_some()
    }

    pub fn new() -> Ref<Self> {
        instantiate(Self::construct())
    }

    /// The clock which controls the animations and transitions on the
    /// object and, by inheritance, on its descendants. The global clock is
    /// used when there is none.
    pub fn clock(&self) -> Option<Rc<dyn IClock>> {
        self.get_value(Self::clock_property())
    }

    pub fn set_clock(&self, value: Option<Rc<dyn IClock>>) {
        self.set_value(Self::clock_property(), value)
    }

    /// The property transitions of the object.
    pub fn transitions(&self) -> Option<Transitions> {
        self.get_value(Self::transitions_property())
    }

    pub fn set_transitions(&self, value: Option<Transitions>) {
        self.set_value(Self::transitions_property(), value)
    }

    /// Enables transitions for the object.
    ///
    /// This is called when the object is attached to the visual tree, so
    /// that transitions do not run on its initial property values.
    pub fn enable_transitions(&self) {
        if !self.transitions_enabled.get() {
            self.transitions_enabled.set(true);

            if let Some(transitions) = self.transitions() {
                if self.transition_data().is_none_or(|data| data.collection_subscriptions.borrow().is_empty()) {
                    self.subscribe_to_collection(&transitions);
                }

                self.add_transitions(&transitions.snapshot());
            }
        }
    }

    /// [`disable_transitions`](Self::disable_transitions) for an object that is being made: it has none yet, so there is nothing to end.
    #[inline]
    pub(crate) fn start_without_transitions(&self) {
        debug_assert!(self.transition_data().is_none(), "an object that is made has no transitions");
        self.transitions_enabled.set(false);
    }

    /// Disables transitions for the object.
    ///
    /// This is called when the object is detached from the visual tree.
    pub fn disable_transitions(&self) {
        if self.transitions_enabled.get() {
            self.transitions_enabled.set(false);

            let Some(data) = self.transition_data() else { return };
            let subscriptions = data.collection_subscriptions.take();
            for (transitions, token) in &subscriptions {
                transitions.remove_collection_changed(*token);
            }
            // Those that run end in the order of the collection. Most were never started: there is nothing to end.
            if data.known.borrow().iter().any(|known| known.state.is_some()) {
                if let Some(transitions) = self.transitions() {
                    self.remove_transitions(&transitions.snapshot());
                }
            }
            let left = data.known.take();
            drop((left, subscriptions));
        }
    }

    /// The items of `first` that are not in `second`, without duplicates.
    fn except(first: &[Rc<dyn ITransition>], second: &[Rc<dyn ITransition>]) -> Vec<Rc<dyn ITransition>> {
        let mut result: Vec<Rc<dyn ITransition>> = Vec::new();
        for item in first {
            if !second.contains(item) && !result.contains(item) {
                result.push(item.clone());
            }
        }
        result
    }

    fn subscribe_to_collection(&self, transitions: &Transitions) {
        // The collection must not keep the object alive: it is usually owned
        // by the object's own value store.
        let weak = self.to_ref().downgrade();
        let handler: Rc<CollectionChangedHandler<Rc<dyn ITransition>>> =
            Rc::new(move |e: &NotifyCollectionChangedEventArgs<'_, Rc<dyn ITransition>>| {
                if let Some(this) = weak.upgrade() {
                    this.transitions_collection_changed(e);
                }
            });
        let token = transitions.add_collection_changed(handler);
        // One collection at a time, but for the moment in which one replaces another.
        self.transition_data_or_new().collection_subscriptions.borrow_mut().push((transitions.clone(), token));
    }

    fn unsubscribe_from_collection(&self, transitions: &Transitions) {
        let token = self.transition_data().and_then(|data| {
            let mut subscriptions = data.collection_subscriptions.borrow_mut();
            subscriptions.iter().rposition(|(t, _)| t.ptr_eq(transitions)).map(|index| subscriptions.remove(index).1)
        });
        if let Some(token) = token {
            transitions.remove_collection_changed(token);
        }
    }

    fn transitions_collection_changed(&self, e: &NotifyCollectionChangedEventArgs<'_, Rc<dyn ITransition>>) {
        if !self.transitions_enabled.get() {
            return;
        }

        match e.action {
            NotifyCollectionChangedAction::Add => self.add_transitions(e.new_items),
            NotifyCollectionChangedAction::Remove => self.remove_transitions(e.old_items),
            NotifyCollectionChangedAction::Replace => {
                self.remove_transitions(e.old_items);
                self.add_transitions(e.new_items);
            }
            NotifyCollectionChangedAction::Reset => crate::refuse!(NotSupported, return, "Transitions collection cannot be reset."),
            NotifyCollectionChangedAction::Move => {}
        }
    }

    fn add_transitions(&self, items: &[Rc<dyn ITransition>]) {
        if !self.transitions_enabled.get() {
            return;
        }

        let data = self.transition_data_or_new();
        data.known.borrow_mut().reserve_exact(items.len());
        for t in items {
            let property = t.property();
            // Where the property has a value that is not its base value, a change of it does not say what that was.
            let shows_base_value = self.values().shows_base_value(property) && !property.coerces(|| self.get_type());
            #[cfg(test)]
            let shows_base_value = shows_base_value && !KEEPS_AT_ONCE.get();
            let state = (!shows_base_value).then(|| TransitionState::new(self, &**t, property, None));
            let mut known = data.known.borrow_mut();
            if known.iter().any(|known| &known.transition == t) {
                crate::refuse!(Argument, return, "An item with the same key has already been added.");
            }
            known.push(KnownTransition { transition: t.clone(), state });
        }
        #[cfg(feature = "language-binding")]
        crate::language_binding::listener_added(crate::Upcast::<FerroObject>::upcast(self));
    }

    fn remove_transitions(&self, items: &[Rc<dyn ITransition>]) {
        let Some(data) = self.transition_data() else { return };
        for t in items {
            if let Some(state) = self.try_get_state(t) {
                state.end();
            }
            let mut known = data.known.borrow_mut();
            let removed = known.iter().position(|known| &known.transition == t).map(|at| known.remove(at));
            drop(known);
            drop(removed);
        }
    }

    /// The progress of the transition that `transition` is currently
    /// running on this object: the instance created when the transition was
    /// last applied. `None` when the transition is not one of the object's
    /// transitions or has not been applied.
    pub fn try_get_transition_instance(&self, transition: &Rc<dyn ITransition>) -> Option<Rc<TransitionInstance>> {
        match self.try_get_state(transition)? {
            TransitionState::Row(row) => row.instance(),
            TransitionState::Applied(applied) => applied.progress.borrow().clone(),
        }
    }

    /// Called by a transition while it is being applied, with the progress
    /// that drives the values it binds.
    pub(crate) fn report_transition_instance(&self, instance: &Rc<TransitionInstance>) {
        *self.transition_data_or_new().applying_transition_instance.borrow_mut() = Some(instance.clone());
    }

    /// The same for a transition that is a row itself, whose progress nobody else has a use for.
    pub(crate) fn report_transition_row(&self, row: &TransitionRow) {
        if self.transition_data().is_some_and(|data| data.transition_context.borrow().applying) {
            if let Some(instance) = row.instance() {
                self.report_transition_instance(&instance);
            }
        }
    }

    /// Takes state left by the preceding application of the same transition on this object.
    ///
    /// This is only available synchronously inside [`ITransition::apply`]. A spring transition
    /// can retain its last sampled velocity here, without storing mutable animation state in
    /// a transition definition that may be shared by several controls. Removal or visual-tree
    /// detachment discards the state. Normal duration-based transitions do not use this hook.
    pub fn take_transition_interruption_state<T: Any>(&self) -> Option<Rc<T>> {
        self.transition_data()?.transition_context.borrow_mut().interruption.take()?.downcast().ok()
    }

    /// Reports state to carry into the next application of this transition on this object.
    ///
    /// Call only from [`ITransition::apply`]. The state may be updated by the running animation,
    /// but must not strongly own the target object. Outside a transition application this has
    /// no effect. Store zero velocity when an animation completes or is accessibility-canceled.
    pub fn report_transition_interruption_state<T: Any>(&self, state: Rc<T>) {
        // Without the data of transitions no transition is being applied.
        let Some(data) = self.transition_data() else { return };
        let mut context = data.transition_context.borrow_mut();
        if context.applying {
            context.interruption = Some(state);
        }
    }

    fn try_get_state(&self, transition: &Rc<dyn ITransition>) -> Option<TransitionState> {
        self.transition_data()?.known.borrow().iter().find(|known| &known.transition == transition)?.state.clone()
    }

    fn get_animation_base_value(&self, property: &'static FerroProperty) -> BoxedValue {
        let value = self.get_base_value_untyped(property);

        if value.is::<UnsetValueType>() {
            self.get_value_untyped(property)
        } else {
            value
        }
    }
}
