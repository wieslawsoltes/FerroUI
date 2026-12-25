use crate::data::{BindingError, BindingNotification, BindingValue, BindingValueType};
use crate::ferro_object::PropertyListener;
use crate::ferro_property::{value_equals, BoxedPayloadSlot};
use crate::reactive::{IDisposable, IObservable, IObserver, ObservableError, Subscription};
use crate::utilities::OptionCell;
use crate::{
    BoxedValue, DirectPropertyBase, FerroObject, FerroProperty, FerroPropertyChangedEventArgs, PropertyValue, StyledProperty, StyledValue, WeakRef,
};
use ferroui_system::cell::RefCell;
use std::cell::Cell;
use std::rc::{Rc, Weak};

/// The source keeps its observer weakly. The value store holds the observer
/// for the binding lifetime, and its subscription guard detaches on drop.
pub(super) struct LocalBindingState {
    // Release the source while the remaining observer fields are still alive.
    subscription: RefCell<Option<Subscription>>,
    pub(super) owner: WeakRef<FerroObject>,
    has_data_validation: bool,
    stopped: Cell<bool>,
}

pub(super) enum ClearValidation {
    BeforeRemoval,
    AfterRemoval,
    Keep,
}

impl LocalBindingState {
    pub(super) fn new(owner: &FerroObject, has_data_validation: bool) -> Self {
        Self { subscription: RefCell::new(None), owner: owner.to_weak(), has_data_validation, stopped: Cell::new(false) }
    }

    pub(super) fn started(&self, subscription: Rc<dyn IDisposable>) {
        let subscription = Subscription::new(subscription);
        if !self.is_stopped() {
            self.subscription.replace(Some(subscription));
        }
    }

    pub(super) fn is_stopped(&self) -> bool {
        self.stopped.get()
    }

    pub(super) fn stop(&self, property: &'static FerroProperty, this: &dyn IDisposable, clear: ClearValidation) {
        let was_stopped = self.stopped.replace(true);
        drop(self.subscription.take());
        if !was_stopped {
            self.complete_core(property, this, clear);
        }
    }

    pub(super) fn validate(
        &self,
        owner: &FerroObject,
        property: &'static FerroProperty,
        kind: BindingValueType,
        error: Option<BindingError>,
    ) {
        if self.has_data_validation && !self.is_stopped() {
            owner.on_update_data_validation(property, kind, error);
        }
    }

    pub(super) fn completed(&self, property: &'static FerroProperty, this: &dyn IDisposable, clear: ClearValidation) {
        if !self.stopped.replace(true) {
            self.complete_core(property, this, clear);
        }
    }

    fn complete_core(&self, property: &'static FerroProperty, this: &dyn IDisposable, clear: ClearValidation) {
        let Some(owner) = self.owner.upgrade() else { return };
        if self.has_data_validation && matches!(clear, ClearValidation::BeforeRemoval) {
            owner.on_update_data_validation(property, BindingValueType::UNSET_VALUE, None);
        }
        owner.values().on_local_value_binding_completed(&owner, property, this);
        if self.has_data_validation && matches!(clear, ClearValidation::AfterRemoval) {
            owner.on_update_data_validation(property, BindingValueType::UNSET_VALUE, None);
        }
    }
}

/// Observes a binding source and writes its values to a styled property with
/// local value priority.
pub(crate) struct LocalValueBindingObserver<T: StyledValue> {
    state: LocalBindingState,
    property: &'static StyledProperty<T>,
    default_value: RefCell<Option<T>>,
}

impl<T: StyledValue> LocalValueBindingObserver<T> {
    pub fn new(owner: &FerroObject, property: &'static StyledProperty<T>) -> Rc<Self> {
        let has_data_validation = property.stored().get_metadata_for(owner).enable_data_validation().unwrap_or(false);
        Rc::new(Self {
            state: LocalBindingState::new(owner, has_data_validation),
            property,
            default_value: RefCell::new(None),
        })
    }

    pub(crate) fn start_typed(self: &Rc<Self>, source: Rc<dyn IObservable<T>>) {
        self.state.started(source.subscribe(Rc::new(Typed(Rc::downgrade(self)))));
    }

    pub(crate) fn start_value(self: &Rc<Self>, source: Rc<dyn IObservable<BindingValue<T>>>) {
        self.state.started(source.subscribe(Rc::new(Value(Rc::downgrade(self)))));
    }

    fn completed(&self) {
        self.state.completed(self.property, self, ClearValidation::BeforeRemoval);
    }

    fn next(&self, mut value: T) {
        if self.state.is_stopped() { return; }
        let Some(owner) = self.state.owner.upgrade() else { return };
        if !self.property.is_valid(&value) {
            value = self.property.binding_default(&owner, &self.default_value);
        }
        owner.values().set_local_value(&owner, self.property, value);
        self.state.validate(&owner, self.property, BindingValueType::VALUE, None);
    }

    fn next_value(&self, value: BindingValue<T>) {
        let kind = value.value_type();
        if self.state.is_stopped() || kind == BindingValueType::DO_NOTHING {
            return;
        }
        let Some(owner) = self.state.owner.upgrade() else { return };
        let (value, error) = value.into_value_and_error();
        let value = match value {
            Some(v) if self.property.is_valid(&v) => Some(v),
            None if kind == BindingValueType::DATA_VALIDATION_ERROR => None,
            _ => Some(self.property.binding_default(&owner, &self.default_value)),
        };
        if let Some(v) = value {
            owner.values().set_local_value(&owner, self.property, v);
        }
        self.state.validate(&owner, self.property, kind, error);
    }
}

impl<T: StyledValue> IDisposable for LocalValueBindingObserver<T> {
    fn dispose(&self) {
        self.state.stop(self.property, self, ClearValidation::BeforeRemoval);
    }
}

struct Typed<T: StyledValue>(Weak<LocalValueBindingObserver<T>>);
impl<T: StyledValue> IObserver<T> for Typed<T> {
    fn on_next(&self, value: T) {
        if let Some(observer) = self.0.upgrade() {
            observer.next(value)
        }
    }
    fn on_error(&self, _error: ObservableError) {
        if let Some(observer) = self.0.upgrade() {
            observer.completed()
        }
    }
    fn on_completed(&self) {
        if let Some(observer) = self.0.upgrade() {
            observer.completed()
        }
    }
}

struct Value<T: StyledValue>(Weak<LocalValueBindingObserver<T>>);
impl<T: StyledValue> IObserver<BindingValue<T>> for Value<T> {
    fn on_next(&self, value: BindingValue<T>) {
        if let Some(observer) = self.0.upgrade() {
            observer.next_value(value)
        }
    }
    fn on_error(&self, _error: ObservableError) {
        if let Some(observer) = self.0.upgrade() {
            observer.completed()
        }
    }
    fn on_completed(&self) {
        if let Some(observer) = self.0.upgrade() {
            observer.completed()
        }
    }
}

/// A local value that follows another property of its object, as one that is bound to an observable of what `read` gives for that property: with the
/// observable, its observer, its handler and its subscription in one, for a property without data validation.
pub(crate) struct OwnPropertyBinding<T: StyledValue> {
    owner: WeakRef<FerroObject>,
    property: &'static StyledProperty<T>,
    source: &'static FerroProperty,
    read: fn(&FerroObject) -> T,
    /// What it gave last. The same value is not given again, whatever the property has now.
    given: OptionCell<T>,
    token: Cell<u64>,
    is_stopped: Cell<bool>,
}

impl<T: StyledValue> OwnPropertyBinding<T> {
    pub fn new(owner: &FerroObject, property: &'static StyledProperty<T>, source: &'static FerroProperty, read: fn(&FerroObject) -> T) -> Rc<Self> {
        Rc::new(Self { owner: owner.to_weak(), property, source, read, given: OptionCell::new(), token: Cell::new(0), is_stopped: Cell::new(false) })
    }

    pub fn start(self: &Rc<Self>, owner: &FerroObject) {
        let value = (self.read)(owner);
        self.given.set(Some(value.clone()));
        let listener: Weak<dyn PropertyListener> = Rc::downgrade(self) as Weak<dyn PropertyListener>;
        self.token.set(owner.add_property_listener(self.source, listener));
        self.give(owner, value);
    }

    fn give(&self, owner: &FerroObject, mut value: T) {
        if self.is_stopped.get() {
            return;
        }
        if !self.property.is_valid(&value) {
            value = self.property.get_default_value_for(owner);
        }
        owner.values().set_local_value(owner, self.property, value);
    }

    fn stop_listening(&self) {
        if let (Some(owner), token @ 1..) = (self.owner.upgrade(), self.token.take()) {
            owner.remove_property_changed_handler(token);
        }
    }
}

impl<T: StyledValue> PropertyListener for OwnPropertyBinding<T> {
    fn told(&self, e: &FerroPropertyChangedEventArgs<'_>) {
        let value = (self.read)(e.sender());
        if self.given.with(|given| given.is_some_and(|given| value_equals(given, &value))) {
            return;
        }
        self.given.set(Some(value.clone()));
        self.give(e.sender(), value);
    }
}

impl<T: StyledValue> IDisposable for OwnPropertyBinding<T> {
    fn dispose(&self) {
        self.stop_listening();
        if !self.is_stopped.replace(true) {
            if let Some(owner) = self.owner.upgrade() {
                owner.values().on_local_value_binding_completed(&owner, self.property, self);
            }
        }
    }
}

impl<T: StyledValue> Drop for OwnPropertyBinding<T> {
    fn drop(&mut self) {
        self.stop_listening();
    }
}

/// Observes a binding source and writes its values to a direct property.
pub(crate) struct DirectBindingObserver<T: PropertyValue> {
    state: LocalBindingState,
    property: &'static DirectPropertyBase<T>,
}

impl<T: PropertyValue> DirectBindingObserver<T> {
    pub fn new(owner: &FerroObject, property: &'static DirectPropertyBase<T>) -> Rc<Self> {
        let has_data_validation = property.as_property().routes().route_enable_data_validation(owner).unwrap_or(false);
        Rc::new(Self { state: LocalBindingState::new(owner, has_data_validation), property })
    }

    pub(crate) fn start_typed(self: &Rc<Self>, source: Rc<dyn IObservable<T>>) {
        self.state.started(source.subscribe(Rc::new(DirectTyped(Rc::downgrade(self)))));
    }

    pub(crate) fn start_value(self: &Rc<Self>, source: Rc<dyn IObservable<BindingValue<T>>>) {
        self.state.started(source.subscribe(Rc::new(DirectValue(Rc::downgrade(self)))));
    }

    fn completed(&self) {
        self.state.completed(self.property.as_property(), self, ClearValidation::AfterRemoval);
    }

    fn next_value(&self, value: BindingValue<T>) {
        if self.state.is_stopped() || value.value_type() == BindingValueType::DO_NOTHING {
            return;
        }
        if let Some(owner) = self.state.owner.upgrade() {
            owner.set_direct_value_unchecked(self.property, value);
        }
    }
}

impl<T: PropertyValue> IDisposable for DirectBindingObserver<T> {
    fn dispose(&self) {
        self.state.stop(self.property.as_property(), self, ClearValidation::AfterRemoval);
    }
}

struct DirectTyped<T: PropertyValue>(Weak<DirectBindingObserver<T>>);
impl<T: PropertyValue> IObserver<T> for DirectTyped<T> {
    fn on_next(&self, value: T) {
        if let Some(observer) = self.0.upgrade() {
            observer.next_value(BindingValue::new(value))
        }
    }
    fn on_error(&self, _error: ObservableError) {
        if let Some(observer) = self.0.upgrade() {
            observer.completed()
        }
    }
    fn on_completed(&self) {
        if let Some(observer) = self.0.upgrade() {
            observer.completed()
        }
    }
}

struct DirectValue<T: PropertyValue>(Weak<DirectBindingObserver<T>>);
impl<T: PropertyValue> IObserver<BindingValue<T>> for DirectValue<T> {
    fn on_next(&self, value: BindingValue<T>) {
        if let Some(observer) = self.0.upgrade() {
            observer.next_value(value)
        }
    }
    fn on_error(&self, _error: ObservableError) {
        if let Some(observer) = self.0.upgrade() {
            observer.completed()
        }
    }
    fn on_completed(&self) {
        if let Some(observer) = self.0.upgrade() {
            observer.completed()
        }
    }
}

/// Observes a binding source of untyped values and writes its values to a
/// direct property.
///
/// The observer is not typed: values stay boxed until the typed write of the
/// direct property, which is the `route_write_direct` of the
/// property. Its other operations do not depend on the value type.
pub(crate) struct DirectBoxedBindingObserver {
    state: LocalBindingState,
    property: &'static FerroProperty,
}

impl DirectBoxedBindingObserver {
    /// `property` is the direct property as registered for the owner.
    pub(crate) fn new(owner: &FerroObject, property: &'static FerroProperty) -> Rc<Self> {
        let has_data_validation = property.routes().route_enable_data_validation(owner).unwrap_or(false);
        Rc::new(Self { state: LocalBindingState::new(owner, has_data_validation), property })
    }

    pub(crate) fn start(self: &Rc<Self>, source: Rc<dyn IObservable<BoxedValue>>) {
        self.state.started(source.subscribe(Rc::new(DirectBoxed(Rc::downgrade(self)))));
    }

    /// `disposing` is true when the binding is disposed, false when its
    /// source completes or fails.
    fn completed(&self, disposing: bool) {
        // Untyped direct bindings clear validation only on explicit disposal.
        let clear = if disposing { ClearValidation::AfterRemoval } else { ClearValidation::Keep };
        self.state.completed(self.property, self, clear);
    }

    /// Interprets an untyped value: a value of the property's value type, the
    /// unset and do-nothing markers, a `BindingValue` of the value type or a
    /// binding notification, in that order. Any other value is a binding
    /// error; there is no implicit conversion.
    fn resolve(&self, value: &BoxedValue) -> BindingValue<BoxedValue> {
        use crate::{DoNothingType, UnsetValueType};
        let property = self.property;
        let any = value.as_any();
        if any.type_id() == property.property_type() {
            BindingValue::new(crate::ferro_property::own_box(property, value, any))
        } else if value.is::<UnsetValueType>() {
            BindingValue::unset()
        } else if value.is::<DoNothingType>() {
            BindingValue::do_nothing()
        } else if let Some(v) = property.routes().route_unpack_binding_value(value.as_any()) {
            v
        } else if let Some(n) = value.downcast_ref::<BindingNotification>() {
            let mut slot = BoxedPayloadSlot::new(property);
            let (kind, error) = n.resolve_binding_value(property, &mut slot);
            BindingValue::from_notification_parts(kind, slot.into_value(), error)
        } else {
            BindingValue::binding_error(BindingError::message("Invalid value type."))
        }
    }

    fn next_value(&self, value: BindingValue<BoxedValue>) {
        if self.state.is_stopped() || value.value_type() == BindingValueType::DO_NOTHING {
            return;
        }
        if let Some(owner) = self.state.owner.upgrade() {
            crate::direct_property::set_binding_value(&owner, self.property, value);
        }
    }
}

impl IDisposable for DirectBoxedBindingObserver {
    fn dispose(&self) {
        self.state.stop(self.property, self, ClearValidation::AfterRemoval);
    }
}

struct DirectBoxed(Weak<DirectBoxedBindingObserver>);
impl IObserver<BoxedValue> for DirectBoxed {
    fn on_next(&self, value: BoxedValue) {
        let Some(observer) = self.0.upgrade() else { return };
        let value = observer.resolve(&value);
        observer.next_value(value)
    }
    fn on_error(&self, _error: ObservableError) {
        if let Some(observer) = self.0.upgrade() {
            observer.completed(false)
        }
    }
    fn on_completed(&self) {
        if let Some(observer) = self.0.upgrade() {
            observer.completed(false)
        }
    }
}
