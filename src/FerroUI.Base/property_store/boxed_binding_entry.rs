use super::binding_entry::{invalid_value_error, BindingEntryState};
use super::{IValueEntry, ValueFrame};
#[cfg(feature = "language-binding")]
use crate::language_binding::ask;
use crate::data::{BindingError, BindingValue, BindingValueType};
use crate::media::{Color, IBrush};
use crate::reactive::{IDisposable, IObservable, IObserver, ObservableError};
use crate::styled_property::resolve_boxed_binding_value;
use crate::{BoxedValue, CornerRadius, FerroObject, FerroProperty, Point, Rect, Size, Thickness, Vector};
use std::any::Any;
#[cfg(feature = "language-binding")]
use std::cell::Cell;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// Where an entry gets its values from.
#[cfg(not(feature = "language-binding"))]
pub(crate) type BoxedSource = Rc<dyn IObservable<BoxedValue>>;
/// Where an entry gets its values from; `None`: a binding of another language gives it each value with a call
/// ([`BoxedBindingEntry::give`]).
#[cfg(feature = "language-binding")]
pub(crate) type BoxedSource = Option<Rc<dyn IObservable<BoxedValue>>>;

/// A value entry in a value frame whose value is produced by an observable of
/// untyped values: a binding of a style setter or of markup.
///
/// The entry is not typed: it keeps its value in a box of its own, which holds
/// exactly the property's value type and is never handed out. The operations
/// that name the type (unpacking a typed binding value, validation, the
/// default value, copying the value) are the routes of the property, so the
/// entry and its observer are compiled once instead of once per value type.
/// Delivery, state transitions and the copies made of a value are those of the
/// typed [`BindingEntry`](super::BindingEntry).
pub(crate) struct BoxedBindingEntry {
    // Drop the subscription before any of the objects its callbacks can use.
    state: BindingEntryState,
    this: Weak<BoxedBindingEntry>,
    property: &'static FerroProperty,
    source: BoxedSource,
    /// What the binding of another language is asked for the values by, and told when nobody wants them any more ([`ask`]); 0 for one that gives them
    /// without that.
    #[cfg(feature = "language-binding")]
    number: Cell<i64>,
    value: RefCell<Option<BoxedValue>>,
    default_value: RefCell<Option<BoxedValue>>,
}

impl BoxedBindingEntry {
    /// Creates the entry for `frame`. Panics for a direct property, which has
    /// no value entries.
    pub(crate) fn new(
        target: &FerroObject,
        frame: Weak<dyn ValueFrame>,
        property: &'static FerroProperty,
        source: impl Into<BoxedSource>,
    ) -> Rc<Self> {
        assert!(!property.is_direct(), "direct properties have no value entries");
        let has_data_validation = property.routes().route_enable_data_validation(target) == Some(true);
        Rc::new_cyclic(|this| Self {
            this: this.clone(),
            state: BindingEntryState::new(frame, has_data_validation),
            property,
            source: source.into(),
            #[cfg(feature = "language-binding")]
            number: Cell::new(0),
            value: RefCell::new(None),
            default_value: RefCell::new(None),
        })
    }

    /// Subscribes to the source if not already subscribed, publishing the
    /// values it produces.
    pub(crate) fn start(&self) {
        self.start_core(true)
    }

    #[inline]
    fn start_core(&self, produce_value: bool) {
        if self.state.begin(produce_value) {
            self.subscribe();
        }
    }

    // Active entries only read the phase when the store asks for a value.
    #[inline(never)]
    fn subscribe(&self) {
        #[cfg(not(feature = "language-binding"))]
        let source = &self.source;
        #[cfg(feature = "language-binding")]
        let Some(source) = &self.source else { return self.go_on() };
        // The observer holds the entry weakly (DEVIATIONS.md, Property
        // system): the entry holds its source, and the source its observers.
        let observer = Rc::new(BoxedBindingObserver(self.this.clone()));
        let subscription = source.subscribe(observer);
        self.state.finish(subscription);
    }

    /// The value it was given last is there already, but for one that rested: it is given the one there is by now.
    #[cfg(feature = "language-binding")]
    fn go_on(&self) {
        let number = self.number.get();
        if number != 0 {
            ask(number, true);
        }
        // Whoever was asked may have ended it, or brought a stronger value.
        if !self.state.go_on() && number != 0 {
            ask(number, false);
        }
    }

    /// Has an entry without a source ask for its values by a number from now on: whether they are wanted now. Those below an animation are, which hides
    /// a value that is current all the same.
    #[cfg(feature = "language-binding")]
    pub(crate) fn follow(&self, number: i64) -> bool {
        if self.state.bound_frame().is_some_and(|bound| bound.is_current(self.property)) && self.state.begin(false) {
            self.state.go_on();
        }
        self.number.set(number);
        self.state.publishes()
    }

    /// A copy of `value`, which holds exactly the property's value type, in a
    /// box of the entry's own.
    fn snapshot(&self, value: &BoxedValue) -> BoxedValue {
        self.property.routes().route_box_value(value.as_any()).expect("the value holds the property's value type")
    }

    /// Interprets the value, then validates it: a value that fails validation
    /// becomes a binding error, as in the typed entry.
    fn receive(self: &Rc<Self>, input: &BoxedValue) {
        let mut value = resolve_boxed_binding_value(self.property, input);
        // The entry keeps a snapshot, as the typed entry keeps a clone: never
        // the box it was given, which the source may share and whose value
        // may change. The other boxes of the resolution are copies already.
        if value.has_value() && Rc::ptr_eq(value.value(), input) {
            value = BindingValue::new(self.snapshot(input));
        }
        let value = if value.has_value() && !self.property.accepts(value.value()) {
            BindingValue::binding_error(invalid_value_error(self.property))
        } else {
            value
        };
        self.set_value(value, drop);
    }

    /// Gives an entry without a source its next value, in a box nobody else has: `None` for the default value of the property. The box
    /// that is not used any more comes back, with the value before or with the new one, which is the same.
    #[cfg(feature = "language-binding")]
    pub(crate) fn give(self: &Rc<Self>, value: Option<BoxedValue>) -> Option<BoxedValue> {
        let value = match value {
            Some(value) if self.property.is_valid_value(value.as_any()) => BindingValue::new(value),
            Some(_) => BindingValue::binding_error(invalid_value_error(self.property)),
            None => BindingValue::unset(),
        };
        let mut unused = None;
        self.set_value(value, |value| unused = value);
        unused
    }

    /// Takes the entry and its value away: there are no more.
    #[cfg(feature = "language-binding")]
    pub(crate) fn end(&self) {
        // Who ends it knows that.
        self.number.set(0);
        self.dispose();
        // Whoever has the entry a while longer does not keep the value.
        self.value.take();
    }

    /// Whether the store looks for the value right now.
    #[cfg(feature = "language-binding")]
    pub(crate) fn is_asked(&self) -> bool {
        self.state.is_asked()
    }

    /// The object the entry has values for, as long as its store has the entry.
    #[cfg(feature = "language-binding")]
    pub(crate) fn owner(&self) -> Option<crate::Ref<FerroObject>> {
        Some(self.state.bound_frame()?.owner)
    }

    /// `unused` has the value the entry does not keep: the one before, or the new one where they are the same.
    fn set_value(self: &Rc<Self>, mut value: BindingValue<BoxedValue>, unused: impl FnOnce(Option<BoxedValue>)) {
        if value.value_type() == BindingValueType::DO_NOTHING {
            return;
        }
        let Some(bound) = self.state.bound_frame() else { return };

        if !value.has_value() && value.value_type() != BindingValueType::DATA_VALIDATION_ERROR {
            let default_value = boxed_binding_default(self.property, &bound.owner, &self.default_value);
            value = value.with_value(self.snapshot(&default_value));
        }

        self.state.set_validation(value.value_type(), value.error());

        if value.has_value() {
            let changed = !matches!(&*self.value.borrow(), Some(current) if **current == **value.value());
            if changed {
                // `replace` releases the borrow before the previous value is
                // dropped: dropping a value may run code that reads the property.
                unused(self.value.replace(value.into_option()));
                if self.state.publishes() {
                    bound.publish(self.clone());
                } else {
                    // One that is not asked for its values is given them also while nobody wants the first of them.
                    #[cfg(feature = "language-binding")]
                    if self.source.is_none() && self.number.get() == 0 {
                        bound.publish_unasked(self.property);
                    }
                }
            } else {
                unused(value.into_option());
            }
        }
    }

    fn binding_completed(&self) {
        self.state.completed(self.property);
    }
}

/// The fallback value of an untyped binding: the default value of the property
/// for the type of `owner`. A binding keeps the first fallback it observes for
/// its owner, even if the property's metadata is subsequently overridden (the
/// boxed form of `StyledProperty::binding_default`).
pub(super) fn boxed_binding_default(
    property: &'static FerroProperty,
    owner: &FerroObject,
    cache: &RefCell<Option<BoxedValue>>,
) -> BoxedValue {
    if let Some(value) = &*cache.borrow() {
        return value.clone();
    }
    let value = property.routes().route_get_default_value(owner.get_type());
    *cache.borrow_mut() = Some(value.clone());
    value
}

impl IValueEntry for BoxedBindingEntry {
    fn property(&self) -> &'static FerroProperty {
        self.property
    }

    fn has_value(&self) -> bool {
        self.start_core(false);
        self.value.borrow().is_some()
    }

    fn try_get_value(&self, out: &mut dyn Any) -> bool {
        self.start_core(false);
        match &*self.value.borrow() {
            Some(value) => self.property.routes().route_copy_value(value.as_any(), out),
            None => false,
        }
    }

    fn get_value_boxed(&self) -> Option<BoxedValue> {
        self.start_core(false);
        self.value.borrow().as_ref().map(|value| self.snapshot(value))
    }

    fn get_data_validation_state(&self) -> Option<(BindingValueType, Option<BindingError>)> {
        self.state.validation()
    }

    fn unsubscribe(&self) {
        #[cfg(feature = "language-binding")]
        let is_told = self.number.get() != 0 && self.state.publishes();
        self.state.unsubscribe();
        #[cfg(feature = "language-binding")]
        if is_told {
            ask(self.number.get(), false);
        }
    }
}

impl IDisposable for BoxedBindingEntry {
    fn dispose(&self) {
        self.unsubscribe();
        self.binding_completed();
    }
}

struct BoxedBindingObserver(Weak<BoxedBindingEntry>);

impl IObserver<BoxedValue> for BoxedBindingObserver {
    fn on_next(&self, value: BoxedValue) {
        let Some(entry) = self.0.upgrade() else { return };
        entry.receive(&value);
    }
    fn on_error(&self, _error: ObservableError) {
        if let Some(entry) = self.0.upgrade() {
            entry.binding_completed()
        }
    }
    fn on_completed(&self) {
        if let Some(entry) = self.0.upgrade() {
            entry.binding_completed()
        }
    }
}

/// Inline value payload for key-frame animations so common animated value
/// types step with zero heap allocations per frame while sharing a single
/// non-generic [`AnimationInstance`](crate::animation::AnimationInstance) and
/// [`AnimationBindingEntry`].
#[derive(Clone)]
pub(crate) enum AnimValue {
    F64(f64),
    F32(f32),
    Bool(bool),
    I32(i32),
    Color(Color),
    Point(Point),
    Size(Size),
    Vector(Vector),
    Rect(Rect),
    Thickness(Thickness),
    CornerRadius(CornerRadius),
    Brush(Option<Rc<dyn IBrush>>),
    Boxed(BoxedValue),
}

#[inline]
fn copy_inline<T: 'static>(value: T, out: &mut dyn Any) -> bool {
    match out.downcast_mut::<Option<T>>() {
        Some(slot) => {
            *slot = Some(value);
            true
        }
        None => false,
    }
}

impl AnimValue {
    #[inline]
    pub(crate) fn as_any(&self) -> &dyn Any {
        match self {
            Self::F64(v) => v,
            Self::F32(v) => v,
            Self::Bool(v) => v,
            Self::I32(v) => v,
            Self::Color(v) => v,
            Self::Point(v) => v,
            Self::Size(v) => v,
            Self::Vector(v) => v,
            Self::Rect(v) => v,
            Self::Thickness(v) => v,
            Self::CornerRadius(v) => v,
            Self::Brush(v) => v,
            Self::Boxed(v) => v.as_any(),
        }
    }

    #[inline]
    pub(crate) fn copy_to(&self, property: &'static FerroProperty, out: &mut dyn Any) -> bool {
        match self {
            Self::F64(v) => copy_inline(*v, out),
            Self::F32(v) => copy_inline(*v, out),
            Self::Bool(v) => copy_inline(*v, out),
            Self::I32(v) => copy_inline(*v, out),
            Self::Color(v) => copy_inline(*v, out),
            Self::Point(v) => copy_inline(*v, out),
            Self::Size(v) => copy_inline(*v, out),
            Self::Vector(v) => copy_inline(*v, out),
            Self::Rect(v) => copy_inline(*v, out),
            Self::Thickness(v) => copy_inline(*v, out),
            Self::CornerRadius(v) => copy_inline(*v, out),
            Self::Brush(v) => copy_inline(v.clone(), out),
            Self::Boxed(v) => property.routes().route_copy_value(v.as_any(), out),
        }
    }

    pub(crate) fn into_boxed(self) -> BoxedValue {
        match self {
            Self::F64(v) => Rc::new(v),
            Self::F32(v) => Rc::new(v),
            Self::Bool(v) => Rc::new(v),
            Self::I32(v) => Rc::new(v),
            Self::Color(v) => Rc::new(v),
            Self::Point(v) => Rc::new(v),
            Self::Size(v) => Rc::new(v),
            Self::Vector(v) => Rc::new(v),
            Self::Rect(v) => Rc::new(v),
            Self::Thickness(v) => Rc::new(v),
            Self::CornerRadius(v) => Rc::new(v),
            Self::Brush(v) => Rc::new(v),
            Self::Boxed(v) => v,
        }
    }

    #[cold]
    #[optimize(size)]
    fn eq_boxed(&self, b: &BoxedValue) -> bool {
        let any = b.as_any();
        match self {
            Self::F64(v) => any.downcast_ref::<f64>() == Some(v),
            Self::F32(v) => any.downcast_ref::<f32>() == Some(v),
            Self::Bool(v) => any.downcast_ref::<bool>() == Some(v),
            Self::I32(v) => any.downcast_ref::<i32>() == Some(v),
            Self::Color(v) => any.downcast_ref::<Color>() == Some(v),
            Self::Point(v) => any.downcast_ref::<Point>() == Some(v),
            Self::Size(v) => any.downcast_ref::<Size>() == Some(v),
            Self::Vector(v) => any.downcast_ref::<Vector>() == Some(v),
            Self::Rect(v) => any.downcast_ref::<Rect>() == Some(v),
            Self::Thickness(v) => any.downcast_ref::<Thickness>() == Some(v),
            Self::CornerRadius(v) => any.downcast_ref::<CornerRadius>() == Some(v),
            Self::Brush(v) => any.downcast_ref::<Option<Rc<dyn IBrush>>>() == Some(v),
            Self::Boxed(a) => **a == **b,
        }
    }
}

impl PartialEq for AnimValue {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::F64(a), Self::F64(b)) => a == b,
            (Self::F32(a), Self::F32(b)) => a == b,
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::I32(a), Self::I32(b)) => a == b,
            (Self::Color(a), Self::Color(b)) => a == b,
            (Self::Point(a), Self::Point(b)) => a == b,
            (Self::Size(a), Self::Size(b)) => a == b,
            (Self::Vector(a), Self::Vector(b)) => a == b,
            (Self::Rect(a), Self::Rect(b)) => a == b,
            (Self::Thickness(a), Self::Thickness(b)) => a == b,
            (Self::CornerRadius(a), Self::CornerRadius(b)) => a == b,
            (Self::Brush(a), Self::Brush(b)) => a == b,
            (Self::Boxed(a), Self::Boxed(b)) => **a == **b,
            (Self::Boxed(b), inline) | (inline, Self::Boxed(b)) => inline.eq_boxed(b),
            _ => false,
        }
    }
}

/// A value entry in a value frame for an animation whose observable produces
/// [`AnimValue`] payloads of `property`'s exact value type (never `UnsetValue`
/// or `BindingValue<T>`).
///
/// Compiled once for all animated property types instead of once per value
/// type like [`BindingEntry`](super::BindingEntry), with zero heap allocations
/// per frame for inline value types.
pub(crate) struct AnimationBindingEntry {
    // Drop the subscription before any of the objects its callbacks can use.
    state: BindingEntryState,
    this: Weak<AnimationBindingEntry>,
    property: &'static FerroProperty,
    source: Rc<dyn IObservable<AnimValue>>,
    value: RefCell<Option<AnimValue>>,
    default_value: RefCell<Option<BoxedValue>>,
}

impl AnimationBindingEntry {
    pub(crate) fn new(
        target: &FerroObject,
        frame: Weak<dyn ValueFrame>,
        property: &'static FerroProperty,
        source: Rc<dyn IObservable<AnimValue>>,
    ) -> Rc<Self> {
        assert!(!property.is_direct(), "direct properties have no value entries");
        let has_data_validation = property.routes().route_enable_data_validation(target) == Some(true);
        Rc::new_cyclic(|this| Self {
            this: this.clone(),
            state: BindingEntryState::new(frame, has_data_validation),
            property,
            source,
            value: RefCell::new(None),
            default_value: RefCell::new(None),
        })
    }

    pub(crate) fn start(&self) {
        self.start_core(true)
    }

    #[inline]
    fn start_core(&self, produce_value: bool) {
        if self.state.begin(produce_value) {
            self.subscribe();
        }
    }

    #[inline(never)]
    fn subscribe(&self) {
        let observer = Rc::new(AnimationBindingObserver(self.this.clone()));
        let subscription = self.source.subscribe(observer);
        self.state.finish(subscription);
    }

    #[inline]
    fn receive(self: &Rc<Self>, input: AnimValue) {
        debug_assert_eq!(input.as_any().type_id(), self.property.property_type());
        let Some(bound) = self.state.bound_frame() else { return };
        let next = if !self.property.has_validation() || self.property.is_valid_value(input.as_any()) {
            self.state.set_validation(BindingValueType::VALUE, None);
            input
        } else {
            let error = invalid_value_error(self.property);
            self.state.set_validation(BindingValueType::BINDING_ERROR, Some(&error));
            AnimValue::Boxed(boxed_binding_default(self.property, &bound.owner, &self.default_value))
        };
        let changed = self.value.borrow().as_ref() != Some(&next);
        if changed {
            // `replace` releases the borrow before the previous value is dropped.
            self.value.replace(Some(next));
            if self.state.publishes() {
                bound.publish(self.clone());
            }
        }
    }

    fn binding_completed(&self) {
        self.state.completed(self.property);
    }
}

impl IValueEntry for AnimationBindingEntry {
    fn property(&self) -> &'static FerroProperty {
        self.property
    }

    fn has_value(&self) -> bool {
        self.start_core(false);
        self.value.borrow().is_some()
    }

    fn try_get_value(&self, out: &mut dyn Any) -> bool {
        self.start_core(false);
        match &*self.value.borrow() {
            Some(value) => value.copy_to(self.property, out),
            None => false,
        }
    }

    fn get_value_boxed(&self) -> Option<BoxedValue> {
        self.start_core(false);
        self.value.borrow().clone().map(AnimValue::into_boxed)
    }

    fn get_data_validation_state(&self) -> Option<(BindingValueType, Option<BindingError>)> {
        self.state.validation()
    }

    fn unsubscribe(&self) {
        self.state.unsubscribe();
    }
}

impl IDisposable for AnimationBindingEntry {
    fn dispose(&self) {
        self.unsubscribe();
        self.binding_completed();
    }
}

struct AnimationBindingObserver(Weak<AnimationBindingEntry>);

impl IObserver<AnimValue> for AnimationBindingObserver {
    fn on_next(&self, value: AnimValue) {
        let Some(entry) = self.0.upgrade() else { return };
        entry.receive(value);
    }
    fn on_error(&self, _error: ObservableError) {
        if let Some(entry) = self.0.upgrade() {
            entry.binding_completed()
        }
    }
    fn on_completed(&self) {
        if let Some(entry) = self.0.upgrade() {
            entry.binding_completed()
        }
    }
}
