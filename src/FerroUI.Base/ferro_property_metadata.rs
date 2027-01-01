use crate::data::BindingMode;
use crate::property_store::{cast_effective_value, EffectiveValue, EffectiveValueDyn, ExplicitFns, UncommonFields};
use crate::{FerroObject, StyledValue, TypeInfo};
use std::any::{Any, TypeId};
use ferroui_system::cell::RefCell;
use std::marker::PhantomData;
use std::rc::Rc;

/// Metadata common to all property kinds.
#[derive(Clone, Debug)]
pub struct FerroPropertyMetadata {
    default_binding_mode: BindingMode,
    enable_data_validation: Option<bool>,
    is_read_only: bool,
    binding_writeback_uses_change_value: Option<bool>,
    /// Whether the store coerces an unchanged input again when it reevaluates the property
    /// (`StyledPropertyMetadata::with_coerce_on_reevaluation`); `None` inherits it, by default
    /// it does. Kept here, untyped, so that the typed metadata of every value type is what it is
    /// without it.
    /// One byte: the metadata is copied by the code of every value type; the typed operations of
    /// explicit coercion (`Some(false)`) are found by their value type (`EXPLICIT_TABLES`).
    reevaluation: Option<bool>,
}

/// The tables of the typed operations of explicit coercion (`ExplicitFns`), by the type of the
/// table, of the value types whose coercion is explicit somewhere (`with_coerce_on_reevaluation`).
static EXPLICIT_TABLES: std::sync::Mutex<Vec<(TypeId, usize)>> = std::sync::Mutex::new(Vec::new());

/// Registers `table`, the table of the typed operations of explicit coercion of one value type.
pub(crate) fn register_explicit_table<T: 'static>(table: &'static ExplicitFns<T>) {
    let id = TypeId::of::<ExplicitFns<T>>();
    let mut tables = EXPLICIT_TABLES.lock().unwrap_or_else(|e| e.into_inner());
    if !tables.iter().any(|(known, _)| *known == id) {
        tables.push((id, table as *const ExplicitFns<T> as usize));
    }
}

/// The resets of explicit coercion (`reset_coercion`), by the type of the effective value.
type ExplicitReset = fn(&dyn EffectiveValueDyn, &FerroObject);
static EXPLICIT_RESETS: std::sync::Mutex<Vec<(TypeId, ExplicitReset)>> = std::sync::Mutex::new(Vec::new());

fn register_explicit_reset(id: TypeId, reset: ExplicitReset) {
    let mut resets = EXPLICIT_RESETS.lock().unwrap_or_else(|e| e.into_inner());
    if !resets.iter().any(|(known, _)| *known == id) {
        resets.push((id, reset));
    }
}

/// The reset of explicit coercion of an effective value of the type `id`, if its coercion is
/// explicit somewhere.
pub(crate) fn explicit_reset(id: TypeId) -> Option<ExplicitReset> {
    let resets = EXPLICIT_RESETS.lock().unwrap_or_else(|e| e.into_inner());
    resets.iter().find(|(known, _)| *known == id).map(|(_, reset)| *reset)
}

/// The address of the registered table of the type `id` (one function for every value type).
#[inline(never)]
fn explicit_table_address(id: TypeId) -> Option<usize> {
    let tables = EXPLICIT_TABLES.lock().unwrap_or_else(|e| e.into_inner());
    tables.iter().find(|(known, _)| *known == id).map(|(_, address)| *address)
}

/// The table of the typed operations of explicit coercion of `T`, if registered.
fn explicit_table<T: 'static>() -> Option<&'static ExplicitFns<T>> {
    let address = explicit_table_address(TypeId::of::<ExplicitFns<T>>())?;
    // SAFETY: the address of the constant table `ExplicitFns::<T>::get`, registered with the
    // type of the table checked above; valid for the whole program.
    Some(unsafe { &*(address as *const ExplicitFns<T>) })
}

impl FerroPropertyMetadata {
    pub fn new(default_binding_mode: BindingMode, enable_data_validation: Option<bool>) -> Self {
        Self {
            default_binding_mode,
            enable_data_validation,
            is_read_only: false,
            binding_writeback_uses_change_value: None,
            reevaluation: None,
        }
    }

    /// The default binding mode for the property.
    pub fn default_binding_mode(&self) -> BindingMode {
        if self.default_binding_mode == BindingMode::Default {
            BindingMode::OneWay
        } else {
            self.default_binding_mode
        }
    }

    /// Whether the property is interested in data validation.
    ///
    /// Data validation is validation performed at the target of a binding, for
    /// example in a view model. To enable it on a binding, the property must
    /// also enable it here.
    pub fn enable_data_validation(&self) -> Option<bool> {
        self.enable_data_validation
    }

    /// Selects the value used by immediate PropertyChanged binding writeback.
    /// `Some(true)` uses the triggering notification's snapshot, even when a
    /// reentrant handler has changed the target again. `Some(false)` rereads
    /// the effective target value. `None` retains the binding implementation's
    /// existing policy (typed notifications, untyped effective target values).
    /// Delayed, explicit and lost-focus updates always read the target.
    pub fn binding_writeback_uses_change_value(&self) -> Option<bool> {
        self.binding_writeback_uses_change_value
    }

    /// Whether the metadata has been frozen.
    pub fn is_read_only(&self) -> bool {
        self.is_read_only
    }

    /// Merges unset members from the base metadata.
    pub fn merge(&mut self, base: &FerroPropertyMetadata) {
        if self.is_read_only {
            crate::refuse!(State, return, "The metadata is read-only.");
        }
        if self.default_binding_mode == BindingMode::Default {
            self.default_binding_mode = base.default_binding_mode();
        }
        if self.enable_data_validation.is_none() {
            self.enable_data_validation = base.enable_data_validation;
        }
        if self.reevaluation.is_none() {
            self.reevaluation = base.reevaluation;
        }
        if self.binding_writeback_uses_change_value.is_none() {
            self.binding_writeback_uses_change_value = base.binding_writeback_uses_change_value;
        }
    }

    /// Makes the metadata read-only.
    pub fn freeze(&mut self) {
        self.is_read_only = true;
    }
}

/// The coercion callback of a styled property.
pub type CoerceValueCallback<T> = Rc<dyn Fn(&FerroObject, T) -> T>;

/// The small typed operations used by explicit recoercion. These functions
/// already serve ordinary typed writes; keeping them separate lets the cold
/// two-value algorithm require only the public metadata's `Clone` bound.
pub(crate) struct CoercionOperations<T> {
    pub(crate) equals: fn(&T, &T) -> bool,
    pub(crate) notify_value_changed: fn(&EffectiveValue<T>, &FerroObject, T) -> bool,
    pub(crate) notify_base_value_changed: fn(&EffectiveValue<T>, &FerroObject),
}

pub(crate) struct DefaultCoercionOperations<T> {
    pub(crate) equals: fn(&T, &T) -> bool,
    pub(crate) set_default: fn(&EffectiveValue<T>, &FerroObject, T),
}

/// The factory borrows the store, owner and property. Keeping that
/// construction outside the algorithm lets public Clone-only metadata retain
/// its existing bounds. The value it makes is an `EffectiveValue<T>`.
pub(crate) trait DefaultEffectiveValueFactory<T> {
    fn create_and_add(&self) -> Rc<dyn EffectiveValueDyn>;
}

// Requests contain only borrows and function pointers: no owned T, Rc or
// observable destructor crosses this dispatch frame. One entry covers all
// coercion paths without enlarging metadata for additional algorithm slots.
enum CoercionRequest<'a, T> {
    Recoerce {
        target: &'a EffectiveValue<T>,
        owner: &'a FerroObject,
        operations: CoercionOperations<T>,
    },
    EndReevaluation {
        target: &'a EffectiveValue<T>,
        owner: &'a FerroObject,
        operations: DefaultCoercionOperations<T>,
    },
    Default {
        coercion: &'a Coercion<T>,
        metadata: &'a StyledPropertyMetadata<T>,
        owner: &'a FerroObject,
        factory: &'a dyn DefaultEffectiveValueFactory<T>,
        operations: DefaultCoercionOperations<T>,
    },
    TypeSafeMetadata {
        metadata: &'a Rc<StyledPropertyMetadata<T>>,
        result: &'a mut Option<Rc<StyledPropertyMetadata<T>>>,
    },
    InitializeUncommon {
        callback: &'a CoerceValueCallback<T>,
        value: &'a T,
        operations: CoercionOperations<T>,
        result: &'a mut Option<Box<UncommonFields<T>>>,
    },
}

/// Constructed only when a caller supplies a coercer. A property without a
/// coercer must not take the address of its cold algorithms merely because
/// its untyped effective-value and property interfaces expose coercion.
pub(crate) struct Coercion<T> {
    callback: CoerceValueCallback<T>,
    apply: for<'a> fn(CoercionRequest<'a, T>),
}

impl<T> Clone for Coercion<T> {
    fn clone(&self) -> Self {
        // Copy the algorithm address without cloning T or wrapping the
        // callback: metadata continues to share the original Rc allocation.
        Self { callback: self.callback.clone(), apply: self.apply }
    }
}

impl<T> Coercion<T> {
    pub(crate) fn callback(&self) -> &CoerceValueCallback<T> {
        &self.callback
    }

    pub(crate) fn apply(&self, target: &EffectiveValue<T>, owner: &FerroObject, operations: CoercionOperations<T>) {
        (self.apply)(CoercionRequest::Recoerce { target, owner, operations });
    }

    pub(crate) fn end_reevaluation(
        &self,
        target: &EffectiveValue<T>,
        owner: &FerroObject,
        operations: DefaultCoercionOperations<T>,
    ) {
        (self.apply)(CoercionRequest::EndReevaluation { target, owner, operations });
    }

    pub(crate) fn coerce_default(
        &self,
        metadata: &StyledPropertyMetadata<T>,
        owner: &FerroObject,
        factory: &dyn DefaultEffectiveValueFactory<T>,
        operations: DefaultCoercionOperations<T>,
    ) {
        (self.apply)(CoercionRequest::Default { coercion: self, metadata, owner, factory, operations });
    }

    fn type_safe_metadata(&self, metadata: &Rc<StyledPropertyMetadata<T>>) -> Rc<StyledPropertyMetadata<T>> {
        let mut result = None;
        (self.apply)(CoercionRequest::TypeSafeMetadata { metadata, result: &mut result });
        ferroui_system::expected!(result, "coercion dispatch returns type-safe metadata")
    }

    /// Boxed where they are made: a value type without a coercer has no code that moves them.
    pub(crate) fn initialize_uncommon(&self, value: &T, operations: CoercionOperations<T>) -> Box<UncommonFields<T>> {
        let mut result = None;
        // Borrow the callback here. Its original Rc clone belongs inside the
        // initializer, before either value clone, including partial unwind.
        (self.apply)(CoercionRequest::InitializeUncommon {
            callback: &self.callback,
            value,
            operations,
            result: &mut result,
        });
        ferroui_system::expected!(result, "coercion dispatch initializes uncommon fields")
    }
}

impl<T: Clone + 'static> Coercion<T> {
    pub(crate) fn new(callback: CoerceValueCallback<T>) -> Self {
        Self { callback, apply: Self::dispatch }
    }

    fn dispatch(request: CoercionRequest<'_, T>) {
        match request {
            CoercionRequest::Recoerce { target, owner, operations } => target.apply_coercion(owner, operations),
            CoercionRequest::EndReevaluation { target, owner, operations } => {
                target.apply_coercion_at_end(owner, operations);
            }
            CoercionRequest::Default { coercion, metadata, owner, factory, operations } => {
                coercion.apply_default(metadata, owner, factory, operations);
            }
            CoercionRequest::TypeSafeMetadata { metadata, result } => {
                // The public implementation keeps its original owned copy
                // frame; only explicit coercer construction roots this call.
                *result = Some(StyledPropertyMetadata::generate_type_safe_metadata(metadata));
            }
            CoercionRequest::InitializeUncommon { callback, value, operations, result } => {
                *result = Some(Box::new(UncommonFields::new(callback, value, operations)));
            }
        }
    }

    fn apply_default(
        &self,
        metadata: &StyledPropertyMetadata<T>,
        owner: &FerroObject,
        factory: &dyn DefaultEffectiveValueFactory<T>,
        operations: DefaultCoercionOperations<T>,
    ) {
        let coerce = &self.callback;
        // The outer typed route retains the original metadata Rc. Keep all
        // owned values in this frame through application and cleanup; never
        // return an owned coerced T after releasing default or metadata.
        let default = metadata.default_value().clone();
        let coerced = coerce(owner, default.clone());
        if (operations.equals)(&default, &coerced) {
            return;
        }
        // Construction reloads current metadata, as it originally did after
        // a potentially reentrant coercer/equality implementation.
        let effective = factory.create_and_add();
        (operations.set_default)(cast_effective_value::<T>(&*effective), owner, coerced);
    }
}

#[cfg(test)]
mod coercion_request_tests {
    use super::*;
    use std::mem::{align_of, needs_drop, size_of};

    #[test]
    fn borrowed_coercion_requests_keep_the_single_pointer_layout_and_unbounded_types() {
        struct DropOnly;
        impl Drop for DropOnly {
            fn drop(&mut self) { panic!("the request must not own this value"); }
        }
        type Original<T> = (
            CoerceValueCallback<T>,
            fn(&EffectiveValue<T>, &FerroObject, CoercionOperations<T>),
        );
        // Preserve the exact pre-construction request representation as an
        // independent mirror; the two new variants contain only borrows.
        #[allow(dead_code)]
        enum OriginalRequest<'a, T> {
            Recoerce {
                target: &'a EffectiveValue<T>,
                owner: &'a FerroObject,
                operations: CoercionOperations<T>,
            },
            EndReevaluation {
                target: &'a EffectiveValue<T>,
                owner: &'a FerroObject,
                operations: DefaultCoercionOperations<T>,
            },
            Default {
                coercion: &'a OriginalDispatch<T>,
                metadata: &'a StyledPropertyMetadata<T>,
                owner: &'a FerroObject,
                factory: &'a dyn DefaultEffectiveValueFactory<T>,
                operations: DefaultCoercionOperations<T>,
            },
        }
        #[allow(dead_code)]
        struct OriginalDispatch<T> {
            callback: CoerceValueCallback<T>,
            apply: for<'a> fn(OriginalRequest<'a, T>),
        }
        assert_eq!(size_of::<Coercion<DropOnly>>(), size_of::<Original<DropOnly>>());
        assert_eq!(align_of::<Coercion<DropOnly>>(), align_of::<Original<DropOnly>>());
        assert_eq!(size_of::<Option<Coercion<DropOnly>>>(), size_of::<Option<Original<DropOnly>>>());
        assert_eq!(size_of::<Coercion<DropOnly>>(), size_of::<OriginalDispatch<DropOnly>>());
        assert_eq!(align_of::<Coercion<DropOnly>>(), align_of::<OriginalDispatch<DropOnly>>());
        assert_eq!(size_of::<Option<Coercion<DropOnly>>>(), size_of::<Option<OriginalDispatch<DropOnly>>>());
        assert_eq!(align_of::<Option<Coercion<DropOnly>>>(), align_of::<Option<OriginalDispatch<DropOnly>>>());
        assert!(size_of::<CoercionRequest<'_, DropOnly>>() <= size_of::<OriginalRequest<'_, DropOnly>>());
        assert_eq!(align_of::<CoercionRequest<'_, DropOnly>>(), align_of::<OriginalRequest<'_, DropOnly>>());
        assert!(!needs_drop::<OriginalRequest<'_, DropOnly>>());
        assert!(!needs_drop::<CoercionRequest<'_, DropOnly>>());
        assert!(!needs_drop::<CoercionOperations<DropOnly>>());
        assert!(!needs_drop::<DefaultCoercionOperations<DropOnly>>());
        assert_eq!(size_of::<CoercionRequest<'_, DropOnly>>(), size_of::<CoercionRequest<'_, String>>());

        // Naming public metadata must not acquire Clone, PartialEq or 'static
        // bounds just because its private dispatch field names a request.
        let _: Option<StyledPropertyMetadata<DropOnly>> = None;
        fn borrowed<'a>(_: &'a ()) -> Option<StyledPropertyMetadata<&'a ()>> { None }
        let local = ();
        assert!(borrowed(&local).is_none());
    }
}

#[cfg(test)]
#[path = "ferro_property_metadata_construction_oracles.rs"]
pub(crate) mod construction_oracles;

/// Metadata for styled properties.
pub struct StyledPropertyMetadata<T> {
    base: FerroPropertyMetadata,
    default_value: Option<T>,
    coerce: Option<Coercion<T>>,
}

impl<T: Clone> Clone for StyledPropertyMetadata<T> {
    fn clone(&self) -> Self {
        Self {
            base: self.base.clone(),
            default_value: self.default_value.clone(),
            coerce: self.coerce.clone(),
        }
    }
}

impl<T> std::ops::Deref for StyledPropertyMetadata<T> {
    type Target = FerroPropertyMetadata;
    fn deref(&self) -> &FerroPropertyMetadata {
        &self.base
    }
}

impl<T: Clone + 'static> StyledPropertyMetadata<T> {
    /// Creates metadata. A `default_value` of `None` inherits the default
    /// value of the base metadata when merged.
    pub fn new(default_value: Option<T>) -> Self {
        Self {
            base: FerroPropertyMetadata::new(BindingMode::Default, Some(false)),
            default_value,
            coerce: None,
        }
    }

    pub fn with_default_binding_mode(mut self, mode: BindingMode) -> Self {
        self.base.default_binding_mode = mode;
        self
    }

    pub fn with_coerce(self, coerce: impl Fn(&FerroObject, T) -> T + 'static) -> Self {
        self.with_registered_coercion(Coercion::new(Rc::new(coerce)))
    }

    pub(crate) fn with_registered_coercion(mut self, coerce: Coercion<T>) -> Self {
        self.coerce = Some(coerce);
        self
    }

    /// Whether frame reevaluation recalculates coercion for an unchanged input
    /// (`with_coerce_on_reevaluation`).
    pub fn coerce_on_reevaluation(&self) -> bool {
        self.base.reevaluation != Some(false)
    }

    /// The typed operations of explicit coercion, for a property whose coercion is explicit.
    pub(crate) fn explicit_coercion(&self) -> Option<&'static crate::property_store::ExplicitFns<T>> {
        match self.base.reevaluation {
            Some(false) => explicit_table::<T>(),
            _ => None,
        }
    }

    pub fn with_enable_data_validation(mut self, enable: bool) -> Self {
        self.base.enable_data_validation = Some(enable);
        self
    }

    /// Selects immediate binding writeback from the change snapshot (`true`)
    /// or from the target's current effective value (`false`).
    pub fn with_binding_writeback_uses_change_value(mut self, value: bool) -> Self {
        self.base.binding_writeback_uses_change_value = Some(value);
        self
    }

    /// The default value of the property. Panics if the metadata has not been
    /// merged with a base that provides one.
    #[inline]
    pub fn default_value(&self) -> &T {
        ferroui_system::expected!(self.default_value.as_ref(), "metadata has no default value")
    }

    pub(crate) fn has_default_value(&self) -> bool {
        self.default_value.is_some()
    }

    /// The value coercion callback, if any.
    #[inline]
    pub fn coerce_value(&self) -> Option<&CoerceValueCallback<T>> {
        self.coerce.as_ref().map(Coercion::callback)
    }

    pub(crate) fn coercion(&self) -> Option<&Coercion<T>> {
        self.coerce.as_ref()
    }
}

impl<T: StyledValue> StyledPropertyMetadata<T> {
    /// Whether frame reevaluation recalculates coercion for an unchanged input.
    /// Defaults to true. A control returning false must explicitly coerce when
    /// its external dependencies change. Explicit writes, changed bindings and
    /// changed winning frame entries still coerce. Removing a winning frame
    /// restores the default without automatically coercing that fallback.
    /// Clearing an input also resets its coercion output without a callback.
    /// `FerroObject::reset_coercion` applies to a property whose coercion is explicit.
    pub fn with_coerce_on_reevaluation(mut self, value: bool) -> Self {
        if !value {
            // The store holds the values of the storage type, and reads the table of that type.
            register_explicit_table(crate::property_store::ExplicitFns::<T::Storage>::get());
            register_explicit_reset(TypeId::of::<EffectiveValue<T::Storage>>(), EffectiveValue::<T::Storage>::reset_erased);
        }
        self.base.reevaluation = Some(value);
        self
    }

    /// The metadata as the property keeps it, with values of the storage type of `T`: this
    /// metadata itself for a type that is its own storage type, else one with the default value
    /// converted and the coercion callback wrapped.
    pub(crate) fn into_stored(self) -> StyledPropertyMetadata<T::Storage> {
        // Decided when the function is compiled: the two types are the same or not.
        if TypeId::of::<T>() == TypeId::of::<T::Storage>() {
            let mut this = Some(self);
            let this: &mut dyn Any = &mut this;
            return this
                .downcast_mut::<Option<StyledPropertyMetadata<T::Storage>>>()
                .and_then(Option::take)
                .expect("a type that is its own storage type");
        }
        StyledPropertyMetadata {
            base: self.base,
            default_value: self.default_value.map(T::into_storage),
            coerce: self.coerce.map(|coerce| Coercion::new(stored_coercion::<T>(coerce.callback))),
        }
    }

    /// The metadata a property keeps, with values of the value type `T`: `stored` itself for a
    /// type that is its own storage type, else a copy.
    pub(crate) fn from_stored(stored: Rc<StyledPropertyMetadata<T::Storage>>) -> Rc<Self> {
        // As above.
        if TypeId::of::<T>() == TypeId::of::<T::Storage>() {
            let stored: Rc<dyn Any> = stored;
            return match stored.downcast::<Self>() {
                Ok(same) => same,
                Err(_) => unreachable!("a type that is its own storage type"),
            };
        }
        let coerce = stored.coerce.as_ref().map(|coerce| {
            let callback = coerce.callback().clone();
            // SAFETY: the callback gives values `T::into_storage` made (`stored_coercion`).
            let typed: CoerceValueCallback<T> =
                Rc::new(move |owner, value| unsafe { T::from_storage_trusted(callback(owner, value.into_storage())) });
            Coercion::new(typed)
        });
        Rc::new(Self {
            base: stored.base.clone(),
            // SAFETY: a property of `T` keeps values `T::into_storage` made.
            default_value: stored.default_value.clone().map(|value| unsafe { T::from_storage_trusted(value) }),
            coerce,
        })
    }
}

/// `callback`, for the values of `T` as the property store keeps them.
pub(crate) fn stored_coercion<T: StyledValue>(callback: CoerceValueCallback<T>) -> CoerceValueCallback<T::Storage> {
    // SAFETY: the store calls it with values `T::into_storage` made.
    Rc::new(move |owner, value| T::into_storage(callback(owner, unsafe { T::from_storage_trusted(value) })))
}

/// Metadata for direct properties. The part all value types have is first, so that code that reads only this is the same for each of them.
#[derive(Clone)]
#[repr(C)]
pub struct DirectPropertyMetadata<T> {
    base: FerroPropertyMetadata,
    unset_value: Option<T>,
}

impl<T> std::ops::Deref for DirectPropertyMetadata<T> {
    type Target = FerroPropertyMetadata;
    fn deref(&self) -> &FerroPropertyMetadata {
        &self.base
    }
}

impl<T: Clone + 'static> DirectPropertyMetadata<T> {
    pub fn new(unset_value: Option<T>) -> Self {
        Self { base: FerroPropertyMetadata::new(BindingMode::Default, None), unset_value }
    }

    pub fn with_default_binding_mode(mut self, mode: BindingMode) -> Self {
        self.base.default_binding_mode = mode;
        self
    }

    pub fn with_enable_data_validation(mut self, enable: bool) -> Self {
        self.base.enable_data_validation = Some(enable);
        self
    }

    /// Selects immediate binding writeback from the change snapshot (`true`)
    /// or from the target's current effective value (`false`).
    pub fn with_binding_writeback_uses_change_value(mut self, value: bool) -> Self {
        self.base.binding_writeback_uses_change_value = Some(value);
        self
    }

    /// The value to use when the property is set to the unset value.
    #[inline]
    pub fn unset_value(&self) -> &T {
        ferroui_system::expected!(self.unset_value.as_ref(), "metadata has no unset value")
    }
}

/// Behaviour shared by the typed metadata kinds so that [`MetadataTable`] can
/// manage them generically.
pub trait PropertyMetadata: Sized + 'static {
    fn merge(&mut self, base: &Self);
    fn freeze(&mut self);
    /// Returns metadata that is safe to use for any host type: a copy without
    /// host-specific callbacks.
    fn generate_type_safe_metadata(this: &Rc<Self>) -> Rc<Self>;
}

// Only MetadataTable::new uses this after freezing its owned metadata. Keep
// the public generation method independent: callers may supply unfrozen
// metadata, which must still make a frozen copy even without a coercer.
pub(crate) trait FrozenPropertyMetadata: PropertyMetadata {
    fn generate_frozen_type_safe_metadata(this: &Rc<Self>) -> Rc<Self>;
}

impl<T: Clone + 'static> FrozenPropertyMetadata for StyledPropertyMetadata<T> {
    fn generate_frozen_type_safe_metadata(this: &Rc<Self>) -> Rc<Self> {
        match this.coercion() {
            Some(coercion) => coercion.type_safe_metadata(this),
            None => this.clone(),
        }
    }
}

impl<T: Clone + 'static> FrozenPropertyMetadata for DirectPropertyMetadata<T> {
    fn generate_frozen_type_safe_metadata(this: &Rc<Self>) -> Rc<Self> {
        this.clone()
    }
}

impl<T: Clone + 'static> PropertyMetadata for StyledPropertyMetadata<T> {
    fn merge(&mut self, base: &Self) {
        self.base.merge(&base.base);
        if self.default_value.is_none() {
            self.default_value = base.default_value.clone();
        }
        if self.coerce.is_none() {
            self.coerce = base.coerce.clone();
        }
    }

    fn freeze(&mut self) {
        self.base.freeze();
    }

    fn generate_type_safe_metadata(this: &Rc<Self>) -> Rc<Self> {
        if this.is_read_only() && this.coerce.is_none() {
            return this.clone();
        }
        let mut copy = StyledPropertyMetadata::new(this.default_value.clone())
            .with_default_binding_mode(this.default_binding_mode())
            .with_enable_data_validation(this.enable_data_validation().unwrap_or(false));
        copy.base.binding_writeback_uses_change_value = this.base.binding_writeback_uses_change_value;
        copy.base.reevaluation = this.base.reevaluation;
        copy.freeze();
        Rc::new(copy)
    }
}

impl<T: Clone + 'static> PropertyMetadata for DirectPropertyMetadata<T> {
    fn merge(&mut self, base: &Self) {
        self.base.merge(&base.base);
        if self.unset_value.is_none() {
            self.unset_value = base.unset_value.clone();
        }
    }

    fn freeze(&mut self) {
        self.base.freeze();
    }

    fn generate_type_safe_metadata(this: &Rc<Self>) -> Rc<Self> {
        this.clone()
    }
}

/// Per-host-type metadata storage of a property, with the lookup rules of the
/// property system: the metadata registered for the nearest base class of the
/// queried type wins, falling back to the type-safe default metadata.
pub(crate) struct MetadataTable<M> {
    default_metadata: Rc<M>,
    inner: RefCell<MetadataEntries>,
    /// The table owns an `Rc<M>` for each value in `inner`.
    values: PhantomData<Rc<M>>,
}

/// A value of a table as the code all tables share holds it: the pointer `Rc::into_raw` gives
/// for an `Rc<M>` the table owns. Only the table knows `M` and turns the pointer back.
///
/// The registrations do not depend on the type of the metadata. With the values typed, adding
/// and removing one was compiled once for every value type of a property (`override_metadata`
/// and `unregister`, the second of which nothing but the table of virtual functions of a property
/// names): docs/binary-size.md, section 4.22.
type RawValue = *const ();

// The normal property has only its registration. Do not allocate the host
// index or cache until a second host actually provides different metadata.
// The cache of the metadata of every type it was asked for is a hash table by
// the address of the type, as the reference's `_metadataCache` dictionary
// (DEVIATIONS.md, corrected divergences); its hierarchy traversal is shared by
// every metadata type.
enum MetadataEntries {
    Single(Option<(&'static TypeInfo, RawValue)>),
    Multiple(Box<MetadataOverrides>),
}

struct MetadataOverrides {
    hosts: MetadataHosts,
    values: Vec<RawValue>,
}

impl MetadataEntries {
    /// Whether `type_` itself has a registration.
    fn has(entries: &RefCell<Self>, type_: &'static TypeInfo) -> bool {
        match &*entries.borrow() {
            MetadataEntries::Single(existing) => existing.as_ref().is_some_and(|(t, _)| std::ptr::eq(*t, type_)),
            MetadataEntries::Multiple(table) => host_index(&table.hosts.owners, type_).is_some(),
        }
    }

    /// The value for `type_`: that of the nearest class of its bases that has one, else `default`.
    #[inline(never)]
    fn find(entries: &RefCell<Self>, default: RawValue, type_: &'static TypeInfo) -> RawValue {
        let mut inner = entries.borrow_mut();
        match &mut *inner {
            MetadataEntries::Single(Some((host, value))) if host.is_assignable_from(type_) => *value,
            MetadataEntries::Single(_) => default,
            MetadataEntries::Multiple(table) => {
                let slot = table.hosts.resolve(type_);
                table.values.get(slot).copied().unwrap_or(default)
            }
        }
    }

    /// Adds the registration of `type_`, which has none.
    #[inline(never)]
    fn insert(entries: &RefCell<Self>, type_: &'static TypeInfo, value: RawValue) {
        let mut inner = entries.borrow_mut();
        match &mut *inner {
            MetadataEntries::Single(existing) => {
                if let Some((host, original)) = existing.take() {
                    *inner = MetadataEntries::Multiple(Box::new(MetadataOverrides {
                        hosts: MetadataHosts::new(host, type_),
                        values: vec![original, value],
                    }));
                } else {
                    *existing = Some((type_, value));
                }
            }
            MetadataEntries::Multiple(table) => {
                table.hosts.owners.push(type_);
                table.values.push(value);
                table.hosts.invalidate();
            }
        }
    }

    /// Removes the registration of `type_` and gives its value up with `release`, the function
    /// of the table for a value that left its entries.
    #[inline(never)]
    fn remove(entries: &RefCell<Self>, type_: &'static TypeInfo, release: unsafe fn(RawValue)) {
        crate::property_store::advance_metadata_generation();
        let removed = {
            let mut inner = entries.borrow_mut();
            match &mut *inner {
                MetadataEntries::Single(existing) => {
                    if existing.as_ref().is_some_and(|(t, _)| std::ptr::eq(*t, type_)) {
                        existing.take().map(|(_, value)| value)
                    } else {
                        None
                    }
                }
                MetadataEntries::Multiple(table) => match host_index(&table.hosts.owners, type_) {
                    Some(i) => {
                        table.hosts.owners.swap_remove(i);
                        let removed = table.values.swap_remove(i);
                        // Descendants may have cached the removed override.
                        table.hosts.invalidate();
                        if table.hosts.owners.len() == 1 {
                            let metadata = table.values.pop().expect("one registration remains");
                            *inner = MetadataEntries::Single(Some((table.hosts.owners[0], metadata)));
                        }
                        Some(removed)
                    }
                    None => None,
                },
            }
        };
        if let Some(removed) = removed {
            // SAFETY: the value left the entries above, and `release` is the function of the
            // table these entries belong to.
            unsafe { release(removed) };
        }
    }

    /// Gives every value up with `release`: what a table that goes away does.
    #[inline(never)]
    fn clear(&mut self, release: unsafe fn(RawValue)) {
        let values = match std::mem::replace(self, MetadataEntries::Single(None)) {
            MetadataEntries::Single(existing) => existing.into_iter().map(|(_, value)| value).collect(),
            MetadataEntries::Multiple(table) => table.values,
        };
        for value in values {
            // SAFETY: as in `remove`.
            unsafe { release(value) };
        }
    }
}

#[cold]
#[optimize(size)]
#[inline(never)]
fn metadata_already_set(property_name: &str, type_: &'static TypeInfo) {
    crate::refuse!(State, (), "Metadata is already set for {property_name} on {type_}.");
}

// Slots are stable until a registration changes. All metadata types share the
// hierarchy lookup and its cache, while the values stay strongly typed.
struct MetadataHosts {
    owners: Vec<&'static TypeInfo>,
    // Each key is a non-null, process-lifetime TypeInfo address. The cache grows
    // by powers of two and stays at most half full so every probe terminates.
    // Removing or adding an owner invalidates every inherited slot at once.
    slots: Vec<(usize, usize)>,
    occupied: usize,
}

impl MetadataHosts {
    fn new(first: &'static TypeInfo, second: &'static TypeInfo) -> Self {
        Self { owners: vec![first, second], slots: Vec::new(), occupied: 0 }
    }

    #[inline]
    fn bucket(key: usize, capacity: usize) -> usize {
        // Adjacent records have an odd stride after the shift. Fold higher
        // address bits into the index for independently aligned type descriptors.
        let hash = key >> std::mem::size_of::<TypeInfo>().trailing_zeros();
        (hash ^ (hash >> 7)) & (capacity - 1)
    }

    #[inline]
    fn resolve(&mut self, host: &'static TypeInfo) -> usize {
        let key = host as *const TypeInfo as usize;
        if !self.slots.is_empty() {
            let bucket = Self::bucket(key, self.slots.len());
            let (cached, slot) = self.slots[bucket];
            if cached == key {
                return slot;
            }
        }
        self.resolve_other(host, key)
    }

    #[inline(never)]
    fn resolve_other(&mut self, host: &'static TypeInfo, key: usize) -> usize {
        if !self.slots.is_empty() {
            let bucket = Self::find(&self.slots, key);
            if self.slots[bucket].0 != 0 {
                return self.slots[bucket].1;
            }
        }
        if self.occupied == self.slots.len() / 2 {
            let mut slots = vec![(0, 0); (self.slots.len() * 2).max(4)];
            for &(cached, slot) in &self.slots {
                if cached != 0 {
                    let bucket = Self::find(&slots, cached);
                    slots[bucket] = (cached, slot);
                }
            }
            self.slots = slots;
        }
        let bucket = Self::find(&self.slots, key);
        let slot = inherited_metadata_index(&self.owners, host).unwrap_or(usize::MAX);
        self.slots[bucket] = (key, slot);
        self.occupied += 1;
        slot
    }

    #[inline]
    fn find(slots: &[(usize, usize)], key: usize) -> usize {
        let mut bucket = Self::bucket(key, slots.len());
        while slots[bucket].0 != 0 && slots[bucket].0 != key {
            bucket = (bucket + 1) & (slots.len() - 1);
        }
        bucket
    }

    fn invalidate(&mut self) {
        self.slots.fill((0, 0));
        self.occupied = 0;
    }
}

fn host_index(hosts: &[&'static TypeInfo], host: &'static TypeInfo) -> Option<usize> {
    hosts.iter().position(|owner| std::ptr::eq(*owner, host))
}

fn inherited_metadata_index(hosts: &[&'static TypeInfo], host: &'static TypeInfo) -> Option<usize> {
    let mut current = Some(host);
    while let Some(t) = current {
        if let Some(index) = host_index(hosts, t) { return Some(index); }
        current = t.base_type();
    }
    None
}

impl<M> MetadataTable<M> {
    /// A table with the default metadata and at most one registration.
    fn from_parts(default_metadata: Rc<M>, registration: Option<(&'static TypeInfo, Rc<M>)>) -> Self {
        let registration = registration.map(|(host, value)| (host, Self::into_raw(value)));
        Self { default_metadata, inner: RefCell::new(MetadataEntries::Single(registration)), values: PhantomData }
    }

    /// Hands `value` to the entries of the table.
    #[inline]
    fn into_raw(value: Rc<M>) -> RawValue {
        Rc::into_raw(value).cast()
    }

    /// Another handle to a value the entries hold.
    ///
    /// # Safety
    ///
    /// `raw` is a value in the entries of this table, which `into_raw` put there and nothing
    /// has taken out since.
    #[inline]
    unsafe fn share(raw: RawValue) -> Rc<M> {
        // SAFETY: by the contract `raw` is the pointer of a live `Rc<M>`, whose count the
        // entries keep at one or more; the new handle has a count of its own.
        unsafe {
            Rc::increment_strong_count(raw.cast::<M>());
            Rc::from_raw(raw.cast::<M>())
        }
    }

    /// Drops the handle the entries held for a value that left them.
    ///
    /// # Safety
    ///
    /// `raw` came from `into_raw` of this table and is in its entries no more.
    unsafe fn release(raw: RawValue) {
        // SAFETY: by the contract this is the one handle `into_raw` gave up.
        drop(unsafe { Rc::from_raw(raw.cast::<M>()) });
    }
}

impl<M> Drop for MetadataTable<M> {
    #[inline]
    fn drop(&mut self) {
        self.inner.get_mut().clear(Self::release);
    }
}

impl<M: PropertyMetadata> MetadataTable<M> {
    pub fn new(host_type: &'static TypeInfo, mut metadata: M) -> Self
    where
        M: FrozenPropertyMetadata,
    {
        metadata.freeze();
        let metadata = Rc::new(metadata);
        let default_metadata = M::generate_frozen_type_safe_metadata(&metadata);
        Self::from_parts(default_metadata, Some((host_type, metadata)))
    }

    /// A table for a property that shares its identity with `source` (added
    /// owner) and optionally carries metadata for the new owner.
    pub fn for_added_owner(source: &Self, owner_type: &'static TypeInfo, metadata: Option<M>) -> Self {
        Self::from_parts(source.default_metadata.clone(), metadata.map(|m| (owner_type, Rc::new(m))))
    }

    #[cfg(test)]
    pub fn default_metadata(&self) -> &Rc<M> {
        &self.default_metadata
    }

    // The look-up stays with the metadata type, as it was: it runs for every read of a default
    // value and of the metadata of a property, and one call more for it (to code all tables
    // share) cost the styling and the propagation benchmarks up to a tenth of their time. Only
    // the values are read as the pointers the entries hold (docs/binary-size.md, section 4.22).
    pub fn get(&self, type_: &'static TypeInfo) -> Rc<M> {
        let mut inner = self.inner.borrow_mut();
        let table = match &mut *inner {
            MetadataEntries::Single(Some((host, value))) => {
                let default: RawValue = Rc::as_ptr(&self.default_metadata).cast();
                return if std::ptr::eq(*value, default) || host.is_assignable_from(type_) {
                    // SAFETY: a value of the entries of this table.
                    unsafe { Self::share(*value) }
                } else {
                    self.default_metadata.clone()
                };
            }
            MetadataEntries::Single(None) => return self.default_metadata.clone(),
            MetadataEntries::Multiple(table) => table,
        };
        let slot = table.hosts.resolve(type_);
        match table.values.get(slot) {
            // SAFETY: a value of the entries of this table.
            Some(value) => unsafe { Self::share(*value) },
            None => self.default_metadata.clone(),
        }
    }

    /// [`get`](Self::get) for the metadata of direct properties, which are asked for seldom: the look-up is shared.
    pub fn get_seldom(&self, type_: &'static TypeInfo) -> Rc<M> {
        // SAFETY: a value of the entries of this table, or its default one.
        unsafe { Self::share(self.find(type_)) }
    }

    /// What `read` takes from the metadata of `type_`, with no handle to it: `read` calls nothing that may change the table.
    #[inline]
    pub fn read<R>(&self, type_: &'static TypeInfo, read: impl FnOnce(&M) -> R) -> R {
        // SAFETY: as in `get_seldom`, and the table keeps the value while `read` runs.
        read(unsafe { &*self.find(type_).cast::<M>() })
    }

    #[inline]
    fn find(&self, type_: &'static TypeInfo) -> RawValue {
        MetadataEntries::find(&self.inner, Rc::as_ptr(&self.default_metadata).cast(), type_)
    }

    pub fn override_metadata(&self, property_name: &str, type_: &'static TypeInfo, mut metadata: M) {
        crate::property_store::advance_metadata_generation();
        if MetadataEntries::has(&self.inner, type_) {
            return metadata_already_set(property_name, type_);
        }
        let base = self.get(type_);
        metadata.merge(&base);
        metadata.freeze();
        MetadataEntries::insert(&self.inner, type_, Self::into_raw(Rc::new(metadata)));
    }

    #[inline]
    pub fn unregister(&self, type_: &'static TypeInfo) {
        MetadataEntries::remove(&self.inner, type_, Self::release);
    }
}

#[cfg(test)]
mod metadata_table_tests {
    use super::*;

    static ROOT: TypeInfo = TypeInfo::new("Root", None);
    static CHILD: TypeInfo = TypeInfo::new("Child", Some(&ROOT));
    static LEAF: TypeInfo = TypeInfo::new("Leaf", Some(&CHILD));
    static SIBLING: TypeInfo = TypeInfo::new("Sibling", Some(&ROOT));

    #[test]
    fn colliding_cache_entries_follow_replaced_and_removed_registrations() {
        static TYPES: [TypeInfo; 16] = [const { TypeInfo::new("Derived", Some(&CHILD)) }; 16];
        let table = MetadataTable::new(&ROOT, StyledPropertyMetadata::new(Some(1)));
        table.override_metadata("Number", &CHILD, StyledPropertyMetadata::new(Some(2)));
        table.override_metadata("Number", &TYPES[0], StyledPropertyMetadata::new(Some(3)));
        for _ in 0..2 {
            for (i, host) in TYPES.iter().enumerate() {
                assert_eq!(*table.get(host).default_value(), if i == 0 { 3 } else { 2 });
            }
        }
        table.unregister(&CHILD);
        for (i, host) in TYPES.iter().enumerate() {
            assert_eq!(*table.get(host).default_value(), if i == 0 { 3 } else { 1 });
        }
        table.override_metadata("Number", &CHILD, StyledPropertyMetadata::new(Some(4)));
        for (i, host) in TYPES.iter().enumerate().rev() {
            assert_eq!(*table.get(host).default_value(), if i == 0 { 3 } else { 4 });
        }
    }

    // The entries hold the values as pointers the code of all tables shares; the table gives a
    // value up when it leaves the entries and when the table goes.
    #[test]
    fn a_table_gives_up_a_value_that_leaves_it_and_every_value_when_it_goes() {
        let table = MetadataTable::new(&ROOT, StyledPropertyMetadata::new(Some(1)));
        table.override_metadata("Number", &CHILD, StyledPropertyMetadata::new(Some(2)));
        table.override_metadata("Number", &SIBLING, StyledPropertyMetadata::new(Some(3)));
        let root = Rc::downgrade(&table.get(&ROOT));
        let child = Rc::downgrade(&table.get(&CHILD));
        let sibling = Rc::downgrade(&table.get(&SIBLING));

        // A handle the table hands out has a count of its own beside the one of the table.
        let held = table.get(&LEAF);
        assert_eq!(*held.default_value(), 2);
        assert_eq!(Rc::strong_count(&held), 2);
        table.unregister(&CHILD);
        assert_eq!(Rc::strong_count(&held), 1);
        drop(held);
        assert!(child.upgrade().is_none());
        assert!(root.upgrade().is_some() && sibling.upgrade().is_some());

        // One registration is left after the next, and none after the last.
        table.unregister(&SIBLING);
        assert!(sibling.upgrade().is_none());
        assert_eq!(*table.get(&SIBLING).default_value(), 1);
        drop(table);
        assert!(root.upgrade().is_none());

        let table = MetadataTable::new(&ROOT, StyledPropertyMetadata::new(Some(1)));
        table.override_metadata("Number", &CHILD, StyledPropertyMetadata::new(Some(2)));
        let (root, child) = (Rc::downgrade(&table.get(&ROOT)), Rc::downgrade(&table.get(&CHILD)));
        drop(table);
        assert!(root.upgrade().is_none() && child.upgrade().is_none());
    }

    #[test]
    fn unregister_invalidates_inherited_and_relocated_overrides() {
        let table = MetadataTable::new(&ROOT, StyledPropertyMetadata::new(Some(1)));
        table.override_metadata("Number", &CHILD, StyledPropertyMetadata::new(Some(2)));
        table.override_metadata("Number", &SIBLING, StyledPropertyMetadata::new(Some(3)));
        assert_eq!(*table.get(&LEAF).default_value(), 2);
        assert_eq!(*table.get(&SIBLING).default_value(), 3);

        table.unregister(&CHILD);
        assert_eq!(*table.get(&LEAF).default_value(), 1);
        assert_eq!(*table.get(&SIBLING).default_value(), 3);
        table.override_metadata("Number", &CHILD, StyledPropertyMetadata::new(Some(4)));
        assert_eq!(*table.get(&LEAF).default_value(), 4);
    }
}
