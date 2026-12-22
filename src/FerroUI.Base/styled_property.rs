use crate::data::{BindingError, BindingNotification, BindingPriority, BindingValue, BindingValueType};
use crate::ferro_property::{
    box_enum_member, copy_converted_property_value, lend_enum_member, own_box, take_boxed_value, BoxedPayloadSlot,
    FerroPropertyInit, NotifyingCallback, PayloadSlot, PropertyRoutes,
};
use crate::ferro_property_metadata::MetadataTable;
use crate::property_store::{EffectiveValueDyn, IValueEntry};
use crate::reactive::{IDisposable, IObservable};
use crate::{
    AnyValue, BoxedValue, ObjectType, DoNothingType, FerroObject, FerroProperty, FerroPropertyMetadata,
    EnumMembers, EnumValue, FerroPropertyRegistry, StyledPropertyMetadata, StyledValue, TypeInfo,
    UnsetValueType,
};
use std::any::{Any, TypeId};
use std::cell::{Cell, OnceCell, RefCell};
use std::marker::PhantomData;
use std::ops::Deref;
use std::rc::Rc;

/// A styled property: a property whose value is held by the property store
/// and can come from local values, styles, templates, animations, bindings and
/// inheritance, resolved by priority.
///
/// It is a typed view of its [`StoredProperty`], which knows the values as the property store
/// keeps them ([`StyledValue::Storage`]): what a property does is compiled once for each storage
/// type, not once for each value type (docs/binary-size.md, section 4.40).
#[repr(transparent)]
pub struct StyledProperty<T: StyledValue> {
    stored: StoredProperty<T::Storage>,
    values: PhantomData<T>,
}

/// A styled property as the property store sees it: with the values of the storage type `S`
/// ([`StyledValue::Storage`]) of its value type. What still depends on the value type is in its
/// [`ValueForm`].
pub(crate) struct StoredProperty<S: 'static> {
    base: FerroProperty,
    /// The routes of the property, shared code for every value type.
    routes: StyledRoutes,
    /// What the value type of the property has of its own.
    form: &'static ValueForm<S>,
    metadata: MetadataTable<StyledPropertyMetadata<S>>,
    /// For performance, the default value is cached while there is only one,
    /// avoiding a metadata lookup that may walk the class hierarchy.
    single_default_value: RefCell<Option<S>>,
    validate: Option<Box<dyn Fn(&S) -> bool>>,
    /// Whether any metadata registered for this property carries a coercion callback.
    has_coercion: Cell<bool>,
}

/// What a value type has of its own, for the code that is compiled once for its storage type `S`:
/// a constant for each value type.
pub(crate) struct ValueForm<S: 'static> {
    /// The value type and its name.
    value_type: fn() -> (TypeId, &'static str),
    /// The members of the value type, when it is an enumeration ([`StyledValue::MEMBERS`]).
    members: fn() -> Option<&'static EnumMembers>,
    /// How a value is kept as one of another type; `None` for a type that is its own storage type,
    /// and for an enumeration with a table of its members, which is all there is to know of it.
    conversion: Option<Conversion<S>>,
    /// The parts of a binding value of the value type.
    binding_parts: for<'a> fn(&'a dyn Any) -> Option<BindingParts<'a>>,
}

/// The way between a value type and its storage type `S`.
struct Conversion<S: 'static> {
    /// A value of the value type as the store keeps it; `None` for a value of another type.
    store: fn(&dyn Any) -> Option<S>,
    /// A stored value in a box of a value of the value type.
    boxed: fn(S) -> BoxedValue,
    /// Lends a stored value as a value of the value type.
    lend: fn(&S, &mut dyn FnMut(&dyn AnyValue)),
}

/// The parts of a `BindingValue` of any value type, lent.
pub(crate) struct BindingParts<'a> {
    kind: BindingValueType,
    value: Option<&'a dyn Any>,
    error: Option<&'a BindingError>,
}

/// The constants of the value type `T`.
struct FormOf<T>(PhantomData<T>);

impl<T: StyledValue> FormOf<T> {
    const FORM: ValueForm<T::Storage> = ValueForm {
        value_type: || (TypeId::of::<T>(), std::any::type_name::<T>()),
        members: T::members,
        // A storage type that is not shared has one value type, itself.
        conversion: if T::Storage::SHARED_STORAGE && !T::HAS_MEMBERS {
            Some(Conversion {
                store: |value| value.downcast_ref::<T>().map(|value| value.clone().into_storage()),
                // SAFETY: the store of a property of `T` has only what `T::into_storage` made.
                boxed: |value| Rc::new(unsafe { T::from_storage_trusted(value) }),
                // SAFETY: as above.
                lend: |value, f| unsafe { T::with_storage_trusted(value, |value| f(value)) },
            })
        } else {
            None
        },
        binding_parts: |value| {
            let value = value.downcast_ref::<BindingValue<T>>()?;
            Some(BindingParts {
                kind: value.value_type(),
                value: if value.has_value() { Some(value.value()) } else { None },
                error: value.error(),
            })
        },
    };
}

impl<S: 'static> ValueForm<S> {
    /// The form of the value type `T`.
    pub(crate) const fn of<T: StyledValue<Storage = S>>() -> &'static Self {
        const { &FormOf::<T>::FORM }
    }
}

impl<S: 'static> StoredProperty<S> {
    /// The untyped base of the property.
    #[inline]
    pub(crate) fn as_property(&'static self) -> &'static FerroProperty {
        &self.base
    }

    #[inline]
    pub(crate) fn is_valid(&self, value: &S) -> bool {
        match &self.validate {
            Some(validate) => validate(value),
            None => true,
        }
    }

    /// Whether any metadata override on this property defines a coercion callback.
    #[inline]
    pub(crate) fn has_any_coercion(&self) -> bool {
        self.has_coercion.get()
    }
}

impl<S: StyledValue> StoredProperty<S> {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn create(
        name: &str,
        owner_type: &'static TypeInfo,
        host_type: &'static TypeInfo,
        metadata: StyledPropertyMetadata<S>,
        inherits: bool,
        validate: Option<Box<dyn Fn(&S) -> bool>>,
        notifying: Option<NotifyingCallback>,
        is_attached: bool,
        form: &'static ValueForm<S>,
    ) -> &'static Self {
        let default_value = metadata.default_value().clone();
        let has_coercion = metadata.coercion().is_some();
        if let Some(validate) = &validate {
            if !validate(&default_value) {
                default_not_valid(name);
            }
        }
        let (property_type, property_type_name) = (form.value_type)();
        debug_assert!(
            S::SHARED_STORAGE || property_type == TypeId::of::<S>(),
            "a storage type that is not shared has one value type"
        );
        let init = FerroPropertyInit { inherits, is_attached, is_direct: false, is_read_only: false };
        let property: &'static Self = Box::leak(Box::new(Self {
            base: FerroProperty::new_core(name, owner_type, init, notifying, property_type, property_type_name)
                .with_members((form.members)())
                .with_validation(validate.is_some()),
            routes: StyledRoutes::new(),
            form,
            metadata: MetadataTable::new(host_type, metadata),
            single_default_value: RefCell::new(Some(default_value)),
            validate,
            has_coercion: Cell::new(has_coercion),
        }));
        // The property has its address now: its routes and its codec know it.
        install_styled_routes(&property.base, &property.routes, property);
        property
    }

    /// Gets the default value for the property on the type of `owner`.
    #[inline(always)]
    pub(crate) fn get_default_value_for(&self, owner: &FerroObject) -> S {
        self.default_for(|| owner.get_type())
    }

    // Inlined into every read of a value: an unset property is the common case of the reads of a
    // layout pass, per child. With `#[inline]` alone it became a call of its own when the typed
    // read of the codec added a caller (`PanelMeasureArrange`, +3 % instructions, #997).
    // The metadata lookup (a table search and an `Rc`) is out of line, so the always-inlined read
    // stays small enough for every caller of `ValueStore::get_value`.
    #[inline(always)]
    fn default_for(&self, host: impl FnOnce() -> &'static TypeInfo) -> S {
        if let Some(value) = &*self.single_default_value.borrow() {
            return value.clone();
        }
        self.metadata_default(host())
    }

    // The default of a property whose metadata is overridden for some class: the cold branch of
    // `default_for`.
    #[inline(never)]
    fn metadata_default(&self, type_: &'static TypeInfo) -> S {
        self.metadata.get(type_).default_value().clone()
    }

    /// Gets the property metadata for the type of `owner`.
    #[inline]
    pub(crate) fn get_metadata_for(&self, owner: &FerroObject) -> Rc<StyledPropertyMetadata<S>> {
        self.metadata.get(owner.get_type())
    }

    /// Overrides the metadata for the property on the specified type.
    pub(crate) fn override_metadata_for(&self, type_: &'static TypeInfo, metadata: StyledPropertyMetadata<S>) {
        if metadata.has_default_value() && !self.is_valid(metadata.default_value()) {
            default_not_valid(self.base.name());
        }
        if metadata.coercion().is_some() {
            self.has_coercion.set(true);
        }
        let new_default = metadata.has_default_value().then(|| metadata.default_value().clone());
        self.metadata.override_metadata(self.base.name(), type_, metadata);
        let mut single = self.single_default_value.borrow_mut();
        if let Some(new_default) = new_default {
            if single.as_ref() != Some(&new_default) {
                *single = None;
            }
        }
    }

    /// `value`, of the value type, as the store keeps it; `None` for a value of another type.
    #[inline]
    fn stored_of(&self, value: &dyn Any) -> Option<S> {
        // Decided when the function is compiled: a type that is its own storage type, and the
        // members of an enumeration, which are read as numbers with one check of their type.
        if S::SHARED_STORAGE {
            if let Some(conversion) = &self.form.conversion {
                return (conversion.store)(value);
            }
            if TypeId::of::<S>() == TypeId::of::<EnumValue>() {
                if value.type_id() != self.base.property_type() {
                    return None;
                }
                let members = self.base.members()?;
                // SAFETY: `value` is of the type of the property, whose members these are.
                let number = EnumValue::new(unsafe { members.number_trusted(value) });
                return (&number as &dyn Any).downcast_ref::<S>().cloned();
            }
        }
        value.downcast_ref::<S>().cloned()
    }

    /// `stored` in a box of its own, as a value of the value type.
    fn boxed_of(&self, stored: S) -> BoxedValue {
        if S::SHARED_STORAGE {
            if let Some(conversion) = &self.form.conversion {
                return (conversion.boxed)(stored);
            }
            if let (Some(members), Some(number)) = (self.base.members(), number_of(&stored)) {
                let index = members.index_of(number).expect("a stored number of an enumeration is one of a member");
                return box_enum_member(members, index).expect("the index of a member");
            }
        }
        Rc::new(stored)
    }

    /// Lends `stored` as a value of the value type.
    fn lend(&self, stored: &S, f: &mut dyn FnMut(&dyn AnyValue)) {
        if S::SHARED_STORAGE {
            if let Some(conversion) = &self.form.conversion {
                return (conversion.lend)(stored, f);
            }
            if let (Some(members), Some(number)) = (self.base.members(), number_of(stored)) {
                return lend_enum_member(members, number, f);
            }
        }
        f(stored)
    }
}

/// The number of a stored value of an enumeration; `None` for any other storage type, decided
/// when the function is compiled.
#[inline(always)]
fn number_of<S: 'static>(stored: &S) -> Option<i64> {
    (stored as &dyn Any).downcast_ref::<EnumValue>().map(|number| number.value())
}

impl<T: StyledValue> Deref for StyledProperty<T> {
    type Target = FerroProperty;
    #[inline]
    fn deref(&self) -> &FerroProperty {
        &self.stored.base
    }
}

impl<T: StyledValue> StyledProperty<T> {
    /// The typed view of `stored`, a property of the value type `T`.
    #[inline]
    pub(crate) fn from_stored(stored: &'static StoredProperty<T::Storage>) -> &'static Self {
        debug_assert!(stored.base.property_type() == TypeId::of::<T>());
        // SAFETY: the view is a transparent wrapper of the property it is made of.
        unsafe { &*(stored as *const StoredProperty<T::Storage> as *const Self) }
    }

    /// The typed view of `codec`, the codec of a property whose value type is `T`.
    ///
    /// # Safety
    /// `codec` is the [`StoredProperty`] of a property of the value type `T`.
    #[inline(always)]
    pub(crate) unsafe fn from_codec(codec: &'static dyn StyledCodec) -> &'static Self {
        // SAFETY: the caller's; the view is a transparent wrapper of the property.
        unsafe { &*(codec as *const dyn StyledCodec as *const Self) }
    }

    /// The property as the store sees it.
    #[inline(always)]
    pub(crate) fn stored(&self) -> &StoredProperty<T::Storage> {
        &self.stored
    }

    /// The untyped base of the property.
    #[inline]
    pub fn as_property(&'static self) -> &'static FerroProperty {
        &self.stored.base
    }

    /// The value validation callback for the property.
    #[inline]
    pub fn validate_value(&self) -> Option<impl Fn(&T) -> bool + '_> {
        self.stored.validate.is_some().then_some(move |value: &T| self.is_valid(value))
    }

    #[inline]
    pub(crate) fn is_valid(&self, value: &T) -> bool {
        let Some(validate) = &self.stored.validate else { return true };
        // Decided when the function is compiled: a type that is its own storage type is asked as it
        // is.
        match (value as &dyn Any).downcast_ref::<T::Storage>() {
            Some(value) => validate(value),
            None => validate(&value.clone().into_storage()),
        }
    }

    /// Whether values are checked before they are set.
    #[cfg(feature = "language-binding")]
    pub(crate) fn is_validated(&self) -> bool {
        self.stored.validate.is_some()
    }

    /// Whether any metadata override on this property defines a coercion callback.
    #[cfg(feature = "language-binding")]
    #[inline]
    pub(crate) fn has_any_coercion(&self) -> bool {
        self.stored.has_any_coercion()
    }

    /// Registers the property on another class.
    pub fn add_owner<TOwner: ObjectType>(&'static self) -> &'static Self {
        FerroPropertyRegistry::instance().register(TOwner::TYPE, self);
        self
    }

    /// Registers the property on another class, with metadata for that class.
    pub fn add_owner_with<TOwner: ObjectType>(&'static self, metadata: StyledPropertyMetadata<T>) -> &'static Self {
        FerroPropertyRegistry::instance().register(TOwner::TYPE, self);
        self.override_metadata::<TOwner>(metadata);
        self
    }

    /// Coerces `base_value` with the coercion callback registered for the
    /// type of `instance`, if any.
    pub fn coerce_value(&self, instance: &FerroObject, base_value: T) -> T {
        let metadata = self.stored.get_metadata_for(instance);
        match metadata.coerce_value() {
            // SAFETY: the callback gives a value `T::into_storage` made.
            Some(coerce) => unsafe { T::from_storage_trusted(coerce(instance, base_value.into_storage())) },
            None => base_value,
        }
    }

    /// Gets the default value for the property on the specified type.
    #[inline]
    pub fn get_default_value(&self, type_: &'static TypeInfo) -> T {
        // SAFETY: the property keeps values `T::into_storage` made.
        unsafe { T::from_storage_trusted(self.stored.default_for(|| type_)) }
    }

    /// Gets the default value for the property on the type of `owner`.
    #[inline(always)]
    pub fn get_default_value_for(&self, owner: &FerroObject) -> T {
        // SAFETY: as above.
        unsafe { T::from_storage_trusted(self.stored.get_default_value_for(owner)) }
    }

    /// A binding keeps the first fallback it observes for its owner, even if
    /// the property's metadata is subsequently overridden.
    pub(crate) fn binding_default(&self, owner: &FerroObject, cache: &RefCell<Option<T>>) -> T {
        if let Some(value) = &*cache.borrow() {
            return value.clone();
        }
        let value = self.get_default_value_for(owner);
        *cache.borrow_mut() = Some(value.clone());
        value
    }

    /// Gets the property metadata for the specified type.
    #[inline]
    pub fn get_metadata(&self, type_: &'static TypeInfo) -> Rc<StyledPropertyMetadata<T>> {
        StyledPropertyMetadata::from_stored(self.stored.metadata.get(type_))
    }

    /// Gets the property metadata for the type of `owner`.
    #[inline]
    pub fn get_metadata_for(&self, owner: &FerroObject) -> Rc<StyledPropertyMetadata<T>> {
        self.get_metadata(owner.get_type())
    }

    /// Overrides the default value for the property on class `TOwner`.
    pub fn override_default_value<TOwner: ObjectType>(&self, default_value: T) {
        self.override_default_value_for(TOwner::TYPE, default_value);
    }

    /// Overrides the default value for the property on the specified type.
    pub fn override_default_value_for(&self, type_: &'static TypeInfo, default_value: T) {
        self.stored.override_metadata_for(type_, StyledPropertyMetadata::new(Some(default_value.into_storage())));
    }

    /// Overrides the metadata for the property on class `TOwner`.
    pub fn override_metadata<TOwner: ObjectType>(&self, metadata: StyledPropertyMetadata<T>) {
        self.override_metadata_for(TOwner::TYPE, metadata)
    }

    /// Overrides the metadata for the property on the specified type.
    pub fn override_metadata_for(&self, type_: &'static TypeInfo, metadata: StyledPropertyMetadata<T>) {
        self.stored.override_metadata_for(type_, metadata.into_stored());
    }

    /// Removes the metadata registered for the specified type.
    pub fn unregister(&self, type_: &'static TypeInfo) {
        self.stored.metadata.unregister(type_);
    }

    /// Creates a property that is not registered, for tests.
    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn create(
        name: &str,
        owner_type: &'static TypeInfo,
        host_type: &'static TypeInfo,
        metadata: StyledPropertyMetadata<T>,
        inherits: bool,
        validate: Option<Box<dyn Fn(&T) -> bool>>,
        notifying: Option<NotifyingCallback>,
        is_attached: bool,
    ) -> &'static Self {
        let validate = validate.map(|validate| -> Box<dyn Fn(&T::Storage) -> bool> {
            // SAFETY: the values of the property are values `T::into_storage` made.
            Box::new(move |value| unsafe { T::with_storage_trusted(value, |value| validate(value)) })
        });
        Self::from_stored(StoredProperty::create(
            name, owner_type, host_type, metadata.into_stored(), inherits, validate, notifying, is_attached,
            ValueForm::of::<T>(),
        ))
    }
}

// The failures of the registration of a property, compiled once instead of once for each value
// type.

#[cold]
#[inline(never)]
fn default_not_valid(name: &str) -> ! {
    panic!("default value is not valid for property '{name}'")
}

#[cold]
#[inline(never)]
fn routes_already_set() -> ! {
    panic!("property routes are already set")
}

/// Interprets a value of an untyped binding of a styled property: a value of
/// the property's value type, a `BindingValue` of it, the unset and do-nothing
/// markers, a binding notification, or a value that converts implicitly, in
/// that order. The value stays boxed: a value of the property's value type is
/// the box that was given, and any other value is copied into a box of its
/// own, which then holds exactly the property's value type. Compiled once; the
/// typed operations are the routes of the property.
pub(crate) fn resolve_boxed_binding_value(property: &FerroProperty, value: &BoxedValue) -> BindingValue<BoxedValue> {
    let any = value.as_any();
    if any.type_id() == property.property_type() {
        BindingValue::new(own_box(property, value, any))
    } else if let Some(value) = property.routes().route_unpack_binding_value(value.as_any()) {
        value
    } else {
        let mut slot = BoxedPayloadSlot::new(property);
        let (kind, error) = resolve_untyped_binding(property, value.as_any(), &mut slot);
        BindingValue::from_notification_parts(kind, slot.into_value(), error)
    }
}

// The marker and conversion policies are common, with the existing
// notification snapshot scope retained around the payload copy.
#[inline(never)]
fn resolve_untyped_binding(
    property: &FerroProperty,
    value: &dyn Any,
    copy_value: &mut dyn PayloadSlot,
) -> (BindingValueType, Option<BindingError>) {
    if value.is::<UnsetValueType>() {
        return (BindingValueType::UNSET_VALUE, None);
    }
    if value.is::<DoNothingType>() {
        return (BindingValueType::DO_NOTHING, None);
    }
    if let Some(notification) = value.downcast_ref::<BindingNotification>() {
        return notification.resolve_binding_value(property.property_type_name(), copy_value);
    }
    if copy_converted_property_value(property, value, copy_value) {
        (BindingValueType::VALUE, None)
    } else {
        (BindingValueType::BINDING_ERROR, Some(BindingError::message(property.invalid_value_message())))
    }
}

/// Gives a property its routes and its codec, once it has its address.
#[inline(never)]
fn install_styled_routes(base: &'static FerroProperty, routes: &'static StyledRoutes, codec: &'static dyn StyledCodec) {
    if routes.property.set(base).is_err() {
        routes_already_set();
    }
    base.set_styled_codec(codec);
    base.set_routes(routes);
}

/// The operations of the routes of a styled property that depend on the type of its values:
/// implemented by [`StoredProperty`], one table for each storage type. Everything else the routes
/// do is in [`StyledRoutes`], compiled once (#997).
pub(crate) trait StyledCodec {
    // The untyped write and read are typed with the storage type: a route shared by every type
    // cost an untyped write or read of an enumeration 7 to 8 % more instructions
    // (docs/binary-size.md, section 4.27).

    /// The write of `value`, a value of the value type, with `priority`; `None` for a value of
    /// another type.
    fn set_value(
        &'static self,
        o: &FerroObject,
        value: &dyn Any,
        priority: BindingPriority,
    ) -> Option<Rc<dyn IDisposable>>;
    /// `value`, of the value type, as the [`EnumValue`] the store keeps it as; `None` for a value
    /// type that is not kept as one (decided when the function is compiled) and for a value of
    /// another type. One check of the type, where `copy_value` has two.
    fn enum_storage(&'static self, value: &dyn Any) -> Option<EnumValue>;
    /// The current value from `value`, a value of the value type; whether it was one.
    fn set_current_value(&'static self, o: &FerroObject, value: &dyn Any) -> bool;
    /// The value of the property on `o` in a box of its own.
    fn get_value_boxed(&'static self, o: &FerroObject) -> BoxedValue;
    /// The value of the property, lent to `f` without a box.
    fn with_value(&'static self, o: &FerroObject, f: &mut dyn FnMut(&dyn AnyValue));
    /// The local value from a box of a value of the value type (the value of a binding).
    fn set_local_boxed(&'static self, o: &FerroObject, value: BoxedValue);
    /// A new effective value of the property on `o`.
    fn create_effective_value(&'static self, o: &FerroObject) -> Rc<dyn EffectiveValueDyn>;
    /// Coerces the default value of the property on `o`.
    fn coerce_default_value(&'static self, o: &FerroObject);
    /// The default value of the property on `type_`, boxed.
    fn default_value_boxed(&'static self, type_: &'static TypeInfo) -> BoxedValue;
    /// Writes the property's default value as the store keeps it into `out` (`&mut Option<S>` of
    /// its storage type).
    fn default_storage_value(&'static self, o: &FerroObject, out: &mut dyn Any) -> bool;
    /// The base metadata of the property on `type_`.
    fn metadata(&'static self, type_: &'static TypeInfo) -> FerroPropertyMetadata;
    /// Removes the metadata of the property for `type_`.
    fn unregister(&'static self, type_: &'static TypeInfo);
    /// Whether `value` is of the value type and accepted by the validation of the property.
    fn is_valid_value(&'static self, value: &dyn Any) -> bool;
    /// [`PropertyRoutes::route_copy_value`].
    fn copy_value(&'static self, value: &dyn Any, out: &mut dyn Any) -> bool;
    /// [`PropertyRoutes::route_box_value`].
    fn box_value(&'static self, value: &dyn Any) -> Option<BoxedValue>;
    /// [`PropertyRoutes::route_with_values`].
    fn with_values(
        &'static self,
        old: Option<&dyn Any>,
        new: &dyn Any,
        f: &mut dyn FnMut(Option<&dyn Any>, &dyn Any),
    );
    /// [`PropertyRoutes::route_enable_data_validation`].
    fn enable_data_validation(&'static self, owner: &FerroObject) -> Option<bool>;
    /// The parts of `value` if it is a `BindingValue` of the value type.
    fn binding_parts<'a>(&'static self, value: &'a dyn Any) -> Option<BindingParts<'a>>;
    /// Whether values of the property are coerced, for some class.
    fn has_coercion(&'static self) -> bool;
}

/// A stored value the store hands out as one of any type.
#[inline]
fn stored_ref<S: 'static>(value: &dyn Any) -> &S {
    value.downcast_ref::<S>().expect("a stored value of a property is not of its storage type")
}

impl<S: StyledValue> StyledCodec for StoredProperty<S> {
    fn has_coercion(&'static self) -> bool {
        self.has_any_coercion()
    }

    fn set_value(
        &'static self,
        o: &FerroObject,
        value: &dyn Any,
        priority: BindingPriority,
    ) -> Option<Rc<dyn IDisposable>> {
        match self.stored_of(value) {
            Some(value) => o.set_stored_value_with_priority(self, value, priority),
            None => set_other_styled_value(&self.base, self, o, value, priority),
        }
    }

    fn enum_storage(&'static self, value: &dyn Any) -> Option<EnumValue> {
        if TypeId::of::<S>() != TypeId::of::<EnumValue>() {
            return None;
        }
        number_of(&self.stored_of(value)?).map(EnumValue::new)
    }

    fn set_current_value(&'static self, o: &FerroObject, value: &dyn Any) -> bool {
        match self.stored_of(value) {
            Some(value) => {
                o.set_current_stored_value(self, value);
                true
            }
            None => false,
        }
    }

    fn get_value_boxed(&'static self, o: &FerroObject) -> BoxedValue {
        self.boxed_of(o.values().get_stored_value(o, self))
    }

    fn with_value(&'static self, o: &FerroObject, f: &mut dyn FnMut(&dyn AnyValue)) {
        self.lend(&o.values().get_stored_value(o, self), f)
    }

    fn set_local_boxed(&'static self, o: &FerroObject, value: BoxedValue) {
        // Decided when the function is compiled: a value that is kept as it is moves out of a box
        // nobody else holds.
        let value = if S::SHARED_STORAGE { self.stored_of(value.as_any()) } else { take_boxed_value::<S>(value) };
        if let Some(value) = value {
            o.values().set_local_stored_value(o, self, value);
        }
    }

    fn create_effective_value(&'static self, o: &FerroObject) -> Rc<dyn EffectiveValueDyn> {
        o.values().create_stored_effective_value(&self.base, self.get_metadata_for(o))
    }

    fn coerce_default_value(&'static self, o: &FerroObject) {
        o.values().coerce_stored_default(o, self);
    }

    fn default_value_boxed(&'static self, type_: &'static TypeInfo) -> BoxedValue {
        self.boxed_of(self.default_for(|| type_))
    }

    fn default_storage_value(&'static self, o: &FerroObject, out: &mut dyn Any) -> bool {
        match out.downcast_mut::<Option<S>>() {
            Some(out) => {
                *out = Some(self.get_default_value_for(o));
                true
            }
            None => false,
        }
    }

    fn metadata(&'static self, type_: &'static TypeInfo) -> FerroPropertyMetadata {
        let metadata = self.metadata.get(type_);
        let base: &FerroPropertyMetadata = &metadata;
        base.clone()
    }

    fn unregister(&'static self, type_: &'static TypeInfo) {
        self.metadata.unregister(type_)
    }

    fn is_valid_value(&'static self, value: &dyn Any) -> bool {
        self.stored_of(value).is_some_and(|value| self.is_valid(&value))
    }

    fn copy_value(&'static self, value: &dyn Any, out: &mut dyn Any) -> bool {
        let Some(out) = out.downcast_mut::<Option<S>>() else { return false };
        match self.stored_of(value) {
            Some(value) => {
                *out = Some(value);
                true
            }
            None => false,
        }
    }

    fn box_value(&'static self, value: &dyn Any) -> Option<BoxedValue> {
        self.stored_of(value).map(|value| self.boxed_of(value))
    }

    fn with_values(
        &'static self,
        old: Option<&dyn Any>,
        new: &dyn Any,
        f: &mut dyn FnMut(Option<&dyn Any>, &dyn Any),
    ) {
        // A type that is its own storage type is never asked (`with_values`): its codec stays the
        // one line it needs (decided when the function is compiled).
        if !S::SHARED_STORAGE {
            return f(old, new);
        }
        self.lend(stored_ref(new), &mut |new| match old {
            Some(old) => self.lend(stored_ref(old), &mut |old| f(Some(old.as_any()), new.as_any())),
            None => f(None, new.as_any()),
        });
    }

    fn enable_data_validation(&'static self, owner: &FerroObject) -> Option<bool> {
        self.get_metadata_for(owner).enable_data_validation()
    }

    fn binding_parts<'a>(&'static self, value: &'a dyn Any) -> Option<BindingParts<'a>> {
        (self.form.binding_parts)(value)
    }
}

/// The routes of a styled (or attached) property, the same code for every value type: the
/// untyped paths read and write the store through its untyped interface (the effective values
/// and their entries) and ask the codec of the property ([`StyledCodec`]) only for what depends
/// on the value type (#997). Kept in the property, which it names.
pub(crate) struct StyledRoutes {
    property: OnceCell<&'static FerroProperty>,
}

impl StyledRoutes {
    fn new() -> Self {
        Self { property: OnceCell::new() }
    }

    #[inline]
    fn property(&self) -> &'static FerroProperty {
        self.property.get().expect("the routes of a styled property know it")
    }

    #[inline]
    fn codec(&self) -> &'static dyn StyledCodec {
        self.property().styled_codec()
    }
}

impl StyledRoutes {
    /// `value`, of another type, converted to the value type of the property (`TryConvert` of
    /// the property) and copied into a box of its own: the temporary of the conversion is released
    /// before the value is validated, coerced or published, as the typed routes released it.
    /// Panics as they did for a value that does not convert.
    fn converted(&self, value: &dyn Any) -> Option<BoxedValue> {
        converted_value(self.property(), self.codec(), value)
    }
}

impl PropertyRoutes for StyledRoutes {
    fn route_clear_value(&'static self, o: &FerroObject) {
        o.values().clear_value(o, self.property());
    }

    fn route_coerce_default_value(&'static self, o: &FerroObject) {
        self.codec().coerce_default_value(o);
    }

    fn route_get_value(&'static self, o: &FerroObject) -> BoxedValue {
        self.codec().get_value_boxed(o)
    }

    fn route_get_base_value(&'static self, o: &FerroObject) -> BoxedValue {
        match o.values().get_boxed_base_value(self.property()) {
            Some(value) => value,
            None => FerroProperty::unset_value(),
        }
    }

    fn route_get_default_value(&'static self, type_: &'static TypeInfo) -> BoxedValue {
        self.codec().default_value_boxed(type_)
    }

    fn route_set_value(
        &'static self,
        o: &FerroObject,
        value: &dyn Any,
        priority: BindingPriority,
    ) -> Option<Rc<dyn IDisposable>> {
        self.codec().set_value(o, value, priority)
    }

    fn route_set_current_value(&'static self, o: &FerroObject, value: &dyn Any) {
        let property = self.property();
        let type_id = value.type_id();
        if type_id != property.property_type() {
            if type_id == TypeId::of::<UnsetValueType>() {
                o.values().clear_value(o, property);
                return;
            }
            if type_id == TypeId::of::<DoNothingType>() {
                return;
            }
            let Some(converted) = self.converted(value) else { return };
            return self.route_set_current_value(o, converted.as_any());
        }
        if !self.codec().set_current_value(o, value) {
            property.invalid_value_type();
        }
    }

    fn route_set_direct_value_unchecked(&'static self, _o: &FerroObject, _entry: &dyn IValueEntry) {
        crate::refuse!(NotSupported, return, "not supported for styled properties");
    }

    fn route_bind(
        &'static self,
        o: &FerroObject,
        source: Rc<dyn IObservable<BoxedValue>>,
        priority: BindingPriority,
    ) -> Rc<dyn IDisposable> {
        crate::unless_refused!(FerroObject::validate_priority(priority), return crate::reactive::Disposable::empty());
        o.values().add_boxed_binding(o, self.property(), source, priority)
    }

    fn route_get_metadata(&'static self, type_: &'static TypeInfo) -> FerroPropertyMetadata {
        self.codec().metadata(type_)
    }

    fn route_unregister(&'static self, type_: &'static TypeInfo) {
        self.codec().unregister(type_)
    }

    fn route_is_valid_value(&'static self, value: &dyn Any) -> bool {
        self.codec().is_valid_value(value)
    }

    fn as_any(&'static self) -> &'static dyn Any {
        self
    }

    fn route_copy_value(&'static self, value: &dyn Any, out: &mut dyn Any) -> bool {
        self.codec().copy_value(value, out)
    }

    fn route_with_values(
        &'static self,
        old: Option<&dyn Any>,
        new: &dyn Any,
        f: &mut dyn FnMut(Option<&dyn Any>, &dyn Any),
    ) {
        self.codec().with_values(old, new, f)
    }

    fn route_box_value(&'static self, value: &dyn Any) -> Option<BoxedValue> {
        self.codec().box_value(value)
    }

    fn route_enable_data_validation(&'static self, owner: &FerroObject) -> Option<bool> {
        self.codec().enable_data_validation(owner)
    }

    fn route_unpack_binding_value(&'static self, value: &dyn Any) -> Option<BindingValue<BoxedValue>> {
        let BindingParts { kind, value, error } = self.codec().binding_parts(value)?;
        let value = value.and_then(|value| self.codec().box_value(value));
        Some(BindingValue::from_notification_parts(kind, value, error.cloned()))
    }

    fn route_set_local_value(&'static self, o: &FerroObject, value: BoxedValue) {
        self.codec().set_local_boxed(o, value);
    }
}

/// The untyped write of a value that is not of the value type: a marker, or a value to convert.
/// Compiled once, and out of the way of the write of a value of the value type.
#[cold]
#[inline(never)]
fn set_other_styled_value(
    property: &'static FerroProperty,
    codec: &'static dyn StyledCodec,
    o: &FerroObject,
    value: &dyn Any,
    priority: BindingPriority,
) -> Option<Rc<dyn IDisposable>> {
    let type_id = value.type_id();
    if type_id == TypeId::of::<UnsetValueType>() {
        if priority == BindingPriority::LocalValue {
            o.values().clear_value(o, property);
        }
        return None;
    }
    if type_id == TypeId::of::<DoNothingType>() {
        return None;
    }
    let converted = converted_value(property, codec, value)?;
    codec.set_value(o, converted.as_any(), priority)
}

/// [`StyledRoutes::converted`] of `property`.
fn converted_value(property: &'static FerroProperty, codec: &'static dyn StyledCodec, value: &dyn Any) -> Option<BoxedValue> {
    let converted = crate::data::core::ValueTypes::try_convert_implicit(value, property.property_type());
    let copy = converted.as_ref().and_then(|converted| codec.box_value(converted.as_any()));
    drop(converted);
    if copy.is_none() {
        property.invalid_value_type();
    }
    copy
}

/// An attached property: a styled property that is defined by one class and
/// set on objects of another.
#[repr(transparent)]
pub struct AttachedProperty<T: StyledValue> {
    base: StyledProperty<T>,
}

impl<T: StyledValue> Deref for AttachedProperty<T> {
    type Target = StyledProperty<T>;
    #[inline]
    fn deref(&self) -> &StyledProperty<T> {
        &self.base
    }
}

impl<T: StyledValue> AttachedProperty<T> {
    /// The typed view of `stored`, an attached property of the value type `T`.
    #[inline]
    pub(crate) fn from_stored(stored: &'static StoredProperty<T::Storage>) -> &'static Self {
        // SAFETY: the view is a transparent wrapper of the property it is made of.
        unsafe { &*(StyledProperty::<T>::from_stored(stored) as *const StyledProperty<T> as *const Self) }
    }

    /// Creates a property that is not registered, for tests.
    #[cfg(test)]
    pub(crate) fn create(
        name: &str,
        owner_type: &'static TypeInfo,
        host_type: &'static TypeInfo,
        metadata: StyledPropertyMetadata<T>,
        inherits: bool,
        validate: Option<Box<dyn Fn(&T) -> bool>>,
        notifying: Option<NotifyingCallback>,
    ) -> &'static Self {
        let property = StyledProperty::create(name, owner_type, host_type, metadata, inherits, validate, notifying, true);
        Self::from_stored(&property.stored)
    }

    /// Attaches the property as a non-attached property on class `TOwner`.
    pub fn add_owner<TOwner: ObjectType>(&'static self) -> &'static Self {
        FerroPropertyRegistry::instance().register(TOwner::TYPE, &self.base);
        self
    }

    /// Attaches the property as a non-attached property on class `TOwner`,
    /// with metadata for that class.
    pub fn add_owner_with<TOwner: ObjectType>(&'static self, metadata: StyledPropertyMetadata<T>) -> &'static Self {
        FerroPropertyRegistry::instance().register(TOwner::TYPE, &self.base);
        self.base.override_metadata::<TOwner>(metadata);
        self
    }
}
