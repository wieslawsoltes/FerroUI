use crate::data::{BindingError, BindingNotification, BindingPriority, BindingValue, BindingValueType};
use crate::ferro_property::{
    box_enum_member, copy_converted_property_value, lend_enum_member, own_box, take_boxed_value, BoxedPayloadSlot,
    FerroPropertyInit, NotifyingCallback, PropertyRoutes,
};
use crate::ferro_property_metadata::MetadataTable;
use crate::property_store::EffectiveValueDyn;
use crate::reactive::IDisposable;
use crate::{
    AnyValue, BoxedValue, ObjectType, DoNothingType, FerroObject, FerroProperty, FerroPropertyMetadata,
    EnumMembers, EnumValue, FerroPropertyRegistry, StyledPropertyMetadata, StyledValue, TypeInfo,
    UnsetValueType,
};
use std::any::{Any, TypeId};
use ferroui_system::cell::RefCell;
use std::cell::OnceCell;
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
}

/// Target of an in-place local write ([`ValueStore::write_in_place`]), passed directly to [`ValueForm::store`] without a trait-object closure.
type InPlaceTarget<'a, S> = (&'a FerroObject, &'static StoredProperty<S>, bool);

/// Whether the values of the storage type are kept in memory of their own ([`StoredShared`](crate::StoredShared)): decided when the function that asks is compiled.
#[inline(always)]
fn has_memory_of_its_own<S: StyledValue>() -> bool {
    S::SHARED_STORAGE && TypeId::of::<S>() != TypeId::of::<EnumValue>()
}

/// What a value type has of its own, for the code that is compiled once for its storage type `S`:
/// a constant for each value type.
pub(crate) struct ValueForm<S: 'static> {
    /// The value type's runtime identifier.
    type_id: TypeId,
    /// The Rust type name when `original-names` is disabled.
    #[cfg(not(feature = "original-names"))]
    type_name: fn() -> &'static str,
    /// The members of the value type, when it is an enumeration ([`StyledValue::MEMBERS`]).
    members: fn() -> Option<&'static EnumMembers>,
    // The way between the value type and a storage type `S` that is another type. There is none for a type that is its own storage type,
    // and for an enumeration with a table of its members, which is all there is to know of it.
    /// A value of the value type as the store keeps it, unless `target` takes it in place ([`StyledValue::into_storage_unless`]); `None` for a value of another type.
    store: Option<for<'a> fn(&'a dyn Any, Option<InPlaceTarget<'a, S>>) -> Option<Option<S>>>,
    /// A stored value in a box of a value of the value type.
    boxed: Option<fn(S) -> BoxedValue>,
    /// Lends a stored value as a value of the value type.
    lend: Option<fn(&S, &mut dyn FnMut(&dyn AnyValue))>,
    /// The parts of a binding value of the value type.
    binding_parts: for<'a> fn(&'a dyn Any) -> Option<BindingParts<'a>>,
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
    /// A storage type that is not shared has one value type, itself.
    const IS_KEPT_AS_ANOTHER: bool = T::Storage::SHARED_STORAGE && !T::HAS_MEMBERS;
    const FORM: ValueForm<T::Storage> = ValueForm {
        type_id: TypeId::of::<T>(),
        #[cfg(not(feature = "original-names"))]
        type_name: crate::type_names::stored_name::<T>,
        members: T::members,
        store: if Self::IS_KEPT_AS_ANOTHER {
            Some(|value, target| {
                value.downcast_ref::<T>().map(|value| match target {
                    Some((owner, property, may_be_refused)) => {
                        value.clone().into_storage_unless(|unboxed| owner.values().write_in_place(owner, property, unboxed, may_be_refused))
                    }
                    None => Some(value.clone().into_storage()),
                })
            })
        } else {
            None
        },
        // SAFETY: the store of a property of `T` has only what `T::into_storage` made.
        boxed: if Self::IS_KEPT_AS_ANOTHER { Some(|value| Rc::new(unsafe { T::from_storage_trusted(value) })) } else { None },
        // SAFETY: as above.
        lend: if Self::IS_KEPT_AS_ANOTHER { Some(|value, f| unsafe { T::with_storage_trusted(value, |value| f(value)) }) } else { None },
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

    #[inline]
    fn type_name(&self) -> &'static str {
        #[cfg(feature = "original-names")]
        {
            ""
        }
        #[cfg(not(feature = "original-names"))]
        {
            (self.type_name)()
        }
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

    /// Whether values are checked before they are set.
    #[inline]
    pub(crate) fn is_checked(&self) -> bool {
        self.validate.is_some()
    }

    /// The value, unless the property refuses it. By value and in a call of its own: who sets it needs no place in memory for a check that most properties
    /// do not have.
    #[inline(never)]
    pub(crate) fn accepted(&self, value: S) -> Option<S> {
        if self.is_valid(&value) {
            return Some(value);
        }
        self.base.value_not_valid();
        None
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
        debug_assert!(
            S::SHARED_STORAGE || form.type_id == TypeId::of::<S>(),
            "a storage type that is not shared has one value type"
        );
        let init = FerroPropertyInit { inherits, is_attached, is_direct: false, is_read_only: false };
        let property: &'static Self = Box::leak(Box::new(Self {
            base: styled_base(name, owner_type, init, notifying, form.type_id, form.type_name(), form.members, validate.is_some()),
            routes: StyledRoutes::new(),
            form,
            metadata: MetadataTable::new(host_type, metadata),
            single_default_value: RefCell::new(Some(default_value)),
            validate,
        }));
        if has_coercion {
            property.base.coerce_values_of(<FerroObject as crate::StaticType>::TYPE);
        }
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
            self.base.coerce_values_of(type_);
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
            if let Some(store) = self.form.store {
                return store(value, None).flatten();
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

    /// The value of the value type that `value` holds, as the store keeps it.
    #[inline]
    fn stored_of_box(&self, value: BoxedValue) -> Option<S> {
        // Decided when the function is compiled: a value that is kept as it is moves out of a box nobody else holds, and only a member
        // of an enumeration may be elsewhere than in its box.
        if !S::SHARED_STORAGE {
            take_boxed_value::<S>(value)
        } else if TypeId::of::<S>() == TypeId::of::<EnumValue>() {
            self.stored_of(value.as_any())
        } else {
            self.stored_of(&*value)
        }
    }

    /// Writes a local value from `value`, which is of the value type, if it can take the place of the one before ([`ValueStore::write_in_place`]). Otherwise
    /// it is given as the store keeps it; `None` for a value of another type.
    ///
    /// [`ValueStore::write_in_place`]: crate::property_store::ValueStore::write_in_place
    #[inline]
    fn write_or_store(&'static self, o: &FerroObject, value: &dyn Any, may_be_refused: bool) -> Result<(), Option<S>> {
        let Some(store) = self.form.store else { return Err(self.stored_of(value)) };
        match store(value, Some((o, self, may_be_refused))) {
            Some(None) => Ok(()),
            Some(stored) => Err(stored),
            None => Err(None),
        }
    }

    /// The value of the property on an object without a slot for it, in a box: its effective value, else what
    /// [`boxed_from_elsewhere`](Self::boxed_from_elsewhere) finds.
    #[inline(never)]
    fn boxed_effective(&'static self, o: &FerroObject) -> BoxedValue {
        match o.values().read_effective::<S>(self.base.id()) {
            Some(stored) => self.boxed_of(stored),
            None => self.boxed_from_elsewhere(o),
        }
    }

    /// The value of the property on an object that has neither a slot nor an effective value for it, in a box: the one it is in already where a template or a
    /// style gives it, one of its own for that of the parent, and for the default value the one that there is for all objects of the class.
    #[inline(never)]
    fn boxed_from_elsewhere(&'static self, o: &FerroObject) -> BoxedValue {
        if self.base.inherits() {
            if let Some(stored) = o.values().inherited_value::<S>(&self.base) {
                return self.boxed_of(stored);
            }
        } else if let Some(boxed) = o.values().given_box(&self.base) {
            return boxed;
        }
        crate::property_store::shared_boxes::default_value(&self.base, o.get_type())
    }

    /// `stored` in a box of its own, as a value of the value type.
    fn boxed_of(&self, stored: S) -> BoxedValue {
        if S::SHARED_STORAGE {
            if let Some(boxed) = self.form.boxed {
                return boxed(stored);
            }
            if let (Some(members), Some(number)) = (self.base.members(), number_of(&stored)) {
                let index = members.index_of(number).expect("a stored number of an enumeration is one of a member");
                return box_enum_member(members, index).expect("the index of a member");
            }
        }
        // Decided when the function is compiled.
        if let Some(value) = (&stored as &dyn Any).downcast_ref::<bool>() {
            return crate::property_store::shared_boxes::truth(*value);
        }
        Rc::new(stored)
    }

    /// Lends `stored` as a value of the value type.
    fn lend(&self, stored: &S, f: &mut dyn FnMut(&dyn AnyValue)) {
        if S::SHARED_STORAGE {
            if let Some(lend) = self.form.lend {
                return lend(stored, f);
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
        self.stored.is_checked()
    }

    /// Registers the property on another class.
    pub fn add_owner<TOwner: ObjectType>(&'static self) -> &'static Self {
        FerroPropertyRegistry::add_owner(TOwner::TYPE, self);
        self
    }

    /// Registers the property on another class, with metadata for that class.
    pub fn add_owner_with<TOwner: ObjectType>(&'static self, metadata: StyledPropertyMetadata<T>) -> &'static Self {
        FerroPropertyRegistry::add_owner(TOwner::TYPE, self);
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
#[optimize(size)]
#[inline(never)]
fn default_not_valid(name: &str) -> ! {
    panic!("default value is not valid for property '{name}'")
}

#[cold]
#[optimize(size)]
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
    if let Some(value) = own_box(property, value) {
        BindingValue::new(value)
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
    copy_value: &mut BoxedPayloadSlot,
) -> (BindingValueType, Option<BindingError>) {
    if value.is::<UnsetValueType>() {
        return (BindingValueType::UNSET_VALUE, None);
    }
    if value.is::<DoNothingType>() {
        return (BindingValueType::DO_NOTHING, None);
    }
    if let Some(notification) = value.downcast_ref::<BindingNotification>() {
        return notification.resolve_binding_value(property, copy_value);
    }
    if copy_converted_property_value(property, value, copy_value) {
        (BindingValueType::VALUE, None)
    } else {
        (BindingValueType::BINDING_ERROR, Some(BindingError::message(property.invalid_value_message())))
    }
}

/// The untyped part of a new property, compiled once.
#[inline(never)]
fn styled_base(
    name: &str,
    owner_type: &'static TypeInfo,
    init: FerroPropertyInit,
    notifying: Option<NotifyingCallback>,
    property_type: TypeId,
    property_type_name: &'static str,
    members: fn() -> Option<&'static EnumMembers>,
    validates: bool,
) -> FerroProperty {
    FerroProperty::new_core(name, owner_type, init, notifying, property_type, property_type_name)
        .with_members(members())
        .with_validation(validates)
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
    /// The value of the property on `o` in a box, which nobody changes: that of a template or a style is the one it is given in, and a default value has one
    /// for all objects of a class.
    fn get_value_boxed(&'static self, o: &FerroObject) -> BoxedValue;
    /// The value of the property, lent to `f` without a box.
    fn with_value(&'static self, o: &FerroObject, f: &mut dyn FnMut(&dyn AnyValue));
    /// The local value from `value`, a box that holds a value of the value type, or, without one, from what `give` writes into an
    /// `Option` of the storage type or else gives in such a box (the value of a binding); whether there was one.
    fn set_local_given(&'static self, o: &FerroObject, value: Option<BoxedValue>, give: &mut dyn FnMut(&mut dyn Any) -> Option<BoxedValue>) -> bool;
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
}

impl dyn StyledCodec {
    /// The local value from a box of a value of the value type.
    pub(crate) fn set_local_boxed(&'static self, o: &FerroObject, value: BoxedValue) {
        self.set_local_given(o, Some(value), &mut |_| None);
    }
}

/// A stored value the store hands out as one of any type.
#[inline]
fn stored_ref<S: 'static>(value: &dyn Any) -> &S {
    value.downcast_ref::<S>().expect("a stored value of a property is not of its storage type")
}

impl<S: StyledValue> StyledCodec for StoredProperty<S> {
    fn set_value(
        &'static self,
        o: &FerroObject,
        value: &dyn Any,
        priority: BindingPriority,
    ) -> Option<Rc<dyn IDisposable>> {
        let stored = if priority == BindingPriority::LocalValue && has_memory_of_its_own::<S>() {
            match self.write_or_store(o, value, true) {
                Ok(()) => return None,
                Err(stored) => stored,
            }
        } else {
            self.stored_of(value)
        };
        match stored {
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
        // One place in each function, and the next one is its last call: none saves registers for the others.
        match o.values().read_slot::<S>(self.base.id()) {
            Some(stored) => self.boxed_of(stored),
            None => self.boxed_effective(o),
        }
    }

    fn with_value(&'static self, o: &FerroObject, f: &mut dyn FnMut(&dyn AnyValue)) {
        self.lend(&o.values().get_stored_value(o, self), f)
    }

    fn set_local_given(&'static self, o: &FerroObject, value: Option<BoxedValue>, give: &mut dyn FnMut(&mut dyn Any) -> Option<BoxedValue>) -> bool {
        let given = 'given: {
            let value = match value {
                Some(value) => value,
                None => {
                    let mut written: Option<S> = None;
                    match give(&mut written) {
                        Some(value) => value,
                        None => break 'given written,
                    }
                }
            };
            if has_memory_of_its_own::<S>() {
                match self.write_or_store(o, &*value, false) {
                    Ok(()) => return true,
                    Err(stored) => break 'given stored,
                }
            }
            self.stored_of_box(value)
        };
        let Some(value) = given else { return false };
        o.values().set_local_stored_value(o, self, value, false);
        true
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

impl PropertyRoutes for StyledRoutes {
    fn route_get_value(&'static self, o: &FerroObject) -> BoxedValue {
        self.codec().get_value_boxed(o)
    }

    fn route_get_default_value(&'static self, type_: &'static TypeInfo) -> BoxedValue {
        crate::property_store::shared_boxes::default_value(self.property(), type_)
    }

    fn route_get_metadata(&'static self, type_: &'static TypeInfo) -> FerroPropertyMetadata {
        self.codec().metadata(type_)
    }

    fn route_unregister(&'static self, type_: &'static TypeInfo) {
        self.codec().unregister(type_)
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
#[optimize(size)]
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

/// The untyped current value: a value of the value type, a marker, or a value to convert.
pub(crate) fn set_current_untyped(o: &FerroObject, property: &'static FerroProperty, codec: &'static dyn StyledCodec, value: &dyn Any) {
    let type_id = value.type_id();
    let is_set = if type_id == property.property_type() {
        codec.set_current_value(o, value)
    } else if type_id == TypeId::of::<UnsetValueType>() {
        return o.values().clear_value(o, property);
    } else if type_id == TypeId::of::<DoNothingType>() {
        return;
    } else {
        let Some(converted) = converted_value(property, codec, value) else { return };
        codec.set_current_value(o, converted.as_any())
    };
    if !is_set {
        property.invalid_value_type();
    }
}

/// `value`, of another type, converted to the value type of `property` (`TryConvert` of the property) and copied into a box of its own: the
/// temporary of the conversion is released before the value is validated, coerced or published. Refused where it does not convert.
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
        FerroPropertyRegistry::add_owner(TOwner::TYPE, &self.base);
        self
    }

    /// Attaches the property as a non-attached property on class `TOwner`,
    /// with metadata for that class.
    pub fn add_owner_with<TOwner: ObjectType>(&'static self, metadata: StyledPropertyMetadata<T>) -> &'static Self {
        FerroPropertyRegistry::add_owner(TOwner::TYPE, &self.base);
        self.base.override_metadata::<TOwner>(metadata);
        self
    }
}
