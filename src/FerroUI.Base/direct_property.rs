use crate::data::{BindingPriority, BindingValue};
use crate::ferro_property::{
    convert_property_value, take_boxed_value, unpack_binding_value, FerroPropertyInit, PropertyRoutes,
};
use crate::ferro_property_metadata::MetadataTable;
use crate::property_store::IValueEntry;
use crate::reactive::{IDisposable, IObservable};
use crate::{
    BoxedValue, ObjectType, DirectPropertyMetadata, DoNothingType, FerroObject, FerroProperty,
    FerroPropertyMetadata, FerroPropertyRegistry, PropertyValue, TypeInfo, UnsetValueType,
};
use std::any::Any;
use std::ops::Deref;
use std::rc::Rc;

/// Base class for direct properties.
///
/// Holds everything about a direct property that does not depend on the type
/// of its owner. Because every `ObjectType` is `#[repr(C)]` with `FerroObject`
/// at offset 0, the owner-typed getter and setter function pointers are stored
/// directly (checked via `owner`) instead of generating a per-`(TOwner, T)`
/// `DirectPropertyAccessor` trait vtable and shim.
pub struct DirectPropertyBase<T: PropertyValue> {
    base: FerroProperty,
    owner: &'static TypeInfo,
    metadata: MetadataTable<DirectPropertyMetadata<T>>,
    getter: unsafe fn(&FerroObject) -> T,
    setter: Option<unsafe fn(&FerroObject, T)>,
}

impl<T: PropertyValue> Deref for DirectPropertyBase<T> {
    type Target = FerroProperty;
    #[inline]
    fn deref(&self) -> &FerroProperty {
        &self.base
    }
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
    ) -> Self {
        let base = FerroProperty::new::<T>(
            name,
            owner_type,
            FerroPropertyInit { inherits: false, is_attached: false, is_direct: true, is_read_only: setter.is_none() },
            None,
        );
        Self {
            base,
            owner: owner_type,
            metadata: MetadataTable::new(owner_type, metadata),
            getter,
            setter,
        }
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
    ) -> Self {
        let metadata = metadata.map(|mut m| {
            use crate::ferro_property_metadata::PropertyMetadata;
            m.merge(&source.metadata.get(source_owner_type));
            m.freeze();
            m
        });
        Self {
            base: FerroProperty::for_added_owner(&source.base, owner_type, setter.is_none()),
            owner: owner_type,
            metadata: MetadataTable::for_added_owner(&source.metadata, owner_type, metadata),
            getter,
            setter,
        }
    }

    /// The untyped base of the property.
    #[inline]
    pub fn as_property(&'static self) -> &'static FerroProperty {
        &self.base
    }

    /// The class that registered this instance of the property.
    #[inline]
    pub fn owner(&self) -> &'static TypeInfo {
        self.owner
    }

    /// Gets the value of the property on the instance.
    #[inline]
    pub(crate) fn invoke_getter(&self, instance: &FerroObject) -> T {
        check_owner(&self.base, self.owner, instance);
        // SAFETY: `check_owner` verified `instance` derives from `self.owner`, which is
        // `#[repr(C)]` with `FerroObject` at offset 0.
        unsafe { (self.getter)(instance) }
    }

    /// Sets the value of the property on the instance.
    #[inline]
    pub(crate) fn invoke_setter(&self, instance: &FerroObject, value: BindingValue<T>) {
        let Some(setter) = self.setter else { read_only(&self.base) };
        if let Some(value) = value.into_option() {
            check_owner(&self.base, self.owner, instance);
            // SAFETY: `check_owner` verified `instance` derives from `self.owner`.
            unsafe { setter(instance, value) };
        }
    }

    /// Gets the unset value for the property on the specified type.
    pub fn get_unset_value(&self, type_: &'static TypeInfo) -> T {
        self.get_metadata(type_).unset_value().clone()
    }

    /// Gets the unset value for the property on the type of `owner`.
    pub fn get_unset_value_for(&self, owner: &FerroObject) -> T {
        self.get_unset_value(owner.get_type())
    }

    /// Gets the property metadata for the specified type.
    pub fn get_metadata(&self, type_: &'static TypeInfo) -> Rc<DirectPropertyMetadata<T>> {
        self.metadata.get(type_)
    }

    /// Gets the property metadata for the type of `owner`.
    pub fn get_metadata_for(&self, owner: &FerroObject) -> Rc<DirectPropertyMetadata<T>> {
        self.metadata.get(owner.get_type())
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

    #[track_caller]
    fn invalid_value(&self) -> ! {
        self.base.invalid_value_type()
    }
}

impl<T: PropertyValue> PropertyRoutes for DirectPropertyBase<T> {
    fn route_clear_value(&'static self, o: &FerroObject) {
        o.clear_direct_value(self);
    }

    fn route_coerce_default_value(&'static self, _o: &FerroObject) {
        // Direct properties are not coerced.
    }

    fn route_get_value(&'static self, o: &FerroObject) -> BoxedValue {
        Rc::new(o.get_direct_value(self))
    }

    fn route_get_base_value(&'static self, o: &FerroObject) -> BoxedValue {
        Rc::new(o.get_direct_value(self))
    }

    fn route_get_default_value(&'static self, type_: &'static TypeInfo) -> BoxedValue {
        Rc::new(self.get_unset_value(type_))
    }

    fn route_set_value(
        &'static self,
        o: &FerroObject,
        value: &dyn Any,
        _priority: BindingPriority,
    ) -> Option<Rc<dyn IDisposable>> {
        let this = self;
        if value.is::<UnsetValueType>() {
            o.clear_direct_value(this);
        } else if value.is::<DoNothingType>() {
        } else if let Some(v) = value.downcast_ref::<T>() {
            o.set_direct_value(this, v.clone());
        } else if let Some(v) = convert_property_value::<T>(self, value) {
            o.set_direct_value(this, v);
        } else {
            self.invalid_value();
        }
        None
    }

    fn route_set_current_value(&'static self, o: &FerroObject, value: &dyn Any) {
        self.route_set_value(o, value, BindingPriority::LocalValue);
    }

    fn route_set_direct_value_unchecked(&'static self, o: &FerroObject, entry: &dyn IValueEntry) {
        let mut value: Option<T> = None;
        if entry.try_get_value(&mut value) {
            if let Some(value) = value {
                o.set_direct_value_unchecked(self, BindingValue::new(value));
            }
        } else if let Some(boxed) = entry.get_value_boxed() {
            // An untyped entry (a binding expression): the value is already
            // converted to the property type, or is a marker. Data validation
            // is reported separately by the expression's sink.
            let value = match boxed.downcast_ref::<T>() {
                Some(value) => Some(value.clone()),
                None if boxed.is::<UnsetValueType>() => Some(self.get_unset_value_for(o)),
                None => None,
            };
            if let Some(value) = value {
                self.invoke_setter(o, BindingValue::new(value));
            }
        }
    }

    fn route_bind(
        &'static self,
        o: &FerroObject,
        source: Rc<dyn IObservable<BoxedValue>>,
        _priority: BindingPriority,
    ) -> Rc<dyn IDisposable> {
        o.bind_direct_untyped(self, source)
    }

    fn route_get_metadata(&'static self, type_: &'static TypeInfo) -> FerroPropertyMetadata {
        let metadata = self.get_metadata(type_);
        let base: &FerroPropertyMetadata = &metadata;
        base.clone()
    }

    fn route_unregister(&'static self, type_: &'static TypeInfo) {
        self.unregister(type_)
    }

    fn route_is_valid_value(&'static self, value: &dyn Any) -> bool {
        value.is::<T>()
    }

    fn as_any(&'static self) -> &'static dyn Any {
        self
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
        self.get_metadata_for(owner).enable_data_validation()
    }

    fn route_unpack_binding_value(&'static self, value: &dyn Any) -> Option<BindingValue<BoxedValue>> {
        unpack_binding_value::<T>(value)
    }

    fn route_set_direct_binding_value(&'static self, o: &FerroObject, value: BindingValue<BoxedValue>) {
        let kind = value.value_type();
        let (value, error) = value.into_value_and_error();
        let value = value.and_then(take_boxed_value::<T>);
        o.set_direct_value_unchecked(self, BindingValue::from_notification_parts(kind, value, error));
    }
}

/// A direct property: a property whose value is stored in a field of its
/// owner and accessed through a getter and an optional setter.
pub struct DirectProperty<TOwner: ObjectType, T: PropertyValue> {
    base: DirectPropertyBase<T>,
    getter: fn(&TOwner) -> T,
    setter: Option<fn(&TOwner, T)>,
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

    pub(crate) fn create(
        name: &str,
        getter: fn(&TOwner) -> T,
        setter: Option<fn(&TOwner, T)>,
        metadata: DirectPropertyMetadata<T>,
    ) -> &'static Self {
        Self::leak(Self {
            base: DirectPropertyBase::new(
                name,
                TOwner::TYPE,
                Self::erase_getter(getter),
                Self::erase_setter(setter),
                metadata,
            ),
            getter,
            setter,
        })
    }

    fn leak(property: Self) -> &'static Self {
        let property: &'static Self = Box::leak(Box::new(property));
        property.base.base.set_routes(&property.base);
        property
    }

    /// The getter function.
    #[inline]
    pub fn getter(&self) -> fn(&TOwner) -> T {
        self.getter
    }

    /// The setter function, if the property is writable.
    #[inline]
    pub fn setter(&self) -> Option<fn(&TOwner, T)> {
        self.setter
    }

    /// Registers the direct property on another class, with accessors for
    /// that class. The new property shares the identity of this one.
    pub fn add_owner<TNewOwner: ObjectType>(
        &'static self,
        getter: fn(&TNewOwner) -> T,
        setter: Option<fn(&TNewOwner, T)>,
        metadata: Option<DirectPropertyMetadata<T>>,
    ) -> &'static DirectProperty<TNewOwner, T> {
        let result = DirectProperty::<TNewOwner, T>::leak(DirectProperty {
            base: DirectPropertyBase::for_added_owner(
                &self.base,
                TOwner::TYPE,
                TNewOwner::TYPE,
                DirectProperty::<TNewOwner, T>::erase_getter(getter),
                DirectProperty::<TNewOwner, T>::erase_setter(setter),
                metadata,
            ),
            getter,
            setter,
        });
        FerroPropertyRegistry::instance().register(TNewOwner::TYPE, result);
        result
    }
}

/// The getter and setter of a direct property with the class that declares them, the class erased
/// from the type: what [`FerroProperty::register_direct_erased`] registers a property with. Made
/// from the accessors of the class by [`new`](Self::new), which is inlined: a crate that only
/// passes them to a function of another crate compiles nothing generic over the value type.
pub struct DirectAccessors<T: PropertyValue> {
    owner: &'static TypeInfo,
    getter: unsafe fn(&FerroObject) -> T,
    setter: Option<unsafe fn(&FerroObject, T)>,
}

impl<T: PropertyValue> DirectAccessors<T> {
    /// The accessors of a direct property of the class `TOwner`; `setter` is `None` for a
    /// read-only property.
    #[inline(always)]
    pub fn new<TOwner: ObjectType>(getter: fn(&TOwner) -> T, setter: Option<fn(&TOwner, T)>) -> Self {
        Self {
            owner: TOwner::TYPE,
            getter: DirectProperty::<TOwner, T>::erase_getter(getter),
            setter: DirectProperty::<TOwner, T>::erase_setter(setter),
        }
    }

    /// The class that declares the accessors.
    #[inline]
    pub fn owner(&self) -> &'static TypeInfo {
        self.owner
    }
}

/// A value type whose own crate compiles the code of its direct properties for the classes of
/// every crate: the routes of a property, its metadata, the boxing of its values and the raising
/// of its changes, which are generic over the value type. A class declares such a property with
/// [`FerroProperty::register_direct_shared`] and sets its field with
/// [`FerroObject::set_and_raise_cell_shared`], which are inlined into calls of the functions of
/// this trait, so its crate compiles none of that code. Without the trait each crate that declares
/// a property of the type compiles the code again, since a build without shared generics compiles
/// a generic instance once per crate that uses it (docs/binary-size.md, section 10, rule 6).
///
/// The implementation, in the crate of the type, is two functions that are not generic, each the
/// call of the generic function it stands for:
///
/// ```ignore
/// impl SharedDirectValue for DensityStyle {
///     #[inline(never)]
///     fn register_direct_property(
///         name: &str,
///         accessors: DirectAccessors<Self>,
///         unset_value: Self,
///     ) -> &'static DirectPropertyBase<Self> {
///         FerroProperty::register_direct_erased(name, accessors, unset_value)
///     }
///
///     #[inline(never)]
///     fn set_direct_cell(
///         object: &FerroObject,
///         property: &'static DirectPropertyBase<Self>,
///         field: &Cell<Self>,
///         value: Self,
///     ) -> bool {
///         object.set_and_raise_cell(property, field, value)
///     }
/// }
/// ```
pub trait SharedDirectValue: PropertyValue + Copy {
    /// Registers a direct property of the type on the class of `accessors`:
    /// [`FerroProperty::register_direct_erased`].
    fn register_direct_property(
        name: &str,
        accessors: DirectAccessors<Self>,
        unset_value: Self,
    ) -> &'static DirectPropertyBase<Self>;

    /// Sets `field`, the field of the direct property `property` of `object`, to `value` and
    /// raises the change when the value changes: [`FerroObject::set_and_raise_cell`].
    fn set_direct_cell(
        object: &FerroObject,
        property: &'static DirectPropertyBase<Self>,
        field: &std::cell::Cell<Self>,
        value: Self,
    ) -> bool;
}

impl<T: PropertyValue> DirectPropertyBase<T> {
    /// Creates the property of the class of `accessors` and registers it on the class
    /// ([`FerroProperty::register_direct_erased`]).
    pub(crate) fn register_erased(
        name: &str,
        accessors: DirectAccessors<T>,
        metadata: DirectPropertyMetadata<T>,
    ) -> &'static Self {
        let DirectAccessors { owner, getter, setter } = accessors;
        let property: &'static Self = Box::leak(Box::new(Self::new(name, owner, getter, setter, metadata)));
        property.base.set_routes(property);
        FerroPropertyRegistry::instance().register(owner, property);
        property
    }
}

// The owner check and failures of the accessors, compiled once instead of once for each owner and value type.

#[inline]
fn check_owner(property: &FerroProperty, owner: &'static TypeInfo, instance: &FerroObject) {
    if !owner.is_assignable_from(instance.get_type()) {
        not_an_owner(property, owner, instance);
    }
}

#[cold]
#[inline(never)]
fn not_an_owner(property: &FerroProperty, owner: &'static TypeInfo, instance: &FerroObject) -> ! {
    panic!(
        "property '{}' is registered on {}, which {} does not derive from",
        property.name(),
        owner,
        instance.get_type()
    )
}

#[cold]
#[inline(never)]
pub(crate) fn read_only(property: &FerroProperty) -> ! {
    panic!("The property {} is readonly.", property.name())
}

/// Type-erased view of a direct property used by the registry.
pub(crate) trait DirectPropertyDyn: 'static {
    fn as_property(&self) -> &FerroProperty;
    fn as_any(&self) -> &dyn Any;
}

impl<T: PropertyValue> DirectPropertyDyn for DirectPropertyBase<T> {
    fn as_property(&self) -> &FerroProperty {
        &self.base
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
