use super::{IPropertyInfo, SinkRef, Value, ValueType, ValueTypes};
use crate::data::core::plugins::property_value_type;
use crate::data::core::PropertyKind;
use crate::data::model::INotifyPropertyChanged;
use crate::data::{BindingError, BindingExpressionBase, BindingMode, BindingPriority, BindingValueType};
use crate::logging::{LogArea, LogEventLevel, Logger};
use crate::property_store::{ImmediateValueFrame, IValueEntry};
use crate::reactive::IDisposable;
use crate::utilities::BooleanBoxes;
use crate::{AnyValue, BoxedValue, FerroObject, FerroProperty, PropertyValue, StyledElement, WeakRef};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// The getter of a typed property description.
enum TypedGetter<TSource: 'static, TValue: PropertyValue> {
    /// Zero-allocation raw function pointer getter (compiled XAML / static accessors).
    FnPtr(fn(&TSource) -> TValue),
    /// Zero-allocation raw function pointer getter taking the shared owner handle.
    HandleFnPtr(fn(&Rc<TSource>) -> Result<TValue, BindingError>),
    Infallible(Rc<dyn Fn(&TSource) -> TValue>),
    /// A getter that can fail: the equivalent of a getter that throws.
    Fallible(Rc<dyn Fn(&TSource) -> Result<TValue, BindingError>>),
    /// A getter that takes the shared handle of the owner (the accessors of
    /// markup metadata).
    Handle(HandleGetter<TSource, TValue>),
}

/// The setter of a typed property description.
enum TypedSetter<TSource: 'static, TValue: PropertyValue> {
    /// Zero-allocation raw function pointer setter.
    FnPtr(fn(&TSource, TValue)),
    /// Zero-allocation raw function pointer setter taking the shared owner handle.
    HandleFnPtr(fn(&Rc<TSource>, TValue)),
    Plain(Rc<dyn Fn(&TSource, TValue)>),
    /// A setter that takes the shared handle of the owner.
    Handle(HandleSetter<TSource, TValue>),
}

/// A getter that takes the shared handle of the owner and can fail.
pub type HandleGetter<TSource, TValue> = Rc<dyn Fn(&Rc<TSource>) -> Result<TValue, BindingError>>;
/// A setter that takes the shared handle of the owner.
pub type HandleSetter<TSource, TValue> = Rc<dyn Fn(&Rc<TSource>, TValue)>;

#[cold]
#[inline(never)]
fn needs_handle(name: &str) -> BindingError {
    BindingError::message(format!("Property {name} is accessed through the shared handle of its owner."))
}

#[cold]
#[inline(never)]
fn wrong_owner_type() -> BindingError {
    BindingError::message("The property owner is of the wrong type.")
}

#[cold]
#[inline(never)]
fn no_setter(name: &str) -> BindingError {
    BindingError::message(format!("Property {name} doesn't have a setter"))
}

#[cold]
#[inline(never)]
fn no_getter_panic(name: &str) -> ! {
    panic!("Property {name} doesn't have a getter")
}

#[cold]
#[inline(never)]
fn no_setter_panic(name: &str) -> ! {
    panic!("Property {name} doesn't have a setter")
}

#[cold]
#[inline(never)]
fn needs_handle_panic(name: &str) -> ! {
    panic!("{}", needs_handle(name))
}

#[cold]
#[inline(never)]
fn get_error_panic(name: &str, error: &BindingError) -> ! {
    panic!("Error getting '{name}': {error}")
}

/// The owner behind an untyped value: the box is the shared object, or
/// holds a handle of it (the form in which an items control gives its
/// items to their containers as data context), or an object that is
/// assignable to the owner type. As the typed expression reads its
/// source.
#[inline(never)]
fn owner_of<TSource: 'static>(target: &BoxedValue) -> Option<Rc<TSource>> {
    let any: Rc<dyn Any> = target.clone();
    any.downcast::<TSource>().ok().or_else(|| {
        ValueTypes::try_cast(target, ValueType::of::<Rc<TSource>>())
            .and_then(|cast| cast.downcast_ref::<Rc<TSource>>().cloned())
    })
}

/// Erased form of [`owner_of`], monomorphized once per `TSource` rather than per `(TSource, TValue)`.
#[inline(never)]
fn owner_erased<TSource: 'static>(target: &BoxedValue) -> Option<Rc<dyn Any>> {
    owner_of::<TSource>(target).map(|rc| rc as Rc<dyn Any>)
}

/// Converts an untyped value to the type of the property (null to the
/// null of a nullable property type).
#[inline(never)]
fn value_from_untyped<TValue: PropertyValue>(property_name: &str, value: Option<&BoxedValue>) -> Result<TValue, BindingError> {
    let typed = match value {
        Some(_) => Value::<TValue>::from_untyped(value),
        None => ValueTypes::null_value(ValueType::of::<TValue>()).and_then(|v| v.downcast_ref::<TValue>().cloned()),
    };
    typed.ok_or_else(|| conversion_error(property_name, value, ValueType::of::<TValue>()))
}

#[cold]
#[inline(never)]
fn conversion_error(property_name: &str, value: Option<&BoxedValue>, target: ValueType) -> BindingError {
    BindingError::message(format!(
        "Object of type '{}' cannot be converted to type '{}' for property '{}'.",
        value.map_or("null", |v| v.type_name()), target, property_name
    ))
}

/// A property description with typed accessors: values are read and written
/// without boxing.
pub struct TypedClrPropertyInfo<TSource: 'static, TValue: PropertyValue> {
    name: Box<str>,
    getter: Option<TypedGetter<TSource, TValue>>,
    setter: Option<TypedSetter<TSource, TValue>>,
    inpc: Option<fn(&TSource) -> &dyn INotifyPropertyChanged>,
}

impl<TSource: 'static, TValue: PropertyValue> TypedClrPropertyInfo<TSource, TValue> {
    pub fn new(
        name: &str,
        getter: Option<Rc<dyn Fn(&TSource) -> TValue>>,
        setter: Option<Rc<dyn Fn(&TSource, TValue)>>,
    ) -> Self {
        Self {
            name: name.into(),
            getter: getter.map(TypedGetter::Infallible),
            setter: setter.map(TypedSetter::Plain),
            inpc: None,
        }
    }

    /// Creates a property description backed directly by raw function pointers
    /// with zero closure allocation.
    pub fn from_fn_ptrs(
        name: &str,
        getter: Option<fn(&TSource) -> TValue>,
        setter: Option<fn(&TSource, TValue)>,
    ) -> Self {
        Self {
            name: name.into(),
            getter: getter.map(TypedGetter::FnPtr),
            setter: setter.map(TypedSetter::FnPtr),
            inpc: None,
        }
    }

    /// Creates a property description backed directly by raw handle-taking
    /// function pointers with zero closure allocation.
    pub fn from_handle_fn_ptrs(
        name: &str,
        getter: Option<fn(&Rc<TSource>) -> Result<TValue, BindingError>>,
        setter: Option<fn(&Rc<TSource>, TValue)>,
    ) -> Self {
        Self {
            name: name.into(),
            getter: getter.map(TypedGetter::HandleFnPtr),
            setter: setter.map(TypedSetter::HandleFnPtr),
            inpc: None,
        }
    }

    /// Creates a property description whose accessors take the shared
    /// handle of the owner (`Rc<TSource>`), as the accessors declared in
    /// markup metadata do. Such a description is read and written through
    /// [`try_get_from`](Self::try_get_from) / [`set_on`](Self::set_on) and
    /// the boxed forms of [`IPropertyInfo`]; the forms that are given only a
    /// view of the owner fail.
    pub fn from_handle_accessors(
        name: &str,
        getter: Option<HandleGetter<TSource, TValue>>,
        setter: Option<HandleSetter<TSource, TValue>>,
    ) -> Self {
        Self {
            name: name.into(),
            getter: getter.map(TypedGetter::Handle),
            setter: setter.map(TypedSetter::Handle),
            inpc: None,
        }
    }

    /// Creates a property description whose getter can fail. An `Err` is the
    /// equivalent of the getter throwing: a binding logs the error and has no
    /// value.
    pub fn new_fallible(
        name: &str,
        getter: impl Fn(&TSource) -> Result<TValue, BindingError> + 'static,
        setter: Option<Rc<dyn Fn(&TSource, TValue)>>,
    ) -> Self {
        Self {
            name: name.into(),
            getter: Some(TypedGetter::Fallible(Rc::new(getter))),
            setter: setter.map(TypedSetter::Plain),
            inpc: None,
        }
    }

    /// States that the owner raises property change notifications.
    pub fn notifying(mut self) -> Self
    where
        TSource: INotifyPropertyChanged,
    {
        self.inpc = Some(|s| s as &dyn INotifyPropertyChanged);
        self
    }

    /// Reads the property. A failing getter panics, as a throwing getter
    /// does for a caller that does not handle the failure: use
    /// [`try_get_typed`](Self::try_get_typed) for properties created with
    /// [`new_fallible`](Self::new_fallible).
    pub fn get_typed(&self, target: &TSource) -> TValue {
        match self.try_get_typed(target) {
            Ok(value) => value,
            Err(e) => get_error_panic(&self.name, &e),
        }
    }

    /// Reads the property. An `Err` is the equivalent of the getter throwing.
    pub fn try_get_typed(&self, target: &TSource) -> Result<TValue, BindingError> {
        match &self.getter {
            Some(TypedGetter::FnPtr(getter)) => Ok(getter(target)),
            Some(TypedGetter::Infallible(getter)) => Ok(getter(target)),
            Some(TypedGetter::Fallible(getter)) => getter(target),
            Some(TypedGetter::Handle(_)) | Some(TypedGetter::HandleFnPtr(_)) => Err(needs_handle(&self.name)),
            None => no_getter_panic(&self.name),
        }
    }

    /// Reads the property of an owner known by its shared handle: works for
    /// every kind of getter.
    pub fn try_get_from(&self, target: &Rc<TSource>) -> Result<TValue, BindingError> {
        match &self.getter {
            Some(TypedGetter::HandleFnPtr(getter)) => getter(target),
            Some(TypedGetter::Handle(getter)) => getter(target),
            _ => self.try_get_typed(target),
        }
    }

    /// Writes the property. A setter that takes the shared handle of the
    /// owner ([`from_handle_accessors`](Self::from_handle_accessors)) cannot
    /// be called with a view of it: use [`set_on`](Self::set_on).
    pub fn set_typed(&self, target: &TSource, value: TValue) {
        match &self.setter {
            Some(TypedSetter::FnPtr(setter)) => setter(target, value),
            Some(TypedSetter::Plain(setter)) => setter(target, value),
            Some(TypedSetter::Handle(_)) | Some(TypedSetter::HandleFnPtr(_)) => needs_handle_panic(&self.name),
            None => no_setter_panic(&self.name),
        }
    }

    /// Writes the property of an owner known by its shared handle: works
    /// for every kind of setter.
    pub fn set_on(&self, target: &Rc<TSource>, value: TValue) {
        match &self.setter {
            Some(TypedSetter::HandleFnPtr(setter)) => setter(target, value),
            Some(TypedSetter::Handle(setter)) => setter(target, value),
            _ => self.set_typed(target, value),
        }
    }

    pub(crate) fn notifier<'a>(&self, source: &'a TSource) -> Option<&'a dyn INotifyPropertyChanged> {
        self.inpc.map(|f| f(source))
    }
}

impl<TSource: 'static, TValue: PropertyValue> IPropertyInfo for TypedClrPropertyInfo<TSource, TValue> {
    fn name(&self) -> &str {
        &self.name
    }

    fn get(&self, target: &dyn AnyValue) -> Option<BoxedValue> {
        self.try_get(target).ok().flatten()
    }

    fn try_get(&self, target: &dyn AnyValue) -> Result<Option<BoxedValue>, BindingError> {
        let Some(target) = target.downcast_ref::<TSource>() else { return Ok(None) };
        // A nullable value reads as null or as its contents, as the values of
        // every other property description do.
        Ok(ValueTypes::normalize(BooleanBoxes::box_value(&self.try_get_typed(target)?)))
    }

    fn set(&self, target: &dyn AnyValue, value: Option<&BoxedValue>) -> Result<(), BindingError> {
        let target = target.downcast_ref::<TSource>().ok_or_else(wrong_owner_type)?;
        if matches!(self.setter, Some(TypedSetter::Handle(_)) | Some(TypedSetter::HandleFnPtr(_))) {
            return Err(needs_handle(&self.name));
        }
        if self.setter.is_none() {
            return Err(no_setter(&self.name));
        }
        self.set_typed(target, value_from_untyped(&self.name, value)?);
        Ok(())
    }

    fn get_boxed(&self, target: &BoxedValue) -> Option<BoxedValue> {
        self.try_get_boxed(target).ok().flatten()
    }

    fn try_get_boxed(&self, target: &BoxedValue) -> Result<Option<BoxedValue>, BindingError> {
        let Some(owner) = owner_of::<TSource>(target) else { return Ok(None) };
        Ok(ValueTypes::normalize(BooleanBoxes::box_value(&self.try_get_from(&owner)?)))
    }

    fn set_boxed(&self, target: &BoxedValue, value: Option<&BoxedValue>) -> Result<(), BindingError> {
        if self.setter.is_none() {
            return Err(no_setter(&self.name));
        }
        let owner = owner_of::<TSource>(target).ok_or_else(wrong_owner_type)?;
        self.set_on(&owner, value_from_untyped(&self.name, value)?);
        Ok(())
    }

    fn can_set(&self) -> bool {
        self.setter.is_some()
    }

    fn can_get(&self) -> bool {
        self.getter.is_some()
    }

    fn property_type(&self) -> ValueType {
        ValueType::of::<TValue>()
    }
}

/// Target-side state shared by all typed binding expressions.
struct BindingTarget {
    property: Cell<Option<&'static FerroProperty>>,
    priority: Cell<BindingPriority>,
    casts_value: Cell<bool>,
    writing_value: Cell<bool>,
    sink: RefCell<Option<SinkRef>>,
    frame: RefCell<Option<Weak<ImmediateValueFrame>>>,
    owner: RefCell<Option<WeakRef<FerroObject>>>,
}

impl BindingTarget {
    fn new(priority: BindingPriority) -> Self {
        Self {
            property: Cell::new(None),
            priority: Cell::new(priority),
            casts_value: Cell::new(false),
            writing_value: Cell::new(false),
            sink: RefCell::new(None),
            frame: RefCell::new(None),
            owner: RefCell::new(None),
        }
    }

    #[inline(always)]
    fn owner(&self) -> Option<crate::Ref<FerroObject>> {
        self.owner.borrow().as_ref().and_then(WeakRef::upgrade)
    }

    fn attach(
        &self,
        value_type: ValueType,
        sink: SinkRef,
        frame: Option<Weak<ImmediateValueFrame>>,
        target: &FerroObject,
        target_property: &'static FerroProperty,
        priority: BindingPriority,
    ) {
        if self.sink.borrow().is_some() {
            crate::refuse!(State, return, "TypedBindingExpression was already attached.");
        }
        if !target.is::<StyledElement>() {
            crate::refuse!(State, return, "TypedBindingExpression may only target StyledElements");
        }
        if self.property.get().is_some_and(|p| p.id() != target_property.id()) {
            crate::refuse!(State, return, "TypedBindingExpression was already attached to a different property.");
        }
        let target_type = property_value_type(target_property);
        if !ValueTypes::is_assignable(value_type, target_type) {
            crate::refuse!(State, return,
                "TypedBindingExpression of type '{}' cannot be bound to a property of type '{}'.",
                value_type.name(),
                target_property.property_type_name()
            );
        }
        self.sink.replace(Some(sink));
        self.frame.replace(frame);
        self.owner.replace(Some(target.to_weak()));
        self.property.set(Some(target_property));
        self.casts_value.set(target_type != value_type);
        self.priority.set(priority);
    }

    fn log(&self, description: &str, error: &str) {
        let Some(log) = Logger::try_get(LogEventLevel::Warning, LogArea::BINDING) else { return };
        let Some(target) = self.owner() else { return };
        let property = self.property.get().map_or("(unknown)", |p| p.name());
        let target: &FerroObject = &target;
        log.log_with_values(
            Some(target as &dyn Any),
            "An error occurred binding {Property} to {Expression}: {Message}",
            &[&property, &description, &error],
        );
    }

    #[inline(always)]
    fn publish(&self, sink: SinkRef, this: Rc<dyn BindingExpressionBase>) {
        struct Restore<'a>(&'a Cell<bool>, bool);
        impl Drop for Restore<'_> {
            fn drop(&mut self) {
                self.0.set(self.1);
            }
        }
        let _restore = Restore(&self.writing_value, self.writing_value.replace(true));
        sink.on_changed(&this, true, false);
    }

    fn complete(
        &self,
        sink: Option<SinkRef>,
        this: Option<Rc<dyn BindingExpressionBase>>,
        frame: Option<Weak<ImmediateValueFrame>>,
    ) {
        if let (Some(sink), Some(this)) = (sink, this) {
            sink.on_completed(&this);
        }
        if let (Some(frame), Some(property)) = (frame.and_then(|f| f.upgrade()), self.property.get()) {
            frame.on_entry_disposed(property);
        }
    }
}

/// The cold operations of a binding (start, stop, disposal, errors) do not depend on the model
/// or its property's Rust type, and are shared. They call back to the concrete expression only
/// for what needs the typed source or payload. Producing a value is not among them: that path
/// runs for every update and stays typed in the expression, from the change notification to
/// the sink.
trait BindingHost: BindingExpressionBase {
    fn controller(&self) -> &BindingController;
    fn weak_host(&self) -> Weak<dyn BindingHost>;
    fn expression(&self) -> Option<Rc<dyn BindingExpressionBase>>;
    fn refresh_source(&self, data_context: Option<BoxedValue>);
    fn disconnect_source(&self);
    fn on_source_changed(&self, name: &str);
    fn write_target_change(&self, change: &crate::FerroPropertyChangedEventArgs<'_>);
}

impl BindingTarget {
    /// Whether a target change writes the value of the notification rather than rereading the
    /// target. Out of the typed write, which is compiled for every value type.
    #[inline(never)]
    fn writeback_uses_change_value(&self, e: &crate::FerroPropertyChangedEventArgs<'_>) -> bool {
        e.property()
            .get_metadata_for(e.sender())
            .binding_writeback_uses_change_value()
            .unwrap_or(!self.casts_value.get())
    }

    #[inline(never)]
    fn read_target_value(&self, target_type: ValueType) -> Option<BoxedValue> {
        let (Some(property), Some(target)) = (self.property.get(), self.owner()) else {
            return None;
        };
        // Source updates in one-way-to-source mode, target casts, or a property
        // explicitly requesting effective-value writeback all reread the target.
        let value = target.get_value_untyped(property);
        if self.casts_value.get() {
            ValueTypes::try_cast(&value, target_type)
        } else {
            Some(value)
        }
    }

    #[inline(never)]
    fn read_cast_change_value(
        &self,
        e: &crate::FerroPropertyChangedEventArgs<'_>,
        target_type: ValueType,
    ) -> Option<BoxedValue> {
        e.to_owned_args().new_value().and_then(|v| ValueTypes::try_cast(&v, target_type))
    }
}

struct BindingController {
    target: BindingTarget,
    mode: BindingMode,
    default_priority: BindingPriority,
    is_running: Cell<bool>,
    produce_value: Cell<bool>,
    should_update_one_time_binding_target: Cell<bool>,
    /// What the binding hears of its target: the data context, and its own property where it writes to the source. The
    /// tokens of the subscriptions, 0 for none.
    heard: Cell<[u64; 2]>,
    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    reload_paused: Cell<bool>,
    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    reload_pending: Cell<bool>,
}

impl BindingController {
    fn new(mode: BindingMode, default_priority: BindingPriority) -> Self {
        Self {
            mode,
            default_priority,
            target: BindingTarget::new(default_priority),
            is_running: Cell::new(false),
            produce_value: Cell::new(true),
            #[cfg(all(debug_assertions, feature = "hot-reload"))]
            reload_paused: Cell::new(false),
            #[cfg(all(debug_assertions, feature = "hot-reload"))]
            reload_pending: Cell::new(false),
            heard: Cell::new([0; 2]),
            should_update_one_time_binding_target: Cell::new(mode == BindingMode::OneTime),
        }
    }

    fn start_core(&self, host: &dyn BindingHost) {
        let (Some(target), Some(property)) = (self.target.owner(), self.target.property.get()) else { return };
        let weak = host.weak_host();
        let handler: Rc<dyn Fn(&crate::FerroPropertyChangedEventArgs<'_>)> = Rc::new(move |e| {
            if let Some(host) = weak.upgrade() {
                host.controller().on_target_property_changed(&*host, e);
            }
        });
        // Those two alone: what listens to every property has each change of the target told and every inherited value
        // that passes by raised on it.
        let data_context = StyledElement::data_context_property().id();
        let writes = matches!(self.mode, BindingMode::TwoWay | BindingMode::OneWayToSource) && property.id() != data_context;
        let first = target.add_property_changed_handler_for(data_context, handler.clone());
        self.heard.set([first, 0]);
        if writes {
            self.heard.set([first, target.add_property_changed_handler_for(property.id(), handler)]);
        }
        let data_context = target.downcast_ref::<StyledElement>().and_then(|e| e.data_context());
        host.refresh_source(data_context);
    }

    #[inline(never)]
    fn subscribe_inpc(host: &dyn BindingHost, inpc: &dyn INotifyPropertyChanged) -> u64 {
        let weak = host.weak_host();
        inpc.property_changed().add(Rc::new(move |name: &str| {
            if let Some(host) = weak.upgrade() {
                host.on_source_changed(name);
            }
        }))
    }

    #[inline(never)]
    fn can_write_to_source(&self) -> bool {
        #[cfg(all(debug_assertions, feature = "hot-reload"))]
        if self.reload_paused.get() {
            return false;
        }
        self.target.property.get().is_some() && self.target.owner().is_some()
    }

    #[inline(never)]
    fn finish_source_write(&self, host: &dyn BindingHost, had_value: bool, has_value: bool) {
        if self.produce_value.get() && self.mode != BindingMode::OneWayToSource {
            // An expression which has no value, and had no value before, must
            // not notify: doing so would push the target property's default
            // value, overriding values from styles or property inheritance.
            // Otherwise always notify, even if the value is unchanged, as the
            // target may hold an uncommitted value.
            if had_value || has_value {
                crate::perf_count!(BindingValuesPublished);
                #[cfg(all(debug_assertions, feature = "hot-reload"))]
                if self.reload_paused.get() {
                    self.reload_pending.set(true);
                    if self.mode == BindingMode::OneTime {
                        self.should_update_one_time_binding_target.set(false);
                    }
                    return;
                }
                self.publish_value_now(host);
            }
            if self.mode == BindingMode::OneTime {
                self.should_update_one_time_binding_target.set(false);
            }
        }
    }

    #[inline(never)]
    fn publish_value_now(&self, host: &dyn BindingHost) {
        let sink = self.target.sink.borrow().clone();
        let (Some(sink), Some(this)) = (sink, host.expression()) else { return };
        self.target.publish(sink, this);
    }

    #[cold]
    #[inline(never)]
    fn log_data_context_mismatch(&self, name: &str, actual: &str, expected: &str) {
        self.target.log(name, &format!("Could not convert DataContext of type '{actual}' to '{expected}'."));
    }

    fn stop_core(&self, host: &dyn BindingHost) {
        self.stop_hearing();
        if self.target.owner().is_some() {
            host.refresh_source(None);
        } else {
            host.disconnect_source();
        }
    }

    fn stop_hearing(&self) {
        let heard = self.heard.take();
        if heard == [0; 2] {
            return;
        }
        let Some(target) = self.target.owner() else { return };
        for token in heard.into_iter().filter(|token| *token != 0) {
            target.remove_property_changed_handler(token);
        }
    }

    fn on_target_property_changed(&self, host: &dyn BindingHost, e: &crate::FerroPropertyChangedEventArgs<'_>) {
        if e.property().id() == StyledElement::data_context_property().id() {
            self.data_context_changed(host);
        } else if self.target.property.get().is_some_and(|p| p.id() == e.property().id()) {
            // Don't write back to the source if this change is the binding
            // pushing the source value to the target.
            if !self.target.writing_value.get()
                && matches!(self.mode, BindingMode::TwoWay | BindingMode::OneWayToSource)
            {
                host.write_target_change(e);
            }
        }
    }

    #[inline(never)]
    fn data_context_changed(&self, host: &dyn BindingHost) {
        let data_context =
            self.target.owner().and_then(|t| t.downcast_ref::<StyledElement>().and_then(|e| e.data_context()));
        host.refresh_source(data_context);
    }

    #[cold]
    #[inline(never)]
    fn log_get_error(&self, name: &str, error: &BindingError) {
        self.target.log(name, &format!("Error getting '{}': {}", name, error));
    }

    fn dispose(&self, host: &dyn BindingHost) {
        if self.target.sink.borrow().is_none() {
            return;
        }
        // Clear the sink before stopping so that the unsubscribe doesn't push
        // a final value to a value store that is about to clear this entry.
        let sink = self.target.sink.borrow_mut().take();
        let frame = self.target.frame.borrow_mut().take();
        self.stop_core(host);
        self.is_running.set(false);
        let this = host.expression();
        self.target.complete(sink, this, frame);
    }

    /// Starts a stopped expression. The check that it is running stays in the expression: every
    /// read of the value makes it.
    #[inline(never)]
    fn start_stopped(&self, host: &dyn BindingHost, produce_value: bool) {
        self.is_running.set(true);
        self.produce_value.set(produce_value);
        self.start_core(host);
        self.produce_value.set(true);
    }
}

/// Inline 16-byte / boxed type-erased storage for the cached source property value.
///
/// Values `<= 16 B` with alignment `<= 8` (`bool`, `i32`, `f64`, `Color`, `Point`, `Size`,
/// `Rc<T>`, `Option<f64>`, enums) live inline with zero heap allocation; larger values spill
/// into a `Box<dyn Any>`.
#[repr(C, align(8))]
struct InlineValueBuf([std::mem::MaybeUninit<u8>; 16]);

enum ErasedValuePayload {
    Empty,
    Inline(InlineValueBuf),
    Boxed(Box<dyn Any>),
}

struct ErasedValueSlot {
    payload: ErasedValuePayload,
    drop_fn: fn(&mut ErasedValuePayload),
}

impl ErasedValueSlot {
    fn empty(drop_fn: fn(&mut ErasedValuePayload)) -> Self {
        Self { payload: ErasedValuePayload::Empty, drop_fn }
    }

    #[inline]
    fn is_some(&self) -> bool {
        !matches!(self.payload, ErasedValuePayload::Empty)
    }

    #[inline]
    fn clear(&mut self) -> bool {
        let had = self.is_some();
        (self.drop_fn)(&mut self.payload);
        had
    }
}

impl Drop for ErasedValueSlot {
    fn drop(&mut self) {
        (self.drop_fn)(&mut self.payload);
    }
}

#[inline]
const fn value_fits_inline<TValue>() -> bool {
    std::mem::size_of::<TValue>() <= 16 && std::mem::align_of::<TValue>() <= 8
}

#[inline(never)]
fn drop_erased_payload<TValue: PropertyValue>(payload: &mut ErasedValuePayload) {
    let old = std::mem::replace(payload, ErasedValuePayload::Empty);
    if let ErasedValuePayload::Inline(mut buf) = old {
        // SAFETY: `Inline` is only written by `store_erased_value::<TValue>` with valid
        // initialized `TValue` bytes at an 8-byte aligned buffer (`align_of::<TValue>() <= 8`).
        unsafe {
            std::ptr::drop_in_place(buf.0.as_mut_ptr().cast::<TValue>());
        }
    }
}

fn store_erased_value<TValue: PropertyValue>(slot: &mut ErasedValueSlot, value: Option<TValue>) -> bool {
    let had = slot.clear();
    if let Some(value) = value {
        if value_fits_inline::<TValue>() {
            let mut buf = InlineValueBuf([std::mem::MaybeUninit::uninit(); 16]);
            // SAFETY: `value_fits_inline::<TValue>()` guarantees `size_of <= 16` and `align_of <= 8`.
            unsafe {
                buf.0.as_mut_ptr().cast::<TValue>().write(value);
            }
            slot.payload = ErasedValuePayload::Inline(buf);
        } else {
            slot.payload = ErasedValuePayload::Boxed(Box::new(value));
        }
    }
    had
}

#[inline]
fn read_erased_value<TValue: PropertyValue>(slot: &ErasedValueSlot) -> Option<&TValue> {
    match &slot.payload {
        ErasedValuePayload::Empty => None,
        ErasedValuePayload::Inline(buf) => {
            // SAFETY: `Inline` holds a valid `TValue` written by `store_erased_value::<TValue>`.
            Some(unsafe { &*buf.0.as_ptr().cast::<TValue>() })
        }
        ErasedValuePayload::Boxed(boxed) => boxed.downcast_ref::<TValue>(),
    }
}

#[inline(never)]
fn slot_try_get_typed<TValue: PropertyValue>(slot: &ErasedValueSlot, target: &BindingTarget, out: &mut dyn Any) -> bool {
    if target.casts_value.get() {
        return false;
    }
    match (out.downcast_mut::<Option<TValue>>(), read_erased_value::<TValue>(slot)) {
        (Some(out), Some(value)) => {
            *out = Some(value.clone());
            true
        }
        _ => false,
    }
}

#[inline(never)]
fn slot_get_boxed<TValue: PropertyValue>(slot: &ErasedValueSlot, target: &BindingTarget) -> Option<BoxedValue> {
    let value = read_erased_value::<TValue>(slot).map(BooleanBoxes::box_value)?;
    match target.property.get() {
        Some(property) if target.casts_value.get() => ValueTypes::try_cast(&value, property_value_type(property)),
        _ => Some(value),
    }
}

#[inline(never)]
fn try_get_target_value<TValue: PropertyValue>(target_state: &BindingTarget) -> Option<TValue> {
    target_state
        .read_target_value(ValueType::of::<TValue>())
        .and_then(|value| value.downcast_ref::<TValue>().cloned())
}

#[inline(never)]
fn extract_target_change<TValue: PropertyValue>(
    target_state: &BindingTarget,
    e: &crate::FerroPropertyChangedEventArgs<'_>,
) -> Option<TValue> {
    if !target_state.writeback_uses_change_value(e) {
        try_get_target_value(target_state)
    } else if target_state.casts_value.get() {
        target_state
            .read_cast_change_value(e, ValueType::of::<TValue>())
            .and_then(|v| v.downcast_ref::<TValue>().cloned())
    } else {
        e.new_value().downcast_ref::<TValue>().cloned()
    }
}

/// Static table of raw function pointers bridging the single non-generic
/// [`ErasedTypedBindingCore`] observer state machine to concrete `(TSource, TValue)` accessors.
struct TypedBindingVTable {
    property_name: fn(&dyn Any) -> &str,
    source_type_name: fn() -> &'static str,
    value_type: fn() -> ValueType,
    extract_owner: fn(&BoxedValue) -> Option<Rc<dyn Any>>,
    as_inpc: for<'a> fn(&dyn Any, &'a dyn Any) -> Option<&'a dyn INotifyPropertyChanged>,
    read_into_slot: fn(&dyn Any, &Rc<dyn Any>, &mut ErasedValueSlot) -> Result<bool, BindingError>,
    write_target_to_source:
        fn(&dyn Any, &Rc<dyn Any>, &BindingTarget, Option<&crate::FerroPropertyChangedEventArgs<'_>>),
    try_get_typed: fn(&ErasedValueSlot, &BindingTarget, &mut dyn Any) -> bool,
    get_boxed: fn(&ErasedValueSlot, &BindingTarget) -> Option<BoxedValue>,
    drop_payload: fn(&mut ErasedValuePayload),
}

fn vtable_for<TSource: 'static, TValue: PropertyValue>() -> &'static TypedBindingVTable {
    fn property_name<TSource: 'static, TValue: PropertyValue>(info: &dyn Any) -> &str {
        ferroui_system::expected!(info.downcast_ref::<TypedClrPropertyInfo<TSource, TValue>>(), "typed property info").name()
    }
    fn as_inpc<'a, TSource: 'static, TValue: PropertyValue>(
        info: &dyn Any,
        owner: &'a dyn Any,
    ) -> Option<&'a dyn INotifyPropertyChanged> {
        let info = info.downcast_ref::<TypedClrPropertyInfo<TSource, TValue>>()?;
        let owner = owner.downcast_ref::<TSource>()?;
        info.notifier(owner)
    }
    fn read_into_slot<TSource: 'static, TValue: PropertyValue>(
        info: &dyn Any,
        owner: &Rc<dyn Any>,
        slot: &mut ErasedValueSlot,
    ) -> Result<bool, BindingError> {
        let info = ferroui_system::expected!(info.downcast_ref::<TypedClrPropertyInfo<TSource, TValue>>(), "typed property info");
        let owner = Rc::downcast::<TSource>(owner.clone()).expect("typed binding owner");
        let value = info.try_get_from(&owner)?;
        Ok(store_erased_value(slot, Some(value)))
    }
    fn write_target_to_source<TSource: 'static, TValue: PropertyValue>(
        info: &dyn Any,
        owner: &Rc<dyn Any>,
        target: &BindingTarget,
        change: Option<&crate::FerroPropertyChangedEventArgs<'_>>,
    ) {
        let value = match change {
            Some(e) => extract_target_change::<TValue>(target, e),
            None => try_get_target_value::<TValue>(target),
        };
        if let Some(value) = value {
            let info = ferroui_system::expected!(info.downcast_ref::<TypedClrPropertyInfo<TSource, TValue>>(), "typed property info");
            let owner = Rc::downcast::<TSource>(owner.clone()).expect("typed binding owner");
            info.set_on(&owner, value);
        }
    }

    &TypedBindingVTable {
        property_name: property_name::<TSource, TValue>,
        source_type_name: crate::type_names::type_name::<TSource>,
        value_type: ValueType::of::<TValue>,
        extract_owner: owner_erased::<TSource>,
        as_inpc: as_inpc::<TSource, TValue>,
        read_into_slot: read_into_slot::<TSource, TValue>,
        write_target_to_source: write_target_to_source::<TSource, TValue>,
        try_get_typed: slot_try_get_typed::<TValue>,
        get_boxed: slot_get_boxed::<TValue>,
        drop_payload: drop_erased_payload::<TValue>,
    }
}

/// Non-generic observer state machine shared by every [`TypedBindingExpression<TSource, TValue>`].
///
/// Compiled once for the entire crate rather than monomorphized per `(TSource, TValue)` pair.
struct ErasedTypedBindingCore {
    property_info: Rc<dyn Any>,
    vtable: &'static TypedBindingVTable,
    controller: BindingController,
    source_weak: RefCell<Option<Weak<dyn Any>>>,
    source_token: Cell<Option<u64>>,
    source_value: RefCell<ErasedValueSlot>,
}

impl ErasedTypedBindingCore {
    #[inline(never)]
    fn new(
        property_info: Rc<dyn Any>,
        vtable: &'static TypedBindingVTable,
        mode: BindingMode,
        default_priority: BindingPriority,
    ) -> Self {
        crate::perf_count!(BindingExpressionsCreated);
        Self {
            property_info,
            vtable,
            controller: BindingController::new(mode, default_priority),
            source_weak: RefCell::new(None),
            source_token: Cell::new(None),
            source_value: RefCell::new(ErasedValueSlot::empty(vtable.drop_payload)),
        }
    }

    #[inline]
    fn name(&self) -> &str {
        (self.vtable.property_name)(&*self.property_info)
    }

    #[inline]
    fn source_upgrade(&self) -> Option<Rc<dyn Any>> {
        self.source_weak.borrow().as_ref().and_then(Weak::upgrade)
    }

    #[inline(never)]
    fn disconnect_source(&self) {
        if let Some(token) = self.source_token.take() {
            if let Some(old) = self.source_upgrade() {
                if let Some(inpc) = (self.vtable.as_inpc)(&*self.property_info, &*old) {
                    inpc.property_changed().remove(token);
                }
            }
        }
    }

    #[inline(never)]
    fn replace_source(&self, host: &dyn BindingHost, data_context: Option<&BoxedValue>) -> Option<Rc<dyn Any>> {
        let source = data_context.and_then(self.vtable.extract_owner);
        if let (Some(d), None) = (data_context, &source) {
            self.controller
                .log_data_context_mismatch(self.name(), d.type_name(), (self.vtable.source_type_name)());
        }

        self.disconnect_source();
        self.source_weak.replace(source.as_ref().map(Rc::downgrade));
        self.controller.should_update_one_time_binding_target.set(true);

        if let Some(source) = &source {
            if let Some(inpc) = (self.vtable.as_inpc)(&*self.property_info, &**source) {
                self.source_token.set(Some(BindingController::subscribe_inpc(host, inpc)));
            }
        }

        source
    }

    #[inline(never)]
    fn update_source(&self, host: &dyn BindingHost, data_context: Option<BoxedValue>) {
        let source = self.replace_source(host, data_context.as_ref());
        if self.controller.mode == BindingMode::OneWayToSource {
            self.write_target_to_source(source.as_ref(), None);
        } else {
            self.write_source_value_to_target(host, source.as_ref());
        }
    }

    #[inline(never)]
    fn write_target_to_source(
        &self,
        source: Option<&Rc<dyn Any>>,
        change: Option<&crate::FerroPropertyChangedEventArgs<'_>>,
    ) {
        if !self.controller.can_write_to_source() {
            return;
        }
        let owned;
        let source = match source {
            Some(s) => s,
            None => {
                owned = self.source_upgrade();
                match owned.as_ref() {
                    Some(s) => s,
                    None => return,
                }
            }
        };
        (self.vtable.write_target_to_source)(&*self.property_info, source, &self.controller.target, change);
    }

    #[inline(never)]
    fn write_source_value_to_target(&self, host: &dyn BindingHost, source: Option<&Rc<dyn Any>>) {
        let controller = &self.controller;
        if controller.mode == BindingMode::OneTime && !controller.should_update_one_time_binding_target.get() {
            return;
        }
        let (had_value, has_value) = match source {
            None => (self.source_value.borrow_mut().clear(), false),
            Some(source) => {
                let mut slot = self.source_value.borrow_mut();
                match (self.vtable.read_into_slot)(&*self.property_info, source, &mut slot) {
                    Ok(had) => (had, true),
                    Err(error) => {
                        let had = slot.clear();
                        drop(slot);
                        controller.log_get_error(self.name(), &error);
                        (had, false)
                    }
                }
            }
        };
        controller.finish_source_write(host, had_value, has_value);
    }

    #[inline(never)]
    fn on_source_changed(&self, host: &dyn BindingHost, name: &str) {
        if name.is_empty() || name == self.name() {
            let source = self.source_upgrade();
            if source.is_some() {
                self.write_source_value_to_target(host, source.as_ref());
            }
        }
    }

    #[inline(never)]
    fn has_value(&self, host: &dyn BindingHost) -> bool {
        self.start(host, false);
        self.source_value.borrow().is_some()
    }

    #[inline(never)]
    fn try_get_value(&self, host: &dyn BindingHost, out: &mut dyn Any) -> bool {
        self.start(host, false);
        let slot = self.source_value.borrow();
        (self.vtable.try_get_typed)(&slot, &self.controller.target, out)
    }

    #[inline(never)]
    fn get_value_boxed(&self, host: &dyn BindingHost) -> Option<BoxedValue> {
        self.start(host, false);
        let slot = self.source_value.borrow();
        (self.vtable.get_boxed)(&slot, &self.controller.target)
    }

    #[inline(never)]
    fn unsubscribe(&self, host: &dyn BindingHost) {
        self.controller.stop_core(host);
        self.controller.is_running.set(false);
    }

    #[inline(never)]
    fn attach(
        &self,
        sink: SinkRef,
        frame: Option<Weak<ImmediateValueFrame>>,
        target: &FerroObject,
        target_property: &'static FerroProperty,
        priority: BindingPriority,
    ) {
        self.controller.target.attach((self.vtable.value_type)(), sink, frame, target, target_property, priority);
    }

    #[inline]
    fn start(&self, host: &dyn BindingHost, produce_value: bool) {
        if !self.controller.is_running.get() {
            self.controller.start_stopped(host, produce_value);
        }
    }

    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    #[inline(never)]
    fn resume_after_reload(&self, host: &dyn BindingHost) {
        if !self.controller.reload_paused.get() {
            return;
        }
        struct Resume<'a>(&'a Cell<bool>);
        impl Drop for Resume<'_> {
            fn drop(&mut self) {
                self.0.set(false);
            }
        }
        let _resume = Resume(&self.controller.reload_paused);
        while self.controller.reload_pending.replace(false) {
            self.controller.publish_value_now(host);
        }
    }
}

impl Drop for ErasedTypedBindingCore {
    fn drop(&mut self) {
        self.disconnect_source();
        self.controller.stop_hearing();
    }
}

/// A binding expression for the common case of a compiled binding: a single
/// plain property read from the data context of the target element, whose
/// type is assignable to the type of the target property. When the two types
/// are the same, values travel typed in both directions and nothing is boxed
/// per update; otherwise the value is cast to the type of the target property
/// (see [`ValueTypes::is_assignable`]).
///
/// Internally delegates all observer state-machine logic to a single non-generic
/// [`ErasedTypedBindingCore`] parameterized by raw function pointers to eliminate
/// per-`(TSource, TValue)` monomorphization bloat.
pub struct TypedBindingExpression<TSource: PartialEq + 'static, TValue: PropertyValue> {
    this: Weak<Self>,
    core: ErasedTypedBindingCore,
    _marker: std::marker::PhantomData<fn(TSource) -> TValue>,
}

impl<TSource: PartialEq + 'static, TValue: PropertyValue> TypedBindingExpression<TSource, TValue> {
    pub fn new(
        property_info: Rc<TypedClrPropertyInfo<TSource, TValue>>,
        mode: BindingMode,
        default_priority: BindingPriority,
    ) -> Rc<Self> {
        let vtable = vtable_for::<TSource, TValue>();
        Rc::new_cyclic(|this: &Weak<Self>| Self {
            this: this.clone(),
            core: ErasedTypedBindingCore::new(property_info, vtable, mode, default_priority),
            _marker: std::marker::PhantomData,
        })
    }

    /// A description of the binding expression.
    pub fn description(&self) -> &str {
        self.core.name()
    }
}

impl<TSource: PartialEq + 'static, TValue: PropertyValue> BindingHost for TypedBindingExpression<TSource, TValue> {
    fn controller(&self) -> &BindingController {
        &self.core.controller
    }

    fn weak_host(&self) -> Weak<dyn BindingHost> {
        self.this.clone()
    }

    fn expression(&self) -> Option<Rc<dyn BindingExpressionBase>> {
        self.this.upgrade().map(|this| this as Rc<dyn BindingExpressionBase>)
    }

    fn refresh_source(&self, data_context: Option<BoxedValue>) {
        self.core.update_source(self, data_context);
    }

    fn disconnect_source(&self) {
        self.core.disconnect_source();
    }

    fn on_source_changed(&self, name: &str) {
        self.core.on_source_changed(self, name);
    }

    fn write_target_change(&self, e: &crate::FerroPropertyChangedEventArgs<'_>) {
        self.core.write_target_to_source(None, Some(e));
    }
}

impl<TSource: PartialEq + 'static, TValue: PropertyValue> IDisposable for TypedBindingExpression<TSource, TValue> {
    fn dispose(&self) {
        self.core.controller.dispose(self);
    }
}

impl<TSource: PartialEq + 'static, TValue: PropertyValue> IValueEntry for TypedBindingExpression<TSource, TValue> {
    fn property(&self) -> &'static FerroProperty {
        self.core.controller.target.property.get().expect("The binding expression is not attached.")
    }

    fn has_value(&self) -> bool {
        self.core.has_value(self)
    }

    fn try_get_value(&self, out: &mut dyn Any) -> bool {
        self.core.try_get_value(self, out)
    }

    fn get_value_boxed(&self) -> Option<BoxedValue> {
        self.core.get_value_boxed(self)
    }

    fn get_data_validation_state(&self) -> Option<(BindingValueType, Option<BindingError>)> {
        // Data validation is not supported by the typed expression: bindings
        // whose target property enables it use the untyped expression.
        None
    }

    fn unsubscribe(&self) {
        self.core.unsubscribe(self);
    }

    fn as_binding_expression(self: Rc<Self>) -> Option<Rc<dyn BindingExpressionBase>> {
        Some(self)
    }
}

#[allow(private_interfaces)]
impl<TSource: PartialEq + 'static, TValue: PropertyValue> BindingExpressionBase
    for TypedBindingExpression<TSource, TValue>
{
    fn priority(&self) -> BindingPriority {
        self.core.controller.target.priority.get()
    }

    fn target_property(&self) -> Option<&'static FerroProperty> {
        self.core.controller.target.property.get()
    }

    fn default_priority(&self) -> BindingPriority {
        self.core.controller.default_priority
    }

    fn is_data_validation_enabled(&self) -> bool {
        false
    }

    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    fn can_pause_for_reload(&self) -> bool {
        matches!(self.core.controller.mode, BindingMode::OneWay | BindingMode::TwoWay)
    }

    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    fn pause_for_reload(&self) -> bool {
        self.can_pause_for_reload() && !self.core.controller.reload_paused.replace(true)
    }

    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    fn resume_after_reload(&self) {
        self.core.resume_after_reload(self);
    }

    fn attach(
        &self,
        sink: SinkRef,
        frame: Option<Weak<ImmediateValueFrame>>,
        target: &FerroObject,
        target_property: &'static FerroProperty,
        priority: BindingPriority,
    ) {
        self.core.attach(sink, frame, target, target_property, priority);
    }

    #[inline]
    fn start(&self, produce_value: bool) {
        self.core.start(self, produce_value);
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
