use crate::data::{BindingError, BindingValue, BindingValueType};
use crate::ferro_property::{own_box, take_boxed_value, unpack_binding_value, FerroPropertyInit, PropertyRoutes};
use crate::ferro_property_metadata::MetadataTable;
use crate::property_store::IValueEntry;
use crate::{
    BoxedValue, ObjectType, DirectPropertyMetadata, DoNothingType, FerroObject, FerroProperty,
    FerroPropertyMetadata, FerroPropertyRegistry, PropertyValue, TypeInfo, UnsetValueType,
};
use std::any::Any;
use std::marker::PhantomData;
use std::ops::Deref;
use std::rc::Rc;

/// Base class for direct properties.
///
/// Holds everything about a direct property that does not depend on the type
/// of its owner. Because every `ObjectType` is `#[repr(C)]` with `FerroObject`
/// at offset 0, the owner-typed getter and setter function pointers are stored
/// directly (checked via the owner type of the property) instead of generating a
/// per-`(TOwner, T)` `DirectPropertyAccessor` trait vtable and shim.
///
/// The parts are in their order: code that reads only what all value types have
/// is the same for each of them, and is there once.
#[repr(C)]
pub struct DirectPropertyBase<T: PropertyValue> {
    base: FerroProperty,
    getter: unsafe fn(&FerroObject) -> T,
    setter: Option<unsafe fn(&FerroObject, T)>,
    metadata: MetadataTable<DirectPropertyMetadata<T>>,
}

impl<T: PropertyValue> Deref for DirectPropertyBase<T> {
    type Target = FerroProperty;
    #[inline]
    fn deref(&self) -> &FerroProperty {
        &self.base
    }
}

/// What the setter of a direct property is called with by code that does not know the type of its values.
pub(crate) enum DirectInput<'a> {
    /// The unset value of the property.
    Unset,
    /// A copy of a value of the value type.
    Copy(&'a dyn Any),
    /// The value of a box that holds one of the value type itself ([`own_box`]).
    Own(BoxedValue),
    /// The value an entry writes into an `Option` of the value type.
    Entry(&'a dyn IValueEntry),
}

impl<T: PropertyValue> DirectPropertyBase<T> {
    // These fields depend on the value type and owner identity, but not the
    // owner's Rust type. Keep their construction shared across owner types.
    #[cold]
    #[inline(never)]
    fn new(
        name: &str,
        owner_type: &'static TypeInfo,
        getter: unsafe fn(&FerroObject) -> T,
        setter: Option<unsafe fn(&FerroObject, T)>,
        metadata: DirectPropertyMetadata<T>,
    ) -> &'static Self {
        let base = FerroProperty::new::<T>(
            name,
            owner_type,
            FerroPropertyInit { inherits: false, is_attached: false, is_direct: true, is_read_only: setter.is_none() },
            None,
        );
        Self::leak(Self { base, getter, setter, metadata: MetadataTable::new(owner_type, metadata) })
    }

    #[cold]
    #[inline(never)]
    fn for_added_owner(
        source: &Self,
        source_owner_type: &'static TypeInfo,
        owner_type: &'static TypeInfo,
        getter: unsafe fn(&FerroObject) -> T,
        setter: Option<unsafe fn(&FerroObject, T)>,
        metadata: Option<DirectPropertyMetadata<T>>,
    ) -> &'static Self {
        let metadata = metadata.map(|mut m| {
            use crate::ferro_property_metadata::PropertyMetadata;
            m.merge(&source.get_metadata(source_owner_type));
            m.freeze();
            m
        });
        Self::leak(Self {
            base: FerroProperty::for_added_owner(&source.base, owner_type, setter.is_none()),
            getter,
            setter,
            metadata: MetadataTable::for_added_owner(&source.metadata, owner_type, metadata),
        })
    }

    fn leak(property: Self) -> &'static Self {
        let property: &'static Self = Box::leak(Box::new(property));
        property.base.set_routes(property);
        property
    }

    /// The untyped base of the property.
    #[inline]
    pub fn as_property(&'static self) -> &'static FerroProperty {
        &self.base
    }

    /// The class that registered this instance of the property.
    #[inline]
    pub fn owner(&self) -> &'static TypeInfo {
        self.base.owner_type()
    }

    /// The property as the class of `o` has it, whose accessors may be called on `o`; `None` where it was refused.
    #[inline]
    pub(crate) fn on(&'static self, o: &FerroObject) -> Option<&'static Self> {
        if std::ptr::eq(self.base.owner_type(), o.get_type()) {
            return Some(self);
        }
        let found = address_on(o, &self.base);
        // SAFETY: a direct property with the value type of this one, or null.
        unsafe { found.cast::<Self>().as_ref() }
    }

    /// The value of the property on `o`.
    #[inline]
    pub(crate) fn get_on(&'static self, o: &FerroObject) -> T {
        match self.on(o) {
            // SAFETY: `o` is of the class the getter is for, which is `#[repr(C)]` with `FerroObject` at offset 0.
            Some(property) => unsafe { (property.getter)(o) },
            None => self.get_unset_value_for(o),
        }
    }

    /// Sets the value of the property on `o`.
    #[inline]
    pub(crate) fn set_on(&'static self, o: &FerroObject, value: T) {
        let Some(property) = self.on(o) else { return };
        match property.setter {
            // SAFETY: as in `get_on`.
            Some(setter) => unsafe { setter(o, value) },
            None => read_only(&property.base),
        }
    }

    /// Calls the setter of this very property, whatever the class of `o` has for it.
    pub(crate) fn write(&self, o: &FerroObject, value: T) {
        if may_write(&self.base, o) {
            if let Some(setter) = self.setter {
                // SAFETY: `may_write` says that `o` is of the class the setter is for.
                unsafe { setter(o, value) };
            }
        }
    }

    /// Gets the unset value for the property on the specified type.
    #[inline(never)]
    pub fn get_unset_value(&self, type_: &'static TypeInfo) -> T {
        self.get_metadata(type_).unset_value().clone()
    }

    /// Gets the unset value for the property on the type of `owner`.
    pub fn get_unset_value_for(&self, owner: &FerroObject) -> T {
        self.get_unset_value(owner.get_type())
    }

    /// Gets the property metadata for the specified type.
    pub fn get_metadata(&self, type_: &'static TypeInfo) -> Rc<DirectPropertyMetadata<T>> {
        self.metadata.get_seldom(type_)
    }

    /// Gets the property metadata for the type of `owner`.
    pub fn get_metadata_for(&self, owner: &FerroObject) -> Rc<DirectPropertyMetadata<T>> {
        self.get_metadata(owner.get_type())
    }

    /// Overrides the metadata for the property on class `TOwner`.
    pub fn override_metadata<TOwner: ObjectType>(&self, metadata: DirectPropertyMetadata<T>) {
        self.override_metadata_for(TOwner::TYPE, metadata);
    }

    /// Overrides the metadata for the property on the specified type.
    pub fn override_metadata_for(&self, type_: &'static TypeInfo, metadata: DirectPropertyMetadata<T>) {
        self.metadata.override_metadata(self.name(), type_, metadata);
    }

    /// Removes the metadata registered for the specified type.
    pub fn unregister(&self, type_: &'static TypeInfo) {
        self.metadata.unregister(type_);
    }
}

impl<T: PropertyValue> PropertyRoutes for DirectPropertyBase<T> {
    fn route_get_value(&'static self, o: &FerroObject) -> BoxedValue {
        Rc::new(o.get_direct_value(self))
    }

    fn route_get_default_value(&'static self, type_: &'static TypeInfo) -> BoxedValue {
        Rc::new(self.get_unset_value(type_))
    }

    fn route_get_metadata(&'static self, type_: &'static TypeInfo) -> FerroPropertyMetadata {
        self.metadata.read(type_, |metadata| FerroPropertyMetadata::clone(metadata))
    }

    fn route_unregister(&'static self, type_: &'static TypeInfo) {
        self.unregister(type_)
    }

    fn route_copy_value(&'static self, value: &dyn Any, out: &mut dyn Any) -> bool {
        match (value.downcast_ref::<T>(), out.downcast_mut::<Option<T>>()) {
            (Some(value), Some(out)) => {
                *out = Some(value.clone());
                true
            }
            _ => false,
        }
    }

    fn route_box_value(&'static self, value: &dyn Any) -> Option<BoxedValue> {
        value.downcast_ref::<T>().map(|value| Rc::new(value.clone()) as BoxedValue)
    }

    fn route_enable_data_validation(&'static self, owner: &FerroObject) -> Option<bool> {
        self.metadata.read(owner.get_type(), |metadata| metadata.enable_data_validation())
    }

    fn route_unpack_binding_value(&'static self, value: &dyn Any) -> Option<BindingValue<BoxedValue>> {
        unpack_binding_value::<T>(value)
    }

    fn route_write_direct(&'static self, o: &FerroObject, input: DirectInput<'_>) -> bool {
        let value = match input {
            DirectInput::Unset => Some(self.get_unset_value_for(o)),
            DirectInput::Copy(value) => value.downcast_ref::<T>().cloned(),
            DirectInput::Own(value) => take_boxed_value(value),
            DirectInput::Entry(entry) => {
                let mut value: Option<T> = None;
                entry.try_get_value(&mut value);
                value
            }
        };
        let Some(value) = value else { return false };
        self.write(o, value);
        true
    }
}

/// A direct property: a property whose value is stored in a field of its
/// owner and accessed through a getter and an optional setter.
///
/// The accessors are those of the [base](DirectPropertyBase), which knows the
/// class they are for: this type says it to the compiler and has nothing of its own.
#[repr(transparent)]
pub struct DirectProperty<TOwner: ObjectType, T: PropertyValue> {
    base: DirectPropertyBase<T>,
    owner: PhantomData<fn(&TOwner)>,
}

impl<TOwner: ObjectType, T: PropertyValue> Deref for DirectProperty<TOwner, T> {
    type Target = DirectPropertyBase<T>;
    #[inline]
    fn deref(&self) -> &DirectPropertyBase<T> {
        &self.base
    }
}

impl<TOwner: ObjectType, T: PropertyValue> DirectProperty<TOwner, T> {
    #[inline(always)]
    fn erase_getter(getter: fn(&TOwner) -> T) -> unsafe fn(&FerroObject) -> T {
        // SAFETY: `TOwner` is `Sized` and `#[repr(C)]` with `FerroObject` at offset 0, so
        // `&TOwner` and `&FerroObject` have identical thin-pointer ABI. Callers check
        // `instance.get_type().is_assignable_to(TOwner::TYPE)` before invoking.
        unsafe { std::mem::transmute::<fn(&TOwner) -> T, unsafe fn(&FerroObject) -> T>(getter) }
    }

    #[inline(always)]
    fn erase_setter(setter: Option<fn(&TOwner, T)>) -> Option<unsafe fn(&FerroObject, T)> {
        // SAFETY: same thin-pointer ABI guarantee as `erase_getter`.
        setter.map(|s| unsafe { std::mem::transmute::<fn(&TOwner, T), unsafe fn(&FerroObject, T)>(s) })
    }

    /// The view of `base`, whose accessors are those of `TOwner`.
    #[inline(always)]
    fn from_base(base: &'static DirectPropertyBase<T>) -> &'static Self {
        // SAFETY: the view is a transparent wrapper of the property it is made of.
        unsafe { &*(base as *const DirectPropertyBase<T> as *const Self) }
    }

    /// Creates a property that is not registered, for tests.
    #[cfg(test)]
    pub(crate) fn create(
        name: &str,
        getter: fn(&TOwner) -> T,
        setter: Option<fn(&TOwner, T)>,
        metadata: DirectPropertyMetadata<T>,
    ) -> &'static Self {
        let (getter, setter) = (Self::erase_getter(getter), Self::erase_setter(setter));
        Self::from_base(DirectPropertyBase::new(name, TOwner::TYPE, getter, setter, metadata))
    }

    /// Creates the property and registers it on its class.
    #[inline]
    pub(crate) fn register(
        name: &str,
        getter: fn(&TOwner) -> T,
        setter: Option<fn(&TOwner, T)>,
        metadata: DirectPropertyMetadata<T>,
    ) -> &'static Self {
        let (getter, setter) = (Self::erase_getter(getter), Self::erase_setter(setter));
        let base = DirectPropertyBase::new(name, TOwner::TYPE, getter, setter, metadata);
        publish(&base.base);
        Self::from_base(base)
    }

    /// The getter function.
    #[inline]
    pub fn getter(&self) -> fn(&TOwner) -> T {
        // SAFETY: the way back of `erase_getter`, which made it for this class.
        unsafe { std::mem::transmute::<unsafe fn(&FerroObject) -> T, fn(&TOwner) -> T>(self.base.getter) }
    }

    /// The setter function, if the property is writable.
    #[inline]
    pub fn setter(&self) -> Option<fn(&TOwner, T)> {
        // SAFETY: the way back of `erase_setter`, which made it for this class.
        self.base.setter.map(|s| unsafe { std::mem::transmute::<unsafe fn(&FerroObject, T), fn(&TOwner, T)>(s) })
    }

    /// Registers the direct property on another class, with accessors for
    /// that class. The new property shares the identity of this one.
    pub fn add_owner<TNewOwner: ObjectType>(
        &'static self,
        getter: fn(&TNewOwner) -> T,
        setter: Option<fn(&TNewOwner, T)>,
        metadata: Option<DirectPropertyMetadata<T>>,
    ) -> &'static DirectProperty<TNewOwner, T> {
        let base = DirectPropertyBase::for_added_owner(
            &self.base,
            TOwner::TYPE,
            TNewOwner::TYPE,
            DirectProperty::<TNewOwner, T>::erase_getter(getter),
            DirectProperty::<TNewOwner, T>::erase_setter(setter),
            metadata,
        );
        publish(&base.base);
        DirectProperty::from_base(base)
    }
}

// What does not depend on the type of the values is below, once for all direct properties: the search for the property a class has, the checks
// of the accessors with their failures, and the untyped access.

/// Registers a new property on its class.
#[inline(never)]
fn publish(property: &'static FerroProperty) {
    FerroPropertyRegistry::instance().register_core(property.owner_type(), property);
}

/// The direct property that the class of `o` has for the identity of `property`, whose accessors may be called on `o`; `None` where it was
/// refused.
fn property_on(o: &FerroObject, property: &'static FerroProperty) -> Option<&'static FerroProperty> {
    let found = FerroPropertyRegistry::instance().direct_of(o.get_type(), property.id());
    match found.filter(|found| found.property_type() == property.property_type()) {
        Some(found) => is_owner(found, o).then_some(found),
        None => {
            crate::ferro_property_registry::direct_not_registered(property.owner_type(), property, o);
            None
        }
    }
}

/// [`property_on`] as the address of the whole typed property, null for `None`.
#[inline(never)]
fn address_on(o: &FerroObject, property: &'static FerroProperty) -> *const () {
    match property_on(o, property) {
        // The routes of a direct property are the property itself.
        Some(found) => (found.routes() as *const dyn PropertyRoutes).cast(),
        None => std::ptr::null(),
    }
}

/// Whether `o` is of the class the accessors of `property` are for: nothing else may be given to them.
fn is_owner(property: &FerroProperty, o: &FerroObject) -> bool {
    let is_owner = property.owner_type().is_assignable_from(o.get_type());
    if !is_owner {
        not_an_owner(property, o);
    }
    is_owner
}

/// Whether the setter of `property` may be called on `o`.
#[inline(never)]
fn may_write(property: &FerroProperty, o: &FerroObject) -> bool {
    if property.is_read_only() {
        read_only(property);
        return false;
    }
    is_owner(property, o)
}

#[cold]
#[inline(never)]
fn not_an_owner(property: &FerroProperty, o: &FerroObject) {
    crate::refuse!(
        Argument,
        (),
        "property '{}' is registered on {}, which {} does not derive from",
        property.name(),
        property.owner_type(),
        o.get_type()
    )
}

#[cold]
#[inline(never)]
pub(crate) fn read_only(property: &FerroProperty) {
    crate::refuse!(Argument, (), "The property {} is readonly.", property.name())
}

/// The property as the class of `o` has it, for a binding, which writes it.
pub(crate) fn property_to_bind(o: &FerroObject, property: &'static FerroProperty) -> Option<&'static FerroProperty> {
    let property = property_on(o, property)?;
    if property.is_read_only() {
        read_only(property);
        return None;
    }
    Some(property)
}

/// Resets a direct property to its unset value.
pub(crate) fn clear(o: &FerroObject, property: &'static FerroProperty) {
    if let Some(property) = property_on(o, property) {
        property.routes().route_write_direct(o, DirectInput::Unset);
    }
}

/// Sets a direct property from an untyped value: one of its value type, a marker, or one that converts.
pub(crate) fn set_untyped(o: &FerroObject, property: &'static FerroProperty, value: &dyn Any) {
    let input = if value.type_id() == property.property_type() {
        DirectInput::Copy(value)
    } else if value.is::<UnsetValueType>() {
        DirectInput::Unset
    } else if value.is::<DoNothingType>() {
        return;
    } else {
        match converted(property, value) {
            Some(value) => DirectInput::Own(value),
            None => return property.invalid_value_type(),
        }
    };
    if let Some(property) = property_on(o, property) {
        property.routes().route_write_direct(o, input);
    }
}

/// `value`, converted to the value type of `property`. What the conversion made besides is gone before the setter is called.
fn converted(property: &FerroProperty, value: &dyn Any) -> Option<BoxedValue> {
    let converted = crate::data::core::ValueTypes::try_convert_implicit(value, property.property_type())?;
    let value = converted.as_any();
    (value.type_id() == property.property_type()).then(|| own_box(property, &converted, value))
}

/// Sets a direct property from an entry of the store, a binding, whose value changed.
pub(crate) fn set_from_entry(o: &FerroObject, property: &'static FerroProperty, entry: &dyn IValueEntry) {
    let routes = property.routes();
    if routes.route_write_direct(o, DirectInput::Entry(entry)) {
        tell_validation(o, property, BindingValueType::VALUE, None);
    } else if let Some(value) = entry.get_value_boxed() {
        // An untyped entry (a binding expression): the value is already converted to the property type, or is a marker. Data validation is
        // reported separately by the expression's sink.
        let input = if value.is::<UnsetValueType>() { DirectInput::Unset } else { DirectInput::Copy(value.as_any()) };
        routes.route_write_direct(o, input);
    }
}

/// Sets a direct property from what an untyped binding gave: its value, if it has one, is in a box that holds one of the value type itself.
pub(crate) fn set_binding_value(o: &FerroObject, property: &'static FerroProperty, value: BindingValue<BoxedValue>) {
    let kind = value.value_type();
    let (value, error) = value.into_value_and_error();
    let input = match value {
        Some(value) if sets(kind) => Some(DirectInput::Own(value)),
        None if sets_unset(kind) => Some(DirectInput::Unset),
        _ => None,
    };
    if let Some(input) = input {
        property.routes().route_write_direct(o, input);
    }
    tell_validation(o, property, kind, error);
}

/// Whether the value of a binding value of this kind sets a property: not that of the flag combinations no binding value has.
pub(crate) fn sets(kind: BindingValueType) -> bool {
    matches!(
        kind,
        BindingValueType::UNSET_VALUE
            | BindingValueType::BINDING_ERROR
            | BindingValueType::VALUE
            | BindingValueType::BINDING_ERROR_WITH_FALLBACK
            | BindingValueType::DATA_VALIDATION_ERROR
            | BindingValueType::DATA_VALIDATION_ERROR_WITH_FALLBACK
    )
}

/// Whether a binding value of this kind that has no value sets a property to its unset value.
pub(crate) fn sets_unset(kind: BindingValueType) -> bool {
    matches!(kind, BindingValueType::UNSET_VALUE | BindingValueType::BINDING_ERROR)
}

/// Tells an object that validates the data of a property what a binding of it gave.
#[inline(never)]
pub(crate) fn tell_validation(
    o: &FerroObject,
    property: &'static FerroProperty,
    kind: BindingValueType,
    error: Option<BindingError>,
) {
    if property.routes().route_enable_data_validation(o) == Some(true) {
        o.on_update_data_validation(property, kind, error);
    }
}
