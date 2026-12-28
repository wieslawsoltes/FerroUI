use super::effective_value::{cast_effective_value, is_trivial_copy_storage};
use super::{
    entry_ptr_eq, frame_ptr_eq, AnimValue, BindingSource, BoxedLocalValueBindingObserver, DirectBindingObserver,
    DirectBoxedBindingObserver, EffectiveValue, EffectiveValueDyn, FramePriority, FrameType, ImmediateValueFrame,
    IValueEntry, LocalValueBindingObserver, ValueFrame,
};
use crate::data::core::SinkRef;
use crate::diagnostics::{
    IValueFrameDiagnostic, LocalValueFrameDiagnostic, StyleValueFrameDiagnostic, ValueEntryDiagnostic,
    ValueFrameDiagnostic, ValueStoreDiagnostic,
};
use crate::data::{BindingExpressionBase, BindingPriority, BindingValueType};
use crate::ferro_property_metadata::{DefaultCoercionOperations, DefaultEffectiveValueFactory};
use crate::reactive::{IDisposable, IObservable};
use crate::utilities::OptionCell;
use crate::{
    BoxedValue, DirectPropertyBase, FerroObject, FerroProperty, PropertyValue, Ref, StyledProperty,
    StyledPropertyMetadata, StyledValue, WeakRef,
};
use std::any::Any;
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::{Rc, Weak};

type EffectiveValueRef = Rc<dyn EffectiveValueDyn>;

// Borrowing only references keeps the factory vtable free of owning drop
// glue. The returned Rc is the original local, with no extra clone.
struct CoercedDefaultFactory<'a> {
    store: &'a ValueStore,
    owner: &'a FerroObject,
    property: &'static FerroProperty,
}

impl<T> DefaultEffectiveValueFactory<T> for CoercedDefaultFactory<'_> {
    fn create_and_add(&self) -> EffectiveValueRef {
        // The property makes the value (with its metadata as it is now), as
        // a value made for a write does.
        let effective = self.property.styled_codec().create_effective_value(self.owner);
        self.store.add_effective_value(self.owner, self.property, effective.clone());
        // No other owning locals or callable temporaries remain after this
        // result is formed. On insertion unwind, effective still drops before
        // the caller's coerced/default values and retained metadata.
        effective
    }
}

/// The value of an inherited property before and after a change of the
/// inheritance ancestor: the effective value the old ancestors hold for it
/// and the one the new ancestors hold, either of which may be absent.
struct OldNewValue {
    property: &'static FerroProperty,
    old: Option<EffectiveValueRef>,
    new: Option<EffectiveValueRef>,
}

/// The most lists the pool below keeps (the size of the pool of the
/// original).
const MAX_OLD_NEW_VALUES_POOL_SIZE: usize = 4;

crate::ferro_thread_local! {
    /// The lists in which [`ValueStore::set_inheritance_parent`] pairs the
    /// old and the new inherited values, kept for the next change (the pool
    /// of property dictionaries of the original): a change takes a list
    /// from the pool, or makes one when the pool is empty (a change that
    /// happens inside the notifications of another has its own list), and
    /// gives it back empty.
    static OLD_NEW_VALUES_POOL: RefCell<Vec<Vec<OldNewValue>>> = const { RefCell::new(Vec::new()) };
}

crate::ferro_thread_local! {
    /// Not upstream: the lists in which a reevaluation copies the effective
    /// values it visits at its end, kept for the next reevaluation (a
    /// reevaluation inside the notifications of another takes a list of its
    /// own), so that a reevaluation does not allocate one.
    static REEVALUATION_LISTS: RefCell<Vec<Vec<EffectiveValueRef>>> = const { RefCell::new(Vec::new()) };
}

crate::ferro_thread_local! {
    /// The local binding expressions being started on this thread, innermost last. One stack for
    /// the thread, not a list in each store: a store holds no state for what lasts only a call.
    static INITIALIZING_LOCAL_EXPRESSIONS: RefCell<Vec<Weak<dyn BindingExpressionBase>>> =
        const { RefCell::new(Vec::new()) };
}

/// The rare part of a store (`ValueStore::local_bindings`), allocated on first use: its local
/// value bindings and the object-owned data slots of its owner.
#[derive(Default)]
struct LocalBindings {
    bindings: RefCell<Vec<(u32, Rc<dyn IDisposable>)>>,
    /// The local value bindings that are binding expressions.
    expressions: RefCell<Vec<(u32, Rc<dyn BindingExpressionBase>)>>,
    /// The object-owned data of the owner (`FerroObject::instance_data`): few objects hold any,
    /// so it lives here and not in every object.
    instance_data: OptionCell<Box<crate::ferro_object::InstanceDataMap>>,
}

/// Stores the styled property values of a [`FerroObject`] and resolves the
/// effective value of each property from the values supplied at different
/// priorities.
///
/// The store lives inside its owner; every operation takes the owner so that
/// change notifications can be raised on it.
pub(crate) struct ValueStore {
    /// Value frames ordered from lowest to highest precedence.
    frames: RefCell<Vec<Rc<dyn ValueFrame>>>,
    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    local_write_versions: RefCell<Vec<(u32, u64, u64)>>,
    /// The local value bindings of the store, made with the first one.
    // Not upstream (docs/porting/desktop-performance.md, section 9.67): few objects have a local
    // value binding, and the two lists were 64 bytes of every store.
    local_bindings: OnceCell<Box<LocalBindings>>,
    /// Effective values sorted by property ID.
    effective_values: RefCell<Vec<(u32, EffectiveValueRef)>>,
    inherited_value_count: Cell<u32>,
    /// Changes with every change of an effective value of the store: the kept copies of property
    /// values (`HotValue`) are valid while it stays the same.
    value_generation: Cell<u32>,
    is_evaluating: Cell<u32>,
    frame_generation: Cell<u32>,
    styling: Cell<u32>,
    /// Set while a styling batch is open (`styling > 0`) when a reevaluation was
    /// put off or a frame was inserted. The end of the outermost batch
    /// reevaluates the store only when this is set, and clears it: a batch that
    /// changed nothing leaves the effective values as they are.
    reevaluation_pending: Cell<bool>,
    /// Set when a binding expression of the store that reads the templated parent of the owner
    /// started (a template binding): `templated_parent_changed` tells the expressions only then,
    /// and an element without one does not walk its frames when its templated parent is set. It
    /// is not cleared. It takes a byte of the padding of the store, which is no larger.
    reads_templated_parent: Cell<bool>,
    /// The nearest ancestor that holds inherited values. `Some(Weak)` pointing
    /// at the owner itself when the owner holds inherited values.
    inheritance_ancestor: OptionCell<WeakRef<FerroObject>>,
    /// The inherited lookups of this store (property id, the effective value found or `None`),
    /// valid while the thread's inheritance generation is `inherited_lookups_generation`
    /// (FerroUI deviation, desktop-performance.md, section 9.3).
    inherited_lookups: RefCell<Vec<(u32, Option<EffectiveValueRef>)>>,
    inherited_lookups_generation: Cell<u64>,
}

impl ValueStore {
    pub fn new() -> Self {
        Self {
            frames: RefCell::new(Vec::new()),
            #[cfg(all(debug_assertions, feature = "hot-reload"))]
            local_write_versions: RefCell::new(Vec::new()),
            local_bindings: OnceCell::new(),
            effective_values: RefCell::new(Vec::new()),
            inherited_value_count: Cell::new(0),
            value_generation: Cell::new(1),
            is_evaluating: Cell::new(0),
            frame_generation: Cell::new(0),
            styling: Cell::new(0),
            reevaluation_pending: Cell::new(false),
            reads_templated_parent: Cell::new(false),
            inheritance_ancestor: OptionCell::new(),
            inherited_lookups: RefCell::new(Vec::new()),
            inherited_lookups_generation: Cell::new(0),
        }
    }

    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    pub fn local_write_version(&self, property: &FerroProperty) -> u64 {
        let mut versions = self.local_write_versions.borrow_mut();
        if let Some((_, version, _)) = versions.iter().find(|(id, _, _)| *id == property.id()) {
            return *version;
        }
        versions.push((property.id(), 0, 0));
        0
    }

    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    pub fn local_assignment_version(&self, property: &FerroProperty) -> u64 {
        self.local_write_version(property);
        self.local_write_versions.borrow().iter()
            .find(|(id, _, _)| *id == property.id()).unwrap().2
    }

    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    fn record_local_write(&self, property: &FerroProperty) {
        if let Some((_, version, assignment)) = self.local_write_versions.borrow_mut().iter_mut().find(|(id, _, _)| *id == property.id()) {
            *version = version.checked_add(1).expect("local write version overflow");
            *assignment = assignment.checked_add(1).expect("local assignment version overflow");
        }
    }

    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    fn record_current_write(&self, property: &FerroProperty) {
        if let Some((_, version, _)) = self.local_write_versions.borrow_mut().iter_mut().find(|(id, _, _)| *id == property.id()) {
            *version = version.checked_add(1).expect("local write version overflow");
        }
    }

    pub fn is_evaluating(&self) -> bool {
        self.is_evaluating.get() > 0
    }

    pub fn frames(&self) -> Vec<Rc<dyn ValueFrame>> {
        self.frames.borrow().clone()
    }

    /// The frame at `index` (`_frames[i]`): the reevaluations read the frames
    /// by index from the last, as the original, instead of copying the list
    /// for every property they reevaluate. An index past the end panics, as
    /// the original throws.
    fn frame_at(&self, index: usize) -> Rc<dyn ValueFrame> {
        self.frames.borrow()[index].clone()
    }

    /// The local value bindings, made when the first one is set.
    fn local_bindings(&self) -> &LocalBindings {
        self.local_bindings.get_or_init(Default::default)
    }

    /// The object-owned data slots of the owner, when the rare part of the store exists.
    pub(crate) fn instance_data(&self) -> Option<&OptionCell<Box<crate::ferro_object::InstanceDataMap>>> {
        self.local_bindings.get().map(|local| &local.instance_data)
    }

    /// The object-owned data slots of the owner, allocating the rare part of the store.
    pub(crate) fn instance_data_or_create(&self) -> &OptionCell<Box<crate::ferro_object::InstanceDataMap>> {
        &self.local_bindings().instance_data
    }

    /// Whether the store keeps the lists of its local value bindings.
    #[cfg(test)]
    pub(crate) fn has_local_bindings(&self) -> bool {
        self.local_bindings.get().is_some()
    }

    pub fn inheritance_ancestor(&self) -> Option<Ref<FerroObject>> {
        self.inheritance_ancestor.upgrade()
    }

    pub fn begin_styling(&self) {
        self.styling.set(self.styling.get() + 1);
    }

    pub fn end_styling(&self, owner: &FerroObject) {
        let styling = self.styling.get() - 1;
        self.styling.set(styling);
        if styling == 0 {
            crate::perf_count!(StylingPassesCompleted);
            if self.reevaluation_pending.replace(false) {
                self.reevaluate_effective_values(owner, None);
            }
        }
    }

    /// Makes the end of the current styling pass reevaluate every value.
    #[cfg(test)]
    pub(crate) fn request_reevaluation(&self) {
        self.reevaluation_pending.set(true);
    }

    pub fn add_frame(&self, owner: &FerroObject, frame: Rc<dyn ValueFrame>) {
        self.insert_frame(owner, frame);
        self.reevaluate_effective_values(owner, None);
    }

    /// Adds a binding to a styled property.
    pub fn add_binding<T: StyledValue, U: 'static>(
        &self,
        owner: &FerroObject,
        property: &'static StyledProperty<T>,
        source: Rc<dyn IObservable<U>>,
        priority: BindingPriority,
        start_local: fn(&Rc<LocalValueBindingObserver<T>>, Rc<dyn IObservable<U>>),
        frame_source: fn(Rc<dyn IObservable<U>>) -> BindingSource<T>,
    ) -> Rc<dyn IDisposable> {
        if priority == BindingPriority::LocalValue {
            let observer = LocalValueBindingObserver::new(owner, property);
            self.dispose_existing_local_value_binding(property);
            self.set_local_value_binding(property, observer.clone());
            start_local(&observer, source);
            observer
        } else {
            let effective = self.get_effective_value(property);
            let frame = self.get_or_create_immediate_value_frame(owner, property, priority);
            let result = frame.add_binding(property, frame_source(source));
            if effective.is_none_or(|e| priority <= e.priority()) {
                result.start();
            }
            result
        }
    }

    /// Installs a boxed source without specializing subscription ownership,
    /// priority selection or delivery for every property value type: the
    /// observer and the entry of a boxed source are not typed.
    pub fn add_boxed_binding(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        source: Rc<dyn IObservable<BoxedValue>>,
        priority: BindingPriority,
    ) -> Rc<dyn IDisposable> {
        if priority == BindingPriority::LocalValue {
            let observer = BoxedLocalValueBindingObserver::new(owner, property);
            self.dispose_existing_local_value_binding(property);
            self.set_local_value_binding(property, observer.clone());
            observer.start(source);
            observer
        } else {
            let effective = self.get_effective_value(property);
            let frame = self.get_or_create_immediate_value_frame(owner, property, priority);
            let result = frame.add_boxed_binding(property, source);
            if effective.is_none_or(|e| priority <= e.priority()) {
                result.start();
            }
            result
        }
    }

    /// Installs an animation binding whose source always produces [`AnimValue`]
    /// payloads of `property`'s exact value type, without specializing per value type.
    pub(crate) fn add_animation_binding(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        source: Rc<dyn IObservable<AnimValue>>,
    ) -> Rc<dyn IDisposable> {
        let priority = BindingPriority::Animation;
        let effective = self.get_effective_value(property);
        let frame = self.get_or_create_immediate_value_frame(owner, property, priority);
        let result = frame.add_animation_binding(property, source);
        if effective.is_none_or(|e| priority <= e.priority()) {
            result.start();
        }
        result
    }

    /// Adds a binding to a direct property.
    pub fn add_direct_binding<T: PropertyValue, U: 'static>(
        &self,
        owner: &FerroObject,
        property: &'static DirectPropertyBase<T>,
        source: Rc<dyn IObservable<U>>,
        start: fn(&Rc<DirectBindingObserver<T>>, Rc<dyn IObservable<U>>),
    ) -> Rc<dyn IDisposable> {
        let observer = DirectBindingObserver::new(owner, property);
        self.dispose_existing_local_value_binding(property);
        self.set_local_value_binding(property, observer.clone());
        start(&observer, source);
        observer
    }

    /// Adds a binding of untyped values to a direct property, `property` as
    /// registered for the owner. The observer is not typed.
    pub fn add_direct_boxed_binding(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        source: Rc<dyn IObservable<BoxedValue>>,
    ) -> Rc<dyn IDisposable> {
        let observer = DirectBoxedBindingObserver::new(owner, property);
        self.dispose_existing_local_value_binding(property);
        self.set_local_value_binding(property, observer.clone());
        observer.start(source);
        observer
    }

    /// Adds a binding expression to a property. The expression's default
    /// priority decides where it is stored; bindings to direct properties
    /// always have local value priority.
    pub fn add_binding_expression(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        source: Rc<dyn BindingExpressionBase>,
    ) -> Rc<dyn BindingExpressionBase> {
        let priority = source.default_priority();
        self.add_binding_expression_with_priority(owner, property, source, priority)
    }

    /// [`add_binding_expression`](Self::add_binding_expression) at the given priority instead of
    /// the expression's default priority (an addition: the values of WinUI's visual states are
    /// bound at animation priority).
    pub fn add_binding_expression_with_priority(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        source: Rc<dyn BindingExpressionBase>,
        priority: BindingPriority,
    ) -> Rc<dyn BindingExpressionBase> {
        if priority == BindingPriority::LocalValue || property.is_direct() {
            self.dispose_existing_local_value_binding(property);
            let disposable: Rc<dyn IDisposable> = source.clone();
            self.set_local_value_binding(property, disposable);
            let local = self.local_bindings();
            local.expressions.borrow_mut().push((property.id(), source.clone()));
            INITIALIZING_LOCAL_EXPRESSIONS.with(|stack| stack.borrow_mut().push(Rc::downgrade(&source)));
            let _initializing = LocalBindingInitializationGuard;
            source.attach(SinkRef::Store(owner.to_weak()), None, owner, property, BindingPriority::LocalValue);
            source.start(true);
        } else {
            let effective = self.get_effective_value(property);
            let frame = self.get_or_create_immediate_value_frame(owner, property, priority);
            source.attach(SinkRef::Store(owner.to_weak()), Some(Rc::downgrade(&frame)), owner, property, priority);
            frame.add_binding_expression(source.clone());
            if effective.is_none_or(|e| priority <= e.priority()) {
                source.start(true);
            }
        }
        source
    }

    /// A binding expression of the store that reads the templated parent of the owner started:
    /// a change of the templated parent is told to the expressions of the store from now on.
    pub(crate) fn note_templated_parent_reader(&self) {
        self.reads_templated_parent.set(true);
    }

    /// Tells the binding expressions of the store that the templated parent of
    /// the owner changed (`StyledElement::set_templated_parent`): the local
    /// value bindings and the entries of the frames that are not shared. A
    /// template binding reads the templated parent of its target here instead
    /// of observing every property change of the target. The frames and the
    /// expressions are read by index, so an expression may change the store
    /// while it is told.
    pub(crate) fn templated_parent_changed(&self) {
        if !self.reads_templated_parent.get() {
            return;
        }
        let mut index = 0;
        loop {
            let expression = self
                .local_bindings
                .get()
                .and_then(|local| local.expressions.borrow().get(index).map(|(_, e)| e.clone()));
            let Some(expression) = expression else { break };
            if let Some(untyped) = expression.as_untyped() {
                untyped.templated_parent_changed();
            }
            index += 1;
        }
        let mut index = 0;
        loop {
            let frame = self.frames.borrow().get(index).cloned();
            let Some(frame) = frame else { break };
            let base = frame.base();
            if !base.is_shared() {
                let mut entry = 0;
                while entry < base.entry_count() {
                    base.get_entry(entry).templated_parent_changed();
                    entry += 1;
                }
            }
            index += 1;
        }
    }

    /// The binding expression that is currently active on the property, if
    /// any.
    pub fn get_expression(&self, property: &'static FerroProperty) -> Option<Rc<dyn BindingExpressionBase>> {
        let local = || {
            self.local_bindings.get().and_then(|local| {
                local.expressions.borrow().iter().find(|(id, _)| *id == property.id()).map(|(_, e)| e.clone())
            })
        };
        let has_local = self.has_local_value_binding(property);

        for frame in self.frames().iter().rev() {
            if frame.base().priority() > BindingPriority::LocalValue && has_local {
                return local();
            }
            if let (Some(entry), _) = frame.try_get_entry_if_active(property) {
                return entry.as_binding_expression();
            }
        }
        local()
    }

    pub fn get_local_expression(&self, property: &'static FerroProperty) -> Option<Rc<dyn BindingExpressionBase>> {
        self.local_bindings.get()?.expressions
            .borrow()
            .iter()
            .find(|(id, _)| *id == property.id())
            .map(|(_, expression)| expression.clone())
    }

    pub fn is_local_binding_expression_initializing(&self, property: &FerroProperty) -> bool {
        let Some(local) = self.local_bindings.get() else { return false };
        let current = local.expressions.borrow().iter()
            .find(|(id, _)| *id == property.id()).map(|(_, expression)| Rc::downgrade(expression));
        current.is_some_and(|current| {
            INITIALIZING_LOCAL_EXPRESSIONS
                .with(|stack| stack.borrow().iter().any(|expression| Weak::ptr_eq(expression, &current)))
        })
    }

    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    pub(crate) fn detach_expression_for_reload(
        &self,
        property: &'static FerroProperty,
        expression: &Rc<dyn BindingExpressionBase>,
    ) -> bool {
        let Some(local) = self.local_bindings.get() else { return false };
        let mut expressions = local.expressions.borrow_mut();
        let Some(index) = expressions.iter().position(|(id, value)| {
            *id == property.id() && Rc::ptr_eq(value, expression)
        }) else {
            return false;
        };
        expressions.remove(index);
        local.bindings.borrow_mut().retain(|(id, _)| *id != property.id());
        self.record_local_write(property);
        true
    }

    /// Reinstalls a paused expression whose sink still points at this store.
    /// It must not be attached or started again: that would recreate subscriptions
    /// and discard pending user input and validation.
    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    pub(crate) fn restore_expression_after_reload(
        &self,
        property: &'static FerroProperty,
        expression: Rc<dyn BindingExpressionBase>,
    ) {
        assert!(!self.has_local_value_binding(property));
        self.set_local_value_binding(property, expression.clone());
        self.local_bindings().expressions.borrow_mut().push((property.id(), expression));
    }

    fn is_current_local_expression(
        &self,
        property: &'static FerroProperty,
        expression: &Rc<dyn BindingExpressionBase>,
    ) -> bool {
        self.local_bindings.get().is_some_and(|local| {
            local.expressions.borrow().iter().any(|(id, value)| *id == property.id() && Rc::ptr_eq(value, expression))
        })
    }

    /// Called by a binding expression attached to this store when its value
    /// or error state changes.
    pub fn on_expression_changed(
        &self,
        owner: &FerroObject,
        instance: &Rc<dyn BindingExpressionBase>,
        has_value_changed: bool,
        has_error_changed: bool,
    ) {
        let property = instance.target_property().expect("the binding expression is attached");
        // A reload transaction can keep a detached expression subscribed while
        // another expression owns the slot. Only the current owner may publish.
        if instance.priority() == BindingPriority::LocalValue
            && !self.is_current_local_expression(property, instance)
        {
            return;
        }
        let entry: Rc<dyn IValueEntry> = instance.clone();
        self.on_entry_changed(owner, property, &entry, instance.priority(), has_value_changed, has_error_changed);
    }

    /// The value or the error state of `entry`, an entry of this store for
    /// `property` with `priority`, changed: of a binding expression that is
    /// its own entry ([`on_expression_changed`](Self::on_expression_changed)),
    /// or of the entry of a setter that holds its expression.
    pub(crate) fn on_entry_changed(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        entry: &Rc<dyn IValueEntry>,
        priority: BindingPriority,
        has_value_changed: bool,
        has_error_changed: bool,
    ) {
        if property.is_direct() {
            if has_value_changed {
                property.routes().route_set_direct_value_unchecked(owner, &**entry);
            }
        } else if has_value_changed {
            if priority == BindingPriority::LocalValue {
                let effective = self.get_or_add_effective_value(owner, property);
                effective.set_local_value_and_raise_entry(owner, &**entry);
            } else {
                match self.get_effective_value(property) {
                    Some(existing) => {
                        if priority <= existing.base_priority() {
                            // Fast path: when `entry` is already the active winning entry at this
                            // exact priority and still holds a value (e.g. a Style DynamicResource
                            // switching from Light brush to Dark brush), update in place in O(1)
                            // instead of rescanning every ValueFrame on the control.
                            if self.styling.get() == 0
                                && existing.priority() == priority
                                && existing.base_priority() == priority
                                && existing
                                    .value_entry()
                                    .is_some_and(|current| std::ptr::addr_eq(Rc::as_ptr(&current), Rc::as_ptr(entry)))
                                && entry.has_value()
                            {
                                existing.set_and_raise(owner, entry, priority);
                            } else {
                                self.reevaluate_effective_value(owner, property, Some(existing), Some(entry), false);
                            }
                        }
                    }
                    None => self.add_effective_value_and_raise(owner, property, entry, priority),
                }
            }
        }

        if has_error_changed {
            if let Some((state, error)) = entry.get_data_validation_state() {
                owner.on_update_data_validation(property, state, error);
            }
        }
    }

    /// Called by a binding expression attached to this store when it
    /// completes.
    pub fn on_expression_completed(&self, owner: &FerroObject, instance: &Rc<dyn BindingExpressionBase>) {
        let property = instance.target_property().expect("the binding expression is attached");
        // Disposing a retired expression must not clear its replacement's
        // validation state (nor its value).
        if instance.priority() == BindingPriority::LocalValue
            && !self.is_current_local_expression(property, instance)
        {
            return;
        }

        if instance.is_data_validation_enabled() {
            owner.on_update_data_validation(property, BindingValueType::UNSET_VALUE, None);
        }

        if instance.priority() == BindingPriority::LocalValue {
            self.on_local_value_binding_completed(owner, property, instance.as_ref());
        }
    }

    pub fn clear_value(&self, owner: &FerroObject, property: &'static FerroProperty) {
        #[cfg(all(debug_assertions, feature = "hot-reload"))]
        self.record_local_write(property);
        if let Some(effective) = self.get_effective_value(property) {
            let overridden = effective.is_overriden_current_value();
            if effective.priority() == BindingPriority::LocalValue || overridden {
                effective.set_is_overriden_current_value(false);
                self.reevaluate_effective_value(owner, property, Some(effective), None, true);
            } else if effective.clears_coercion_on_clear() {
                // A local value hidden by an animation is not what this clear removes.
                if effective.base_priority() == BindingPriority::LocalValue {
                    self.reset_coercion(owner, property);
                } else {
                    self.reevaluate_effective_value(owner, property, Some(effective), None, true);
                }
            }
        }
    }

    pub fn clear_local_value(&self, owner: &FerroObject, property: &'static FerroProperty) {
        #[cfg(all(debug_assertions, feature = "hot-reload"))]
        self.record_local_write(property);
        if let Some(effective) = self.get_effective_value(property) {
            if effective.base_priority() == BindingPriority::LocalValue {
                effective.set_is_overriden_current_value(false);
                self.reevaluate_effective_value(owner, property, Some(effective), None, true);
            }
        }
    }

    pub fn clear_local_value_and_binding(&self, owner: &FerroObject, property: &'static FerroProperty) {
        // Detach before invoking source disposal. Its completion callback must
        // not clear the input or notify halfway through this operation.
        if let Some(local) = self.local_bindings.get() {
            let binding = {
                let mut bindings = local.bindings.borrow_mut();
                bindings.iter().position(|(id, _)| *id == property.id())
                    .map(|index| bindings.remove(index).1)
            };
            let expression = {
                let mut expressions = local.expressions.borrow_mut();
                expressions.iter().position(|(id, _)| *id == property.id())
                    .map(|index| expressions.remove(index).1)
            };
            // The expression is already detached, so its completion does not clear this state.
            let had_validation = expression.as_ref().is_some_and(|e| e.is_data_validation_enabled());
            if let Some(binding) = binding {
                binding.dispose();
            }
            drop(expression);
            self.clear_local_value(owner, property);
            if had_validation {
                owner.on_update_data_validation(property, BindingValueType::UNSET_VALUE, None);
            }
            return;
        }
        self.clear_local_value(owner, property);
    }

    pub fn set_value<T: StyledValue>(
        &self,
        owner: &FerroObject,
        property: &'static StyledProperty<T>,
        value: T,
        priority: BindingPriority,
    ) -> Option<Rc<dyn IDisposable>> {
        if !property.is_valid(&value) {
            property.value_not_valid();
        }
        // A local value takes the path it took when the store was compiled for every value type
        // (the write of the value itself is compiled once for each storage type); a value with
        // another priority is an entry of a frame, compiled once for each storage type.
        if priority != BindingPriority::LocalValue {
            self.set_frame_value(owner, property.as_property(), value.into_storage(), priority)
        } else {
            self.set_local_stored_value(owner, property.as_property(), value.into_storage());
            None
        }
    }

    /// The value of `property` with a priority other than the local value, as the store keeps
    /// it: an entry of the immediate value frame of the priority.
    #[cold]
    #[inline(never)]
    fn set_frame_value<S: StyledValue>(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        value: S,
        priority: BindingPriority,
    ) -> Option<Rc<dyn IDisposable>> {
        let frame = self.get_or_create_immediate_value_frame(owner, property, priority);
        let result = frame.add_value(property, value);
        let entry: Rc<dyn IValueEntry> = result.clone();
        let effective = self.get_or_add_effective_value(owner, property);
        effective.set_and_raise(owner, &entry, priority);
        Some(result)
    }

    pub fn set_current_value<T: StyledValue>(&self, owner: &FerroObject, property: &'static StyledProperty<T>, value: T) {
        self.set_current_stored_value(owner, property.as_property(), value.into_storage());
    }

    #[inline(never)]
    fn set_current_stored_value<S: StyledValue>(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        value: S,
    ) {
        #[cfg(all(debug_assertions, feature = "hot-reload"))]
        self.record_current_write(property);
        let effective = self.get_or_add_effective_value(owner, property);
        cast_effective_value::<S>(&*effective).set_current_value_and_raise(owner, value);
    }

    pub fn restore_current_value<T: StyledValue>(
        &self,
        owner: &FerroObject,
        property: &'static StyledProperty<T>,
        previous_local_value: T,
    ) {
        self.restore_current_stored_value(owner, property.as_property(), previous_local_value.into_storage());
    }

    fn restore_current_stored_value<S: StyledValue>(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        previous_local_value: S,
    ) {
        let Some(effective) = self.get_effective_value(property) else { return };
        #[cfg(all(debug_assertions, feature = "hot-reload"))]
        self.record_current_write(property);
        if effective.priority() == BindingPriority::LocalValue {
            // SetCurrentValue replaced this input. Restore it through the
            // effective value, retaining the local binding and clearing the
            // temporary override before its one change notification.
            cast_effective_value::<S>(&*effective).set_local_value_and_raise(owner, previous_local_value);
        } else {
            // A lower-priority write may already have cleared the override
            // flag without replacing the effective animated value. Always
            // reevaluate the owning source; do not clear its local base input.
            effective.set_is_overriden_current_value(false);
            self.reevaluate_effective_value(owner, property, Some(effective), None, false);
        }
    }

    pub fn set_local_value<T: StyledValue>(&self, owner: &FerroObject, property: &'static StyledProperty<T>, value: T) {
        self.set_local_stored_value(owner, property.as_property(), value.into_storage());
    }

    /// Sets a local `Option<String>` styled property without allocating a `String` when
    /// the effective value is already an uncoerced local value equal to `value`.
    pub fn set_local_option_str(
        &self,
        owner: &FerroObject,
        property: &'static StyledProperty<Option<String>>,
        value: Option<&str>,
    ) {
        if property.validate_value().is_none() {
            #[cfg(all(debug_assertions, feature = "hot-reload"))]
            self.record_local_write(property.as_property());
            let unchanged = {
                let values = self.effective_values.borrow();
                Self::find(&values, property.id()).is_some_and(|index| {
                    cast_effective_value::<Option<String>>(&*values[index].1)
                        .is_uncoerced_local_option_str_equal(value)
                })
            };
            if unchanged {
                return;
            }
        }
        let _ = self.set_value(owner, property, value.map(str::to_owned), BindingPriority::LocalValue);
    }

    // Inlined into the typed set (pinned: not inlined, it was a call more for every local write
    // through the codec, property_subsystem::UntypedRoutes.set_untyped, #997).
    #[inline(always)]
    fn set_local_stored_value<S: StyledValue>(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        value: S,
    ) {
        #[cfg(all(debug_assertions, feature = "hot-reload"))]
        self.record_local_write(property);
        let effective = self.get_or_add_effective_value(owner, property);
        cast_effective_value::<S>(&*effective).set_local_value_and_raise(owner, value);
    }

    /// The value of a styled property: the effective value, else the inherited
    /// value, else the default value.
    // Small enough to be inlined into every accessor, and the accessors into their callers, as
    // in v0.5.0: the cold parts are out of line (`inherited_or_default`, the metadata default of
    // `StyledProperty::default_for`). Forced inline, it made the accessors too large to be
    // inlined themselves in the fat-LTO dist build (#1506).
    #[inline]
    pub fn get_value<T: StyledValue>(&self, owner: &FerroObject, property: &'static StyledProperty<T>) -> T {
        // <!> Performance critical method.
        if is_trivial_copy_storage::<T::Storage>() {
            debug_assert!(self.effective_values.try_borrow().is_ok());
            // SAFETY: `self.effective_values` is never mutably borrowed across user code, and
            // reading a trivial `Copy` storage value executes zero user code.
            let values = unsafe { &*self.effective_values.as_ptr() };
            if let Some(index) = Self::find(values, property.id()) {
                // SAFETY: effective value slot was created exclusively for `StyledProperty<T>`.
                return unsafe { T::from_storage_trusted(cast_effective_value::<T::Storage>(&*values[index].1).value()) };
            }
        } else {
            let values = self.effective_values.borrow();
            if let Some(index) = Self::find(&values, property.id()) {
                // SAFETY: effective value slot was created exclusively for `StyledProperty<T>`.
                return unsafe { T::from_storage_trusted(cast_effective_value::<T::Storage>(&*values[index].1).value()) };
            }
        }
        if property.inherits() {
            self.inherited_or_default(owner, property)
        } else {
            property.get_default_value_for(owner)
        }
    }

    /// Out-of-line read for cold untyped vtable adapters (`StyledCodec::get_value_boxed`) so
    /// every styled property type does not duplicate the inlined `get_value` body.
    #[inline(never)]
    pub(crate) fn get_value_outlined<T: StyledValue>(&self, owner: &FerroObject, property: &'static StyledProperty<T>) -> T {
        self.get_value(owner, property)
    }

    pub fn with_value<T: StyledValue, R>(
        &self,
        owner: &FerroObject,
        property: &'static StyledProperty<T>,
        read: impl FnOnce(&T) -> R,
    ) -> R {
        // Release the store lookup borrow before calling user code. The selected
        // effective value is retained independently for the duration of the read.
        let value = self.get_effective_value(property.as_property()).or_else(|| {
            property.inherits().then(|| self.try_get_inherited_value(property)).flatten()
        });
        match value {
            // SAFETY: effective value slot was created exclusively for `StyledProperty<T>`.
            Some(value) => cast_effective_value::<T::Storage>(&*value)
                .with_value(|value| unsafe { T::with_storage_trusted(value, read) }),
            None => read(property.get_metadata_for(owner).default_value()),
        }
    }

    // Keep the inherited value's temporary Rc and its unwind cleanup off the
    // hot paths for a local value or the default of a non-inheriting property.
    #[inline(never)]
    fn inherited_or_default<T: StyledValue>(&self, owner: &FerroObject, property: &'static StyledProperty<T>) -> T {
        // The stored value converted where it is read, with no function of its own between: the
        // read of an inherited value of a type that is its own storage type is the read of main.
        match self.try_get_inherited_value(property) {
            // SAFETY: inherited effective value slot was created exclusively for `StyledProperty<T>`.
            Some(value) => unsafe { T::from_storage_trusted(cast_effective_value::<T::Storage>(&*value).value()) },
            None => property.get_default_value_for(owner),
        }
    }

    pub fn is_animating(&self, property: &FerroProperty) -> bool {
        self.get_effective_value(property).is_some_and(|v| v.priority() <= BindingPriority::Animation)
    }

    pub fn is_set(&self, property: &FerroProperty) -> bool {
        Self::find(&self.effective_values.borrow(), property.id()).is_some()
    }

    pub fn has_local_value_binding(&self, property: &FerroProperty) -> bool {
        self.local_bindings
            .get()
            .is_some_and(|local| local.bindings.borrow().iter().any(|(id, _)| *id == property.id()))
    }

    pub fn coerce_value(&self, owner: &FerroObject, property: &'static FerroProperty) {
        match self.get_effective_value(property) {
            Some(v) => v.coerce_value(owner),
            None => property.routes().route_coerce_default_value(owner),
        }
    }

    pub fn reset_coercion(&self, owner: &FerroObject, property: &'static FerroProperty) {
        if let Some(value) = self.get_effective_value(property) {
            value.reset_coercion(owner);
            if value.can_remove() {
                self.remove_effective_value(owner, property);
                value.dispose_and_raise_unset(owner);
            }
        }
    }

    #[inline]
    pub fn coerce_default_value<T: StyledValue>(&self, owner: &FerroObject, property: &'static StyledProperty<T>) {
        let metadata = property.get_metadata_for(owner);
        if metadata.coercion().is_none() {
            return;
        }
        self.coerce_default_stored_value(owner, property.as_property(), &metadata.for_storage());
    }

    #[cold]
    #[inline(never)]
    fn coerce_default_stored_value<S: StyledValue>(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        metadata: &Rc<StyledPropertyMetadata<S>>,
    ) {
        let Some(coercion) = metadata.coercion() else { return };
        // Retain this exact metadata Rc through application and cleanup.
        // The factory separately reloads metadata at the original point.
        coercion.coerce_default(
            metadata,
            owner,
            &CoercedDefaultFactory { store: self, owner, property },
            DefaultCoercionOperations {
                // This route originally used PartialEq, not value_equals:
                // preserve its distinct NaN behavior.
                equals: <S as PartialEq>::eq,
                set_default: EffectiveValue::<S>::set_coerced_default_value_and_raise,
            },
        );
    }

    pub fn get_base_value<T: StyledValue>(&self, property: &'static StyledProperty<T>) -> Option<T> {
        // SAFETY: effective value slot was created exclusively for `StyledProperty<T>`.
        self.get_stored_base_value::<T::Storage>(property).map(|v| unsafe { T::from_storage_trusted(v) })
    }

    pub(crate) fn unanimated_value<T: StyledValue>(
        &self, owner: &FerroObject, property: &'static StyledProperty<T>,
    ) -> T {
        self.get_base_value(property).unwrap_or_else(|| {
            if property.inherits() {
                self.inherited_or_default(owner, property)
            } else {
                property.get_default_value_for(owner)
            }
        })
    }

    /// Non-generic form of [`unanimated_value`](Self::unanimated_value): the base
    /// value, or the inherited / default value if there is no stored base.
    pub(crate) fn unanimated_value_boxed(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
    ) -> BoxedValue {
        if let Some(base) = self.get_effective_value(property).and_then(|effective| effective.boxed_base_value()) {
            return base;
        }
        if property.inherits() {
            if let Some(inherited) = self.try_get_inherited_value(property) {
                return inherited.boxed_value();
            }
        }
        property.routes().route_get_default_value(owner.get_type())
    }

    fn get_stored_base_value<S: StyledValue>(&self, property: &FerroProperty) -> Option<S> {
        let effective = self.get_effective_value(property)?;
        cast_effective_value::<S>(&*effective).try_get_base_value()
    }

    pub fn get_local_value<T: StyledValue>(&self, property: &'static StyledProperty<T>) -> Option<T> {
        // SAFETY: effective value slot was created exclusively for `StyledProperty<T>`.
        self.get_stored_local_value::<T::Storage>(property).map(|v| unsafe { T::from_storage_trusted(v) })
    }

    fn get_stored_local_value<S: StyledValue>(&self, property: &FerroProperty) -> Option<S> {
        let effective = self.get_effective_value(property)?;
        cast_effective_value::<S>(&*effective).try_get_local_value()
    }

    /// Finds the effective value of an inherited property on the nearest
    /// ancestor that has one.
    pub fn try_get_inherited_value(&self, property: &FerroProperty) -> Option<EffectiveValueRef> {
        debug_assert!(property.inherits());
        // No store holds a value of the property: every element inherits the default.
        if property.holders() == 0 {
            return None;
        }
        let generation = inheritance_generation::current();
        if self.inherited_lookups_generation.get() == generation {
            if let Some((_, found)) = self.inherited_lookups.borrow().iter().find(|(id, _)| *id == property.id()) {
                return found.clone();
            }
        } else {
            self.inherited_lookups.borrow_mut().clear();
            self.inherited_lookups_generation.set(generation);
        }
        let found = self.find_inherited_value(property);
        self.inherited_lookups.borrow_mut().push((property.id(), found.clone()));
        found
    }

    /// Walks the inheritance ancestors for the nearest effective value of `property`.
    fn find_inherited_value(&self, property: &FerroProperty) -> Option<EffectiveValueRef> {
        let mut current = self.inheritance_ancestor();
        while let Some(ancestor) = current {
            let store = ancestor.values();
            if let Some(v) = store.get_effective_value(property) {
                return Some(v);
            }
            let next = store.inheritance_ancestor();
            // A store that holds inherited values is its own ancestor marker;
            // never loop on it.
            current = match next {
                Some(n) if n.ptr_eq(&ancestor) => None,
                other => other,
            };
        }
        None
    }

    pub fn create_effective_value<T: StyledValue>(
        &self,
        owner: &FerroObject,
        property: &'static StyledProperty<T>,
    ) -> Rc<EffectiveValue<T::Storage>> {
        let metadata = property.get_metadata_for(owner).for_storage();
        self.create_stored_effective_value(property.as_property(), metadata)
    }

    fn create_stored_effective_value<S: StyledValue>(
        &self,
        property: &'static FerroProperty,
        metadata: Rc<StyledPropertyMetadata<S>>,
    ) -> Rc<EffectiveValue<S>> {
        let inherited = if property.inherits() { self.try_get_inherited_value(property) } else { None };
        let inherited = inherited.as_deref().map(cast_effective_value::<S>);
        Rc::new(EffectiveValue::new(property, metadata, inherited))
    }

    /// The ancestor store to use for inherited value lookups starting at
    /// `object`: the object itself if it holds inherited values, otherwise its
    /// own ancestor.
    fn ancestor_for(object: &Ref<FerroObject>) -> Option<Ref<FerroObject>> {
        if object.values().inherited_value_count.get() == 0 {
            object.values().parent_ancestor()
        } else {
            Some(object.clone())
        }
    }

    /// The inheritance ancestor excluding the owner itself.
    fn parent_ancestor(&self) -> Option<Ref<FerroObject>> {
        self.inheritance_ancestor()
    }

    pub fn set_inheritance_parent(&self, owner: &FerroObject, new_parent: Option<&Ref<FerroObject>>) {
        let old_ancestor = self.inheritance_ancestor();
        let new_ancestor = new_parent.and_then(Self::ancestor_for);

        // The old and new inheritance ancestors are the same, nothing to do.
        let same = match (&old_ancestor, &new_ancestor) {
            (Some(a), Some(b)) => a.ptr_eq(b),
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        crate::perf_count!(InheritanceAncestorChanges);
        inheritance_generation::advance();
        self.inherited_lookups.borrow_mut().clear();

        // A list of the pool. The pool is not there any more while the
        // thread is torn down: a new list serves then.
        let mut values: Vec<OldNewValue> =
            OLD_NEW_VALUES_POOL.try_with(|pool| pool.borrow_mut().pop()).ok().flatten().unwrap_or_default();

        fn collect(
            start: Option<Ref<FerroObject>>,
            mut visit: impl FnMut(&'static FerroProperty, &EffectiveValueRef),
        ) {
            let mut current = start;
            while let Some(ancestor) = current {
                for (_, value) in ancestor.values().effective_values.borrow().iter() {
                    if value.property().inherits() {
                        visit(value.property(), value);
                    }
                }
                current = ancestor.values().parent_ancestor_of(&ancestor);
            }
        }

        // First get the old values from the old inheritance ancestor.
        collect(old_ancestor, |property, value| {
            if !values.iter().any(|v| v.property.id() == property.id()) {
                values.push(OldNewValue { property, old: Some(value.clone()), new: None });
            }
        });

        // Get the new values from the new inheritance ancestor.
        collect(new_ancestor.clone(), |property, value| {
            match values.iter_mut().find(|v| v.property.id() == property.id()) {
                Some(existing) => {
                    if existing.new.is_none() {
                        existing.new = Some(value.clone());
                    }
                }
                None => values.push(OldNewValue { property, old: None, new: Some(value.clone()) }),
            }
        });

        self.on_inheritance_ancestor_changed(owner, new_ancestor.as_ref());

        // Raise PropertyChanged events where necessary on this object and
        // inheritance children. The pairs whose values differ stay in the
        // list, in the order they were added, and are raised property by
        // property (`inherited_values_changed`).
        //
        // Deviation (DEVIATIONS.md, Property system): the dictionary of the
        // original is sorted by property ID, so it raises the properties in
        // the order of their IDs; this list is in the order the pairs were
        // found (the nearest old ancestor first, each store by property ID,
        // then the properties only the new ancestors hold). The two orders
        // are the same when all the values come from one store.
        values.retain(|v| {
            crate::perf_count!(InheritedValuesCompared);
            let same = match (&v.old, &v.new) {
                (Some(a), Some(b)) => std::ptr::addr_eq(Rc::as_ptr(a), Rc::as_ptr(b)),
                _ => false,
            };
            if !same {
                crate::perf_count!(InheritedValuesDiffering);
            }
            !same
        });
        if !values.is_empty() {
            self.inherited_values_changed(owner, &values);
        }
        values.clear();

        // Give the list, now empty, back to the pool.
        let _ = OLD_NEW_VALUES_POOL.try_with(|pool| {
            let mut pool = pool.borrow_mut();
            if pool.len() < MAX_OLD_NEW_VALUES_POOL_SIZE {
                pool.push(values);
            }
        });
    }

    /// The next ancestor up the chain from `this_object`'s store, skipping the
    /// self-marker.
    fn parent_ancestor_of(&self, this_object: &Ref<FerroObject>) -> Option<Ref<FerroObject>> {
        match self.inheritance_ancestor() {
            Some(a) if a.ptr_eq(this_object) => {
                // This store is its own marker; continue from the owner's parent.
                this_object.inheritance_parent().and_then(|p| Self::ancestor_for(&p))
            }
            other => other,
        }
    }

    pub fn on_binding_value_changed(&self, owner: &FerroObject, entry: &Rc<dyn IValueEntry>, priority: BindingPriority) {
        debug_assert!(priority != BindingPriority::LocalValue);
        let property = entry.property();
        match self.get_effective_value(property) {
            Some(existing) => {
                if priority <= existing.base_priority() {
                    self.reevaluate_effective_value(owner, property, Some(existing), Some(entry), false);
                }
            }
            None => self.add_effective_value_and_raise(owner, property, entry, priority),
        }
    }

    // Inlined into the activation of a style instance, the path of every class or pseudo-class
    // change (pinned: thin LTO stopped inlining it after unrelated changes of the store).
    #[inline]
    pub fn on_frame_activation_changed(&self, owner: &FerroObject, frame: &Rc<dyn ValueFrame>) {
        match frame.base().entry_count() {
            0 => {}
            1 => {
                let property = frame.base().get_entry(0).property();
                let current = self.get_effective_value(property);
                self.reevaluate_effective_value(owner, property, current, None, false);
            }
            _ => self.reevaluate_effective_values(owner, None),
        }
    }

    /// Called when the nearest ancestor holding inherited values changes.
    /// `ancestor` is the new ancestor for the owner's children when the owner
    /// holds no inherited values itself.
    pub fn on_inheritance_ancestor_changed(&self, owner: &FerroObject, ancestor: Option<&Ref<FerroObject>>) {
        crate::perf_count!(InheritanceAncestorWalkVisits);
        let is_self = ancestor.is_some_and(|a| {
            let a: &FerroObject = a;
            std::ptr::eq(a, owner)
        });
        if !is_self {
            self.inheritance_ancestor.set(ancestor.map(Ref::downgrade));
            self.inherited_lookups.borrow_mut().clear();
            if self.inherited_value_count.get() > 0 {
                return;
            }
        }
        owner.for_each_inheritance_child(|child| {
            child.values().on_inheritance_ancestor_changed(child, ancestor);
        });
    }

    pub fn on_inherited_effective_value_changed(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        old_value: &dyn Any,
        new_value: &dyn Any,
    ) {
        debug_assert!(property.inherits());
        owner.for_each_inheritance_child(|child| {
            child.values().on_ancestor_inherited_value_changed(child, property, old_value, new_value);
        });
    }

    pub fn on_local_value_binding_completed(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        observer: &dyn IDisposable,
    ) {
        let removed = self.local_bindings.get().is_some_and(|local| {
            let mut bindings = local.bindings.borrow_mut();
            match bindings.iter().position(|(id, _)| *id == property.id()) {
                Some(index) if std::ptr::addr_eq(Rc::as_ptr(&bindings[index].1), std::ptr::from_ref(observer)) => {
                    bindings.remove(index);
                    local.expressions.borrow_mut().retain(|(id, _)| *id != property.id());
                    true
                }
                _ => false,
            }
        });
        if removed {
            self.clear_value(owner, property);
        }
    }

    fn on_ancestor_inherited_value_changed(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        old_value: &dyn Any,
        new_value: &dyn Any,
    ) {
        crate::perf_count!(InheritedEffectiveValueWalkVisits);
        // If the inherited value is set locally, propagation stops here.
        if self.is_set(property) {
            return;
        }
        let notifying = property.notifying();
        if let Some(notifying) = notifying {
            notifying(owner, true);
        }
        if notifying.is_some() || owner.hears_inherited(property) {
            owner.raise_inherited_property_changed(property, old_value, new_value, BindingPriority::Inherited);
        }
        owner.for_each_inheritance_child(|child| {
            child.values().on_ancestor_inherited_value_changed(child, property, old_value, new_value);
        });
        if let Some(notifying) = notifying {
            notifying(owner, false);
        }
    }

    pub fn on_value_entry_removed(&self, owner: &FerroObject, frame: &Rc<dyn ValueFrame>, property: &'static FerroProperty) {
        if frame.base().entry_count() == 0 {
            let mut frames = self.frames.borrow_mut();
            if let Some(index) = frames.iter().position(|f| frame_ptr_eq(f, frame)) {
                frames.remove(index);
                self.frame_generation.set(self.frame_generation.get().wrapping_add(1));
            }
        }
        if let Some(existing) = self.get_effective_value(property) {
            if frame.base().priority() <= existing.priority() {
                self.reevaluate_effective_value(owner, property, Some(existing), None, false);
            }
        }
    }

    pub fn remove_frame(&self, owner: &FerroObject, frame: &Rc<dyn ValueFrame>) -> bool {
        let removed = {
            let mut frames = self.frames.borrow_mut();
            frames.iter().position(|f| frame_ptr_eq(f, frame)).map(|i| frames.remove(i))
        };
        match removed {
            Some(frame) => {
                frame.dispose();
                self.frame_generation.set(self.frame_generation.get().wrapping_add(1));
                self.reevaluate_effective_values(owner, None);
                true
            }
            None => false,
        }
    }

    /// Removes all style/theme frames of the given type (immediate value
    /// frames are kept).
    pub fn remove_frames(&self, owner: &FerroObject, type_: FrameType) {
        self.remove_frames_where(owner, |frame| {
            !frame.as_any().is::<ImmediateValueFrame>() && frame.base().frame_priority().is_type(type_)
        });
    }

    /// Removes all frames matching `predicate`.
    pub fn remove_frames_where(&self, owner: &FerroObject, predicate: impl Fn(&Rc<dyn ValueFrame>) -> bool) {
        let removed: Vec<Rc<dyn ValueFrame>> = {
            let mut frames = self.frames.borrow_mut();
            let mut removed = Vec::new();
            let mut i = frames.len();
            while i > 0 {
                i -= 1;
                if predicate(&frames[i]) {
                    removed.push(frames.remove(i));
                }
            }
            removed
        };
        if !removed.is_empty() {
            for frame in &removed {
                frame.dispose();
            }
            self.frame_generation.set(self.frame_generation.get().wrapping_add(1));
            self.reevaluate_effective_values(owner, None);
        }
    }

    /// The priority the property's effective value currently has.
    pub fn get_priority(&self, property: &FerroProperty) -> BindingPriority {
        match self.get_effective_value(property) {
            Some(v) => v.priority(),
            None if property.inherits() && self.try_get_inherited_value(property).is_some() => {
                BindingPriority::Inherited
            }
            None => BindingPriority::Unset,
        }
    }

    fn insert_frame(&self, owner: &FerroObject, frame: Rc<dyn ValueFrame>) -> usize {
        debug_assert!(!self.frames.borrow().iter().any(|f| frame_ptr_eq(f, &frame)));
        let index = self.binary_search_frame(frame.base().frame_priority());
        frame.base().set_owner(Some(owner.to_weak()));
        self.frames.borrow_mut().insert(index, frame);
        self.frame_generation.set(self.frame_generation.get().wrapping_add(1));
        if self.styling.get() > 0 {
            self.reevaluation_pending.set(true);
        }
        index
    }

    fn get_or_create_immediate_value_frame(
        &self,
        owner: &FerroObject,
        property: &FerroProperty,
        priority: BindingPriority,
    ) -> Rc<ImmediateValueFrame> {
        debug_assert!(priority != BindingPriority::LocalValue);
        let index = self.binary_search_frame(FramePriority::new(priority, FrameType::Style));
        if index > 0 {
            let frames = self.frames.borrow();
            let candidate = &frames[index - 1];
            if candidate.base().priority() == priority && !candidate.base().contains(property) {
                let any: Rc<dyn std::any::Any> = candidate.clone();
                if let Ok(frame) = any.downcast::<ImmediateValueFrame>() {
                    return frame;
                }
            }
        }
        let result = ImmediateValueFrame::new(priority);
        self.insert_frame(owner, result.clone());
        result
    }

    fn get_or_add_effective_value(&self, owner: &FerroObject, property: &'static FerroProperty) -> EffectiveValueRef {
        match self.get_effective_value(property) {
            Some(existing) => existing,
            None => self.create_and_add_effective_value(owner, property),
        }
    }

    // The construction route preserves the property's Rust type. Only a miss
    // needs this dispatch; lookup and insertion are the same for every type.
    fn create_and_add_effective_value(&self, owner: &FerroObject, property: &'static FerroProperty) -> EffectiveValueRef {
        let value = property.styled_codec().create_effective_value(owner);
        self.add_effective_value(owner, property, value.clone());
        value
    }

    /// The generation of the effective values of the store.
    #[inline]
    pub(crate) fn value_generation(&self) -> u32 {
        self.value_generation.get()
    }

    /// Records a change of an effective value of the store.
    #[inline]
    pub(crate) fn advance_value_generation(&self) {
        self.value_generation.set(self.value_generation.get().wrapping_add(1).max(1));
    }

    fn add_effective_value(&self, owner: &FerroObject, property: &FerroProperty, value: EffectiveValueRef) {
        self.advance_value_generation();
        {
            let mut values = self.effective_values.borrow_mut();
            if values.capacity() == 0 {
                // A control holds several values once styled: room for them in one allocation
                // instead of growing through four.
                values.reserve_exact(8);
            }
            let index = values.partition_point(|(id, _)| *id < property.id());
            debug_assert!(values.get(index).is_none_or(|(id, _)| *id != property.id()));
            values.insert(index, (property.id(), value));
        }
        if property.inherits() {
            property.add_holder();
            inheritance_generation::advance();
            let count = self.inherited_value_count.get();
            self.inherited_value_count.set(count + 1);
            if count == 0 {
                self.on_inheritance_ancestor_changed(owner, Some(&owner.to_ref()));
            }
        }
    }

    fn add_effective_value_and_raise(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        entry: &Rc<dyn IValueEntry>,
        priority: BindingPriority,
    ) {
        debug_assert!(priority < BindingPriority::Inherited);
        let effective = self.create_and_add_effective_value(owner, property);
        effective.set_and_raise(owner, entry, priority);
    }

    fn remove_effective_value(&self, owner: &FerroObject, property: &FerroProperty) -> bool {
        self.advance_value_generation();
        let removed = {
            let mut values = self.effective_values.borrow_mut();
            Self::find(&values, property.id()).map(|index| values.remove(index))
        };
        if removed.is_none() {
            return false;
        }
        if property.inherits() {
            property.remove_holder();
            inheritance_generation::advance();
            let count = self.inherited_value_count.get() - 1;
            self.inherited_value_count.set(count);
            if count == 0 {
                let ancestor = owner.inheritance_parent().and_then(|p| Self::ancestor_for(&p));
                // Detach the self-marker first so the notification is not
                // mistaken for "the owner is the ancestor".
                self.inheritance_ancestor.set(ancestor.as_ref().map(Ref::downgrade));
                inheritance_generation::advance();
                owner.for_each_inheritance_child(|child| {
                    child.values().on_inheritance_ancestor_changed(child, ancestor.as_ref());
                });
            }
        }
        true
    }

    /// Raises the changes of the inherited `values` that differ after a change of the
    /// inheritance parent, property by property: the change of one property on the object and
    /// on its inheritance children comes before the change of the next property on any of them
    /// (upstream: `SetInheritanceParent` calls `InheritedValueChanged` once for each property,
    /// and each call walks the subtree).
    ///
    /// Raising is all that walk does where no property notifies its change. One walk for all
    /// the properties first looks for something that hears one of them
    /// (`inherited_values_heard`); where nothing does, the changes have nobody to reach and that
    /// walk was the only one. Where something does, or a property notifies its change, the walks
    /// of the properties follow one by one in the upstream order: a handler of a change may
    /// change the tree or the values the later walks go through.
    fn inherited_values_changed(&self, owner: &FerroObject, values: &[OldNewValue]) {
        if values.len() == 1 || values.len() > u64::BITS as usize {
            for v in values {
                self.inherited_value_changed(owner, v.property, v.old.as_deref(), v.new.as_deref());
            }
            return;
        }
        // Compute in a single subtree walk which non-notifying inherited properties are actually
        // heard by at least one reachable node, skipping whole-subtree walks for unheard properties.
        let mut notify_mask = 0u64;
        let mut probe_mask = 0u64;
        for (i, v) in values.iter().enumerate() {
            if v.property.notifying().is_some() {
                notify_mask |= 1u64 << i;
            } else {
                probe_mask |= 1u64 << i;
            }
        }
        let mut heard_mask = notify_mask;
        if probe_mask != 0 {
            let mut found = 0u64;
            self.inherited_values_heard_mask(owner, values, probe_mask, &mut found);
            heard_mask |= found;
        }
        if heard_mask == 0 {
            return;
        }
        for (i, v) in values.iter().enumerate() {
            if (heard_mask & (1u64 << i)) != 0 {
                self.inherited_value_changed(owner, v.property, v.old.as_deref(), v.new.as_deref());
            }
        }
    }

    /// Walks the inheritance subtree once, setting a bit in `found` for every property in `active`
    /// heard by a reachable descendant. Once a property is found (or locally set), its bit is
    /// cleared from `active` so deeper nodes stop testing it; when `active == 0` the walk stops.
    fn inherited_values_heard_mask(
        &self,
        owner: &FerroObject,
        values: &[OldNewValue],
        mut active: u64,
        found: &mut u64,
    ) {
        let mut remaining = active & !*found;
        while remaining != 0 {
            let index = remaining.trailing_zeros() as usize;
            let bit = 1u64 << index;
            remaining &= remaining - 1;
            crate::perf_count!(InheritedValueWalkVisits);
            let property = values[index].property;
            if self.is_set(property) {
                active &= !bit;
            } else if owner.hears_inherited(property) {
                *found |= bit;
                active &= !bit;
            }
        }
        active &= !*found;
        if active == 0 {
            return;
        }
        owner.for_each_inheritance_child(|child| {
            let sub_active = active & !*found;
            if sub_active != 0 {
                child.values().inherited_values_heard_mask(child, values, sub_active, found);
            }
        });
    }

    fn inherited_value_changed(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        old_value: Option<&dyn EffectiveValueDyn>,
        new_value: Option<&dyn EffectiveValueDyn>,
    ) {
        debug_assert!(old_value.is_some() || new_value.is_some());
        crate::perf_count!(InheritedValueWalkVisits);

        // If the value is set locally, propagation ends here.
        if self.is_set(property) {
            return;
        }

        let notifying = property.notifying();
        if let Some(notifying) = notifying {
            notifying(owner, true);
        }

        // Raise PropertyChanged on this object if necessary: where something there can hear it
        // (section 9.101 of desktop-performance.md).
        if notifying.is_some() || owner.hears_inherited(property) {
            let raiser = old_value.or(new_value).expect("one of the values is set");
            raiser.raise_inherited_value_changed(property, owner, old_value, new_value);
        }

        owner.for_each_inheritance_child(|child| {
            child.values().inherited_value_changed(child, property, old_value, new_value)
        });

        if let Some(notifying) = notifying {
            notifying(owner, false);
        }
    }

    fn reevaluate_effective_value(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        mut current: Option<EffectiveValueRef>,
        changed_value_entry: Option<&Rc<dyn IValueEntry>>,
        ignore_local_value: bool,
    ) {
        self.is_evaluating.set(self.is_evaluating.get() + 1);
        let _guard = EvaluatingGuard(&self.is_evaluating);

        'restart: loop {
            // Don't reevaluate if a styling pass is in effect, reevaluation
            // will be done when it has finished.
            if self.styling.get() > 0 {
                // The pending pass does not know this was a clear: a property that opted out of
                // coercion on reevaluation records it on the value now. Every other value is left
                // to the pass, as before the option existed.
                if ignore_local_value {
                    if let Some(current) = current.as_ref().filter(|current| current.clears_coercion_on_clear()) {
                        record_deferred_clear(&**current, changed_value_entry.is_some());
                    }
                }
                self.reevaluation_pending.set(true);
                return;
            }

            let generation = self.frame_generation.get();

            // Notify the existing effective value that reevaluation is starting.
            crate::perf_count!(SingleValueReevaluations);
            if let Some(current) = &current {
                current.begin_reevaluation(ignore_local_value, changed_value_entry.is_some());
            }

            // Iterate the frames to get the effective value.
            let mut index = self.frames.borrow().len();
            while index > 0 {
                index -= 1;
                let frame = self.frame_at(index);
                let priority = frame.base().priority();

                // Exit early if the current effective value has higher priority
                // than this frame.
                if let Some(current) = &current {
                    if current.priority() < priority && current.base_priority() < priority {
                        break;
                    }
                }

                // Try to get an entry from the frame for the property.
                let (entry, active_changed) = frame.try_get_entry_if_active(property);

                // If the active state of the frame has changed since the last
                // read, and the frame holds multiple values then we need to
                // re-evaluate the effective values of all properties.
                if active_changed && frame.base().entry_count() > 1 {
                    self.reevaluate_effective_values(owner, changed_value_entry);
                    return;
                }

                // If the frame has an entry for this property with a higher
                // priority than the current effective value (and that entry has
                // a value), then we have a new value for the property. The
                // check for `has_value` must be evaluated last as it can cause
                // bindings to be subscribed.
                if let Some(entry) = entry {
                    if Self::has_higher_priority(&entry, priority, current.as_deref(), changed_value_entry)
                        && entry.has_value()
                    {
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

                if generation != self.frame_generation.get() {
                    continue 'restart;
                }
            }

            if let Some(current) = &current {
                current.finish_reevaluation(owner);

                if current.can_remove() {
                    if current.base_priority() == BindingPriority::Unset {
                        self.remove_effective_value(owner, property);
                        current.dispose_and_raise_unset(owner);
                    } else {
                        current.remove_animation(owner);
                    }
                }

                current.unsubscribe_if_necessary();
            }
            return;
        }
    }

    fn reevaluate_effective_values(&self, owner: &FerroObject, changed_value_entry: Option<&Rc<dyn IValueEntry>>) {
        self.is_evaluating.set(self.is_evaluating.get() + 1);
        let _guard = EvaluatingGuard(&self.is_evaluating);

        'restart: loop {
            // Don't reevaluate if a styling pass is in effect, reevaluation
            // will be done when it has finished.
            if self.styling.get() > 0 {
                self.reevaluation_pending.set(true);
                return;
            }

            let generation = self.frame_generation.get();

            crate::perf_count!(FullValueReevaluations);

            // Notify the existing effective values that reevaluation is
            // starting. They are visited in place, as the original indexes
            // its list: `begin_reevaluation` only resets the priorities the
            // value records and calls nothing that could reach the store, so
            // no copy of the list is needed for the visit.
            for (_, value) in self.effective_values.borrow().iter() {
                crate::perf_count!(ReevaluatedEffectiveValues);
                value.begin_reevaluation(false, changed_value_entry.is_some());
            }

            // Iterate the frames, setting and creating effective values.
            let mut index = self.frames.borrow().len();
            while index > 0 {
                index -= 1;
                let frame = self.frame_at(index);
                if !frame.is_active() {
                    continue;
                }

                let priority = frame.base().priority();
                let count = frame.base().entry_count();

                for j in 0..count {
                    if j >= frame.base().entry_count() {
                        break;
                    }
                    let entry = frame.base().get_entry(j);
                    crate::perf_count!(ReevaluatedFrameEntries);
                    let property = entry.property();
                    let effective = self.get_effective_value(property);

                    if !Self::has_higher_priority(&entry, priority, effective.as_deref(), changed_value_entry) {
                        continue;
                    }
                    if !entry.has_value() {
                        continue;
                    }

                    match effective {
                        Some(effective) => effective.set_and_raise(owner, &entry, priority),
                        None => {
                            self.add_effective_value_and_raise(owner, property, &entry, priority);
                        }
                    }

                    if generation != self.frame_generation.get() {
                        continue 'restart;
                    }
                }
            }

            // Remove all effective values that are still unset.
            let mut values = REEVALUATION_LISTS.with(|lists| lists.borrow_mut().pop()).unwrap_or_default();
            values.extend(self.effective_values.borrow().iter().map(|(_, v)| v.clone()));
            for value in values.iter().rev() {
                let property = value.property();
                value.finish_reevaluation(owner);
                if value.can_remove() {
                    if value.base_priority() == BindingPriority::Unset {
                        self.remove_effective_value(owner, property);
                        value.dispose_and_raise_unset(owner);
                    } else {
                        value.remove_animation(owner);
                    }
                }
                value.unsubscribe_if_necessary();
            }
            values.clear();
            if values.capacity() <= 64 {
                REEVALUATION_LISTS.with(|lists| lists.borrow_mut().push(values));
            }
            return;
        }
    }

    fn has_higher_priority(
        entry: &Rc<dyn IValueEntry>,
        entry_priority: BindingPriority,
        current: Option<&dyn EffectiveValueDyn>,
        changed_value_entry: Option<&Rc<dyn IValueEntry>>,
    ) -> bool {
        // Set the value if: there is no current effective value; or
        let Some(current) = current else { return true };

        // The value's priority is higher than the current effective value's
        // priority; or
        if entry_priority < current.priority() && entry_priority < current.base_priority() {
            return true;
        }

        // - The value's priority is equal to the current effective value's priority
        // - But the effective value was set via SetCurrentValue
        // - As long as the SetCurrentValue wasn't overriding the value from the
        //   value entry under consideration
        // - Or if it was, the value entry under consideration has changed; or
        if entry_priority == current.priority()
            && current.is_overriden_current_value()
            && Self::overrides_current_value(entry, current, changed_value_entry)
        {
            return true;
        }

        // The value is a non-animation value and its priority is higher than
        // the current effective value's base priority.
        entry_priority > BindingPriority::Animation && entry_priority < current.base_priority()
    }

    /// Whether `entry` replaces a value set by `set_current_value`: it is not the entry the
    /// current value overrode, or that entry has changed.
    // Out of line: a current value is rare, and the release of the entry it holds made
    // `has_higher_priority` too large to be inlined into the loops of the reevaluation in the
    // fat-LTO dist build, a call more for every entry (styling_subsystem::SetterApply).
    #[cold]
    #[inline(never)]
    fn overrides_current_value(
        entry: &Rc<dyn IValueEntry>,
        current: &dyn EffectiveValueDyn,
        changed_value_entry: Option<&Rc<dyn IValueEntry>>,
    ) -> bool {
        let is_current_entry = current.value_entry().is_some_and(|e| entry_ptr_eq(&e, entry));
        let is_changed_entry = changed_value_entry.is_some_and(|e| entry_ptr_eq(e, entry));
        !is_current_entry || is_changed_entry
    }

    #[inline]
    fn find(values: &[(u32, EffectiveValueRef)], id: u32) -> Option<usize> {
        // Objects typically hold a handful of values: a linear scan over the
        // sorted IDs beats a binary search at these sizes.
        if values.len() <= 8 {
            values.iter().position(|(i, _)| *i == id)
        } else {
            values.binary_search_by_key(&id, |(i, _)| *i).ok()
        }
    }

    #[inline]
    pub fn get_effective_value(&self, property: &FerroProperty) -> Option<EffectiveValueRef> {
        let values = self.effective_values.borrow();
        Self::find(&values, property.id()).map(|index| values[index].1.clone())
    }

    /// The diagnostic of the store: its effective values of local value
    /// priority as one frame, followed by a diagnostic of each frame.
    pub fn get_store_diagnostic(&self) -> ValueStoreDiagnostic {
        let mut frames: Vec<Rc<dyn IValueFrameDiagnostic>> = Vec::new();

        let effective_values: Vec<EffectiveValueRef> =
            self.effective_values.borrow().iter().map(|(_, value)| value.clone()).collect();
        let mut effective_local_values = Vec::with_capacity(effective_values.len());
        for effective_value in effective_values {
            if effective_value.priority() == BindingPriority::LocalValue {
                effective_local_values
                    .push(ValueEntryDiagnostic::new(effective_value.property(), Some(effective_value.boxed_value())));
            }
        }

        if !effective_local_values.is_empty() {
            frames.push(Rc::new(LocalValueFrameDiagnostic::new(effective_local_values)));
        }

        for frame in self.frames() {
            match StyleValueFrameDiagnostic::new(&frame) {
                Some(style_frame) => frames.push(Rc::new(style_frame)),
                None => frames.push(Rc::new(ValueFrameDiagnostic::new(frame))),
            }
        }

        ValueStoreDiagnostic::new(frames)
    }

    fn set_local_value_binding(&self, property: &FerroProperty, binding: Rc<dyn IDisposable>) {
        #[cfg(all(debug_assertions, feature = "hot-reload"))]
        self.record_local_write(property);
        // The slot is being taken over: a binding expression that held it is
        // no longer the property's local value binding.
        let local = self.local_bindings();
        local.expressions.borrow_mut().retain(|(id, _)| *id != property.id());
        let mut bindings = local.bindings.borrow_mut();
        match bindings.iter_mut().find(|(id, _)| *id == property.id()) {
            Some(slot) => slot.1 = binding,
            None => bindings.push((property.id(), binding)),
        }
    }

    fn dispose_existing_local_value_binding(&self, property: &FerroProperty) {
        let existing = self.local_bindings.get().and_then(|local| {
            local.bindings.borrow().iter().find(|(id, _)| *id == property.id()).map(|(_, b)| b.clone())
        });
        if let Some(existing) = existing {
            existing.dispose();
        }
    }

    fn binary_search_frame(&self, priority: FramePriority) -> usize {
        // Insertion point: after all frames with a priority value greater than
        // or equal to `priority` (the list runs from lowest to highest
        // precedence, i.e. descending priority value).
        self.frames.borrow().partition_point(|f| priority <= f.base().frame_priority())
    }
}

struct EvaluatingGuard<'a>(&'a Cell<u32>);

/// A store dropped with effective values of inheriting properties no longer holds them
/// (`FerroProperty::holders`).
/// Records a clear of a value of a property that opted out of coercion on reevaluation, while a
/// styling pass defers its reevaluation.
#[cold]
#[inline(never)]
fn record_deferred_clear(current: &dyn EffectiveValueDyn, changed_value_entry: bool) {
    current.begin_reevaluation(true, changed_value_entry);
}

impl Drop for ValueStore {
    fn drop(&mut self) {
        for (_, value) in self.effective_values.get_mut().iter() {
            let property = value.property();
            if property.inherits() {
                property.remove_holder();
            }
        }
    }
}

struct LocalBindingInitializationGuard;

impl Drop for LocalBindingInitializationGuard {
    fn drop(&mut self) {
        let popped = INITIALIZING_LOCAL_EXPRESSIONS.with(|stack| stack.borrow_mut().pop());
        debug_assert!(popped.is_some());
    }
}

impl Drop for EvaluatingGuard<'_> {
    fn drop(&mut self) {
        self.0.set(self.0.get() - 1);
    }
}

#[cfg(test)]
#[path = "value_store_default_coercion_tests.rs"]
mod default_coercion_tests;

/// The generation of the inheritance, one for the process: it changes whenever the object that holds
/// the inherited value an object reads can change (an inheriting property's effective value added
/// to or removed from a store, an inheritance parent or ancestor changed). A store keeps the
/// results of its inherited lookups while the generation stays the same; a change of an inherited
/// value itself does not change the generation, because a lookup keeps the effective value, which
/// holds the current value.
mod inheritance_generation {
    use std::sync::atomic::{AtomicU64, Ordering};

    // One for the process, not one a thread: every read of an inherited value compares it, and a
    // load of a static costs less than the address of a thread-local value
    // (docs/porting/desktop-performance.md, section 9.28). A change on one thread makes the
    // stores of every thread look their inherited values up once more.
    static GENERATION: AtomicU64 = AtomicU64::new(1);

    #[inline]
    pub(super) fn current() -> u64 {
        GENERATION.load(Ordering::Relaxed)
    }

    pub(super) fn advance() {
        GENERATION.fetch_add(1, Ordering::Relaxed);
    }
}
