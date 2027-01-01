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
use std::mem::{align_of, size_of, ManuallyDrop, MaybeUninit};
use std::ops::Deref;
use std::ptr::NonNull;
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
#[optimize(size)]
#[inline(never)]
fn needs_handle(name: &str) -> BindingError {
    BindingError::message(format!("Property {name} is accessed through the shared handle of its owner."))
}

#[cold]
#[optimize(size)]
#[inline(never)]
fn wrong_owner_type() -> BindingError {
    BindingError::message("The property owner is of the wrong type.")
}

#[cold]
#[optimize(size)]
#[inline(never)]
fn no_setter(name: &str) -> BindingError {
    BindingError::message(format!("Property {name} doesn't have a setter"))
}

#[cold]
#[optimize(size)]
#[inline(never)]
fn no_getter_panic(name: &str) -> ! {
    panic!("Property {name} doesn't have a getter")
}

#[cold]
#[optimize(size)]
#[inline(never)]
fn no_setter_panic(name: &str) -> ! {
    panic!("Property {name} doesn't have a setter")
}

#[cold]
#[optimize(size)]
#[inline(never)]
fn needs_handle_panic(name: &str) -> ! {
    panic!("{}", needs_handle(name))
}

#[cold]
#[optimize(size)]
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
#[optimize(size)]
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
            Some(TypedGetter::FnPtr(getter)) => Ok(getter(target)),
            Some(TypedGetter::HandleFnPtr(getter)) => getter(target),
            Some(TypedGetter::Infallible(getter)) => Ok(getter(target)),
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

/// Target-side state of a typed binding.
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

    /// Whether [`owner`](Self::owner) gives one, for who does not need it.
    #[inline]
    fn has_owner(&self) -> bool {
        self.owner.borrow().as_ref().is_some_and(WeakRef::is_alive)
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

/// The value a binding read last, of the type its property knows: in place where three words have room for it (a number,
/// a string, a handle, and each of them where it may be missing), else in a box.
struct HeldValue {
    is_some: bool,
    place: [MaybeUninit<u64>; 3],
}

impl HeldValue {
    const NONE: Self = Self { is_some: false, place: [MaybeUninit::uninit(); 3] };

    const fn has_room<TValue>() -> bool {
        size_of::<TValue>() <= size_of::<[u64; 3]>() && align_of::<TValue>() <= align_of::<u64>()
    }

    /// Where the value is that `place` holds.
    ///
    /// # Safety
    /// It holds a `TValue`.
    #[inline]
    unsafe fn at<TValue>(place: *const MaybeUninit<u64>) -> *mut TValue {
        // SAFETY: a value that has no room in the place is where the place says.
        if Self::has_room::<TValue>() { place.cast_mut().cast() } else { unsafe { *place.cast() } }
    }

    /// # Safety
    /// Every value that was put in is a `TValue`.
    #[inline]
    unsafe fn get<TValue>(&self) -> Option<&TValue> {
        // SAFETY: the caller's. The value stays until `replace`, which needs `self` alone.
        self.is_some.then(|| unsafe { &*Self::at(self.place.as_ptr()) })
    }

    /// Puts `value` in and gives back the one that was there, whose box a value after it takes.
    ///
    /// # Safety
    /// Every value that was put in is a `TValue`.
    #[inline]
    unsafe fn replace<TValue>(&mut self, value: Option<TValue>) -> Option<TValue> {
        let place = self.place.as_mut_ptr();
        let had = std::mem::replace(&mut self.is_some, value.is_some());
        // SAFETY: the caller's. `had` says whether there is a value, which is moved out once; `is_some` whether there is
        // one from here on, which is written.
        unsafe {
            match value {
                Some(value) if had => return Some(Self::at::<TValue>(place).replace(value)),
                Some(value) if Self::has_room::<TValue>() => place.cast::<TValue>().write(value),
                Some(value) => place.cast::<*mut TValue>().write(Box::into_raw(Box::new(value))),
                None if !had => {}
                None if Self::has_room::<TValue>() => return Some(place.cast::<TValue>().read()),
                None => return Some(*Box::from_raw(Self::at::<TValue>(place))),
            }
        }
        None
    }
}

/// Copies the value held into `out`, an `Option` of its type. Compiled for the value type alone, as those below.
///
/// # Safety
/// `held` holds values of the type `TValue`.
#[inline(never)]
unsafe fn give_held<TValue: PropertyValue>(held: &RefCell<HeldValue>, out: &mut dyn Any) -> bool {
    let Some(out) = out.downcast_mut::<Option<TValue>>() else { return false };
    // SAFETY: the caller's.
    let Some(value) = (unsafe { held.borrow().get::<TValue>().cloned() }) else { return false };
    *out = Some(value);
    true
}

/// # Safety
/// `held` holds values of the type `TValue`.
#[inline(never)]
unsafe fn box_held<TValue: PropertyValue>(held: &RefCell<HeldValue>) -> Option<BoxedValue> {
    // A boolean is boxed as its cached box, so that reading it into an untyped target property does not allocate per
    // read. SAFETY: the caller's.
    unsafe { held.borrow().get::<TValue>().map(BooleanBoxes::box_value) }
}

/// Drops the value held, which nothing is told of before it is gone from there: whether there was one.
///
/// # Safety
/// `held` holds values of the type `TValue`.
#[inline(never)]
unsafe fn drop_held<TValue: PropertyValue>(held: &RefCell<HeldValue>) -> bool {
    // SAFETY: the caller's.
    let before = unsafe { held.borrow_mut().replace::<TValue>(None) };
    before.is_some()
}

/// The value of the target in the type of the source: that of `change`, or without one the value it has.
#[inline(never)]
fn target_value<TValue: PropertyValue>(
    target: &BindingTarget,
    change: Option<&crate::FerroPropertyChangedEventArgs<'_>>,
) -> Option<TValue> {
    let boxed = match change {
        Some(e) if target.writeback_uses_change_value(e) => {
            if !target.casts_value.get() {
                return e.new_value().downcast_ref::<TValue>().cloned();
            }
            target.read_cast_change_value(e, ValueType::of::<TValue>())
        }
        _ => target.read_target_value(ValueType::of::<TValue>()),
    };
    boxed.and_then(|value| value.downcast_ref::<TValue>().cloned())
}

/// What a typed binding asks its property. The binding is compiled once: it knows neither the type of the source nor that
/// of the value, keeps both for the property, and gives them to no other one.
///
/// # Safety
/// The functions that take a source or a held value are called with a source that [`source_of`](Self::source_of) of the
/// same property gave, and with one held value that no other property is given.
trait TypedProperty {
    fn name(&self) -> &str;
    fn source_type_name(&self) -> &'static str;
    fn value_type(&self) -> ValueType;
    /// The source `data_context` is or holds a handle of.
    fn source_of(&self, data_context: &BoxedValue) -> Option<Rc<dyn Any>>;
    unsafe fn notifier_of<'a>(&self, source: &'a Rc<dyn Any>) -> Option<&'a dyn INotifyPropertyChanged>;
    /// Reads the property of `source` into `held`: whether there was a value before. One that cannot be read leaves it.
    unsafe fn read(&self, source: &Rc<dyn Any>, held: &RefCell<HeldValue>) -> Result<bool, BindingError>;
    /// Writes the value of the target into the property of `source` ([`target_value`]).
    unsafe fn write(
        &self,
        source: &Rc<dyn Any>,
        target: &BindingTarget,
        change: Option<&crate::FerroPropertyChangedEventArgs<'_>>,
    );
    unsafe fn give(&self, held: &RefCell<HeldValue>, out: &mut dyn Any) -> bool;
    unsafe fn boxed(&self, held: &RefCell<HeldValue>) -> Option<BoxedValue>;
    unsafe fn clear(&self, held: &RefCell<HeldValue>) -> bool;
}

/// A counted handle of a property that points to the property itself. An `Rc` of any property points before it, by a
/// distance that is worked out from its table at every call, and each value of a binding makes three.
struct PropertyHandle(NonNull<dyn TypedProperty>);

impl PropertyHandle {
    fn new(property: Rc<dyn TypedProperty>) -> Self {
        // SAFETY: the pointer of an `Rc` is not null.
        Self(unsafe { NonNull::new_unchecked(Rc::into_raw(property).cast_mut()) })
    }
}

impl Deref for PropertyHandle {
    type Target = dyn TypedProperty;

    #[inline]
    fn deref(&self) -> &Self::Target {
        // SAFETY: this is a count of the `Rc` that the pointer came from.
        unsafe { self.0.as_ref() }
    }
}

impl Drop for PropertyHandle {
    fn drop(&mut self) {
        // SAFETY: the count that `new` took, given back once.
        drop(unsafe { Rc::from_raw(self.0.as_ptr()) });
    }
}

/// The handle `source` is, in its own type, without counting it.
///
/// # Safety
/// `source` was made of an `Rc<TSource>`.
#[inline]
unsafe fn as_typed<TSource: 'static>(source: &Rc<dyn Any>) -> ManuallyDrop<Rc<TSource>> {
    debug_assert!((**source).is::<TSource>());
    // SAFETY: the caller's; the handle is not dropped, so the count stays that of `source`.
    ManuallyDrop::new(unsafe { Rc::from_raw(Rc::as_ptr(source).cast()) })
}

impl<TSource: 'static, TValue: PropertyValue> TypedProperty for TypedClrPropertyInfo<TSource, TValue> {
    fn name(&self) -> &str {
        &self.name
    }

    fn source_type_name(&self) -> &'static str {
        crate::type_names::type_name::<TSource>()
    }

    fn value_type(&self) -> ValueType {
        ValueType::of::<TValue>()
    }

    fn source_of(&self, data_context: &BoxedValue) -> Option<Rc<dyn Any>> {
        owner_erased::<TSource>(data_context)
    }

    unsafe fn notifier_of<'a>(&self, source: &'a Rc<dyn Any>) -> Option<&'a dyn INotifyPropertyChanged> {
        // SAFETY: the caller's.
        self.inpc.map(|notifier| notifier(unsafe { &*Rc::as_ptr(source).cast::<TSource>() }))
    }

    unsafe fn read(&self, source: &Rc<dyn Any>, held: &RefCell<HeldValue>) -> Result<bool, BindingError> {
        // SAFETY: the caller's.
        let value = self.try_get_from(unsafe { &as_typed::<TSource>(source) })?;
        // Neither the getter nor the end of the value before runs while the place is taken: each may read the binding.
        // SAFETY: the caller's.
        let before = unsafe { held.borrow_mut().replace(Some(value)) };
        Ok(before.is_some())
    }

    unsafe fn write(
        &self,
        source: &Rc<dyn Any>,
        target: &BindingTarget,
        change: Option<&crate::FerroPropertyChangedEventArgs<'_>>,
    ) {
        if let Some(value) = target_value::<TValue>(target, change) {
            // SAFETY: the caller's.
            self.set_on(unsafe { &as_typed::<TSource>(source) }, value);
        }
    }

    unsafe fn give(&self, held: &RefCell<HeldValue>, out: &mut dyn Any) -> bool {
        // SAFETY: the caller's, here and below.
        unsafe { give_held::<TValue>(held, out) }
    }

    unsafe fn boxed(&self, held: &RefCell<HeldValue>) -> Option<BoxedValue> {
        unsafe { box_held::<TValue>(held) }
    }

    unsafe fn clear(&self, held: &RefCell<HeldValue>) -> bool {
        unsafe { drop_held::<TValue>(held) }
    }
}

/// All of a typed binding, for every type of source and of value: what differs by them is the property's
/// ([`TypedProperty`]). It has a handle of the expression it is in, for who is told of a change.
struct TypedBindingCore {
    /// The [`TypedBindingExpression`] that this is all of.
    this: Weak<dyn BindingExpressionBase>,
    property: PropertyHandle,
    target: BindingTarget,
    mode: BindingMode,
    default_priority: BindingPriority,
    is_running: Cell<bool>,
    produce_value: Cell<bool>,
    should_update_one_time_binding_target: Cell<bool>,
    /// What the binding hears of its target: the data context, and its own property where it writes to the source. The
    /// tokens of the subscriptions, 0 for none.
    heard: Cell<[u64; 2]>,
    /// The source, of the type of the property, and the token of the subscription to its changes.
    source: RefCell<Option<Weak<dyn Any>>>,
    source_token: Cell<Option<u64>>,
    held: RefCell<HeldValue>,
    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    reload_paused: Cell<bool>,
    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    reload_pending: Cell<bool>,
}

impl TypedBindingCore {
    #[inline(never)]
    fn new(
        this: Weak<dyn BindingExpressionBase>,
        property: Rc<dyn TypedProperty>,
        mode: BindingMode,
        default_priority: BindingPriority,
    ) -> Self {
        crate::perf_count!(BindingExpressionsCreated);
        Self {
            this,
            property: PropertyHandle::new(property),
            target: BindingTarget::new(default_priority),
            mode,
            default_priority,
            is_running: Cell::new(false),
            produce_value: Cell::new(true),
            should_update_one_time_binding_target: Cell::new(mode == BindingMode::OneTime),
            heard: Cell::new([0; 2]),
            source: RefCell::new(None),
            source_token: Cell::new(None),
            held: RefCell::new(HeldValue::NONE),
            #[cfg(all(debug_assertions, feature = "hot-reload"))]
            reload_paused: Cell::new(false),
            #[cfg(all(debug_assertions, feature = "hot-reload"))]
            reload_pending: Cell::new(false),
        }
    }

    /// The handle of this for what it listens with, which finds it without the table of the expression.
    fn to_weak(&self) -> Weak<Self> {
        // SAFETY: `this` is the expression that this is in, whose layout is that of this and which ends as this does.
        unsafe { Weak::from_raw(Weak::into_raw(self.this.clone()).cast()) }
    }

    #[inline]
    fn source(&self) -> Option<Rc<dyn Any>> {
        self.source.borrow().as_ref().and_then(Weak::upgrade)
    }

    /// Drops the value: whether there was one.
    fn clear(&self) -> bool {
        // SAFETY: the held value is the one of `property`, which never changes.
        unsafe { self.property.clear(&self.held) }
    }

    #[inline]
    fn start(&self, produce_value: bool) {
        if !self.is_running.get() {
            self.start_stopped(produce_value);
        }
    }

    /// Starts a stopped expression. Every read of the value checks that it is running, in place.
    #[inline(never)]
    fn start_stopped(&self, produce_value: bool) {
        self.is_running.set(true);
        self.produce_value.set(produce_value);
        self.start_hearing();
        self.produce_value.set(true);
    }

    fn start_hearing(&self) {
        let (Some(target), Some(property)) = (self.target.owner(), self.target.property.get()) else { return };
        // Those two alone: what listens to every property has each change of the target told and every inherited value
        // that passes by raised on it.
        let data_context = StyledElement::data_context_property().id();
        let this = self.to_weak();
        let first = target.add_property_changed_handler_for(
            data_context,
            Rc::new(move |_: &crate::FerroPropertyChangedEventArgs<'_>| {
                if let Some(this) = this.upgrade() {
                    this.data_context_changed();
                }
            }),
        );
        self.heard.set([first, 0]);
        if matches!(self.mode, BindingMode::TwoWay | BindingMode::OneWayToSource) && property.id() != data_context {
            let this = self.to_weak();
            let second = target.add_property_changed_handler_for(
                property.id(),
                Rc::new(move |e: &crate::FerroPropertyChangedEventArgs<'_>| {
                    if let Some(this) = this.upgrade() {
                        // Don't write back to the source if this change is the binding
                        // pushing the source value to the target.
                        if !this.target.writing_value.get() {
                            this.write_to_source(None, Some(e));
                        }
                    }
                }),
            );
            self.heard.set([first, second]);
        }
        self.update_source(target.downcast_ref::<StyledElement>().and_then(|e| e.data_context()));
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

    fn stop(&self) {
        self.stop_hearing();
        if self.target.has_owner() {
            self.update_source(None);
        } else {
            self.disconnect_source();
        }
        // The expression can be started again if the value store takes this entry up later.
        self.is_running.set(false);
    }

    #[inline(never)]
    fn dispose(&self) {
        if self.target.sink.borrow().is_none() {
            return;
        }
        // Clear the sink before stopping so that the unsubscribe doesn't push
        // a final value to a value store that is about to clear this entry.
        let sink = self.target.sink.borrow_mut().take();
        let frame = self.target.frame.borrow_mut().take();
        self.stop();
        self.target.complete(sink, self.this.upgrade(), frame);
    }

    #[inline(never)]
    fn data_context_changed(&self) {
        let target = self.target.owner();
        self.update_source(target.and_then(|t| t.downcast_ref::<StyledElement>().and_then(|e| e.data_context())));
    }

    #[inline(never)]
    fn disconnect_source(&self) {
        if let Some(token) = self.source_token.take() {
            if let Some(old) = self.source() {
                // SAFETY: `replace_source` keeps what the property gave.
                if let Some(inpc) = unsafe { self.property.notifier_of(&old) } {
                    inpc.property_changed().remove(token);
                }
            }
        }
    }

    #[inline(never)]
    fn replace_source(&self, data_context: Option<&BoxedValue>) -> Option<Rc<dyn Any>> {
        let source = data_context.and_then(|data_context| self.property.source_of(data_context));
        if let (Some(d), None) = (data_context, &source) {
            self.log_data_context_mismatch(d.type_name());
        }

        self.disconnect_source();
        self.source.replace(source.as_ref().map(Rc::downgrade));
        self.should_update_one_time_binding_target.set(true);

        // SAFETY: the property gave the source.
        if let Some(inpc) = source.as_ref().and_then(|source| unsafe { self.property.notifier_of(source) }) {
            let this = self.to_weak();
            self.source_token.set(Some(inpc.property_changed().add(Rc::new(move |name: &str| {
                if let Some(this) = this.upgrade() {
                    this.on_source_changed(name);
                }
            }))));
        }

        source
    }

    #[inline(never)]
    fn update_source(&self, data_context: Option<BoxedValue>) {
        let source = self.replace_source(data_context.as_ref());
        if self.mode == BindingMode::OneWayToSource {
            self.write_to_source(source.as_ref(), None);
        } else {
            self.read_from_source(source.as_ref());
        }
    }

    #[inline]
    fn on_source_changed(&self, name: &str) {
        // An empty name means "all properties changed".
        if name.is_empty() || name == self.property.name() {
            let source = self.source();
            if source.is_some() {
                self.read_from_source(source.as_ref());
            }
        }
    }

    /// Writes the value of `change`, or that of the target, to `source`, or the one the binding has. A target that is gone
    /// has no value.
    #[inline(never)]
    fn write_to_source(&self, source: Option<&Rc<dyn Any>>, change: Option<&crate::FerroPropertyChangedEventArgs<'_>>) {
        #[cfg(all(debug_assertions, feature = "hot-reload"))]
        if self.reload_paused.get() {
            return;
        }
        let own = if source.is_none() { self.source() } else { None };
        if let Some(source) = source.or(own.as_ref()) {
            // SAFETY: `replace_source` keeps what the property gave, and gives it on.
            unsafe { self.property.write(source, &self.target, change) };
        }
    }

    #[inline(never)]
    fn read_from_source(&self, source: Option<&Rc<dyn Any>>) {
        if self.mode == BindingMode::OneTime && !self.should_update_one_time_binding_target.get() {
            return;
        }
        let (had_value, has_value) = match source {
            None => (self.clear(), false),
            // SAFETY: `replace_source` keeps what the property gave, and the held value is that of the property.
            Some(source) => match unsafe { self.property.read(source, &self.held) } {
                Ok(had_value) => (had_value, true),
                Err(error) => {
                    // Getter failures must not escape into the source's
                    // change notification: the error is logged and the value
                    // cleared, as the untyped binding path does.
                    self.log_get_error(&error);
                    (self.clear(), false)
                }
            },
        };
        if !self.produce_value.get() || self.mode == BindingMode::OneWayToSource {
            return;
        }
        // An expression which has no value, and had no value before, must
        // not notify: doing so would push the target property's default
        // value, overriding values from styles or property inheritance.
        // Otherwise always notify, even if the value is unchanged, as the
        // target may hold an uncommitted value.
        if had_value || has_value {
            crate::perf_count!(BindingValuesPublished);
            self.publish();
        }
        if self.mode == BindingMode::OneTime {
            self.should_update_one_time_binding_target.set(false);
        }
    }

    fn publish(&self) {
        #[cfg(all(debug_assertions, feature = "hot-reload"))]
        if self.reload_paused.get() {
            self.reload_pending.set(true);
            return;
        }
        self.tell_sink();
    }

    /// Tells the sink that the value changed.
    #[inline]
    fn tell_sink(&self) {
        struct Restore<'a>(&'a Cell<bool>, bool);
        impl Drop for Restore<'_> {
            fn drop(&mut self) {
                self.0.set(self.1);
            }
        }
        let sink = self.target.sink.borrow().as_ref().and_then(SinkRef::upgrade);
        let (Some(sink), Some(this)) = (sink, self.this.upgrade()) else { return };
        let writing_value = &self.target.writing_value;
        let _restore = Restore(writing_value, writing_value.replace(true));
        sink.on_changed(&this, true, false);
    }

    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn log_data_context_mismatch(&self, actual: &str) {
        let expected = self.property.source_type_name();
        self.target.log(
            self.property.name(),
            &format!("Could not convert DataContext of type '{actual}' to '{expected}'."),
        );
    }

    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn log_get_error(&self, error: &BindingError) {
        let name = self.property.name();
        self.target.log(name, &format!("Error getting '{name}': {error}"));
    }

    #[inline(never)]
    fn has_value(&self) -> bool {
        self.start(false);
        self.held.borrow().is_some
    }

    #[inline(never)]
    fn try_get_value(&self, out: &mut dyn Any) -> bool {
        self.start(false);
        // A value that has to be cast to the type of the target property is
        // read through `get_value_boxed`.
        // SAFETY: the held value is the one of `property`, which never changes; here and below.
        !self.target.casts_value.get() && unsafe { self.property.give(&self.held, out) }
    }

    #[inline(never)]
    fn get_value_boxed(&self) -> Option<BoxedValue> {
        self.start(false);
        let value = unsafe { self.property.boxed(&self.held) }?;
        match self.target.property.get() {
            // The store requires a value of exactly the target property type.
            Some(property) if self.target.casts_value.get() => ValueTypes::try_cast(&value, property_value_type(property)),
            _ => Some(value),
        }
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
        self.target.attach(self.property.value_type(), sink, frame, target, target_property, priority);
    }

    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    #[inline(never)]
    fn resume_after_reload(&self) {
        if !self.reload_paused.get() {
            return;
        }
        struct Resume<'a>(&'a Cell<bool>);
        impl Drop for Resume<'_> {
            fn drop(&mut self) {
                self.0.set(false);
            }
        }
        let _resume = Resume(&self.reload_paused);
        while self.reload_pending.replace(false) {
            self.tell_sink();
        }
    }
}

impl Drop for TypedBindingCore {
    fn drop(&mut self) {
        self.disconnect_source();
        self.stop_hearing();
        self.clear();
    }
}

/// A binding expression for the common case of a compiled binding: a single
/// plain property read from the data context of the target element, whose
/// type is assignable to the type of the target property. When the two types
/// are the same, values travel typed in both directions and nothing is boxed
/// per update; otherwise the value is cast to the type of the target property
/// (see [`ValueTypes::is_assignable`]).
///
/// All that it does is in one type that is compiled once ([`TypedBindingCore`]); a pair of types adds the functions of its
/// property that know them, and the table of this type.
#[repr(transparent)]
pub struct TypedBindingExpression<TSource: PartialEq + 'static, TValue: PropertyValue> {
    core: TypedBindingCore,
    _marker: std::marker::PhantomData<fn(TSource) -> TValue>,
}

impl<TSource: PartialEq + 'static, TValue: PropertyValue> TypedBindingExpression<TSource, TValue> {
    pub fn new(
        property_info: Rc<TypedClrPropertyInfo<TSource, TValue>>,
        mode: BindingMode,
        default_priority: BindingPriority,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| Self {
            core: TypedBindingCore::new(this.clone(), property_info, mode, default_priority),
            _marker: std::marker::PhantomData,
        })
    }

    /// A description of the binding expression.
    pub fn description(&self) -> &str {
        self.core.property.name()
    }
}

impl<TSource: PartialEq + 'static, TValue: PropertyValue> IDisposable for TypedBindingExpression<TSource, TValue> {
    fn dispose(&self) {
        self.core.dispose();
    }
}

impl<TSource: PartialEq + 'static, TValue: PropertyValue> IValueEntry for TypedBindingExpression<TSource, TValue> {
    fn property(&self) -> &'static FerroProperty {
        self.core.target.property.get().expect("The binding expression is not attached.")
    }

    fn has_value(&self) -> bool {
        self.core.has_value()
    }

    fn try_get_value(&self, out: &mut dyn Any) -> bool {
        self.core.try_get_value(out)
    }

    fn get_value_boxed(&self) -> Option<BoxedValue> {
        self.core.get_value_boxed()
    }

    fn get_data_validation_state(&self) -> Option<(BindingValueType, Option<BindingError>)> {
        // Data validation is not supported by the typed expression: bindings
        // whose target property enables it use the untyped expression.
        None
    }

    fn unsubscribe(&self) {
        self.core.stop();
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
        self.core.target.priority.get()
    }

    fn target_property(&self) -> Option<&'static FerroProperty> {
        self.core.target.property.get()
    }

    fn default_priority(&self) -> BindingPriority {
        self.core.default_priority
    }

    fn is_data_validation_enabled(&self) -> bool {
        false
    }

    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    fn can_pause_for_reload(&self) -> bool {
        matches!(self.core.mode, BindingMode::OneWay | BindingMode::TwoWay)
    }

    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    fn pause_for_reload(&self) -> bool {
        self.can_pause_for_reload() && !self.core.reload_paused.replace(true)
    }

    #[cfg(all(debug_assertions, feature = "hot-reload"))]
    fn resume_after_reload(&self) {
        self.core.resume_after_reload();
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
        self.core.start(produce_value);
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Counts how often it is dropped, with as many words beside it as are asked for.
    struct Counted<const WORDS: usize>(Rc<Cell<u32>>, [u64; WORDS]);

    impl<const WORDS: usize> Drop for Counted<WORDS> {
        fn drop(&mut self) {
            self.0.set(self.0.get() + 1);
        }
    }

    /// Where the value held is, and whether that is in the place itself.
    fn place_of<TValue>(held: &HeldValue) -> (*const TValue, bool) {
        // SAFETY: the tests hold one type.
        let value = std::ptr::from_ref(unsafe { held.get::<TValue>() }.expect("a value is held"));
        (value, held.place.as_ptr_range().contains(&value.cast()))
    }

    fn a_value_goes_in_and_out<const WORDS: usize>(in_place: bool) {
        let dropped = Rc::new(Cell::new(0));
        let value = |mark: u64| Counted::<WORDS>(dropped.clone(), [mark; WORDS]);
        let mut held = HeldValue::NONE;
        // SAFETY: one type is held.
        unsafe {
            assert!(held.get::<Counted<WORDS>>().is_none());
            assert!(held.replace::<Counted<WORDS>>(None).is_none());
            assert!(held.replace(Some(value(1))).is_none());
            let first = place_of::<Counted<WORDS>>(&held);
            assert_eq!(first.1, in_place);
            // The value after it takes its place, or its box, and gives it back whole.
            let before = held.replace(Some(value(2))).expect("the first value");
            assert_eq!((before.1, dropped.get()), ([1; WORDS], 0));
            assert_eq!(place_of::<Counted<WORDS>>(&held), first);
            drop(before);
            assert_eq!(held.get::<Counted<WORDS>>().map(|value| value.1), Some([2; WORDS]));
            let last = held.replace::<Counted<WORDS>>(None).expect("the second value");
            assert_eq!((last.1, dropped.get()), ([2; WORDS], 1));
            assert!(held.get::<Counted<WORDS>>().is_none() && held.replace::<Counted<WORDS>>(None).is_none());
            drop(last);
        }
        assert_eq!((dropped.get(), Rc::strong_count(&dropped)), (2, 1));
    }

    #[test]
    fn a_held_value_is_in_place_or_in_one_box() {
        a_value_goes_in_and_out::<0>(true);
        a_value_goes_in_and_out::<2>(true);
        a_value_goes_in_and_out::<3>(false);
        a_value_goes_in_and_out::<20>(false);
    }

    /// The values most bindings hold need no box; one that lies on more than eight bytes has no place here, whatever its
    /// size is.
    #[test]
    fn numbers_strings_and_handles_have_room() {
        assert!(HeldValue::has_room::<bool>() && HeldValue::has_room::<Option<f64>>());
        assert!(HeldValue::has_room::<String>() && HeldValue::has_room::<Option<String>>());
        assert!(HeldValue::has_room::<Option<BoxedValue>>() && HeldValue::has_room::<()>());
        assert!(!HeldValue::has_room::<[f64; 4]>());
        #[repr(align(16))]
        struct Wide(#[allow(dead_code)] u8);
        assert!(!HeldValue::has_room::<Wide>());
        let mut held = HeldValue::NONE;
        // SAFETY: one type is held.
        unsafe {
            held.replace(Some(Wide(7)));
            assert!(held.get::<Wide>().is_some_and(|value| value.0 == 7 && std::ptr::from_ref(value).is_aligned()));
            held.replace::<Wide>(None);
        }
    }
}
