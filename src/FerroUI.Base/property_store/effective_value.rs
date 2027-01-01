use super::value_store::{of_shared, own_shared};
use super::{entry_ptr_eq, FixedValueEntry, IValueEntry};
use crate::data::{BindingPriority, BindingValueType};
use crate::ferro_property::value_equals;
use crate::ferro_property_metadata::{CoerceValueCallback, CoercionOperations, DefaultCoercionOperations};
use crate::utilities::OptionCell;
use crate::{BoxedValue, EnumValue, FerroObject, FerroProperty, StyledPropertyMetadata, StyledValue};
use std::any::{Any, TypeId};
use ferroui_system::cell::RefCell;
use ferroui_system::{StoredShared, UnboxedShared};
use std::cell::Cell;
use std::rc::Rc;

/// The untyped interface of an [`EffectiveValue`].
pub(crate) trait EffectiveValueDyn: Any {
    // A single projection gives the common store its property identity,
    // priorities and subscriptions for every payload type.
    fn state(&self) -> &EffectiveValueState;
    fn boxed_value(&self) -> BoxedValue;
    /// The base value in a box of its own, if there is one.
    fn boxed_base_value(&self) -> Option<BoxedValue>;
    fn end_reevaluation(&self, owner: &FerroObject);
    /// Reads the entry as this property's Rust type, then applies it. Whether the value changed by it, for one that nothing coerces.
    fn apply_entry(&self, owner: &FerroObject, entry: &dyn IValueEntry, priority: BindingPriority) -> bool;
    /// Takes a value that there is already, of `entry` where one gives it, and tells nobody.
    fn adopt(&self, value: &BoxedValue, entry: Option<&Rc<dyn IValueEntry>>, priority: BindingPriority);
    /// Makes the base value the value, and tells the change.
    fn set_to_base_and_raise(&self, owner: &FerroObject);
    fn coerce_value(&self, owner: &FerroObject);
    fn raise_unset(
        &self,
        owner: &FerroObject,
        inherited: Option<&dyn EffectiveValueDyn>,
        clear_data_validation: bool,
    );
}

/// The write of a value of a property with a coercion callback (`EffectiveValue::set_and_raise_coerced`).
type CoercedSet<T> = fn(&EffectiveValue<T>, &FerroObject, T, BindingPriority, bool, bool);

/// What the next coerced write of a value does instead of coercing its input (`EffectiveValueState::
/// pending_coercion`): set by the untyped store right before the write, and taken by the write, so that
/// the typed code of every value type stays what it is without these cases.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum EntryCoercion {
    /// Coerce the input: every write but the ones below.
    Recompute,
    /// Explicit coercion: an unchanged winning entry reuses its coerced output.
    ReuseUnchanged { base: bool },
    /// Explicit coercion: a clear deferred by a styling pass writes its input uncoerced.
    Raw,
    /// The value under an animation that ended: the uncoerced base value is the input again.
    RestoreBase,
}

/// The typed operations of explicit coercion (`StyledPropertyMetadata::with_coerce_on_reevaluation`).
/// The table of a value type is made by that builder alone, so a value type whose coercion is not
/// explicit carries none of them (docs/binary-size.md, section 4.17).
pub(crate) struct ExplicitFns<T> {
    /// The output of a write whose coercion is reused or skipped, `None` to coerce it.
    output: fn(&EffectiveValue<T>, &T, BindingPriority, EntryCoercion) -> Option<T>,
}

impl<T: StyledValue> ExplicitFns<T> {
    const FNS: Self = Self {
        output: EffectiveValue::<T>::explicit_output,
    };

    /// The table of `T`, a constant.
    pub(crate) fn get() -> &'static Self {
        &Self::FNS
    }
}

pub(crate) struct UncommonFields<T> {
    coerce: CoerceValueCallback<T>,
    uncoerced_value: RefCell<T>,
    uncoerced_base_value: RefCell<T>,
    coerced_value_valid: Cell<bool>,
    coerced_base_valid: Cell<bool>,
    /// The write of a value with the callback. Its address is taken here alone, where a coercion callback
    /// was registered, and not by the write of every value type.
    set: CoercedSet<T>,
    /// The typed leaves of that write (the comparison and the two notifications), named once where the
    /// value is made: named in the write of every value type, each copy of the write kept copies of them.
    operations: CoercionOperations<T>,
}

impl<T: Clone + 'static> UncommonFields<T> {
    pub(crate) fn new(coerce: &CoerceValueCallback<T>, value: &T, operations: CoercionOperations<T>) -> Self {
        // Preserve the original map closure's initialization and partial-drop
        // order. In particular, the callback is cloned before either T clone.
        Self {
            coerce: coerce.clone(),
            uncoerced_value: RefCell::new(value.clone()),
            uncoerced_base_value: RefCell::new(value.clone()),
            coerced_value_valid: Cell::new(false),
            coerced_base_valid: Cell::new(false),
            set: EffectiveValue::<T>::set_and_raise_coerced,
            operations,
        }
    }
}

/// Entry selection and subscription lifetime are identical for every styled
/// property. Only the resolved values and their coercion callback depend on T.
pub(crate) struct EffectiveValueState {
    property: &'static FerroProperty,
    priority: Cell<BindingPriority>,
    base_priority: Cell<BindingPriority>,
    value_entry: OptionCell<Rc<dyn IValueEntry>>,
    base_value_entry: OptionCell<Rc<dyn IValueEntry>>,
    is_overriden_current_value: Cell<bool>,
    is_coerced_default_value: Cell<bool>,
    /// The entry took the place of a value that was set over one of its priority (`set_current_value`): any entry of
    /// that priority may, so it need not be the strongest. The next look finds that one.
    took_current_value: Cell<bool>,
    explicit_coercion: bool,
    reuse_unmodified_coercion: Cell<bool>,
    reset_coercion_on_reevaluation: Cell<bool>,
    pending_coercion: Cell<EntryCoercion>,
    /// The base value is the value (`EffectiveValue::base_value`): what a value without an animation over it
    /// has, and it is then kept once.
    base_is_value: Cell<bool>,
}

impl EffectiveValueState {
    fn new(property: &'static FerroProperty, explicit_coercion: bool) -> Self {
        Self {
            property,
            priority: Cell::new(BindingPriority::Unset),
            base_priority: Cell::new(BindingPriority::Unset),
            value_entry: OptionCell::new(),
            base_value_entry: OptionCell::new(),
            is_overriden_current_value: Cell::new(false),
            is_coerced_default_value: Cell::new(false),
            took_current_value: Cell::new(false),
            explicit_coercion,
            reuse_unmodified_coercion: Cell::new(false),
            reset_coercion_on_reevaluation: Cell::new(false),
            pending_coercion: Cell::new(EntryCoercion::Recompute),
            base_is_value: Cell::new(false),
        }
    }

    /// The value that was just written is that of `entry`, with `priority`.
    #[inline(never)]
    fn adopt(&self, entry: Option<&Rc<dyn IValueEntry>>, priority: BindingPriority) {
        self.priority.set(priority);
        self.base_priority.set(priority);
        self.is_overriden_current_value.set(false);
        self.value_entry.set(entry.cloned());
    }

    /// A local value comes, and does not take the place of a value that was set over that of an animation: the next look finds that of the animation again.
    #[inline]
    fn takes_local_value(&self) {
        if self.is_overriden_current_value.get() && self.priority.get() <= BindingPriority::Animation {
            self.took_current_value.set(true);
        }
    }

    fn update_value_entry(&self, entry: Option<&Rc<dyn IValueEntry>>, priority: BindingPriority) {
        debug_assert!(priority != BindingPriority::LocalValue);

        fn same(a: Option<&Rc<dyn IValueEntry>>, b: Option<&Rc<dyn IValueEntry>>) -> bool {
            match (a, b) {
                (Some(a), Some(b)) => entry_ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
        }

        fn replace(slot: &OptionCell<Rc<dyn IValueEntry>>, entry: Option<&Rc<dyn IValueEntry>>) {
            if !slot.with(|current| same(current, entry)) {
                let old = slot.replace(entry.cloned());
                if let Some(old) = old {
                    old.unsubscribe();
                }
            }
        }

        let current = self.priority.get();
        if priority <= BindingPriority::Animation {
            // If we've received an animation value and the current value is a
            // non-animation value, then the current entry becomes our base entry.
            if current > BindingPriority::LocalValue && current < BindingPriority::Inherited {
                // The list of a template has none (`take_from_list`).
                let entry = self.value_entry.take();
                debug_assert!(entry.is_some() || current == BindingPriority::Template);
                self.base_value_entry.set(entry);
            }
            replace(&self.value_entry, entry);
        } else if current <= BindingPriority::Animation {
            // We've received a non-animation value and have an active animation
            // value, so the new entry becomes our base entry.
            replace(&self.base_value_entry, entry);
        } else {
            // Both the current value and the new value are non-animation values,
            // so the new entry replaces the existing entry.
            replace(&self.value_entry, entry);
        }
    }

    fn begin_reevaluation(&self, clear_local_value: bool, force_coerce: bool) {
        // Only a property that opted out of coercion on reevaluation keeps this state: every other
        // value pays one test of a field here, as before the option existed.
        if self.explicit_coercion {
            self.begin_explicit_coercion_reevaluation(clear_local_value, force_coerce);
        }
        let overridden = self.is_overriden_current_value.get();
        if clear_local_value || (self.priority.get() != BindingPriority::LocalValue && !overridden) {
            self.priority.set(BindingPriority::Unset);
        }
        if clear_local_value || (self.base_priority.get() != BindingPriority::LocalValue && !overridden) {
            self.base_priority.set(BindingPriority::Unset);
        }
    }

    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn begin_explicit_coercion_reevaluation(&self, clear_local_value: bool, force_coerce: bool) {
        self.reuse_unmodified_coercion.set(!force_coerce);
        // A clear deferred by a styling pass stays requested until the pass reevaluates.
        self.reset_coercion_on_reevaluation
            .set(clear_local_value || self.reset_coercion_on_reevaluation.get());
        if clear_local_value {
            self.is_coerced_default_value.set(false);
        }
    }

    /// Whether a coerced write watches its local input for a watcher of suppressed local writes.
    #[inline(never)]
    fn watches_local_input(
        owner: &FerroObject,
        priority: BindingPriority,
        is_overridden_current_value: bool,
        is_coerced_default_value: bool,
    ) -> bool {
        priority == BindingPriority::LocalValue
            && !is_overridden_current_value
            && !is_coerced_default_value
            && owner.has_suppressed_local_value_handlers()
    }

    /// The end of a reevaluation of a property that opted out of coercion on reevaluation.
    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn end_explicit_coercion_reevaluation(&self) {
        self.reuse_unmodified_coercion.set(false);
        self.reset_coercion_on_reevaluation.set(false);
    }

    /// Stores `entry` and says how its value is coerced, for a property that opted out of
    /// coercion on reevaluation: an unchanged winning entry reuses its coerced output.
    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn update_explicit_coercion_entry(
        &self,
        owner: &FerroObject,
        entry: &Rc<dyn IValueEntry>,
        priority: BindingPriority,
    ) -> EntryCoercion {
        let base = priority > BindingPriority::Animation && self.priority.get() <= BindingPriority::Animation;
        let slot = if base { &self.base_value_entry } else { &self.value_entry };
        let can_reuse = owner.values().is_evaluating() && self.reuse_unmodified_coercion.get()
            && slot.with(|previous| previous.is_some_and(|previous| entry_ptr_eq(previous, entry)));
        self.update_value_entry(Some(entry), priority);
        if self.reset_coercion_on_reevaluation.get() && owner.values().is_evaluating() {
            EntryCoercion::Raw
        } else if can_reuse && slot.with(|current| current.is_some_and(|current| entry_ptr_eq(current, entry))) {
            EntryCoercion::ReuseUnchanged { base }
        } else {
            EntryCoercion::Recompute
        }
    }

    fn unsubscribe_if_necessary(&self) {
        if self.priority.get() == BindingPriority::Unset {
            if let Some(entry) = self.value_entry.take() {
                entry.unsubscribe();
            }
        }
        if self.base_priority.get() == BindingPriority::Unset {
            if let Some(entry) = self.base_value_entry.take() {
                entry.unsubscribe();
            }
        }
    }

    fn data_validation_enabled(&self) -> bool {
        // The entry is read outside the cell: what it answers with may read this value.
        let has = |slot: &OptionCell<Rc<dyn IValueEntry>>| {
            slot.get().map(|e| e.get_data_validation_state().is_some())
        };
        has(&self.value_entry).or_else(|| has(&self.base_value_entry)).unwrap_or(false)
    }

    #[inline(never)]
    fn notify_base_changed(&self, owner: &FerroObject, base: &dyn Any) {
        owner.raise_property_changed_values(self.property, None, base, self.base_priority.get(), false);
    }

    #[inline(never)]
    fn finish_unset(
        &self,
        owner: &FerroObject,
        old: &dyn Any,
        new: &dyn Any,
        priority: BindingPriority,
        changed: bool,
        clear_data_validation: bool,
    ) {
        if changed {
            owner.raise_property_changed_values(self.property, Some(old), new, priority, true);
            if self.property.inherits() {
                owner.values().on_inherited_effective_value_changed(owner, self.property, old, new);
            }
        }
        if clear_data_validation {
            owner.on_update_data_validation(self.property, BindingValueType::UNSET_VALUE, None);
        }
    }

}

/// Asks an entry for its value, for every type of value: written into `out`, an `Option` of the storage type, or given back in its box by an untyped
/// entry (a binding expression). Neither where the entry has none.
#[inline(never)]
pub(super) fn entry_value(entry: &dyn IValueEntry, out: &mut dyn Any) -> Option<BoxedValue> {
    if entry.has_value() && !entry.try_get_value(out) {
        entry.get_value_boxed()
    } else {
        None
    }
}

#[cfg(test)]
crate::ferro_thread_local! {
    /// How often this thread told of a change with something before or after it.
    pub(crate) static TOLD_WITH_WHAT_FOLLOWS: Cell<u32> = const { Cell::new(0) };
}

/// Tells of the change of a value of a storage type that is the value type itself, for every type and both places of a value: a slot of the store
/// and an effective value. The priority is read when the change is told, and `get_current` calls what it is given with the value as it is then.
#[inline(never)]
pub(super) fn notify_changed(
    owner: &FerroObject,
    property: &'static FerroProperty,
    priority: &Cell<BindingPriority>,
    old: &dyn Any,
    new: &dyn Any,
    get_current: &mut dyn FnMut(&mut dyn FnMut(&dyn Any)),
) {
    // Nearly every property: nothing is to be done before or after the change is told.
    if property.notifying().is_none() && !property.inherits() {
        return owner.raise_property_changed_values(property, Some(old), new, priority.get(), true);
    }
    notify_changed_with_what_follows(owner, property, priority, old, new, get_current);
}

/// [`notify_changed`] for a property that announces its changes, or whose value others inherit.
#[inline(never)]
fn notify_changed_with_what_follows(
    owner: &FerroObject,
    property: &'static FerroProperty,
    priority: &Cell<BindingPriority>,
    old: &dyn Any,
    new: &dyn Any,
    get_current: &mut dyn FnMut(&mut dyn FnMut(&dyn Any)),
) {
    #[cfg(test)]
    TOLD_WITH_WHAT_FOLLOWS.set(TOLD_WITH_WHAT_FOLLOWS.get() + 1);
    let notifying = property.notifying();
    if let Some(notifying) = notifying {
        notifying(owner, true);
    }
    owner.raise_property_changed_values(property, Some(old), new, priority.get(), true);
    if property.inherits() {
        // A change handler may have changed the value again: inheritance
        // children are told the value as it is now, not the value that
        // was announced to the handlers of this object.
        get_current(&mut |current| {
            owner.values().on_inherited_effective_value_changed(owner, property, old, current);
        });
    }
    if let Some(notifying) = notifying {
        notifying(owner, false);
    }
}

// The store already holds these values through a trait object. Only methods
// that read or write a typed payload need a distinct vtable slot per T.
impl dyn EffectiveValueDyn {
    pub(crate) fn property(&self) -> &'static FerroProperty {
        self.state().property
    }

    /// Uses the capability of the already-selected property, avoiding another
    /// state projection and a typed vtable slot for non-inheriting properties.
    pub(crate) fn raise_inherited_value_changed(
        &self,
        property: &'static FerroProperty,
        owner: &FerroObject,
        old_value: Option<&dyn EffectiveValueDyn>,
        new_value: Option<&dyn EffectiveValueDyn>,
    ) {
        (property.inherited_value_changed())(self, owner, old_value, new_value);
    }

    pub(crate) fn priority(&self) -> BindingPriority {
        self.state().priority.get()
    }

    pub(crate) fn base_priority(&self) -> BindingPriority {
        self.state().base_priority.get()
    }

    /// The priority, that of the base value, and whether the value was set over the one of its priority: what every entry is held against.
    #[inline]
    pub(crate) fn ranks(&self) -> (BindingPriority, BindingPriority, bool) {
        let state = self.state();
        (state.priority.get(), state.base_priority.get(), state.is_overriden_current_value.get())
    }

    pub(crate) fn value_entry(&self) -> Option<Rc<dyn IValueEntry>> {
        self.state().value_entry.get()
    }

    /// Whether the value is that of `entry`.
    pub(crate) fn is_given_by(&self, entry: &Rc<dyn IValueEntry>) -> bool {
        self.state().value_entry.with(|current| current.is_some_and(|current| entry_ptr_eq(current, entry)))
    }

    /// Whether the base value is that of `entry`.
    pub(crate) fn is_base_given_by(&self, entry: &Rc<dyn IValueEntry>) -> bool {
        self.state().base_value_entry.with(|current| current.is_some_and(|current| entry_ptr_eq(current, entry)))
    }

    pub(crate) fn base_value_entry(&self) -> Option<Rc<dyn IValueEntry>> {
        self.state().base_value_entry.get()
    }

    /// Puts `next` in the place of `entry`, which gives the same.
    pub(crate) fn give_instead(&self, entry: &Rc<dyn IValueEntry>, next: Rc<dyn IValueEntry>) {
        let state = self.state();
        for giver in [&state.value_entry, &state.base_value_entry] {
            if giver.get().is_some_and(|giver| std::ptr::addr_eq(Rc::as_ptr(&giver), Rc::as_ptr(entry))) {
                giver.set(Some(next.clone()));
            }
        }
    }

    pub(crate) fn is_overriden_current_value(&self) -> bool {
        self.state().is_overriden_current_value.get()
    }

    pub(crate) fn set_is_overriden_current_value(&self, value: bool) {
        self.state().is_overriden_current_value.set(value);
    }

    pub(crate) fn begin_reevaluation(&self, clear_local_value: bool, force_coerce: bool) {
        self.state().begin_reevaluation(clear_local_value, force_coerce);
    }

    /// The animation of the value goes on, and what gives the value under it is asked anew: what [`begin_reevaluation`](Self::begin_reevaluation) and the entry
    /// of the animation come to. Not where a look at the property may change more: the animation has no value now, a value was set over it, a local one is
    /// under it, or the property coerces its values.
    pub(crate) fn begin_base(&self) -> bool {
        let state = self.state();
        let goes_on = state.priority.get() == BindingPriority::Animation
            && state.base_priority.get() != BindingPriority::LocalValue
            && !self.changes_by_a_look()
            && !state.property.has_coercion()
            && state.value_entry.get().is_some_and(|entry| entry.has_value());
        if goes_on {
            state.base_priority.set(BindingPriority::Unset);
        }
        goes_on
    }

    /// The end of a reevaluation: the default is coerced again where nothing is left, except for
    /// a local value hidden by an animation that just ended, which is still the input of the
    /// property (restored by `remove_animation`), for explicit coercion, and for a value set by
    /// `set_current_value` (a deviation, DEVIATIONS.md: the original replaces it by the coerced
    /// default at the end of each look).
    pub(crate) fn finish_reevaluation(&self, owner: &FerroObject) {
        let state = self.state();
        if state.explicit_coercion {
            state.end_explicit_coercion_reevaluation();
        } else if state.base_priority.get() == BindingPriority::Unset && !state.is_overriden_current_value.get() {
            self.end_reevaluation(owner);
        }
    }

    /// Removes an animation that ended: the base value is the value again; a coerced value takes
    /// its uncoerced base value as the input.
    pub(crate) fn remove_animation(&self, owner: &FerroObject) {
        let state = self.state();
        debug_assert!(state.priority.get() != BindingPriority::Animation);
        debug_assert!(state.base_priority.get() != BindingPriority::Unset);
        state.pending_coercion.set(EntryCoercion::RestoreBase);
        state.update_value_entry(None, BindingPriority::Animation);
        self.set_to_base_and_raise(owner);
        state.pending_coercion.set(EntryCoercion::Recompute);
    }

    /// The animation of the value ended, and what is under it is what it was: the base value is the value again, and what gives it is not asked.
    pub(crate) fn end_animation(&self, owner: &FerroObject) {
        let state = self.state();
        // A handler of the change may ask what gives the value.
        let entry = if state.base_priority.get() > BindingPriority::LocalValue { state.base_value_entry.get() } else { None };
        let ended = state.value_entry.replace(entry);
        state.priority.set(BindingPriority::Unset);
        if let Some(ended) = ended {
            ended.unsubscribe();
        }
        self.set_to_base_and_raise(owner);
    }

    /// The list of the template of the element gives the value: that is one without an entry, which has the priority of a template.
    pub(crate) fn take_from_list(&self, owner: &FerroObject, value: &BoxedValue) {
        let state = self.state();
        state.took_current_value.set(state.is_overriden_current_value.get());
        state.update_value_entry(None, BindingPriority::Template);
        self.apply_entry(owner, &FixedValueEntry { property: state.property, value: value.clone() }, BindingPriority::Template);
    }

    /// Whether the value is the one of the list of the template, or was set over that.
    pub(crate) fn is_of_list(&self) -> bool {
        let state = self.state();
        state.priority.get() == BindingPriority::Template && state.value_entry.with(|entry| entry.is_none())
    }

    /// The list of the template is written out: `entry` gives from now on what the list gave.
    pub(crate) fn has_entry_for_list(&self, entry: &Rc<dyn IValueEntry>) {
        let state = self.state();
        let is_under_animation = state.priority.get() <= BindingPriority::Animation && state.base_priority.get() == BindingPriority::Template;
        if self.is_of_list() {
            state.value_entry.set(Some(entry.clone()));
        } else if is_under_animation && state.base_value_entry.with(|entry| entry.is_none()) {
            state.base_value_entry.set(Some(entry.clone()));
        }
    }

    /// The uncoerced inputs become the values again, for a property whose coercion is explicit
    /// (`StyledPropertyMetadata::with_coerce_on_reevaluation`); nothing for any other property.
    pub(crate) fn reset_coercion(&self, owner: &FerroObject) {
        if self.state().explicit_coercion {
            // Found by the type of the value: registered with the explicit coercion of its type.
            if let Some(reset) = crate::ferro_property_metadata::explicit_reset(Any::type_id(self)) {
                reset(self, owner);
            }
        }
    }

    /// Whether the end of an evaluation has nothing to do for the value: it has an entry that gives it, its base value as well, and no coercion that waits.
    #[inline]
    pub(crate) fn is_settled(&self) -> bool {
        let state = self.state();
        !state.explicit_coercion && state.priority.get() != BindingPriority::Unset && state.base_priority.get() != BindingPriority::Unset
    }

    /// The value came without a look, from a source whose style may be off.
    pub(crate) fn came_without_a_look(&self) {
        self.state().took_current_value.set(true);
    }

    pub(crate) fn takes_local_value(&self) {
        self.state().takes_local_value();
    }

    /// Whether a look asks for the value anew ([`begin_reevaluation`](EffectiveValueState::begin_reevaluation)), as of every value but a local one and one
    /// set by `set_current_value`, which something stronger replaces. No answer for one whose coercion is explicit, and for one under an animation.
    pub(crate) fn is_begun_anew_by_a_look(&self) -> Option<bool> {
        let state = self.state();
        let priority = state.priority.get();
        let is_begun_anew = priority != BindingPriority::LocalValue && !state.is_overriden_current_value.get();
        (!state.explicit_coercion && (!is_begun_anew || priority == state.base_priority.get())).then_some(is_begun_anew)
    }

    /// Whether a look at the property can change the value though nothing that gives it a value did.
    pub(crate) fn changes_by_a_look(&self) -> bool {
        let state = self.state();
        state.is_overriden_current_value.get() || state.took_current_value.get() || state.explicit_coercion
    }

    pub(crate) fn clears_coercion_on_clear(&self) -> bool {
        self.state().explicit_coercion
    }

    pub(crate) fn can_remove(&self) -> bool {
        let state = self.state();
        state.priority.get() == BindingPriority::Unset
            && !state.is_overriden_current_value.get()
            && !state.is_coerced_default_value.get()
    }

    pub(crate) fn unsubscribe_if_necessary(&self) {
        self.state().unsubscribe_if_necessary();
    }

    pub(crate) fn set_and_raise(&self, owner: &FerroObject, entry: &Rc<dyn IValueEntry>, priority: BindingPriority) {
        debug_assert!(priority != BindingPriority::LocalValue);
        let state = self.state();
        state.took_current_value.set(state.is_overriden_current_value.get());
        if state.explicit_coercion {
            let coercion = state.update_explicit_coercion_entry(owner, entry, priority);
            state.pending_coercion.set(coercion);
            self.apply_entry(owner, &**entry, priority);
            state.pending_coercion.set(EntryCoercion::Recompute);
        } else {
            state.update_value_entry(Some(entry), priority);
            self.apply_entry(owner, &**entry, priority);
        }
        self.tell_validation(owner, entry, priority);
    }

    /// [`set_and_raise`](Self::set_and_raise) of the first value of a property, by the one that made this for it: nobody else is asked whether a value is the
    /// first. Nothing is under it, so it is its own base value from now on, and is written as every value over another one; but for an animation, which
    /// leaves the base value open, and for a value that is coerced.
    pub(crate) fn begin_and_raise(&self, owner: &FerroObject, entry: &Rc<dyn IValueEntry>, priority: BindingPriority) {
        let state = self.state();
        if priority <= BindingPriority::Animation || state.explicit_coercion || state.property.has_coercion() {
            return self.set_and_raise(owner, entry, priority);
        }
        debug_assert!(priority != BindingPriority::LocalValue && !state.base_is_value.get());
        debug_assert!((state.priority.get(), state.base_priority.get()) == (BindingPriority::Unset, BindingPriority::Unset));
        #[cfg(test)]
        BEGUN.with(|begun| begun.set(begun.get() + 1));
        state.base_is_value.set(true);
        state.update_value_entry(Some(entry), priority);
        if !self.apply_entry(owner, &**entry, priority) {
            self.tell_first_base(owner, entry);
        }
        self.tell_validation(owner, entry, priority);
    }

    #[inline]
    fn tell_validation(&self, owner: &FerroObject, entry: &Rc<dyn IValueEntry>, priority: BindingPriority) {
        if priority > BindingPriority::LocalValue {
            if let Some((kind, error)) = entry.get_data_validation_state() {
                owner.on_update_data_validation(self.state().property, kind, error);
            }
        }
    }

    /// The first value is the default, so that the value did not change, but there is a base value now.
    #[inline(never)]
    fn tell_first_base(&self, owner: &FerroObject, entry: &Rc<dyn IValueEntry>) {
        let state = self.state();
        // Most entries have it in a box. One of another type was converted, or is no value.
        let is_of_property = |value: &BoxedValue| (**value).type_id() == state.property.property_type();
        if let Some(base) = entry.get_value_boxed().filter(is_of_property).or_else(|| self.boxed_base_value()) {
            state.notify_base_changed(owner, base.as_any());
        }
    }

    pub(crate) fn set_local_value_and_raise_entry(&self, owner: &FerroObject, entry: &dyn IValueEntry) {
        self.apply_entry(owner, entry, BindingPriority::LocalValue);
    }

    pub(crate) fn dispose_and_raise_unset(&self, owner: &FerroObject) {
        let state = self.state();
        let clear_data_validation = state.data_validation_enabled();
        if let Some(entry) = state.value_entry.take() {
            entry.unsubscribe();
        }
        if let Some(entry) = state.base_value_entry.take() {
            entry.unsubscribe();
        }
        let inherited = if state.property.inherits() { owner.values().try_get_inherited_value(state.property) } else { None };
        self.raise_unset(owner, inherited.as_deref(), clear_data_validation);
    }
}

/// The effective (resolved) value of a styled property on an object: the
/// highest priority value and the highest priority non-animation ("base")
/// value.
///
/// `T` is the storage type of the property's value type
/// ([`StyledValue::Storage`]): the store is compiled once for each storage
/// type, not once for each value type (docs/binary-size.md, section 4.27).
// Keep the representation unbounded so Clone-only public metadata can name
// its cold algorithm. Construction, store access and notification impls require
// a StyledValue storage type; none of the typed fields is erased or recast.
pub(crate) struct EffectiveValue<T> {
    metadata: Rc<StyledPropertyMetadata<T>>,
    state: EffectiveValueState,
    value: RefCell<T>,
    /// The base value where it is not the value: under an animation, and while a value is evaluated again. Where
    /// it is the value (`EffectiveValueState::base_is_value`, nearly every value) this holds nothing and the
    /// value is kept once.
    base_value: OptionCell<Rc<T>>,
    /// What a property with a coercion callback keeps: boxed, so that a value
    /// of a property without one (nearly every value) is not the larger for
    /// it.
    uncommon: Option<Box<UncommonFields<T>>>,
}

/// Compile-time predicate for known `Copy` (`!needs_drop`) property storage types whose reads
/// execute zero user code and can read directly without `RefCell` borrow-counter traffic.
#[inline(always)]
pub(crate) fn is_trivial_copy_storage<T: 'static>() -> bool {
    !std::mem::needs_drop::<T>()
        && (TypeId::of::<T>() == TypeId::of::<f64>()
            || TypeId::of::<T>() == TypeId::of::<f32>()
            || TypeId::of::<T>() == TypeId::of::<i32>()
            || TypeId::of::<T>() == TypeId::of::<u32>()
            || TypeId::of::<T>() == TypeId::of::<i64>()
            || TypeId::of::<T>() == TypeId::of::<u64>()
            || TypeId::of::<T>() == TypeId::of::<usize>()
            || TypeId::of::<T>() == TypeId::of::<bool>()
            || TypeId::of::<T>() == TypeId::of::<EnumValue>()
            || TypeId::of::<T>() == TypeId::of::<Option<EnumValue>>()
            || TypeId::of::<T>() == TypeId::of::<crate::Thickness>()
            || TypeId::of::<T>() == TypeId::of::<crate::CornerRadius>()
            || TypeId::of::<T>() == TypeId::of::<crate::media::Color>()
            || TypeId::of::<T>() == TypeId::of::<crate::media::FontWeight>()
            || TypeId::of::<T>() == TypeId::of::<crate::Point>()
            || TypeId::of::<T>() == TypeId::of::<crate::Size>()
            || TypeId::of::<T>() == TypeId::of::<crate::Rect>()
            || TypeId::of::<T>() == TypeId::of::<crate::Vector>())
}

impl<T: Clone + 'static> EffectiveValue<T> {
    /// The current value.
    #[inline]
    pub fn value(&self) -> T {
        if is_trivial_copy_storage::<T>() {
            debug_assert!(self.value.try_borrow().is_ok());
            // SAFETY: `T` is a known `Copy` storage type (`!needs_drop`) and `self.value` is
            // never mutably borrowed across user code (all writes use `RefCell::replace`).
            unsafe { std::ptr::read(self.value.as_ptr()) }
        } else {
            self.value.borrow().clone()
        }
    }

    pub fn with_value<R>(&self, read: impl FnOnce(&T) -> R) -> R {
        read(&self.value.borrow())
    }

    /// The current value where it is.
    ///
    /// # Safety
    /// Nobody is in the middle of a change of the value: whoever changes it runs no code of others until that is done. And no code of others runs as long
    /// as it is lent.
    #[inline(always)]
    pub(super) unsafe fn lent(&self) -> &T {
        debug_assert!(self.value.try_borrow().is_ok());
        // SAFETY: the caller's.
        unsafe { &*self.value.as_ptr() }
    }

    /// Calls `read` with the base value, whichever of the two it is kept as.
    pub(crate) fn with_base_value<R>(&self, read: impl FnOnce(Option<&T>) -> R) -> R {
        if self.state.base_is_value.get() {
            read(Some(&self.value.borrow()))
        } else {
            // Outside the cell: `read` compares values, and a comparison may read this one.
            let base = self.base_value.get();
            read(base.as_deref())
        }
    }

    #[inline(never)]
    fn base_value_equals(&self, other: &T, equals: fn(&T, &T) -> bool) -> bool {
        if self.state.base_is_value.get() {
            equals(&self.value.borrow(), other)
        } else {
            let base = self.base_value.get();
            base.as_deref().is_some_and(|base| equals(base, other))
        }
    }

    /// A clone of the base value.
    #[inline(never)]
    fn base_value(&self) -> Option<T> {
        self.with_base_value(|base| base.cloned())
    }

    /// Replaces the value alone. A base value that was the value stays what it was: the value that is replaced
    /// becomes it.
    #[inline(never)]
    fn set_value_alone(&self, value: T) {
        // `replace` releases the borrow before the previous value is dropped: dropping a value may run code
        // that reads the property.
        let previous = self.value.replace(value);
        if self.state.base_is_value.get() {
            self.base_value.set(Some(Rc::new(previous)));
            self.state.base_is_value.set(false);
        }
    }

    /// Replaces the base value alone, with a value of its own.
    #[inline(never)]
    pub(crate) fn set_base_value(&self, base: T) {
        let previous = self.base_value.replace(Some(Rc::new(base)));
        self.state.base_is_value.set(false);
        drop(previous);
    }

    /// Makes the value the base value as well.
    #[inline(never)]
    fn set_base_to_value(&self) {
        self.state.base_is_value.set(true);
        self.base_value.set(None);
    }

    /// The uncoerced inputs become the default, which a coerced default is written from; the
    /// previous inputs, dropped by the caller after the write.
    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn replace_inputs_with_default(&self) -> (T, T) {
        let uncommon = ferroui_system::expected!(self.uncommon.as_ref(), "a coerced write has the uncommon fields");
        let default = self.metadata.default_value().clone();
        (uncommon.uncoerced_value.replace(default.clone()), uncommon.uncoerced_base_value.replace(default))
    }

    /// The input and the output of a coerced write that the untyped store asked something else of
    /// (`EntryCoercion`): the uncoerced base value after an animation, or the output that explicit
    /// coercion reuses or skips.
    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn pending_input(&self, value: T, priority: BindingPriority, pending: EntryCoercion) -> (T, Option<T>) {
        if pending == EntryCoercion::RestoreBase {
            let uncommon = ferroui_system::expected!(self.uncommon.as_ref(), "a coerced write has the uncommon fields");
            return (uncommon.uncoerced_base_value.borrow().clone(), None);
        }
        let output = match self.metadata.explicit_coercion() {
            Some(explicit) => (explicit.output)(self, &value, priority, pending),
            None => None,
        };
        (value, output)
    }

    /// Whether a local write requests another input than the local input (a watcher of
    /// suppressed local writes is told of it).
    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn local_input_changed(&self, requested: &T) -> bool {
        if self.state.base_priority.get() != BindingPriority::LocalValue {
            return true;
        }
        let uncommon = ferroui_system::expected!(self.uncommon.as_ref(), "a coerced write has the uncommon fields");
        // Compared in place: a comparison does not write the input it reads.
        !(uncommon.operations.equals)(&uncommon.uncoerced_base_value.borrow(), requested)
    }

    /// The output of a write of explicit coercion whose coercion is reused or skipped, `None` to
    /// coerce the input (`ExplicitFns::output`).
    fn explicit_output(&self, value: &T, priority: BindingPriority, coercion: EntryCoercion) -> Option<T> {
        let uncommon = self.uncommon.as_ref()?;
        match coercion {
            EntryCoercion::Raw => Some(value.clone()),
            EntryCoercion::ReuseUnchanged { base } => {
                let (valid, raw, effective_priority) = if base {
                    (&uncommon.coerced_base_valid, &uncommon.uncoerced_base_value, self.state.base_priority.get())
                } else {
                    (&uncommon.coerced_value_valid, &uncommon.uncoerced_value, self.state.priority.get())
                };
                let raw = raw.borrow().clone();
                if valid.get()
                    && (effective_priority == BindingPriority::Unset || effective_priority == priority)
                    && (uncommon.operations.equals)(&raw, value)
                {
                    if base { self.base_value() } else { Some(self.value()) }
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    /// `reset_coerced` of an untyped value of this type (`explicit_reset`).
    pub(crate) fn reset_erased(value: &dyn EffectiveValueDyn, owner: &FerroObject) {
        if let Some(value) = (value as &dyn Any).downcast_ref::<Self>() {
            value.reset_coerced(owner);
        }
    }

    /// The uncoerced inputs become the value and the base value again (`reset_coercion`).
    fn reset_coerced(&self, owner: &FerroObject) {
        let Some(uncommon) = &self.uncommon else { return };
        let operations = &uncommon.operations;
        let old = self.value();
        let raw = uncommon.uncoerced_value.borrow().clone();
        let raw_base = uncommon.uncoerced_base_value.borrow().clone();
        let changed = !(operations.equals)(&old, &raw);
        let old_base = self.base_value();
        let base_changed = old_base.as_ref().is_some_and(|value| !(operations.equals)(value, &raw_base));
        owner.values().advance_value_generation();
        self.set_value_alone(raw);
        if old_base.is_some() {
            if self.state.priority.get() == self.state.base_priority.get() {
                self.set_base_to_value();
            } else {
                self.set_base_value(raw_base);
            }
        }
        self.state.is_coerced_default_value.set(false);
        uncommon.coerced_value_valid.set(true);
        uncommon.coerced_base_valid.set(old_base.is_some());
        if changed {
            (operations.notify_value_changed)(self, owner, old);
        }
        if base_changed {
            (operations.notify_base_value_changed)(self, owner);
        }
    }

    // Preserve the two owned-value frames and their argument evaluation:
    // clone the uncoerced value, then the base, then read priorities in the
    // original call. Clone, equality, coercion and Drop can reenter the store.
    pub(crate) fn apply_coercion(&self, owner: &FerroObject, operations: CoercionOperations<T>) {
        let Some(uncommon) = &self.uncommon else { return };
        let value = uncommon.uncoerced_value.borrow().clone();
        let base_value = uncommon.uncoerced_base_value.borrow().clone();
        self.set_and_raise_core_with_base(owner, value, self.state.priority.get(), base_value, self.state.base_priority.get(), operations);
    }

    pub(crate) fn apply_coercion_at_end(&self, owner: &FerroObject, operations: DefaultCoercionOperations<T>) {
        if let Some(uncommon) = &self.uncommon {
            // Coerce the default value and raise if it differs. The default
            // stays alive through the typed setter, including its unwind.
            let default = self.metadata.default_value().clone();
            let coerced = (uncommon.coerce)(owner, default.clone());
            if !(operations.equals)(&default, &coerced) {
                (operations.set_default)(self, owner, coerced);
            }
        }
    }

    /// The write of a value of a property with a coercion callback: what `set_and_raise_core` does for every
    /// other property, with the coercion and the two uncoerced values. It is reached through the uncommon
    /// fields, which only the registration of a coercion callback makes (docs/binary-size.md, section 4.17), so
    /// a value type without one does not carry it.
    pub(crate) fn set_and_raise_coerced(
        &self,
        owner: &FerroObject,
        value: T,
        priority: BindingPriority,
        is_overridden_current_value: bool,
        is_coerced_default_value: bool,
    ) {
        let uncommon = ferroui_system::expected!(self.uncommon.as_deref(), "a coerced write has the uncommon fields");
        let operations = &uncommon.operations;
        // What the untyped store asked of this write instead of a coercion of its input.
        let (value, output) = match self.state.pending_coercion.replace(EntryCoercion::Recompute) {
            EntryCoercion::Recompute => (value, None),
            pending => self.pending_input(value, priority, pending),
        };
        // The coerced default: its inputs are the default while it is written; the previous ones
        // are dropped after it.
        let previous_inputs = is_coerced_default_value.then(|| self.replace_inputs_with_default());
        let old_value = self.value();
        let mut value_changed = false;
        let mut base_value_changed = false;
        let watch_local =
            EffectiveValueState::watches_local_input(owner, priority, is_overridden_current_value, is_coerced_default_value);

        self.state.is_overriden_current_value.set(is_overridden_current_value);
        self.state.is_coerced_default_value.set(is_coerced_default_value);

        // `v = value`, or the coerced value. The value as it was given is
        // only read again where it is stored uncoerced, so without a
        // coercion `v` is the value itself and not a copy of it.
        let (v, uncoerced) = if is_coerced_default_value {
            (value, None)
        } else {
            if output.is_none() {
                if priority <= self.state.priority.get() {
                    uncommon.coerced_value_valid.set(false);
                }
                if priority <= self.state.base_priority.get() && priority >= BindingPriority::LocalValue {
                    uncommon.coerced_base_valid.set(false);
                }
            }
            (output.unwrap_or_else(|| (uncommon.coerce)(owner, value.clone())), Some(value))
        };

        let sets_base = |state: &EffectiveValueState| {
            priority <= state.base_priority.get() && priority >= BindingPriority::LocalValue
        };
        let local_changed = watch_local
            && sets_base(&self.state)
            && uncoerced.as_ref().is_some_and(|requested| self.local_input_changed(requested));

        if priority <= self.state.priority.get() {
            value_changed = !(operations.equals)(&*self.value.borrow(), &v);
            // Before the write: dropping the previous value may read the property.
            owner.values().advance_value_generation();
            if sets_base(&self.state) {
                // The value and the base value at once, which is every set without an animation over the
                // value: `v` is kept once, and a base value that was the value changed if the value did.
                if self.state.base_is_value.get() {
                    // `replace` releases the borrow before the previous value is dropped: dropping a value
                    // may run code that reads the property.
                    drop(self.value.replace(v));
                    base_value_changed = value_changed;
                } else {
                    drop(self.value.replace(v));
                    let value = self.value.borrow();
                    base_value_changed = !self.base_value_equals(&value, operations.equals);
                    drop(value);
                    self.set_base_to_value();
                }
                self.state.priority.set(priority);
                if let Some(value) = &uncoerced {
                    uncommon.uncoerced_value.replace(value.clone());
                    uncommon.coerced_value_valid.set(true);
                }
                self.state.base_priority.set(priority);
                if let Some(value) = uncoerced {
                    uncommon.uncoerced_base_value.replace(value);
                    uncommon.coerced_base_valid.set(true);
                }
            } else {
                self.set_value_alone(v);
                self.state.priority.set(priority);
                if let Some(value) = uncoerced {
                    uncommon.uncoerced_value.replace(value);
                    uncommon.coerced_value_valid.set(true);
                }
            }
        } else if sets_base(&self.state) {
            base_value_changed = !self.base_value_equals(&v, operations.equals);
            self.set_base_value(v);
            self.state.base_priority.set(priority);
            if let Some(value) = uncoerced {
                uncommon.uncoerced_base_value.replace(value);
                uncommon.coerced_base_valid.set(true);
            }
        }

        if value_changed {
            (operations.notify_value_changed)(self, owner, old_value);
        } else if base_value_changed {
            (operations.notify_base_value_changed)(self, owner);
        }
        if local_changed && !value_changed {
            owner.notify_suppressed_local_value_changed(self.state.property);
        }
        drop(previous_inputs);
    }

    fn set_and_raise_core_with_base(
        &self,
        owner: &FerroObject,
        value: T,
        priority: BindingPriority,
        base_value: T,
        base_priority: BindingPriority,
        operations: CoercionOperations<T>,
    ) {
        debug_assert!(base_priority > BindingPriority::Animation);
        debug_assert!(priority <= base_priority);

        let old_value = self.value();
        let mut value_changed = false;
        let mut base_value_changed = false;
        let mut v = value.clone();
        let mut bv = base_value.clone();

        if let Some(uncommon) = &self.uncommon {
            uncommon.coerced_value_valid.set(false);
            uncommon.coerced_base_valid.set(false);
            v = (uncommon.coerce)(owner, value.clone());
            // The base value is coerced from its own input. At one priority it is the value.
            if priority != base_priority {
                bv = (uncommon.coerce)(owner, base_value.clone());
            } else {
                bv = v.clone();
            }
        }

        if !(operations.equals)(&*self.value.borrow(), &v) {
            owner.values().advance_value_generation();
            self.set_value_alone(v.clone());
            value_changed = true;
            if let Some(uncommon) = &self.uncommon {
                uncommon.uncoerced_value.replace(value);
            }
        }

        if !self.base_value_equals(&bv, operations.equals) {
            // A base value under an animation keeps its own value and its own input.
            if priority == base_priority {
                self.set_base_to_value();
            } else {
                self.set_base_value(bv);
            }
            base_value_changed = true;
            if let Some(uncommon) = &self.uncommon {
                uncommon.uncoerced_base_value.replace(base_value);
            }
        }

        self.state.priority.set(priority);
        self.state.base_priority.set(base_priority);
        if let Some(uncommon) = &self.uncommon {
            uncommon.coerced_value_valid.set(true);
            uncommon.coerced_base_valid.set(true);
        }

        if value_changed {
            (operations.notify_value_changed)(self, owner, old_value);
        }
        if base_value_changed {
            (operations.notify_base_value_changed)(self, owner);
        }
    }
}

/// Calls `f` with `old` and `new`, values of the storage type `T`, as values of the value type
/// of `property`: as they are where `T` is the value type itself (decided when the function is
/// compiled), the static members for an enumeration, else converted by the property
/// ([`PropertyRoutes::route_with_values`]), one call that only a change of a value of another
/// shared storage type makes.
///
/// [`PropertyRoutes::route_with_values`]: crate::ferro_property::PropertyRoutes::route_with_values
#[inline]
pub(crate) fn with_values<T: StyledValue>(
    property: &'static FerroProperty,
    old: Option<&T>,
    new: &T,
    f: impl FnOnce(Option<&dyn Any>, &dyn Any),
) {
    if T::SHARED_STORAGE {
        // A member of an enumeration: the static member itself, found by its stored value, with
        // no call to the property.
        let members = property.members();
        if let Some(new) = new.member_of(members) {
            let old = old.map(|old| old.member_of(members).expect("a member of the same enumeration"));
            return f(old, new);
        }
        let mut f = Some(f);
        property.routes().route_with_values(old.map(|old| old as &dyn Any), new, &mut |old, new| {
            if let Some(f) = f.take() {
                f(old, new);
            }
        });
    } else {
        f(old.map(|old| old as &dyn Any), new);
    }
}

/// A stored value of `property` in a box of its own, holding the value type of the property.
pub(crate) fn box_stored<T: StyledValue>(property: &'static FerroProperty, value: &T) -> BoxedValue {
    if T::SHARED_STORAGE {
        let mut boxed = None;
        with_values(property, None, value, |_, value| boxed = property.styled_codec().box_value(value));
        ferroui_system::expected!(boxed, "the property boxes a value of its own type")
    } else {
        Rc::new(value.clone())
    }
}

impl<T: StyledValue> EffectiveValue<T> {
    // Its address is taken only by an explicit inheritance registration.
    // Keep the original owned-value frame: the selected source's metadata
    // supplies defaults, then old/new clones, equality and notification run
    // in their original order. The checked projection adds no owning handle.
    pub(crate) fn notify_inherited_value_changed(
        source: &dyn EffectiveValueDyn,
        owner: &FerroObject,
        old_value: Option<&dyn EffectiveValueDyn>,
        new_value: Option<&dyn EffectiveValueDyn>,
    ) {
        let source = ferroui_system::expected!((source as &dyn Any).downcast_ref::<Self>(), "inherited value has the property's Rust type");
        debug_assert!(old_value.is_some() || new_value.is_some());
        let default = || source.metadata.default_value().clone();
        let o = old_value.map(|v| cast_effective_value::<T>(v).value()).unwrap_or_else(default);
        let n = new_value.map(|v| cast_effective_value::<T>(v).value()).unwrap_or_else(default);
        let priority = if new_value.is_some() { BindingPriority::Inherited } else { BindingPriority::Unset };
        if !value_equals(&o, &n) {
            let property = source.state.property;
            with_values(property, Some(&o), &n, |o, n| {
                owner.raise_inherited_property_changed(property, o.expect("the old value"), n, priority);
            });
        }
    }

    /// The effective value of `property`, whose value type has the storage type `T`, with the
    /// metadata of the property for the type of its owner (as the store reads it,
    /// [`StyledPropertyMetadata::into_stored`]).
    pub fn new(
        property: &'static FerroProperty,
        metadata: Rc<StyledPropertyMetadata<T>>,
        inherited: Option<&EffectiveValue<T>>,
    ) -> Self {
        debug_assert!(
            T::SHARED_STORAGE || property.property_type() == std::any::TypeId::of::<T>(),
            "a storage type that other value types share states it (StyledValue::SHARED_STORAGE)"
        );
        let value = match inherited {
            Some(inherited) => inherited.value(),
            None => metadata.default_value().clone(),
        };
        let uncommon = metadata.coercion().map(|coercion| {
            coercion.initialize_uncommon(
                &value,
                CoercionOperations {
                    equals: value_equals::<T>,
                    notify_value_changed: Self::notify_value_changed,
                    notify_base_value_changed: Self::notify_base_value_changed,
                },
            )
        });
        let explicit_coercion = uncommon.is_some() && !metadata.coerce_on_reevaluation();
        Self {
            metadata,
            state: EffectiveValueState::new(property, explicit_coercion),
            value: RefCell::new(value),
            base_value: OptionCell::new(),
            uncommon,
        }
    }

    /// [`EffectiveValueState::takes_local_value`], and [`set_local_value_and_raise`](Self::set_local_value_and_raise).
    pub fn take_local_value_and_raise(&self, owner: &FerroObject, value: T) {
        self.state.takes_local_value();
        self.set_local_value_and_raise(owner, value);
    }

    pub fn set_local_value_and_raise(&self, owner: &FerroObject, value: T) {
        self.set_and_raise_core(owner, value, BindingPriority::LocalValue, false, false);
    }

    /// Adopts an existing value promoted out of a [`CompactValueStore`](super::ValueStore) inline
    /// slot without raising duplicate change notifications.
    pub(crate) fn initialize_from_inline(&self, value: T, priority: BindingPriority, overridden: bool) {
        self.set_value_alone(value);
        self.set_base_to_value();
        self.state.priority.set(priority);
        self.state.base_priority.set(priority);
        self.state.is_overriden_current_value.set(overridden);
    }

    pub fn set_current_value_and_raise(&self, owner: &FerroObject, value: T) {
        self.set_and_raise_core(owner, value, self.state.priority.get(), true, false);
    }

    pub fn set_coerced_default_value_and_raise(&self, owner: &FerroObject, value: T) {
        self.set_and_raise_core(owner, value, self.state.priority.get(), false, true);
    }

    pub fn try_get_local_value(&self) -> Option<T> {
        if self.state.base_priority.get() != BindingPriority::LocalValue {
            return None;
        }
        match &self.uncommon {
            Some(uncommon) => Some(uncommon.uncoerced_base_value.borrow().clone()),
            None => self.base_value(),
        }
    }

    /// The base value, if there is one.
    pub fn try_get_base_value(&self) -> Option<T> {
        if self.state.base_priority.get() != BindingPriority::Unset {
            self.base_value()
        } else {
            None
        }
    }

    fn get_entry_value(&self, entry: &dyn IValueEntry) -> T {
        let mut out: Option<T> = None;
        if let Some(boxed) = entry_value(entry, &mut out) {
            // The value of an untyped entry is already converted to the property type, or is
            // the unset marker. A value of a type that is not its own storage type is converted
            // by the property.
            out = if T::SHARED_STORAGE {
                self.stored_from_value(boxed.as_any())
            } else {
                boxed.downcast_ref::<T>().cloned()
            };
        }
        out.unwrap_or_else(|| self.metadata.default_value().clone())
    }

    /// `value`, of the value type of the property, as this shared storage type.
    #[inline]
    fn stored_from_value(&self, value: &dyn Any) -> Option<T> {
        let codec = self.state.property.styled_codec();
        // Decided when the function is compiled: an enumeration is converted with one check of
        // its type.
        if TypeId::of::<T>() == TypeId::of::<EnumValue>() {
            let stored = codec.enum_storage(value)?;
            return (&stored as &dyn Any).downcast_ref::<T>().cloned();
        }
        let mut out = None;
        codec.copy_value(value, &mut out);
        out
    }

    /// The value, if a local one can take its place ([`write_in_place`](Self::write_in_place)): nobody else has it, it is its own base value, no animation is
    /// over it, and nothing coerces it. One more has it then.
    pub(super) fn own_shared(&self) -> Option<StoredShared> {
        let state = &self.state;
        let is_plain = self.uncommon.is_none()
            && state.base_is_value.get()
            && state.priority.get() >= BindingPriority::LocalValue
            && state.base_priority.get() >= BindingPriority::LocalValue;
        if is_plain { own_shared(&*self.value.borrow()) } else { None }
    }

    /// [`take_local_value_and_raise`](Self::take_local_value_and_raise) for a value without memory of its own (`ValueStore::write_in_place`): whether it took
    /// the place of the value there. That one is lent while the two are compared, as in every write of an effective value.
    #[inline(never)]
    pub(super) fn write_in_place(&self, owner: &FerroObject, value: &mut UnboxedShared<'_>) -> bool {
        let Some(held) = self.own_shared() else { return false };
        let lent = self.value.borrow();
        let Some(is_equal) = value.is_equal_to(&held) else { return false };
        drop(lent);
        if held.owners() != 2 {
            return false;
        }
        owner.values().advance_value_generation();
        // SAFETY: they were compared, and nobody has the value but this one and `held`.
        unsafe { value.swap(&held) };
        drop(held);
        self.state.is_overriden_current_value.set(false);
        self.state.is_coerced_default_value.set(false);
        self.state.priority.set(BindingPriority::LocalValue);
        self.state.base_priority.set(BindingPriority::LocalValue);
        if !is_equal {
            // SAFETY: who is told is lent the value before, and keeps none.
            self.notify_value_changed(owner, of_shared(unsafe { value.as_stored() }));
        }
        true
    }

    fn set_and_raise_core(
        &self,
        owner: &FerroObject,
        value: T,
        priority: BindingPriority,
        is_overridden_current_value: bool,
        is_coerced_default_value: bool,
    ) -> bool {
        // A property with a coercion callback: its write is made with the callback (the uncommon fields carry
        // it), so that the write of every other value type is only what follows.
        if let Some(uncommon) = &self.uncommon {
            (uncommon.set)(self, owner, value, priority, is_overridden_current_value, is_coerced_default_value);
            return true;
        }

        self.state.is_overriden_current_value.set(is_overridden_current_value);
        self.state.is_coerced_default_value.set(is_coerced_default_value);

        let sets_base = priority <= self.state.base_priority.get() && priority >= BindingPriority::LocalValue;
        // Hot common path (~99% of writes): non-animation write replacing both value and base value
        // when no separate base value is held.
        if priority <= self.state.priority.get() && sets_base && self.state.base_is_value.get() {
            debug_assert!(!self.base_value.is_some(), "a value that is its own base value has no other");
            let value_changed = !value_equals(&*self.value.borrow(), &value);
            if !value_changed
                && self.state.priority.get() == priority
                && self.state.base_priority.get() == priority
                && is_trivial_copy_storage::<T>()
            {
                return false;
            }
            owner.values().advance_value_generation();
            let previous = self.value.replace(value);
            self.state.priority.set(priority);
            self.state.base_priority.set(priority);
            return value_changed && self.notify_value_changed(owner, previous);
        }
        self.set_and_raise_animated(owner, value, priority, sets_base);
        true
    }

    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn set_and_raise_animated(&self, owner: &FerroObject, value: T, priority: BindingPriority, sets_base: bool) {
        #[cfg(test)]
        ANIMATED_WRITES.with(|writes| writes.set(writes.get() + 1));
        let mut value_changed = false;
        let mut base_value_changed = false;
        let mut old_value = None;

        if priority <= self.state.priority.get() {
            value_changed = !value_equals(&*self.value.borrow(), &value);
            // Before the write: dropping the previous value may read the property.
            owner.values().advance_value_generation();
            let previous = self.value.replace(value);
            if sets_base {
                let value = self.value.borrow();
                base_value_changed = !self.base_value_equals(&value, value_equals::<T>);
                drop(value);
                self.set_base_to_value();
                self.state.priority.set(priority);
                self.state.base_priority.set(priority);
                old_value = Some(previous);
            } else {
                // The value alone. A base value that was the value stays what it was: the value that is
                // replaced becomes it.
                if self.state.base_is_value.get() {
                    old_value = value_changed.then(|| previous.clone());
                    self.base_value.set(Some(Rc::new(previous)));
                    self.state.base_is_value.set(false);
                } else {
                    old_value = Some(previous);
                }
                self.state.priority.set(priority);
            }
        } else if sets_base {
            base_value_changed = !self.base_value_equals(&value, value_equals::<T>);
            self.set_base_value(value);
            self.state.base_priority.set(priority);
        }

        if value_changed {
            self.notify_value_changed(owner, ferroui_system::expected!(old_value, "the old value of a changed value is kept"));
        } else if base_value_changed {
            self.notify_base_value_changed(owner);
        }
    }

    /// Tells that the value changed, and says so to the write that calls it.
    #[inline(never)]
    fn notify_value_changed(&self, owner: &FerroObject, old_value: T) -> bool {
        let property = self.state.property;
        let new_value = self.value();
        if T::SHARED_STORAGE {
            let notifying = property.notifying();
            if let Some(notifying) = notifying {
                notifying(owner, true);
            }
            let priority = self.state.priority.get();
            if owner.is_change_unheard(property) {
                #[cfg(feature = "language-binding")]
                if property.inherits() {
                    crate::property_store::inherited_value_changes();
                }
                crate::perf_count!(PropertyChangesRaised);
                crate::perf_count!(PropertyChangesEffective);
            } else {
                with_values(property, Some(&old_value), &new_value, |old, new| {
                    owner.raise_property_changed_values(property, old, new, priority, true);
                });
            }
            if property.inherits() {
                let new_value = self.value();
                with_values(property, Some(&old_value), &new_value, |old, new| {
                    owner.values().on_inherited_effective_value_changed(owner, property, old.expect("the old value"), new);
                });
            }
            if let Some(notifying) = notifying {
                notifying(owner, false);
            }
        } else {
            notify_changed(owner, property, &self.state.priority, &old_value, &new_value, &mut |emit| {
                let current = self.value();
                emit(&current);
            });
        }
        true
    }

    #[inline(never)]
    fn notify_base_value_changed(&self, owner: &FerroObject) {
        let Some(base) = self.base_value() else { return };
        if T::SHARED_STORAGE {
            let (property, priority) = (self.state.property, self.state.base_priority.get());
            with_values(property, None, &base, |_, base| {
                owner.raise_property_changed_values(property, None, base, priority, false);
            });
        } else {
            self.state.notify_base_changed(owner, &base);
        }
    }
}

#[cfg(test)]
crate::ferro_thread_local! {
    /// How many writes found an animation, or a base value that is not the value.
    static ANIMATED_WRITES: Cell<u32> = const { Cell::new(0) };
    /// How many first values were written as such.
    static BEGUN: Cell<u32> = const { Cell::new(0) };
}

impl EffectiveValue<Option<String>> {
    /// Returns `true` when this effective value is an uncoerced local value equal to `value`,
    /// allowing `Option<&str>` setters to short-circuit without allocating a `String`.
    #[inline]
    pub(crate) fn is_uncoerced_local_option_str_equal(&self, value: Option<&str>) -> bool {
        self.uncommon.is_none()
            && self.state.priority.get() == BindingPriority::LocalValue
            && self.state.base_priority.get() == BindingPriority::LocalValue
            && self.state.base_is_value.get()
            && !self.state.is_overriden_current_value.get()
            && !self.state.is_coerced_default_value.get()
            && self.value.borrow().as_deref() == value
    }
}

/// Downcasts an untyped effective value to its typed form, `T` the storage type of the
/// property's value type.
#[inline]
pub(crate) fn cast_effective_value<T: 'static>(value: &dyn EffectiveValueDyn) -> &EffectiveValue<T> {
    debug_assert!((value as &dyn Any).is::<EffectiveValue<T>>());
    // SAFETY: effective values are created exclusively by
    // `StyledProperty<V>::create_effective_value`, as an
    // `EffectiveValue<V::Storage>`, and stored under that property's ID, and a
    // property ID is never shared between properties of different value types.
    // A value looked up for a `StyledProperty<V>` is therefore always an
    // `EffectiveValue<V::Storage>`. Skipping the checked downcast
    // matters because reading a property value is the hottest path of the
    // property system.
    unsafe { &*(value as *const dyn EffectiveValueDyn as *const EffectiveValue<T>) }
}

impl<T: StyledValue> EffectiveValueDyn for EffectiveValue<T> {
    fn state(&self) -> &EffectiveValueState {
        &self.state
    }

    fn boxed_value(&self) -> BoxedValue {
        box_stored(self.state.property, &self.value())
    }

    fn boxed_base_value(&self) -> Option<BoxedValue> {
        self.try_get_base_value().map(|value| box_stored(self.state.property, &value))
    }

    fn end_reevaluation(&self, owner: &FerroObject) {
        // (The base priority and explicit coercion are tested by `finish_reevaluation`, untyped.)
        if self.state.priority.get() == BindingPriority::Unset {
            // Keep the priority short circuit before even reading metadata.
            if let Some(coercion) = self.metadata.coercion() {
                coercion.end_reevaluation(self, owner, DefaultCoercionOperations {
                    equals: value_equals::<T>,
                    set_default: Self::set_coerced_default_value_and_raise,
                });
            }
        }
    }

    fn apply_entry(&self, owner: &FerroObject, entry: &dyn IValueEntry, priority: BindingPriority) -> bool {
        let value = self.get_entry_value(entry);
        self.set_and_raise_core(owner, value, priority, false, false)
    }

    fn adopt(&self, value: &BoxedValue, entry: Option<&Rc<dyn IValueEntry>>, priority: BindingPriority) {
        let mut stored: Option<T> = None;
        self.state.property.routes().route_copy_value(value.as_any(), &mut stored);
        self.set_value_alone(stored.expect("a value of the value type"));
        self.set_base_to_value();
        self.state.adopt(entry, priority);
    }

    fn set_to_base_and_raise(&self, owner: &FerroObject) {
        // A coerced value takes its uncoerced base value instead (`EntryCoercion::RestoreBase`).
        let base = ferroui_system::expected!(self.base_value(), "base value is set");
        self.set_and_raise_core(owner, base, self.state.base_priority.get(), false, false);
    }

    fn coerce_value(&self, owner: &FerroObject) {
        let Some(coercion) = self.metadata.coercion() else { return };
        // These typed leaves are the only PropertyValue-specific operations
        // of explicit recoercion. The algorithm address comes from the actual
        // coercer registration, never from this all-value-types vtable entry.
        coercion.apply(self, owner, CoercionOperations {
            equals: value_equals::<T>,
            notify_value_changed: Self::notify_value_changed,
            notify_base_value_changed: Self::notify_base_value_changed,
        });
    }

    fn raise_unset(
        &self,
        owner: &FerroObject,
        inherited: Option<&dyn EffectiveValueDyn>,
        clear_data_validation: bool,
    ) {
        let (new_value, priority) = match inherited {
            Some(i) => (cast_effective_value::<T>(i).value(), BindingPriority::Inherited),
            None => (self.metadata.default_value().clone(), BindingPriority::Unset),
        };

        let old_value = self.value();
        let changed = !value_equals(&new_value, &old_value);
        // Decided when the function is compiled: only a value of a shared storage type is converted, which one that
        // did not change need not be.
        if changed && T::SHARED_STORAGE {
            with_values(self.state.property, Some(&old_value), &new_value, |old, new| {
                self.state.finish_unset(owner, old.expect("the old value"), new, priority, true, clear_data_validation);
            });
        } else {
            self.state.finish_unset(owner, &old_value, &new_value, priority, changed, clear_data_validation);
        }
        // Release any strong reference retained inside this detached EffectiveValue (for example,
        // a cleared DataContext or Image.Source still referenced by a descendant's inherited
        // lookup cache) so the previous object can drop immediately.
        self.set_value_alone(self.metadata.default_value().clone());
        self.set_base_to_value();
    }
}

#[cfg(test)]
#[path = "effective_value_coercion_tests.rs"]
mod coercion_tests;

#[cfg(test)]
#[path = "effective_value_inheritance_tests.rs"]
mod inheritance_tests;

#[cfg(test)]
#[path = "effective_value_construction_tests.rs"]
mod construction_tests;

#[cfg(test)]
#[path = "effective_value_base_tests.rs"]
mod base_tests;
