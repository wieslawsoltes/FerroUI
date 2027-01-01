//! Runtime knowledge about value types for the untyped parts of the binding
//! system.
//!
//! An untyped value ([`BoxedValue`]) holds exactly one Rust type and offers
//! no way to ask "is this nullable", "can this be shown as text" or "can this
//! be converted to the target property's type". The managed runtime answers
//! those questions through reflection; here they are answered by a per-thread
//! table keyed by [`TypeId`], filled by explicit registration. Typed
//! (compiled) bindings whose source and target types match never consult the
//! table.

use crate::stored_call::{Call1, Call2};
use crate::utilities::CultureInfo;
use icu_locale_core::Locale;
use crate::{AnyValue, BoxedValue, FerroObject, ObjectType, PropertyValue, Ref, StyledElement, TypeInfo, Upcast};
use std::any::TypeId;
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::hash::{BuildHasherDefault, Hasher};
use std::rc::Rc;

/// Identifies the type of a value: the equivalent of a runtime type handle
/// for values that are not class instances.
#[derive(Clone, Copy)]
pub struct ValueType {
    id: TypeId,
    name: &'static str,
}

impl ValueType {
    /// The value type of `T`.
    #[inline]
    pub fn of<T: 'static>() -> Self {
        Self { id: TypeId::of::<T>(), name: crate::type_names::stored_name::<T>() }
    }

    /// Creates a value type from its parts.
    #[inline]
    pub fn new(id: TypeId, name: &'static str) -> Self {
        Self { id, name }
    }

    /// The value type of the contents of an untyped value.
    #[inline]
    pub fn of_value(value: &dyn AnyValue) -> Self {
        Self { id: value_type_id(&*value), name: value.any_value_type_name() }
    }

    /// The "any value" type: the type of targets that accept every value
    /// unconverted.
    #[inline]
    pub fn object() -> Self {
        Self::of::<Option<BoxedValue>>()
    }

    #[inline]
    pub fn id(&self) -> TypeId {
        self.id
    }

    #[inline]
    pub fn name(&self) -> &'static str {
        crate::type_names::name_of(self.id, self.name)
    }

    #[inline]
    pub fn is<T: 'static>(&self) -> bool {
        self.id == TypeId::of::<T>()
    }

    /// Whether this is the "any value" type (`Option<BoxedValue>` or
    /// `BoxedValue`).
    #[inline]
    pub fn is_object(&self) -> bool {
        self.is::<Option<BoxedValue>>() || self.is::<BoxedValue>()
    }

    /// Whether this is the string type.
    #[inline]
    pub fn is_string(&self) -> bool {
        self.is::<String>() || self.is::<Option<String>>()
    }
}

impl PartialEq for ValueType {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for ValueType {}

impl fmt::Debug for ValueType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl fmt::Display for ValueType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// The type ID of the contents of an untyped value.
#[inline]
pub(crate) fn value_type_id(value: &dyn AnyValue) -> TypeId {
    <dyn std::any::Any>::type_id(value.as_any())
}

/// A hasher for `TypeId` keys: type IDs are already well distributed.
#[derive(Default)]
struct IdHasher(u64);

impl Hasher for IdHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = self.0.rotate_left(8) ^ u64::from(b);
        }
    }
    fn write_u64(&mut self, i: u64) {
        self.0 = self.0.rotate_left(32) ^ i;
    }
}

type IdMap<K, V> = HashMap<K, V, BuildHasherDefault<IdHasher>>;

type ErasedBoxFn = fn(Rc<dyn std::any::Any>) -> Result<BoxedValue, Rc<dyn std::any::Any>>;
type DisplayFn = fn(&dyn AnyValue) -> String;

/// A registered conversion between two value types: data, not a closure (rule 2 of the
/// porting guide's "Binary size", #566). A registration stores the typed function it is
/// given and the adapter of its pair of types, which downcasts the value, calls the function
/// and boxes the result: no closure type, vtable or drop glue per registration. Only what
/// captures state ([`ValueTypes::register_cast_with`], the boxed casts) is a closure.
#[derive(Clone)]
enum ErasedConversion {
    /// A typed function with its adapter ([`TypedConvert`]).
    Typed(TypedConvert),
    /// The wrap of a value of the inner type of a nullable form (`T` to `Option<T>`).
    Nullable(NullableHandler),
    /// One of the casts between the forms of a reference type ([`ValueTypes::register_reference`]).
    Reference(fn(ReferenceCastKind, &BoxedValue) -> Option<BoxedValue>, ReferenceCastKind),
    /// A closure of a borrowed value.
    AnyClosure(AnyClosure),
    /// A closure that needs the shared box itself ([`ValueTypes::register_boxed_cast`]).
    BoxedClosure(BoxedClosure),
}

impl ErasedConversion {
    /// `value` converted, or `None` when it does not convert.
    fn apply(&self, value: &BoxedValue) -> Option<BoxedValue> {
        match self {
            ErasedConversion::Typed(typed) => typed.apply(value.as_any()),
            ErasedConversion::Nullable(operation) => operation.run(NullableRequest::Wrap(value.as_any())),
            ErasedConversion::Reference(cast, kind) => cast(*kind, value),
            ErasedConversion::AnyClosure(convert) => convert.run(value.as_any()),
            ErasedConversion::BoxedClosure(convert) => convert.run(value),
        }
    }

    /// A borrowed value converted. The conversions that need the shared box (the casts of a
    /// reference type, the boxed casts) are never registered for borrowed values.
    fn apply_any(&self, value: &dyn std::any::Any) -> Option<BoxedValue> {
        match self {
            ErasedConversion::Typed(typed) => typed.apply(value),
            ErasedConversion::Nullable(operation) => operation.run(NullableRequest::Wrap(value)),
            ErasedConversion::AnyClosure(convert) => convert.run(value),
            ErasedConversion::Reference(..) | ErasedConversion::BoxedClosure(_) => None,
        }
    }
}

/// A typed conversion function with its type erased, and the adapter compiled once for its
/// pair of types that calls it. Made only by the constructors below, each of which pairs a
/// function with the adapter of its own type.
#[derive(Clone, Copy)]
struct TypedConvert {
    adapter: unsafe fn(*const (), &dyn std::any::Any) -> Option<BoxedValue>,
    typed: *const (),
}

impl TypedConvert {
    /// A cast: `fn(&TFrom) -> TTo`.
    fn cast<TFrom: 'static, TTo: PropertyValue>(cast: fn(&TFrom) -> TTo) -> Self {
        /// # Safety
        /// `typed` is a `fn(&TFrom) -> TTo`.
        #[optimize(size)]
        unsafe fn adapter<TFrom: 'static, TTo: PropertyValue>(typed: *const (), value: &dyn std::any::Any) -> Option<BoxedValue> {
            // SAFETY: the constructor stored a function of this type.
            let cast = unsafe { std::mem::transmute::<*const (), fn(&TFrom) -> TTo>(typed) };
            value.downcast_ref::<TFrom>().map(|value| Rc::new(cast(value)) as BoxedValue)
        }
        Self { adapter: adapter::<TFrom, TTo>, typed: cast as *const () }
    }

    /// A conversion: `fn(&TFrom) -> Option<TTo>`.
    fn conversion<TFrom: 'static, TTo: PropertyValue>(convert: fn(&TFrom) -> Option<TTo>) -> Self {
        /// # Safety
        /// `typed` is a `fn(&TFrom) -> Option<TTo>`.
        #[optimize(size)]
        unsafe fn adapter<TFrom: 'static, TTo: PropertyValue>(typed: *const (), value: &dyn std::any::Any) -> Option<BoxedValue> {
            // SAFETY: the constructor stored a function of this type.
            let convert = unsafe { std::mem::transmute::<*const (), fn(&TFrom) -> Option<TTo>>(typed) };
            value.downcast_ref::<TFrom>().and_then(convert).map(|value| Rc::new(value) as BoxedValue)
        }
        Self { adapter: adapter::<TFrom, TTo>, typed: convert as *const () }
    }

    /// A cast that holds for some values only: `fn(&TFrom) -> Result<TTo, String>`.
    fn try_cast<TFrom: 'static, TTo: PropertyValue>(cast: fn(&TFrom) -> Result<TTo, String>) -> Self {
        /// # Safety
        /// `typed` is a `fn(&TFrom) -> Result<TTo, String>`.
        #[optimize(size)]
        unsafe fn adapter<TFrom: 'static, TTo: PropertyValue>(typed: *const (), value: &dyn std::any::Any) -> Option<BoxedValue> {
            // SAFETY: the constructor stored a function of this type.
            let cast = unsafe { std::mem::transmute::<*const (), fn(&TFrom) -> Result<TTo, String>>(typed) };
            value.downcast_ref::<TFrom>().and_then(|value| cast(value).ok()).map(|value| Rc::new(value) as BoxedValue)
        }
        Self { adapter: adapter::<TFrom, TTo>, typed: cast as *const () }
    }

    /// The conversion of text: `fn(&str) -> Option<T>` applied to a `String`.
    fn parse<T: PropertyValue>(parse: fn(&str) -> Option<T>) -> Self {
        /// # Safety
        /// `typed` is a `fn(&str) -> Option<T>`.
        #[optimize(size)]
        unsafe fn adapter<T: PropertyValue>(typed: *const (), value: &dyn std::any::Any) -> Option<BoxedValue> {
            // SAFETY: the constructor stored a function of this type.
            let parse = unsafe { std::mem::transmute::<*const (), fn(&str) -> Option<T>>(typed) };
            value.downcast_ref::<String>().and_then(|text| parse(text)).map(|value| Rc::new(value) as BoxedValue)
        }
        Self { adapter: adapter::<T>, typed: parse as *const () }
    }

    #[inline]
    fn apply(self, value: &dyn std::any::Any) -> Option<BoxedValue> {
        // SAFETY: `adapter` was made for `typed` by the constructor that paired them.
        unsafe { (self.adapter)(self.typed, value) }
    }
}

/// Why a value is refused by a cast that holds for some values of its type only: the error
/// of the typed function of [`ValueTypes::register_try_cast`], with its type erased as in
/// [`TypedConvert`].
#[derive(Clone, Copy)]
struct TypedCastError {
    adapter: unsafe fn(*const (), &dyn AnyValue) -> Option<String>,
    typed: *const (),
}

impl TypedCastError {
    fn new<TFrom: 'static, TTo: 'static>(cast: fn(&TFrom) -> Result<TTo, String>) -> Self {
        /// # Safety
        /// `typed` is a `fn(&TFrom) -> Result<TTo, String>`.
        #[optimize(size)]
        unsafe fn adapter<TFrom: 'static, TTo: 'static>(typed: *const (), value: &dyn AnyValue) -> Option<String> {
            // SAFETY: the constructor stored a function of this type.
            let cast = unsafe { std::mem::transmute::<*const (), fn(&TFrom) -> Result<TTo, String>>(typed) };
            cast(value.downcast_ref::<TFrom>()?).err()
        }
        Self { adapter: adapter::<TFrom, TTo>, typed: cast as *const () }
    }

    fn apply(self, value: &dyn AnyValue) -> Option<String> {
        // SAFETY: `adapter` was made for `typed` by the constructor that paired them.
        unsafe { (self.adapter)(self.typed, value) }
    }
}

// The request borrows its input: the caller retains the original owning box
// through conversion and unwinding. Each nullable type supplies one operation
// entry instead of separately address-taken unwrap, null and wrap leaves.
enum NullableRequest<'a> {
    /// The contents of a `Some` of the nullable type, `None` for a null.
    Unwrap(&'a dyn AnyValue),
    /// A boxed null of the nullable type.
    Null,
    /// A value of the inner type wrapped in the nullable type, `None` for a
    /// value of another type.
    Wrap(&'a dyn std::any::Any),
}

type NullableOperation = for<'a> fn(NullableRequest<'a>) -> Option<BoxedValue>;

/// Out-of-line type check for [`nullable_operation`] so each of its ~1,300
/// monomorphizations avoids duplicating `TypeId` comparison and vtable dispatch.
#[inline(never)]
#[optimize(size)]
fn downcast_any_data(value: &dyn std::any::Any, expected: TypeId) -> Option<std::ptr::NonNull<()>> {
    (value.type_id() == expected).then(|| std::ptr::NonNull::from(value).cast())
}

/// The typed leaf of `Option<T>`: the only nullable code compiled per type.
#[optimize(size)]
fn nullable_operation<T: PropertyValue>(request: NullableRequest<'_>) -> Option<BoxedValue> {
    match request {
        NullableRequest::Unwrap(value) => {
            let ptr = downcast_any_data(value.as_any(), TypeId::of::<Option<T>>())?;
            // SAFETY: `downcast_any_data` verified the runtime type is `Option<T>`.
            match unsafe { ptr.cast::<Option<T>>().as_ref() } {
                Some(v) => Some(Rc::new(v.clone())),
                None => None,
            }
        }
        NullableRequest::Null => Some(Rc::new(Option::<T>::None)),
        NullableRequest::Wrap(value) => {
            let ptr = downcast_any_data(value, TypeId::of::<T>())?;
            // SAFETY: `downcast_any_data` verified the runtime type is `T`.
            let v = unsafe { ptr.cast::<T>().as_ref() };
            Some(Rc::new(Some(v.clone())))
        }
    }
}

/// Dispatches nullable operations without generating per-class or per-enum wrapper functions.
#[derive(Clone, Copy)]
enum NullableHandler {
    Fn(NullableOperation),
    Handle(&'static HandleForm),
    Enum(&'static crate::EnumMembers, &'static crate::EnumMembers),
}

impl NullableHandler {
    #[inline]
    fn run(self, request: NullableRequest<'_>) -> Option<BoxedValue> {
        match self {
            NullableHandler::Fn(op) => op(request),
            NullableHandler::Handle(form) => handle_nullable_operation(form, request),
            NullableHandler::Enum(members, nullable) => nullable_enum_member(members, nullable, request),
        }
    }
}

/// Dispatches root-to-handle object restoration without generating per-class wrapper functions.
#[derive(Clone, Copy)]
enum FromObjectHandler {
    Fn(FromObjectFn),
    Handle(&'static HandleForm),
}

impl FromObjectHandler {
    #[inline]
    fn run(self, value: Ref<FerroObject>) -> Option<BoxedValue> {
        match self {
            FromObjectHandler::Fn(f) => f(value),
            FromObjectHandler::Handle(form) => handle_from_object(form, value),
        }
    }
}

/// What the handle types `Ref<T>` and `Option<Ref<T>>` of a class differ in from those of another class. The handles of all classes have one
/// layout, so the code that makes, reads and converts them is one, and a class adds this row alone.
struct HandleForm {
    class: &'static TypeInfo,
    identity: &'static crate::type_system::TypeIdentity,
    /// The numbers of `Ref<T>` and `Option<Ref<T>>`.
    ids: [TypeId; 2],
    #[cfg(not(feature = "original-names"))]
    name: fn() -> &'static str,
    boxed: fn(Rc<Ref<FerroObject>>) -> BoxedValue,
    boxed_nullable: fn(Rc<Option<Ref<FerroObject>>>) -> BoxedValue,
}

impl HandleForm {
    const fn of<T: ObjectType>() -> Self {
        #[optimize(size)]
        fn boxed<T: ObjectType>(value: Rc<Ref<FerroObject>>) -> BoxedValue {
            // SAFETY: `Ref` is transparent over a pointer whose type does not name the class, and who boxes has a handle of a `T`.
            unsafe { Rc::from_raw(Rc::into_raw(value).cast::<Ref<T>>()) }
        }
        #[optimize(size)]
        fn boxed_nullable<T: ObjectType>(value: Rc<Option<Ref<FerroObject>>>) -> BoxedValue {
            // SAFETY: as above; so have the nullable forms one layout.
            unsafe { Rc::from_raw(Rc::into_raw(value).cast::<Option<Ref<T>>>()) }
        }
        Self {
            class: T::TYPE,
            identity: T::IDENTITY,
            ids: [TypeId::of::<Ref<T>>(), TypeId::of::<Option<Ref<T>>>()],
            #[cfg(not(feature = "original-names"))]
            name: crate::type_names::stored_name::<Ref<T>>,
            boxed: boxed::<T>,
            boxed_nullable: boxed_nullable::<T>,
        }
    }

    #[inline]
    fn type_name(&self) -> &'static str {
        #[cfg(feature = "original-names")]
        {
            ""
        }
        #[cfg(not(feature = "original-names"))]
        {
            (self.name)()
        }
    }
}

/// The object in a boxed handle of any class.
///
/// # Safety
/// `value` is a `Ref<T>`: the registry has its type among those of handles.
unsafe fn handle_in(value: &dyn std::any::Any) -> &Ref<FerroObject> {
    // SAFETY: the caller's; `Ref` is transparent over a pointer whose type does not name the class.
    unsafe { &*std::ptr::from_ref(value).cast::<Ref<FerroObject>>() }
}

fn handle_as_object(value: &dyn AnyValue) -> Option<Ref<FerroObject>> {
    // SAFETY: `ValueTypes::as_object` finds this function by the type of the value.
    Some(unsafe { handle_in(value.as_any()) }.clone())
}

#[inline(never)]
#[optimize(size)]
fn handle_from_object(form: &'static HandleForm, value: Ref<FerroObject>) -> Option<BoxedValue> {
    (*value).get_type().derives_from(form.identity).then(|| (form.boxed)(Rc::new(value)))
}

#[inline(never)]
#[optimize(size)]
fn handle_from_object_nullable(form: &'static HandleForm, value: Ref<FerroObject>) -> Option<BoxedValue> {
    (*value).get_type().derives_from(form.identity).then(|| (form.boxed_nullable)(Rc::new(Some(value))))
}

/// [`nullable_operation`] of the handles of a class. Who has the operation found it by the type of the value it gives.
#[inline(never)]
#[optimize(size)]
fn handle_nullable_operation(form: &'static HandleForm, request: NullableRequest<'_>) -> Option<BoxedValue> {
    match request {
        NullableRequest::Unwrap(value) => {
            // SAFETY: the registry has the operation for the type `Option<Ref<T>>` of the value, whose layout is one for all classes.
            let value = unsafe { &*std::ptr::from_ref(value.as_any()).cast::<Option<Ref<FerroObject>>>() };
            value.clone().map(|value| (form.boxed)(Rc::new(value)))
        }
        NullableRequest::Null => Some((form.boxed_nullable)(Rc::new(None))),
        NullableRequest::Wrap(value) => {
            // SAFETY: the registry has the operation for the type `Ref<T>` of the value.
            Some((form.boxed_nullable)(Rc::new(Some(unsafe { handle_in(value) }.clone()))))
        }
    }
}

/// [`nullable_operation`] of an enumeration, read from the table of its members and the table of
/// its nullable form (`None` first, then `Some` of each member in order): the contents of a nullable
/// member is the member, a null and a wrapped member are the static values of the nullable form.
#[inline(never)]
#[optimize(size)]
fn nullable_enum_member(
    members: &'static crate::EnumMembers,
    nullable: &'static crate::EnumMembers,
    request: NullableRequest<'_>,
) -> Option<BoxedValue> {
    match request {
        NullableRequest::Unwrap(value) => {
            let index = nullable.index_of(nullable.number_of(value.as_any())?)?;
            crate::ferro_property::box_enum_member(members, index.checked_sub(1)?)
        }
        NullableRequest::Null => crate::ferro_property::box_enum_member(nullable, 0),
        NullableRequest::Wrap(value) => {
            let index = members.index_of(members.number_of(value)?)?;
            crate::ferro_property::box_enum_member(nullable, index + 1)
        }
    }
}

type ObjectFn = fn(&dyn AnyValue) -> Option<Ref<FerroObject>>;
type FromObjectFn = fn(Ref<FerroObject>) -> Option<BoxedValue>;
type AnyClosure = Rc<dyn for<'a> Call1<&'a dyn std::any::Any, Option<BoxedValue>>>;
type BoxedClosure = Rc<dyn for<'a> Call1<&'a BoxedValue, Option<BoxedValue>>>;
type ReferenceIdentityFn = Rc<dyn for<'a> Call1<&'a dyn AnyValue, Option<*const ()>>>;
type InterfaceObjectFn = Rc<dyn for<'a> Call1<&'a dyn AnyValue, Option<Ref<FerroObject>>>>;
type OrderingFn = Rc<dyn for<'a, 'b> Call2<&'a dyn AnyValue, &'b dyn AnyValue, Option<std::cmp::Ordering>>>;
type ReferenceViewFn = Rc<dyn Fn(&BoxedValue) -> Option<BoxedValue>>;

/// The cast of an object to the handle of an interface its class declares, with its types erased as in [`TypedConvert`].
#[derive(Clone, Copy)]
struct InterfaceFn {
    adapter: unsafe fn(*const (), &Ref<FerroObject>) -> Option<BoxedValue>,
    typed: *const (),
}

impl InterfaceFn {
    fn of<T: ObjectType, I: PropertyValue>(cast: fn(Ref<T>) -> I) -> Self {
        /// # Safety
        /// `typed` is a `fn(Ref<T>) -> I`.
        #[optimize(size)]
        unsafe fn adapter<T: ObjectType, I: PropertyValue>(typed: *const (), object: &Ref<FerroObject>) -> Option<BoxedValue> {
            // SAFETY: the constructor stored a function of this type.
            let cast = unsafe { std::mem::transmute::<*const (), fn(Ref<T>) -> I>(typed) };
            object.cast::<T>().map(|object| Rc::new(cast(object)) as BoxedValue)
        }
        Self { adapter: adapter::<T, I>, typed: cast as *const () }
    }

    fn apply(self, object: &Ref<FerroObject>) -> Option<BoxedValue> {
        // SAFETY: `adapter` was made for `typed` by the constructor that paired them.
        unsafe { (self.adapter)(self.typed, object) }
    }
}

/// The registrations that recover values from `Rc<dyn Any>` (the erased boxers and the reference
/// views), apart from the table: only an application that makes one links them and their maps.
#[derive(Default)]
struct ErasedRegistry {
    boxes: IdMap<TypeId, ErasedBoxFn>,
    /// Declared model views (for example `Rc<dyn Trait>`) -> the same object allocation.
    views: IdMap<TypeId, ReferenceViewFn>,
}

crate::ferro_thread_local! {
    static ERASED: RefCell<ErasedRegistry> = RefCell::new(ErasedRegistry::default());
}

fn find_reference_view(id: TypeId) -> Option<ReferenceViewFn> {
    ERASED.with(|r| r.borrow().views.get(&id).cloned())
}

fn insert_reference_view(id: TypeId, view: ReferenceViewFn) {
    ERASED.with(|r| r.borrow_mut().views.insert(id, view));
    with_registry(|r| r.view_lookup = Some(find_reference_view));
}

#[derive(Default)]
struct TypeEntry {
    display: Option<DisplayFn>,
    nullable: Option<NullableHandler>,
    nullable_inner: Option<ValueType>,
    object: Option<&'static HandleForm>,
    is_reference: bool,
    reference_handle_target: Option<TypeId>,
    reference_object_handle: Option<TypeId>,
    reference_identity: Option<ReferenceIdentityFn>,
    #[cfg(feature = "compiler-metadata")]
    element_ref: Option<(&'static TypeInfo, bool)>,
    element_ref_object: Option<(ObjectFn, FromObjectFn)>,
    interfaces: Option<Box<Vec<(&'static TypeInfo, InterfaceFn)>>>,
    interface_object: Option<InterfaceObjectFn>,
    ordering: Option<OrderingFn>,
}

#[derive(Default)]
struct PairEntry {
    conversion: Option<ErasedConversion>,
    cast: Option<ErasedConversion>,
    cast_error: Option<TypedCastError>,
    any_conversion: Option<ErasedConversion>,
    #[cfg(feature = "compiler-metadata")]
    is_deref: bool,
}

#[derive(Default)]
struct Registry {
    types: IdMap<TypeId, Box<TypeEntry>>,
    pairs: IdMap<(TypeId, TypeId), Box<PairEntry>>,
    #[cfg(feature = "compiler-metadata")]
    deref_count: usize,
    /// The lookup of a reference view (`find_reference_view`), installed by the first view
    /// registered on the thread: until then no value is a view, and `reference_object` reads none.
    view_lookup: Option<fn(TypeId) -> Option<ReferenceViewFn>>,
}

/// A registered cast of a reference type that applies to another form of
/// the source or of the target: the cast between the forms of the source
/// (if needed), the registered cast, the cast between the forms of the
/// target (if needed).
type ReferenceCast = (Option<ErasedConversion>, ErasedConversion, Option<ErasedConversion>);

impl Registry {
    #[inline]
    fn type_entry(&self, id: TypeId) -> Option<&TypeEntry> {
        self.types.get(&id).map(|e| &**e)
    }

    #[inline]
    fn type_entry_mut(&mut self, id: TypeId) -> &mut TypeEntry {
        &mut **self.types.entry(id).or_default()
    }

    #[inline]
    fn pair_entry(&self, key: (TypeId, TypeId)) -> Option<&PairEntry> {
        self.pairs.get(&key).map(|e| &**e)
    }

    #[inline]
    fn pair_entry_mut(&mut self, key: (TypeId, TypeId)) -> &mut PairEntry {
        &mut **self.pairs.entry(key).or_default()
    }

    /// Whether a value of the type `id`, which is neither `BoxedValue` nor `Option<BoxedValue>`, is
    /// its own untyped form: not a registered nullable, not the handle of a model type and, while
    /// no reference view is registered, not a view. Most values are (numbers, strings, records),
    /// and the boxing of every item of a source and every binding value asks this first: one
    /// lookup of the unified type map, with no call out of line.
    #[inline]
    fn is_own_untyped_form(&self, id: TypeId) -> bool {
        self.view_lookup.is_none()
            && self.type_entry(id).is_none_or(|e| e.nullable.is_none() && e.reference_handle_target.is_none())
    }

    /// The other form of a reference type: the handle `Rc<T>` of the object
    /// form `T`, and the reverse.
    fn other_reference_form(&self, id: TypeId) -> Option<TypeId> {
        let entry = self.type_entry(id)?;
        entry.reference_handle_target.or(entry.reference_object_handle)
    }

    /// The assignability cast registered between any form of the reference
    /// type `from` (the object `A`, its handle `Rc<A>`) and any form of
    /// `to`, whichever forms it was registered for.
    fn reference_cast(&self, from: TypeId, to: TypeId) -> Option<ReferenceCast> {
        let from_other = self.other_reference_form(from);
        let to_other = self.other_reference_form(to);
        if from_other.is_none() && to_other.is_none() {
            return None;
        }
        for source in [Some(from), from_other].into_iter().flatten() {
            for target in [Some(to), to_other].into_iter().flatten() {
                if (source, target) == (from, to) || source == target {
                    continue;
                }
                let Some(cast) = self.pair_entry((source, target)).and_then(|p| p.cast.as_ref()) else {
                    continue;
                };
                let before = match source == from {
                    true => None,
                    false => Some(self.pair_entry((from, source)).and_then(|p| p.cast.clone())?),
                };
                let after = match target == to {
                    true => None,
                    false => Some(self.pair_entry((target, to)).and_then(|p| p.cast.clone())?),
                };
                return Some((before, cast.clone(), after));
            }
        }
        None
    }

    /// The conversion to the interface handle `interface` declared by the
    /// most derived class that `class` is or derives from.
    fn interface_cast(&self, interface: TypeId, class: &'static TypeInfo) -> Option<&InterfaceFn> {
        let mut best: Option<&(&'static TypeInfo, InterfaceFn)> = None;
        for entry in self.type_entry(interface)?.interfaces.as_deref()? {
            if entry.0.is_assignable_from(class) && best.is_none_or(|b| b.0.is_assignable_from(entry.0)) {
                best = Some(entry);
            }
        }
        best.map(|entry| &entry.1)
    }
}

crate::ferro_thread_local! {
    static REGISTRY: RefCell<Option<Registry>> = const { RefCell::new(None) };
    /// Registrations made before the table was first used on the thread.
    static DEFERRED: RefCell<Vec<fn()>> = const { RefCell::new(Vec::new()) };
}

/// Registration functions that apply to every thread ([`ValueTypes::register_global`]), in
/// the order they were added, and the addresses of the ones added (a type registers once
/// however many of its properties are registered).
struct GlobalRegistrations {
    functions: Vec<fn()>,
    known: Option<std::collections::HashSet<usize>>,
}

static GLOBAL: std::sync::Mutex<GlobalRegistrations> =
    std::sync::Mutex::new(GlobalRegistrations { functions: Vec::new(), known: None });
/// The length of [`GLOBAL`], readable without the lock.
static GLOBAL_LEN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

crate::ferro_thread_local! {
    /// How many of the [`GLOBAL`] registrations ran on the thread.
    static GLOBAL_APPLIED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Runs the process-wide registrations the thread has not run yet.
#[cold]
#[optimize(size)]
fn apply_global(applied: usize) {
    let pending: Vec<fn()> = {
        let global = GLOBAL.lock().unwrap_or_else(|e| e.into_inner());
        let functions = &global.functions;
        // Set first: a registration uses the table itself.
        GLOBAL_APPLIED.set(functions.len());
        functions[applied.min(functions.len())..].to_vec()
    };
    for register in pending {
        register();
    }
}

#[cold]
#[optimize(size)]
#[inline(never)]
fn init_registry_and_apply_globals() {
    let initialized = REGISTRY.with(|r| r.borrow().is_some());
    if !initialized {
        REGISTRY.with(|r| *r.borrow_mut() = Some(Registry::default()));
        register_defaults();
        for register in DEFERRED.take() {
            register();
        }
    }
    // A registration may add others (a table registers each of its types as used): they
    // run before the table is used.
    loop {
        let applied = GLOBAL_APPLIED.get();
        if applied == GLOBAL_LEN.load(std::sync::atomic::Ordering::Acquire) {
            break;
        }
        apply_global(applied);
    }
}

fn with_registry<R>(f: impl FnOnce(&mut Registry) -> R) -> R {
    let needs_init = REGISTRY.with(|r| r.borrow().is_none())
        || GLOBAL_APPLIED.get() != GLOBAL_LEN.load(std::sync::atomic::Ordering::Acquire);
    if needs_init {
        init_registry_and_apply_globals();
    }
    REGISTRY.with(|r| f(r.borrow_mut().as_mut().expect("registry is initialized")))
}

// The insertions of the registration functions. The registration functions
// are instantiated once per registered type; what they do with the table
// does not depend on the type, so it lives here, compiled once.

fn insert_display(id: TypeId, display: DisplayFn) {
    with_registry(|r| {
        r.type_entry_mut(id).display = Some(display);
    });
}

/// Registers the nullable form `id` of `inner` and the assignability cast of
/// a value of `inner` to it (as `register_cast::<T, Option<T>>` does), all
/// through the one typed operation.
#[inline(never)]
fn insert_nullable(id: TypeId, inner: ValueType, operation: NullableHandler) {
    let key = (inner.id(), id);
    with_registry(|r| {
        let entry = r.type_entry_mut(id);
        entry.nullable = Some(operation);
        entry.nullable_inner = Some(inner);
        let pair = r.pair_entry_mut(key);
        pair.conversion = Some(ErasedConversion::Nullable(operation));
        pair.cast = Some(ErasedConversion::Nullable(operation));
        pair.any_conversion = Some(ErasedConversion::Nullable(operation));
    });
}

/// Registers the cast `key` of a boxed value only (the boxed casts).
#[inline(never)]
fn insert_cast(key: (TypeId, TypeId), cast: ErasedConversion) {
    with_registry(|r| {
        let pair = r.pair_entry_mut(key);
        pair.conversion = Some(cast.clone());
        pair.cast = Some(cast);
    });
}

/// Registers the cast `key` of a boxed value and of a borrowed one: the cast of a
/// boxed value is the cast of the value it holds, through the same entry (a typed
/// cast is compiled once, not once per form).
#[inline(never)]
fn insert_any_cast(key: (TypeId, TypeId), cast: ErasedConversion) {
    with_registry(|r| {
        let pair = r.pair_entry_mut(key);
        pair.conversion = Some(cast.clone());
        pair.cast = Some(cast.clone());
        pair.any_conversion = Some(cast);
    });
}

#[inline(never)]
fn insert_conversion(key: (TypeId, TypeId), convert: ErasedConversion) {
    with_registry(|r| {
        r.pair_entry_mut(key).conversion = Some(convert);
    });
}

/// A conversion between two value types, as the registry finds it: a registered one, or one it
/// derives from the entries of the registry or the built-in scalar conversion rules.
enum Conversion {
    /// Registered with [`ValueTypes::register_conversion`] (or a cast, which is also a conversion).
    Registered(ErasedConversion),
    /// Built-in scalar/numeric/boolean/character/decimal conversion (replaces hundreds of
    /// monomorphized `register_conversion` entries with one shared runtime dispatcher).
    Scalar(ScalarKind, ScalarTarget),
    /// Built-in text-to-scalar parsing (`String` -> primitive/`bool`/`Decimal`, and
    /// `&'static str` -> `Decimal`), targeting `T` or `Option<T>`.
    ParseScalar { from_static_str: bool, target: ScalarTarget },
    /// The root handle (`Ref<FerroObject>`) to the handle of a class: the object, when it is of
    /// the class. Derived from the object entry of the class ([`ValueTypes::register_object`]).
    RootToHandle(&'static HandleForm),
    /// The root handle to the nullable form of the handle of a class: the object wrapped, when it
    /// is of the class.
    RootToNullableHandle(&'static HandleForm),
}

impl Conversion {
    /// The conversion of values of the type `from` to the type `to`, when there is one.
    fn find(from: TypeId, to: TypeId) -> Option<Conversion> {
        let registered = with_registry(|r| {
            if let Some(convert) = r.pair_entry((from, to)).and_then(|p| p.conversion.as_ref()) {
                return Some(Conversion::Registered(convert.clone()));
            }
            if from != TypeId::of::<Ref<FerroObject>>() {
                return None;
            }
            let to_entry = r.type_entry(to)?;
            if let Some(form) = to_entry.object {
                return Some(Conversion::RootToHandle(form));
            }
            let inner = to_entry.nullable_inner?;
            let form = r.type_entry(inner.id())?.object?;
            Some(Conversion::RootToNullableHandle(form))
        });
        if registered.is_some() {
            return registered;
        }
        if let Some(target) = ScalarTarget::from_id(to) {
            if from == TypeId::of::<String>() {
                return Some(Conversion::ParseScalar { from_static_str: false, target });
            }
            if from == TypeId::of::<&'static str>() && target.kind == ScalarKind::Decimal {
                return Some(Conversion::ParseScalar { from_static_str: true, target });
            }
            if let Some(source) = ScalarKind::from_id(from) {
                if source.can_convert_to(target.kind) {
                    return Some(Conversion::Scalar(source, target));
                }
            }
        }
        None
    }

    /// `value` converted, or `None` when it does not convert.
    fn apply(&self, value: &BoxedValue) -> Option<BoxedValue> {
        match self {
            Conversion::Registered(convert) => convert.apply(value),
            Conversion::Scalar(from, to) => convert_scalar(*from, *to, value.as_any()),
            Conversion::ParseScalar { from_static_str, target } => parse_scalar(*from_static_str, *target, value.as_any()),
            Conversion::RootToHandle(form) => handle_from_object(form, value.downcast_ref::<Ref<FerroObject>>()?.clone()),
            Conversion::RootToNullableHandle(form) => {
                handle_from_object_nullable(form, value.downcast_ref::<Ref<FerroObject>>()?.clone())
            }
        }
    }
}

#[inline(never)]
fn insert_object(form: &'static HandleForm) {
    let [id, nullable] = form.ids;
    with_registry(|r| {
        r.type_entry_mut(id).object = Some(form);
    });
    insert_nullable(nullable, ValueType::new(id, form.type_name()), NullableHandler::Handle(form));
}

fn insert_interface(interface: TypeId, class: &'static TypeInfo, convert: InterfaceFn) {
    with_registry(|r| {
        let entries = r.type_entry_mut(interface).interfaces.get_or_insert_with(Default::default);
        match entries.iter_mut().find(|e| std::ptr::eq(e.0, class)) {
            Some(entry) => entry.1 = convert,
            None => entries.push((class, convert)),
        }
    });
}

/// One of the casts between a reference (model) type `T`, its handle `Rc<T>`
/// and its nullable handle `Option<Rc<T>>` ([`ValueTypes::register_reference`]).
#[derive(Clone, Copy)]
enum ReferenceCastKind {
    ObjectToNullable,
    ObjectToHandle,
    HandleToObject,
    HandleToNullable,
}

/// What [`ValueTypes::register_reference`] registers of a reference type: its
/// types and the typed functions, which the registry adapts to its entries.
struct ReferenceEntry {
    object: ValueType,
    handle: TypeId,
    nullable: TypeId,
    nullable_operation: NullableOperation,
    cast: fn(ReferenceCastKind, &BoxedValue) -> Option<BoxedValue>,
    identity: fn(&dyn AnyValue) -> Option<*const ()>,
}

#[inline(never)]
fn insert_reference(entry: ReferenceEntry) {
    let ReferenceEntry { object, handle, nullable, nullable_operation, cast, identity } = entry;
    let registered = with_registry(|r| {
        let obj = r.type_entry_mut(object.id());
        let already = obj.is_reference;
        obj.is_reference = true;
        already
    });
    if registered {
        return;
    }
    let identity: ReferenceIdentityFn = Rc::new(move |value: &dyn AnyValue| identity(value));
    with_registry(|r| {
        {
            let h = r.type_entry_mut(handle);
            h.reference_identity = Some(identity);
            h.reference_handle_target = Some(object.id());
        }
        {
            let n = r.type_entry_mut(nullable);
            n.nullable = Some(NullableHandler::Fn(nullable_operation));
            n.nullable_inner = Some(object);
        }
        r.type_entry_mut(object.id()).reference_object_handle = Some(handle);
        for (key, kind) in [
            ((object.id(), nullable), ReferenceCastKind::ObjectToNullable),
            ((object.id(), handle), ReferenceCastKind::ObjectToHandle),
            ((handle, object.id()), ReferenceCastKind::HandleToObject),
            ((handle, nullable), ReferenceCastKind::HandleToNullable),
        ] {
            let pair = r.pair_entry_mut(key);
            pair.conversion = Some(ErasedConversion::Reference(cast, kind));
            pair.cast = Some(ErasedConversion::Reference(cast, kind));
        }
    });
}

static CUSTOM_DEFAULT_ORDERING_REGISTERED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

fn insert_ordering(id: TypeId, compare: OrderingFn) {
    if is_default_ordered(id) {
        CUSTOM_DEFAULT_ORDERING_REGISTERED.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    with_registry(|r| {
        r.type_entry_mut(id).ordering = Some(compare);
    });
}

/// What the untyped value conversions need to know about a type that registers when it is
/// first used (#566): its nullable form, its text, the casts and conversions to it.
///
/// A crate implements it for its value types, enumerations, contracts (`dyn Trait`, for the
/// handle `Rc<dyn Trait>`) and reference types (`T`, for `Rc<T>`), never for an `Option<_>` or
/// an `Rc<_>`: the uses below cover those forms. The registrations run on every thread,
/// once ([`ValueTypes::register_used`]), when the type is first used:
/// - a property of the type is registered: `T`, `Option<T>`, `Rc<T>` or `Option<Rc<T>>` as the
///   value type of a styled, attached or direct property ([`ferro_property!`](crate::ferro_property));
/// - its markup metadata becomes known ([`MarkupType::value_types`](crate::metadata::MarkupType::value_types)):
///   the value type of a property of a registered type, a type an application registers, every
///   type of the tables of types.
///
/// With the tables of types (`full-reflection`) each crate registers all of its types at start-up
/// ([`ValueTypes::register_table`]). What a crate cannot register on first use stays in the
/// list it registers at start-up ([`ValueTypes::register_global`]): the casts and nullable
/// forms of the types that members of markup types hold, which compiled markup converts a
/// value for before it sets the member.
///
/// ```ignore
/// impl ValueTypeRegistration for Thickness {
///     fn register_value_conversions() {
///         ValueTypes::register_nullable::<Thickness>();
///         ValueTypes::register_display::<Thickness>();
///     }
/// }
/// ```
pub trait ValueTypeRegistration: 'static {
    /// Makes the registrations of the type with the table of the calling thread.
    fn register_value_conversions();
}

/// The registration of a type when its markup metadata becomes known
/// ([`MarkupType::value_types`](crate::metadata::MarkupType::value_types)): chosen where the
/// metadata is declared, by the method that a reference to a reference to the probe resolves
/// to. The implementation for a type with registrations (on `&Probe`) takes that receiver as
/// it is and is found first; the one of every type (on `Probe`) after one dereference.
#[doc(hidden)]
pub struct __ValueTypeProbe<T: ?Sized>(std::marker::PhantomData<fn() -> *const T>);

impl<T: ?Sized> __ValueTypeProbe<T> {
    #[doc(hidden)]
    pub const NEW: Self = Self(std::marker::PhantomData);
}

#[doc(hidden)]
pub trait __ValueTypeRegistrationOf {
    fn __register_value_type(&self);
}

impl<T: ?Sized + ValueTypeRegistration> __ValueTypeRegistrationOf for &__ValueTypeProbe<T> {
    #[inline(always)]
    fn __register_value_type(&self) {
        ValueTypes::register_used::<T>();
    }
}

#[doc(hidden)]
pub trait __NoValueTypeRegistration {
    #[inline(always)]
    fn __register_value_type(&self) {}
}

impl<T: ?Sized> __NoValueTypeRegistration for __ValueTypeProbe<T> {}

/// The per-thread table of value type knowledge used by untyped bindings.
pub struct ValueTypes;

impl ValueTypes {
    /// Registers how to recover an untyped property value from an `Rc<dyn Any>`
    /// whose allocation actually contains `T`. This changes only the trait-object
    /// view of the SAME allocation; it neither clones `T` nor creates a proxy.
    ///
    /// Registrations are thread-local, like the other value-type registrations.
    /// Every type opts in here, the concrete model behind a reference view
    /// ([`register_reference_view`](Self::register_reference_view)) too: the hundreds of
    /// reference, nullable and handle types the framework registers get no boxer, so an
    /// application that never recovers values from `Rc<dyn Any>` pays nothing for it.
    #[optimize(size)]
    pub fn register_erased_value<T: AnyValue>() {
        fn box_value<T: AnyValue>(
            value: Rc<dyn std::any::Any>,
        ) -> Result<BoxedValue, Rc<dyn std::any::Any>> {
            value.downcast::<T>().map(|v| v as BoxedValue)
        }
        ERASED.with(|r| r.borrow_mut().boxes.insert(TypeId::of::<T>(), box_value::<T>));
    }

    /// Recovers a registered property's native value without changing its
    /// allocation, reference identity, mutable state or equality implementation.
    ///
    /// Unknown types return the original erased reference in `Err`. No value is
    /// copied, guessed, wrapped, or silently replaced. Register its concrete
    /// `AnyValue` type with [`Self::register_erased_value`] before retrying.
    pub fn box_erased(value: Rc<dyn std::any::Any>) -> Result<BoxedValue, Rc<dyn std::any::Any>> {
        let id = value.as_ref().type_id();
        let boxer = ERASED.with(|r| r.borrow().boxes.get(&id).copied());
        match boxer {
            Some(boxer) => boxer(value),
            None => Err(value),
        }
    }

    /// Runs `register` (a function that makes registrations with this table)
    /// now if the table is in use on the thread, and otherwise when it is
    /// first used. This is how classes register their handle types: a
    /// thread that never converts untyped values does not build the table.
    // Not copied into the initialisation of each class, which calls it once for each thread (docs/binary-size.md, section 4.44).
    #[inline(never)]
    #[optimize(size)]
    pub fn register_deferred(register: fn()) {
        if REGISTRY.with(|r| r.borrow().is_some()) {
            register();
        } else {
            DEFERRED.with(|d| d.borrow_mut().push(register));
        }
    }

    /// Adds a registration function that applies to EVERY thread: it runs on
    /// each thread when the thread next uses the table (the calling thread
    /// included), whether the thread first used the table before or after
    /// this call. Adding the same function again does nothing.
    ///
    /// This is how a crate registers the value types it declares metadata
    /// for (from its `register_types()`): the per-thread table then knows
    /// them on whatever thread untyped values are converted, with no
    /// per-thread call.
    #[optimize(size)]
    pub fn register_global(register: fn()) {
        let mut global = GLOBAL.lock().unwrap_or_else(|e| e.into_inner());
        let global = &mut *global;
        if global.known.get_or_insert_with(Default::default).insert(register as usize) {
            global.functions.push(register);
            GLOBAL_LEN.store(global.functions.len(), std::sync::atomic::Ordering::Release);
        }
    }

    /// Registers what the untyped value conversions need to know about the type `T` (its
    /// nullable form, its text, the casts to it: [`ValueTypeRegistration`]) on every thread,
    /// once (#566). Called when the type is first used: with the first property of the type
    /// (`T`, `Option<T>`, `Rc<T>` or `Option<Rc<T>>`, see [`ferro_property!`](crate::ferro_property))
    /// and when its markup metadata becomes known ([`MarkupType::value_types`](crate::metadata::MarkupType::value_types)).
    /// A type nothing uses is not registered, and the code of its registrations is not linked.
    #[inline]
    #[cfg(not(ferroui_no_reflection))]
    pub fn register_used<T: ?Sized + ValueTypeRegistration>() {
        Self::register_global(<T as ValueTypeRegistration>::register_value_conversions);
    }

    #[cfg(ferroui_no_reflection)]
    #[inline(always)]
    pub fn register_used<T: ?Sized + ValueTypeRegistration>() {}

    /// What [`register_used`](Self::register_used) registers for `T`, for a caller that does it for many types; `None` where it does nothing.
    #[inline(always)]
    pub(crate) fn used<T: ?Sized + ValueTypeRegistration>() -> Option<fn()> {
        #[cfg(not(ferroui_no_reflection))]
        return Some(<T as ValueTypeRegistration>::register_value_conversions);
        #[cfg(ferroui_no_reflection)]
        return None;
    }

    /// Whether the tables of types are kept: the feature `full-reflection` of this crate (and its
    /// own unit tests), decided where this crate is built, whatever crate asks.
    pub const TYPE_TABLES: bool = cfg!(any(all(feature = "full-reflection", not(ferroui_bounded_reflection)), test));

    /// Registers the table of value types of a crate of the framework (`register`, a function
    /// that registers every type of the crate that registers on first use, with
    /// [`register_used`](Self::register_used)) at start-up from the crate's `register_types()`,
    /// with the feature `full-reflection` (section 4.6 of `docs/binary-size.md`): what looks types
    /// up by name finds every type converted from the start. Without the feature the table is
    /// trimmed: this does nothing, and what only the table reaches is left out of the binary;
    /// a type registers when it is first used (#566).
    #[cfg(any(all(feature = "full-reflection", not(ferroui_bounded_reflection)), test))]
    #[inline(always)]
    pub fn register_table(register: fn()) {
        Self::register_global(register);
    }

    /// Trimmed (without `full-reflection`): the table is not kept.
    #[cfg(not(any(all(feature = "full-reflection", not(ferroui_bounded_reflection)), test)))]
    #[inline(always)]
    pub fn register_table(register: fn()) {
        let _ = register;
    }

    /// Registers `T` as convertible to text through its [`fmt::Display`]
    /// implementation (the `ToString()` of the value), and to `String`.
    #[optimize(size)]
    pub fn register_display<T: fmt::Display + 'static>() {
        #[optimize(size)]
        fn display<T: fmt::Display + 'static>(value: &dyn AnyValue) -> String {
            value.downcast_ref::<T>().map(T::to_string).unwrap_or_default()
        }
        insert_display(TypeId::of::<T>(), display::<T>);
    }

    /// Registers `Option<T>` as the nullable form of `T`: untyped bindings
    /// treat `None` as null and `Some(v)` as `v`, and convert a `T` (or null)
    /// to `Option<T>` when a target requires it.
    pub fn register_nullable<T: PropertyValue>() {
        insert_nullable(TypeId::of::<Option<T>>(), ValueType::of::<T>(), NullableHandler::Fn(nullable_operation::<T>));
    }

    /// Registers `Option<T>` as the nullable form of the enumeration `T`, as
    /// [`register_nullable`](Self::register_nullable) does, with the tables of the members of `T`
    /// and of its nullable form ([`StyledValue::MEMBERS`](crate::StyledValue::MEMBERS),
    /// [`StyledValue::NULLABLE_MEMBERS`](crate::StyledValue::NULLABLE_MEMBERS)): the conversions
    /// are code that every enumeration shares, and a boxed null, member or nullable member is a box
    /// of a static value of its type. A type without the tables (a set of flags, an enumeration
    /// whose nullable form is wider than it) registers as with `register_nullable`; the choice is
    /// made when the function is compiled.
    pub fn register_nullable_enum<T: crate::StyledValue + PropertyValue>() {
        if T::HAS_NULLABLE_MEMBERS {
            if let (Some(members), Some(nullable_members)) = (T::members(), T::nullable_members()) {
                insert_nullable(
                    TypeId::of::<Option<T>>(),
                    ValueType::of::<T>(),
                    NullableHandler::Enum(members, nullable_members),
                );
                return;
            }
        }
        Self::register_nullable::<T>();
    }

    /// Registers an assignability cast: values of `TFrom` are values of
    /// `TTo` (the same value, seen as a wider type), as opposed to values
    /// that can merely be converted to it. A cast is also a conversion.
    ///
    /// The cast is a function (a closure that captures nothing coerces to one): the
    /// registration stores it as data, with the adapter of its pair of types. A cast that
    /// captures state registers with [`register_cast_with`](Self::register_cast_with).
    pub fn register_cast<TFrom: 'static, TTo: PropertyValue>(cast: fn(&TFrom) -> TTo) {
        // The cast of a value that is only borrowed (the untyped property routes are
        // handed `&dyn Any`, see `try_convert_implicit`) and of a boxed value, through the
        // same entry.
        insert_any_cast((TypeId::of::<TFrom>(), TypeId::of::<TTo>()), ErasedConversion::Typed(TypedConvert::cast(cast)));
    }

    /// Registers an assignability cast as [`register_cast`](Self::register_cast) does, with a
    /// cast that captures state: a closure stored for the pair of types.
    #[optimize(size)]
    pub fn register_cast_with<TFrom: 'static, TTo: PropertyValue>(cast: impl Fn(&TFrom) -> TTo + 'static) {
        let convert: AnyClosure =
            Rc::new(move |v: &dyn std::any::Any| v.downcast_ref::<TFrom>().map(|v| Rc::new(cast(v)) as BoxedValue));
        insert_any_cast((TypeId::of::<TFrom>(), TypeId::of::<TTo>()), ErasedConversion::AnyClosure(convert));
    }

    /// Registers an assignability cast that holds for some values of `TFrom`
    /// only: a value `cast` converts is a value of `TTo`, and a value it
    /// refuses is not one (a negative `SignedDuration` is not a
    /// [`Duration`](std::time::Duration)). The cast applies wherever one of
    /// [`register_cast`](Self::register_cast) does ([`is_assignable`](Self::is_assignable)
    /// states it of the two types, [`try_cast`](Self::try_cast),
    /// [`try_convert`](Self::try_convert) and the untyped property routes
    /// perform it); a refused value is a value that does not convert, which a
    /// binding reports as a conversion error and a markup loader as a load
    /// error, and [`cast_error`](Self::cast_error) gives the error of `cast`.
    pub fn register_try_cast<TFrom: 'static, TTo: PropertyValue>(cast: fn(&TFrom) -> Result<TTo, String>) {
        let key = (TypeId::of::<TFrom>(), TypeId::of::<TTo>());
        insert_any_cast(key, ErasedConversion::Typed(TypedConvert::try_cast(cast)));
        let error = TypedCastError::new(cast);
        with_registry(|r| {
            r.pair_entry_mut(key).cast_error = Some(error);
        });
    }

    /// Why `value` does not cast to `target` although its type is assignable
    /// to it: the error of the cast registered with
    /// [`register_try_cast`](Self::register_try_cast). `None` when no such
    /// cast is registered between the two types, or when the value casts. For
    /// the nullable form of a type (`Option<Url>`), the error of the cast to
    /// the type, which the cast to the nullable form performs.
    pub fn cast_error(value: &BoxedValue, target: ValueType) -> Option<String> {
        let key = (value_type_id(&**value), target.id());
        let (error, inner) = with_registry(|r| {
            (
                r.pair_entry(key).and_then(|p| p.cast_error),
                r.type_entry(target.id()).and_then(|e| e.nullable_inner),
            )
        });
        match error {
            Some(error) => error.apply(&**value),
            None => Self::cast_error(value, inner?),
        }
    }

    /// States that the Rust type `TFrom` dereferences to `TTo`: `&TFrom`
    /// coerces to `&TTo` (a named collection that implements `Deref` down to
    /// the list it derives from). `deref` is that coercion, written `|c| c`:
    /// the call compiles exactly when the coercion does, so the fact cannot
    /// be stated of two types it does not hold for.
    ///
    /// The fact is recorded for the emitter of Rust source, which writes the
    /// instance of a member the base declares as `&value` only for a pair
    /// stated here; it changes no conversion (the cast of the pair is
    /// registered with [`register_cast`](Self::register_cast)). Without the
    /// `compiler-metadata` feature nothing is recorded.
    pub fn register_deref<TFrom: 'static, TTo: 'static>(deref: fn(&TFrom) -> &TTo) {
        let _ = deref;
        #[cfg(feature = "compiler-metadata")]
        with_registry(|r| {
            let pair = r.pair_entry_mut((TypeId::of::<TFrom>(), TypeId::of::<TTo>()));
            if !pair.is_deref {
                pair.is_deref = true;
                r.deref_count += 1;
            }
        });
    }

    /// Whether `from` is registered as dereferencing to `to`
    /// ([`register_deref`](Self::register_deref)).
    #[cfg(feature = "compiler-metadata")]
    pub fn dereferences(from: TypeId, to: TypeId) -> bool {
        with_registry(|r| r.pair_entry((from, to)).is_some_and(|p| p.is_deref))
    }

    /// The number of pairs registered with
    /// [`register_deref`](Self::register_deref).
    #[cfg(feature = "compiler-metadata")]
    pub fn dereference_count() -> usize {
        with_registry(|r| r.deref_count)
    }

    /// Registers a conversion between two value types. Returning `None`
    /// means the value cannot be converted.
    ///
    /// The conversion is a function (a closure that captures nothing coerces to one), stored
    /// as data; one that captures state registers with
    /// [`register_conversion_with`](Self::register_conversion_with).
    pub fn register_conversion<TFrom: 'static, TTo: PropertyValue>(convert: fn(&TFrom) -> Option<TTo>) {
        insert_conversion((TypeId::of::<TFrom>(), TypeId::of::<TTo>()), ErasedConversion::Typed(TypedConvert::conversion(convert)));
    }

    /// Registers the conversion of text to the enumeration `T` by the names of its members, as
    /// the default converter of an enumeration reads them in the managed original
    /// (`EnumConverter`): a name in any case with space around it, the names of flags separated
    /// by commas. A number of a member converts without it. A library that edits an enumeration
    /// with no conversion from text of its own as text registers it (the inspector of the Dock
    /// edits `Orientation` in a text box). The nullable form of `T` converts from text the same
    /// way.
    // Deviation (DEVIATIONS.md, Bindings): the conversion of a value converts text to an
    // enumeration by its member names only once this is registered for the enumeration.
    #[optimize(size)]
    pub fn register_enum_text_conversion<T: crate::metadata::MarkupTyped + PropertyValue + Clone>()
    where
        Option<T>: PropertyValue,
    {
        #[optimize(size)]
        fn from_text<T: crate::metadata::MarkupTyped + Clone + 'static>(text: &String) -> Option<T> {
            let markup = T::MARKUP;
            let member = markup.enum_from_value(markup.find_enum_value(text)?)?;
            member.downcast_ref::<T>().cloned()
        }
        Self::register_conversion::<String, T>(from_text::<T>);
        Self::register_conversion::<String, Option<T>>(|text| from_text::<T>(text).map(Some));
    }

    /// Registers a conversion as [`register_conversion`](Self::register_conversion) does, with
    /// a conversion that captures state: a closure stored for the pair of types.
    #[optimize(size)]
    pub fn register_conversion_with<TFrom: 'static, TTo: PropertyValue>(
        convert: impl Fn(&TFrom) -> Option<TTo> + 'static,
    ) {
        let convert: AnyClosure = Rc::new(move |v: &dyn std::any::Any| {
            v.downcast_ref::<TFrom>().and_then(&convert).map(|v| Rc::new(v) as BoxedValue)
        });
        insert_conversion((TypeId::of::<TFrom>(), TypeId::of::<TTo>()), ErasedConversion::AnyClosure(convert));
    }

    /// Registers the conversion of text to `T` through `parse`, the
    /// equivalent of a type converter from string.
    pub fn register_parse<T: PropertyValue>(parse: fn(&str) -> Option<T>) {
        insert_conversion((TypeId::of::<String>(), TypeId::of::<T>()), ErasedConversion::Typed(TypedConvert::parse(parse)));
    }

    /// Registers the handle type of class `T` (`Ref<T>`), so that untyped
    /// bindings recognise values of it as objects with registered properties
    /// and can convert them to base class handles and nullable handles.
    pub fn register_object<T: ObjectType>() {
        insert_object(const { &HandleForm::of::<T>() });
        // The conversions of the root handle to `Ref<T>` and `Option<Ref<T>>` are derived from
        // this entry when they are looked up (`Conversion::find`): no code per class.
    }

    /// Registers the element reference type of class `T`
    /// ([`ElementRef<T>`](crate::ElementRef)): the value type of properties
    /// that point at an element they do not own. Handles (`Ref<T>`,
    /// `Option<Ref<T>>`, object handles) convert to it and it converts back
    /// to handles, in bindings and in untyped property access, so that
    /// such a property behaves like one of type `Ref<T>`.
    #[optimize(size)]
    pub fn register_element_ref<T: ObjectType>() {
        use crate::ElementRef;

        Self::register_nullable::<ElementRef<T>>();
        #[optimize(size)]
        fn element<T: ObjectType>(value: &dyn AnyValue) -> Option<Ref<FerroObject>> {
            let element = value.downcast_ref::<ElementRef<T>>()?.get()?;
            let object: &FerroObject = (*element).upcast();
            Some(object.to_ref())
        }
        #[optimize(size)]
        fn reference<T: ObjectType>(object: Ref<FerroObject>) -> Option<BoxedValue> {
            object.cast::<T>().map(|element| Rc::new(ElementRef::of(&element)) as BoxedValue)
        }
        with_registry(|r| {
            r.type_entry_mut(TypeId::of::<ElementRef<T>>()).element_ref_object = Some((element::<T>, reference::<T>));
        });
        #[cfg(feature = "compiler-metadata")]
        with_registry(|r| {
            r.type_entry_mut(TypeId::of::<ElementRef<T>>()).element_ref = Some((T::TYPE, false));
            r.type_entry_mut(TypeId::of::<Option<ElementRef<T>>>()).element_ref = Some((T::TYPE, true));
        });
        Self::register_cast::<Ref<T>, ElementRef<T>>(|o| ElementRef::of(o));
        Self::register_cast::<Ref<T>, Option<ElementRef<T>>>(|o| Some(ElementRef::of(o)));
        Self::register_cast::<Option<Ref<T>>, Option<ElementRef<T>>>(|o| ElementRef::from_nullable(o.clone()));
        Self::register_conversion::<Ref<FerroObject>, ElementRef<T>>(|o| o.cast::<T>().map(|o| ElementRef::of(&o)));
        Self::register_conversion::<Ref<FerroObject>, Option<ElementRef<T>>>(|o| {
            o.cast::<T>().map(|o| Some(ElementRef::of(&o)))
        });
        Self::register_conversion::<ElementRef<T>, Ref<T>>(|e| e.get());
        Self::register_cast::<ElementRef<T>, Option<Ref<T>>>(|e| e.get());
        Self::register_cast::<Option<ElementRef<T>>, Option<Ref<T>>>(|e| ElementRef::resolve(e));

        fn any<TFrom: 'static, TTo: PropertyValue>(convert: fn(&TFrom) -> TTo) -> ((TypeId, TypeId), ErasedConversion) {
            ((TypeId::of::<TFrom>(), TypeId::of::<TTo>()), ErasedConversion::Typed(TypedConvert::cast(convert)))
        }
        with_registry(|r| {
            for (key, conv) in [
                any::<Ref<T>, Option<ElementRef<T>>>(|o| Some(ElementRef::of(o))),
                any::<Option<Ref<T>>, Option<ElementRef<T>>>(|o| ElementRef::from_nullable(o.clone())),
                any::<ElementRef<T>, Option<ElementRef<T>>>(|e| Some(e.clone())),
            ] {
                r.pair_entry_mut(key).any_conversion = Some(conv);
            }
        });
    }

    /// Converts a borrowed untyped value to the value type `target` of a
    /// property that was given a value of another type, if a conversion for
    /// untyped property access is registered (element references accept
    /// handles this way).
    pub fn try_convert_for_property(value: &dyn std::any::Any, target: TypeId) -> Option<BoxedValue> {
        let key = (<dyn std::any::Any>::type_id(value), target);
        let f = with_registry(|r| r.pair_entry(key).and_then(|p| p.any_conversion.clone()));
        f.and_then(|f| f.apply_any(value))
    }

    /// Converts a borrowed untyped value to the value type `target` with the
    /// conversions the managed original allows implicitly when a property is
    /// set through its untyped route (`TypeUtilities.TryConvertImplicit`):
    /// an assignability cast (a value to its nullable form, a handle to a
    /// base class or interface handle, an element to an element reference)
    /// and the implicit numeric conversions of the language. A conversion
    /// that can lose the value (a narrowing one, parsing text) is not among
    /// them; neither is a user-defined implicit operator, which the managed
    /// original finds by reflection: a type states such a conversion with
    /// [`ValueTypes::register_cast`].
    pub fn try_convert_implicit(value: &dyn std::any::Any, target: TypeId) -> Option<BoxedValue> {
        Self::try_convert_for_property(value, target).or_else(|| implicit_numeric(value, target))
    }

    /// Registers the interface handle type `I` (for example
    /// `Rc<dyn IBrush>`) as one that handles of class `T`, and of every
    /// class deriving from it, convert to. The conversion is an
    /// assignability cast, like the cast of a handle to a base class handle,
    /// and also applies to the nullable form `Option<I>`.
    ///
    /// Classes state their interfaces with `ferro_class_info!`, which calls
    /// this when the class is initialised. When several classes of a chain
    /// register the same interface, the most derived one converts.
    pub fn register_interface<T: ObjectType, I: PropertyValue>(cast: fn(Ref<T>) -> I) {
        insert_interface(TypeId::of::<I>(), T::TYPE, InterfaceFn::of(cast));
        Self::register_nullable::<I>();
    }

    /// Converts an object to the interface handle type `target` (or its
    /// nullable form), if the class of the object declares the interface.
    fn object_to_interface(object: &Ref<FerroObject>, target: ValueType) -> Option<BoxedValue> {
        Self::object_to_interface_id(object, target.id())
    }

    fn object_to_interface_id(object: &Ref<FerroObject>, target: TypeId) -> Option<BoxedValue> {
        let class = object.get_type();
        let (cast, wrap) = with_registry(|r| {
            if let Some(cast) = r.interface_cast(target, class) {
                return (Some(*cast), None);
            }
            let Some(inner) = r.type_entry(target).and_then(|e| e.nullable_inner) else {
                return (None, None);
            };
            (
                r.interface_cast(inner.id(), class).copied(),
                r.pair_entry((inner.id(), target)).and_then(|p| p.cast.clone()),
            )
        });
        let value = cast?.apply(object)?;
        match wrap {
            Some(wrap) => wrap.apply(&value),
            None if value_type_id(&*value) == target => Some(value),
            None => None,
        }
    }

    /// Registers the conversion of handles of class `T` to handles of its
    /// base class `TBase`.
    pub fn register_upcast<T: ObjectType + Upcast<TBase>, TBase: ObjectType>() {
        Self::register_cast::<Ref<T>, Ref<TBase>>(|o| o.clone().upcast());
        Self::register_cast::<Ref<T>, Option<Ref<TBase>>>(|o| Some(o.clone().upcast()));
    }

    /// Normalises a value read from a property for use in a binding chain:
    /// a nullable (`Option<T>`) value becomes null or the contained value.
    /// An untyped handle boxed by typed generated code retains its payload
    /// allocation, rather than becoming a new object representing the handle.
    pub fn normalize(value: BoxedValue) -> Option<BoxedValue> {
        // A value that is no nullable, the common case, is answered here; the unwrapping is
        // out of line.
        let id = value_type_id(&*value);
        if !is_untyped_wrapper(id) && !with_registry(|r| r.type_entry(id).is_some_and(|e| e.nullable.is_some())) {
            return Some(value);
        }
        Self::normalize_nullable(value)
    }

    /// Whether `id` is a type for values of any type, whose contents are what a binding passes on.
    #[inline]
    pub(crate) fn is_untyped(id: TypeId) -> bool {
        is_untyped_wrapper(id)
    }

    /// Whether a binding passes `value` on as it is: it is neither a nullable or an untyped wrapper, which
    /// [`normalize`](Self::normalize) opens, nor one of the marks that say something to a binding.
    pub(crate) fn is_plain(value: &BoxedValue) -> bool {
        let id = value_type_id(&**value);
        id != TypeId::of::<crate::UnsetValueType>()
            && id != TypeId::of::<crate::DoNothingType>()
            && !is_untyped_wrapper(id)
            && !with_registry(|r| r.type_entry(id).is_some_and(|e| e.nullable.is_some()))
    }

    /// [`normalize`](Self::normalize) of a value that is a nullable or an untyped wrapper.
    #[inline(never)]
    fn normalize_nullable(value: BoxedValue) -> Option<BoxedValue> {
        let mut value = value;
        loop {
            let id = value_type_id(&*value);
            if id == TypeId::of::<BoxedValue>() {
                value = value.downcast_ref::<BoxedValue>()?.clone();
                continue;
            }
            if id == TypeId::of::<Option<BoxedValue>>() {
                match value.downcast_ref::<Option<BoxedValue>>() {
                    Some(Some(inner)) => {
                        let inner = inner.clone();
                        value = inner;
                        continue;
                    }
                    _ => return None,
                }
            }
            let operation = with_registry(|r| r.type_entry(id).and_then(|e| e.nullable));
            return match operation {
                Some(operation) => operation.run(NullableRequest::Unwrap(&*value)),
                None => Some(value),
            };
        }
    }

    /// The text a value is, `None` for one that is no text. An object of the binding of another language is asked: it has a text of its own.
    pub fn text_of(value: &dyn AnyValue) -> Option<Cow<'_, str>> {
        if let Some(text) = value.downcast_ref::<String>() {
            return Some(Cow::Borrowed(text));
        }
        #[cfg(feature = "language-binding")]
        let text = crate::language_binding::text_of(value).map(Cow::Owned);
        #[cfg(not(feature = "language-binding"))]
        let text = None;
        text
    }

    /// The text form of a value (its `ToString()`): its registered display
    /// form; without one, the dotted full name of its type (the run-time
    /// class of an object of the class hierarchy, the name the metadata of
    /// the type states) or the name of the member for a value of an
    /// enumeration with metadata; only then the Rust type name. Null is
    /// `"(null)"`.
    pub fn to_display_string(value: Option<&BoxedValue>) -> String {
        match value {
            None => "(null)".to_string(),
            Some(v) => Self::try_to_string(&**v).unwrap_or_else(|| (**v).type_name().to_string()),
        }
    }

    /// The text form of a value, if its type has one: its registered
    /// display form, or else the name [`to_display_string`](Self::to_display_string)
    /// describes for a type that is a class of the object model or has
    /// registered metadata. `None` for a type nothing is known about.
    pub fn try_to_string(value: &dyn AnyValue) -> Option<String> {
        if let Some(s) = value.downcast_ref::<String>() {
            return Some(s.clone());
        }
        if let Some(s) = value.downcast_ref::<&'static str>() {
            return Some((*s).to_string());
        }
        let id = value_type_id(&*value);
        let display = with_registry(|r| r.type_entry(id).and_then(|e| e.display));
        if let Some(display) = display {
            return Some(display(value));
        }
        if let Some(text) = display_default(value, id) {
            return Some(text);
        }
        if let Some(object) = Self::as_object(value) {
            return Some(object.get_type().full_name());
        }
        let markup = crate::metadata::MarkupType::find_by_handle(id)?;
        if markup.kind == crate::metadata::MarkupTypeKind::Enum {
            if let Some(member) = markup.find_enum_member_of(value) {
                return Some(member.name.to_string());
            }
        }
        Some(markup.full_name())
    }

    /// The dotted full name of a type, as the managed original prints a
    /// type: the name of the runtime library type a primitive mirrors
    /// (`System.Int32`, `System.String`, `System.Object`), the full name of
    /// the class of a handle, the name the registered metadata of the type
    /// states (for any of its handles), ``System.Nullable`1[..]`` for the
    /// nullable form of a value type; the Rust type name for a type nothing
    /// is known about.
    pub fn type_full_name(type_: ValueType) -> String {
        if type_.is_object() {
            return "System.Object".to_string();
        }
        if let Some(name) = primitive_full_name(type_.id()) {
            return name.to_string();
        }
        let (class, inner) = with_registry(|r| match r.type_entry(type_.id()) {
            Some(e) => (e.object.map(|form| form.class), e.nullable_inner),
            None => (None, None),
        });
        if let Some(class) = class {
            return class.full_name();
        }
        if let Some(markup) = crate::metadata::MarkupType::find_by_handle(type_.id()) {
            return markup.full_name();
        }
        if let Some(markup) = crate::metadata::MarkupType::find_by_nullable_handle(type_.id()) {
            return format!("System.Nullable`1[{}]", markup.full_name());
        }
        match inner {
            Some(inner) if inner.is::<String>() => "System.String".to_string(),
            Some(inner) if primitive_full_name(inner.id()).is_some() => {
                format!("System.Nullable`1[{}]", Self::type_full_name(inner))
            }
            Some(inner) => Self::type_full_name(inner),
            // With `original-names` there is no name of a Rust type.
            None if type_.name.is_empty() => format!("{:?}", type_.id),
            None => type_.name.to_string(),
        }
    }

    /// The untyped form of a value that may be a nullable, an untyped wrapper, a model handle or
    /// a reference view (the general case of the object branch of [`try_cast`](Self::try_cast)).
    #[inline(never)]
    fn untyped_object_form(value: &BoxedValue) -> Option<BoxedValue> {
        let untyped = Self::normalize(value.clone())?;
        Some(Self::reference_object(&untyped).unwrap_or(untyped))
    }

    /// The shared object behind a concrete reference handle or a declared
    /// reference view, including a non-null nullable handle. The raw object
    /// itself and ordinary values return `None`.
    pub fn reference_object(value: &BoxedValue) -> Option<BoxedValue> {
        let handle = value_type_id(&**value);
        let (cast, nullable, view_lookup) = with_registry(|r| {
            let entry = r.type_entry(handle);
            (
                entry
                    .and_then(|e| e.reference_handle_target)
                    .and_then(|object| r.pair_entry((handle, object)).and_then(|p| p.cast.clone())),
                entry.is_some_and(|e| e.nullable_inner.is_some()),
                r.view_lookup,
            )
        });
        if let Some(cast) = cast {
            return cast.apply(value);
        }
        if let Some(view) = view_lookup.and_then(|find| find(handle)) {
            return view(value);
        }
        if nullable {
            let inner = Self::normalize(value.clone())?;
            return if Self::is_reference(value_type_id(&*inner)) {
                Some(inner)
            } else {
                Self::reference_object(&inner)
            };
        }
        None
    }

    /// Declares a handle which views a plain reference model through a
    /// contract. `object` must return the SAME allocation, erased to `Any`;
    /// the actual concrete type must be registered with `register_reference`
    /// and its boxer with `register_erased_value`.
    /// No payload clone, wrapper object, inferred cast or owning cache is made.
    ///
    /// This complements `register_reference::<T>()`, which describes a concrete
    /// model. Registering `Rc<dyn Trait>` as `T` would describe a different,
    /// nested allocation and is not a substitute for a reference view.
    ///
    /// # Panics
    /// A declared view returning an unregistered concrete model is an invalid
    /// registration. It fails explicitly rather than turning a binding source
    /// into a strongly held plain value.
    #[optimize(size)]
    pub fn register_reference_view<I: PropertyValue>(object: fn(&I) -> Rc<dyn std::any::Any>) {
        Self::register_nullable::<I>();
        let view = Rc::new(move |value: &BoxedValue| {
            let model = object(
                value
                    .downcast_ref::<I>()
                    .expect("registered reference view type"),
            );
            assert!(
                Self::is_reference(model.as_ref().type_id()),
                "Reference view requires register_reference for its concrete model"
            );
            Some(Self::box_erased(model)
                .unwrap_or_else(|_| panic!("the model of a reference view registers its boxer (register_erased_value)")))
        });
        insert_reference_view(TypeId::of::<I>(), view);
    }

    /// Registers a reference view whose implementation may decline normalization.
    /// `None` leaves the original value available to the caller; `Some` must name
    /// the same allocation of a registered concrete reference model. This keeps
    /// unregistered custom implementations usable through their existing view,
    /// without inferring a concrete class or creating an owning payload cache.
    /// A `Some` unregistered model is a registration error, as in the strict API.
    #[optimize(size)]
    pub fn register_reference_view_if<I: PropertyValue>(object: fn(&I) -> Option<Rc<dyn std::any::Any>>) {
        Self::register_nullable::<I>();
        let view = Rc::new(move |value: &BoxedValue| {
            let model = object(value.downcast_ref::<I>().expect("registered reference view type"))?;
            assert!(Self::is_reference(model.as_ref().type_id()),
                "Reference view requires register_reference for its concrete model");
            Some(Self::box_erased(model)
                .unwrap_or_else(|_| panic!("the model of a reference view registers its boxer (register_erased_value)")))
        });
        insert_reference_view(TypeId::of::<I>(), view);
    }

    /// Registers the enclosing object identity of a typed view. `identity`
    /// returns the address of the shared object which the view keeps alive,
    /// never a temporary adapter or a value-derived hash. The address is only
    /// compared, never dereferenced. Registration does not change conversions.
    #[optimize(size)]
    pub fn register_reference_identity<T: 'static>(identity: fn(&T) -> *const ()) {
        let identity: ReferenceIdentityFn = Rc::new(move |value: &dyn AnyValue| value.downcast_ref::<T>().map(identity));
        with_registry(|r| {
            r.type_entry_mut(TypeId::of::<T>()).reference_identity = Some(identity);
        });
    }

    /// The identity of the object an untyped value represents. Native objects,
    /// registered interface/class views and Rc<T> handles use their enclosing
    /// object; other boxes retain their own identity, never value equality.
    pub fn reference_identity(value: &BoxedValue) -> *const () {
        if let Some(object) = Self::as_object(&**value) {
            return &*object as *const FerroObject as *const ();
        }
        Self::boxed_reference_identity(value)
    }

    fn boxed_reference_identity(value: &BoxedValue) -> *const () {
        let identity = with_registry(|r| r.type_entry(value_type_id(&**value)).and_then(|e| e.reference_identity.clone()));
        if let Some(identity) = identity.and_then(|identity| identity.run(&**value)) {
            return identity;
        }
        let object = Self::reference_object(value).unwrap_or_else(|| value.clone());
        Rc::as_ptr(&object) as *const ()
    }

    /// Whether two non-null boxed values represent the same object instance.
    /// Equal value-type boxes remain distinct objects.
    pub fn reference_equals(first: &BoxedValue, other: &BoxedValue) -> bool {
        if Rc::ptr_eq(first, other) {
            return true;
        }
        // Keep native objects alive through both lookups, including weak element
        // references, and invoke each native projection only once.
        let first_native = Self::as_object(&**first);
        let other_native = Self::as_object(&**other);
        let first_identity = first_native.as_ref().map(|object| &**object as *const FerroObject as *const ())
            .unwrap_or_else(|| Self::boxed_reference_identity(first));
        let other_identity = other_native.as_ref().map(|object| &**object as *const FerroObject as *const ())
            .unwrap_or_else(|| Self::boxed_reference_identity(other));
        first_identity == other_identity
    }

    /// The class `T` of a registered element reference type
    /// ([`register_element_ref`](Self::register_element_ref)) with the id
    /// `id` (`ElementRef<T>`, or `Option<ElementRef<T>>`, the nullable form),
    /// and whether it is the nullable form. For the emitter of Rust source,
    /// which names the type by the class.
    #[cfg(feature = "compiler-metadata")]
    pub fn element_ref_class(id: TypeId) -> Option<(&'static TypeInfo, bool)> {
        with_registry(|r| r.type_entry(id).and_then(|e| e.element_ref))
    }

    /// Views a value as an object of the class hierarchy, if it is a
    /// registered handle type. Deviation (DEVIATIONS.md, Bindings): a
    /// registered element reference ([`ElementRef<T>`](crate::ElementRef))
    /// is viewed as the element it refers to while that is alive: a value that is one (a `DataContext`
    /// that is an ancestor of its element) is the element to a binding.
    pub fn as_object(value: &dyn AnyValue) -> Option<Ref<FerroObject>> {
        let any = value.as_any();
        let id = <dyn std::any::Any>::type_id(any);
        if id == TypeId::of::<Ref<FerroObject>>() {
            // SAFETY: `id == TypeId::of::<Ref<FerroObject>>()` just verified the concrete type of `any`.
            return Some(unsafe { &*(any as *const dyn std::any::Any as *const Ref<FerroObject>) }.clone());
        }
        Self::object_of_type(value, id)
    }

    /// [`as_object`](Self::as_object) for whoever has asked `value` for its type already: `id` is that type. To ask takes two calls through the
    /// table of the value, and a value may stand for another one.
    #[inline]
    pub(crate) fn object_of_type(value: &dyn AnyValue, id: TypeId) -> Option<Ref<FerroObject>> {
        debug_assert_eq!(id, value_type_id(value), "the type is that of the value");
        if id == TypeId::of::<Ref<FerroObject>>() {
            // SAFETY: `id` is the concrete `TypeId` of `value.as_any()`.
            return Some(unsafe { &*(value.as_any() as *const dyn std::any::Any as *const Ref<FerroObject>) }.clone());
        }
        Self::object_of_registered_type(value, id)
    }

    fn object_of_registered_type(value: &dyn AnyValue, id: TypeId) -> Option<Ref<FerroObject>> {
        // A type is in one of the three roles: the first that matches answers, in a single table lookup.
        let (f, interface) = with_registry(|r| match r.type_entry(id) {
            Some(e) => match e.object.map(|_| handle_as_object as ObjectFn).or_else(|| e.element_ref_object.map(|e| e.0)) {
                Some(f) => (Some(f), None),
                None => (None, e.interface_object.clone()),
            },
            None => (None, None),
        });
        match f {
            Some(f) => f(value),
            None => interface.and_then(|f| f.run(value)),
        }
    }

    /// Registers the interface handle type `I` (for example
    /// `Rc<dyn IFoo>`, the handle of a contract that classes of the object
    /// model implement) as one that holds an object: `as_object` gives the
    /// object behind a handle, `None` for a handle of an implementation that
    /// is not one. Untyped code then sees the object through the handle, as
    /// upstream sees the object whatever the static type of the reference:
    /// [`as_object`](Self::as_object) answers it, so that a content that is
    /// a handle of a control is that control, and a binding converts the
    /// handle to the handles of the class of the object.
    ///
    /// The class states which handles it converts to (`ferro_class_info!`,
    /// `interfaces:`); this is the reverse, stated once by the contract.
    #[optimize(size)]
    pub fn register_interface_object<I: PropertyValue>(as_object: fn(&I) -> Option<Ref<FerroObject>>) {
        let f: InterfaceObjectFn = Rc::new(move |value: &dyn AnyValue| value.downcast_ref::<I>().and_then(as_object));
        with_registry(|r| {
            r.type_entry_mut(TypeId::of::<I>()).interface_object = Some(f);
        });
        Self::register_nullable::<I>();
    }

    /// Registers `T` as a reference (model) type: a type whose instances are
    /// shared objects with identity, boxed as the shared object itself
    /// (`Rc<T>` coerced to a [`BoxedValue`]). Bindings hold such sources
    /// weakly, treat null as a valid value of the type, and convert between
    /// the object and `Rc<T>` / `Option<Rc<T>>` typed properties.
    pub fn register_reference<T: PartialEq + 'static>() {
        // The nullable handle of a model unwraps to the model object itself,
        // cloning its Rc, never the object (the type need not be Clone).
        #[optimize(size)]
        fn nullable<T: PartialEq + 'static>(request: NullableRequest<'_>) -> Option<BoxedValue> {
            match request {
                NullableRequest::Unwrap(value) => match value.downcast_ref::<Option<Rc<T>>>() {
                    Some(Some(v)) => Some(v.clone() as BoxedValue),
                    _ => None,
                },
                NullableRequest::Null => Some(Rc::new(Option::<Rc<T>>::None)),
                // The wrapping casts of a model are the boxed casts below.
                NullableRequest::Wrap(_) => None,
            }
        }
        #[optimize(size)]
        fn to_rc<T: PartialEq + 'static>(value: &BoxedValue) -> Option<Rc<T>> {
            let any: Rc<dyn std::any::Any> = value.clone();
            any.downcast::<T>().ok()
        }
        // The object, its handle and its nullable handle are the same
        // reference: these conversions are assignability casts. One typed
        // function performs the four, the registry adapts it to each.
        #[optimize(size)]
        fn cast<T: PartialEq + 'static>(kind: ReferenceCastKind, v: &BoxedValue) -> Option<BoxedValue> {
            match kind {
                ReferenceCastKind::ObjectToNullable => to_rc::<T>(v).map(|v| Rc::new(Some(v)) as BoxedValue),
                ReferenceCastKind::ObjectToHandle => to_rc::<T>(v).map(|v| Rc::new(v) as BoxedValue),
                ReferenceCastKind::HandleToObject => v.downcast_ref::<Rc<T>>().map(|v| v.clone() as BoxedValue),
                ReferenceCastKind::HandleToNullable => {
                    v.downcast_ref::<Rc<T>>().map(|v| Rc::new(Some(v.clone())) as BoxedValue)
                }
            }
        }
        // The identity of a handle is the object it shares.
        #[optimize(size)]
        fn identity<T: 'static>(value: &dyn AnyValue) -> Option<*const ()> {
            value.downcast_ref::<Rc<T>>().map(|value| Rc::as_ptr(value) as *const ())
        }
        insert_reference(ReferenceEntry {
            object: ValueType::of::<T>(),
            handle: TypeId::of::<Rc<T>>(),
            nullable: TypeId::of::<Option<Rc<T>>>(),
            nullable_operation: nullable::<T>,
            cast: cast::<T>,
            identity: identity::<T>,
        });
    }

    /// Whether the type is a registered reference (model) type.
    pub fn is_reference(id: TypeId) -> bool {
        with_registry(|r| r.type_entry(id).is_some_and(|e| e.is_reference))
    }

    /// Re-creates the registered handle type `id` from a root handle.
    pub(crate) fn from_object(id: TypeId, object: Ref<FerroObject>) -> Option<BoxedValue> {
        if id == TypeId::of::<Ref<FerroObject>>() {
            return Some(Rc::new(object));
        }
        let f = with_registry(|r| {
            r.type_entry(id).and_then(|e| {
                e.object
                    .map(FromObjectHandler::Handle)
                    .or_else(|| e.element_ref_object.map(|e| FromObjectHandler::Fn(e.1)))
            })
        });
        match f {
            Some(restore) => restore.run(object),
            // Weak binding sources retain the original interface handle type.
            // Restore it through the class's declared interface facts, including
            // inherited and nullable views, without retaining a strong source.
            None => Self::object_to_interface_id(&object, id),
        }
    }

    /// The type a registered nullable form holds: `T` for `Option<T>` and for
    /// `Option<Rc<T>>`, `None` for any other type.
    pub fn nullable_inner(type_: ValueType) -> Option<ValueType> {
        with_registry(|r| r.type_entry(type_.id()).and_then(|e| e.nullable_inner))
    }

    /// Whether `target` accepts null.
    pub fn accepts_null(target: ValueType) -> bool {
        target.is_object()
            || with_registry(|r| r.type_entry(target.id()).is_some_and(|e| e.nullable.is_some() || e.is_reference))
    }

    /// The boxed null of a nullable target type.
    pub fn null_value(target: ValueType) -> Option<BoxedValue> {
        if target.is::<Option<BoxedValue>>() {
            return Some(Rc::new(Option::<BoxedValue>::None));
        }
        let f = with_registry(|r| r.type_entry(target.id()).and_then(|e| e.nullable));
        f.and_then(|f| f.run(NullableRequest::Null))
    }

    /// Looks up a registered conversion.
    pub fn try_convert_registered(value: &BoxedValue, target: ValueType) -> Option<BoxedValue> {
        Conversion::find(value_type_id(&**value), target.id()).and_then(|conversion| conversion.apply(value))
    }

    /// Converts a value to exactly `target`. Returns `None` if no conversion
    /// applies; `Some(None)` (null) is only returned for a null value when
    /// `target` is the untyped "any value" [`BoxedValue`] type or a reference
    /// (model) type.
    ///
    /// The order follows the managed implicit conversion rules: identity,
    /// null to nullable, wrapping into "any value", registered conversions
    /// (which include wrapping into `Option<T>`, numeric conversions, parsing
    /// from text and handle casts), and finally conversion to text.
    pub fn try_convert(value: Option<&BoxedValue>, target: ValueType) -> Option<Option<BoxedValue>> {
        let Some(value) = value else {
            if target.is::<BoxedValue>() || Self::is_reference(target.id()) {
                return Some(None);
            }
            return Self::null_value(target).map(Some);
        };
        let id = value_type_id(&**value);
        if id == target.id() {
            return Some(Some(value.clone()));
        }
        if target.is::<Option<BoxedValue>>() {
            return Some(Some(Rc::new(Some(value.clone()))));
        }
        if target.is::<BoxedValue>() {
            return Some(Some(Rc::new(value.clone())));
        }
        let conversion = Conversion::find(id, target.id());
        if let Some(conversion) = conversion {
            if let Some(v) = conversion.apply(value) {
                return Some(Some(v));
            }
        } else if let Some(v) = Self::try_cast(value, target) {
            // Assignability includes the object/handle form of a reference and
            // lifting an interface handle to its nullable target. Do not run a
            // registered failing converter twice while looking for that path.
            return Some(Some(v));
        }
        // An assignability cast can span reference object/handle forms and a
        // nullable target without having one direct conversion table entry.
        // Registered conversions keep their precedence; recover the same value
        // through the existing cast rules before trying value conversions.
        if let Some(value) = Self::try_cast(value, target) {
            return Some(Some(value));
        }
        // A nullable source: convert its contents.
        if with_registry(|r| r.type_entry(id).is_some_and(|e| e.nullable.is_some())) {
            let inner = Self::normalize(value.clone());
            return Self::try_convert(inner.as_ref(), target);
        }
        // Handles convert through the root handle.
        if let Some(object) = Self::as_object(&**value) {
            if id != TypeId::of::<Ref<FerroObject>>() {
                let root: BoxedValue = Rc::new(object.clone());
                if target.is::<Ref<FerroObject>>() {
                    return Some(Some(root));
                }
                if let Some(v) = Self::try_convert_registered(&root, target) {
                    return Some(Some(v));
                }
            }
            // And to the interface handles their class declares.
            if let Some(v) = Self::object_to_interface(&object, target) {
                return Some(Some(v));
            }
        }
        if target.is::<String>() {
            return Self::try_to_string(&**value).map(|s| Some(Rc::new(s) as BoxedValue));
        }
        if target.is::<Option<String>>() {
            return Self::try_to_string(&**value).map(|s| Some(Rc::new(Some(s)) as BoxedValue));
        }
        if let Some(v) = Self::try_convert_enumeration(value, id, target) {
            return Some(Some(v));
        }
        // Text converts to a type that states its conversion from text in
        // its markup metadata: the type converter of the managed original.
        Self::try_parse_text(value, target).map(Some)
    }

    /// The conversions between an enumeration and a number
    /// (`TypeUtilities.TryConvert`): a value that is not of an enumeration
    /// converts to an enumeration when it converts to the underlying type of
    /// the enumeration (`Enum.ToObject(to, value)`), and a value of an
    /// enumeration converts to a numeric type through its numeric value
    /// (`Convert.ChangeType((int)value, to)`). `id` is the type of `value`.
    // Deviation (DEVIATIONS.md, Bindings): a number that is not the value of a member of a
    // plain enumeration does not convert: an enumeration of the port holds its members only.
    fn try_convert_enumeration(value: &BoxedValue, id: TypeId, target: ValueType) -> Option<BoxedValue> {
        use crate::metadata::{MarkupType, MarkupTypeKind};

        let enumeration = |markup: Option<&'static MarkupType>| markup.filter(|markup| markup.kind == MarkupTypeKind::Enum);
        match enumeration(MarkupType::find_by_handle(id)) {
            None => {
                let (markup, is_nullable) = match enumeration(MarkupType::find_by_handle(target.id())) {
                    Some(markup) => (markup, false),
                    None => (enumeration(MarkupType::find_by_nullable_handle(target.id()))?, true),
                };
                let number = Self::try_convert(Some(value), ValueType::of::<i32>())??;
                let member = markup.enum_from_value(i64::from(*number.downcast_ref::<i32>()?))?;
                match is_nullable {
                    true => Self::try_convert_registered(&member, target),
                    false => Some(member),
                }
            }
            Some(markup) => {
                let target_id = with_registry(|r| {
                    r.type_entry(target.id())
                        .and_then(|e| e.nullable_inner)
                        .map_or(target.id(), |inner| inner.id())
                });
                number_kind(target_id)?;
                let number = markup.enum_to_value(&**value)?;
                let number: BoxedValue = Rc::new(i32::try_from(number).ok()?);
                Self::try_convert(Some(&number), target)?
            }
        }
    }

    /// Converts a value to exactly `target` as [`try_convert`](Self::try_convert)
    /// does, with the conventions of `culture` for the conversions between
    /// numbers or dates and text (`TypeUtilities.TryConvert(to, value, culture)`,
    /// which converts them with `Convert.ToString(value, culture)` and
    /// `Convert.ChangeType(value, to, culture)`).
    ///
    /// A number or a date becomes text as the culture formats it. Text
    /// becomes a number as the culture writes one: for an integer the signs
    /// of the culture, for a floating point number and a decimal also its
    /// decimal separator and its group separators. Every other conversion
    /// does not depend on the culture, and the invariant culture gives
    /// exactly [`try_convert`](Self::try_convert).
    // Deviation (DEVIATIONS.md, Bindings): the conversion of text to a number is the
    // invariant conversion applied to the text with the symbols of the culture replaced by
    // the invariant ones, not a port of the number parser of the runtime for every type;
    // text is not converted to a date with the culture.
    pub fn try_convert_with_culture(
        value: Option<&BoxedValue>,
        target: ValueType,
        culture: &CultureInfo,
    ) -> Option<Option<BoxedValue>> {
        if culture.is_invariant() {
            return Self::try_convert(value, target);
        }
        let Some(value) = value else {
            return Self::try_convert(None, target);
        };
        let Some(inner) = Self::normalize(value.clone()) else {
            return Self::try_convert(Some(value), target);
        };
        let id = value_type_id(&*inner);
        if id == target.id() {
            return Self::try_convert(Some(value), target);
        }

        if (target.is::<String>() || target.is::<Option<String>>()) && is_formatted_with_culture(id) {
            let text = crate::data::converters::composite_format::format_values_with(
                "{0}",
                std::slice::from_ref(&Some(inner)),
                culture,
            )
            .ok()?;
            return Some(Some(if target.is::<String>() { Rc::new(text) } else { Rc::new(Some(text)) }));
        }

        if let Some(text) = inner.downcast_ref::<String>() {
            let target_id = with_registry(|r| {
                r.type_entry(target.id())
                    .and_then(|e| e.nullable_inner)
                    .map_or(target.id(), |inner| inner.id())
            });
            if let Some(kind) = number_kind(target_id) {
                let invariant = number_text_to_invariant(text, kind, &culture.number_format())?;
                let invariant: BoxedValue = Rc::new(invariant);
                return Self::try_convert(Some(&invariant), target);
            }
        }

        Self::try_convert(Some(value), target)
    }

    /// The class of the object model that `type_` is a handle of: `Ref<T>`
    /// or its nullable form `Option<Ref<T>>` of a registered class `T`.
    pub fn class_of(type_: ValueType) -> Option<&'static TypeInfo> {
        with_registry(|r| {
            let id = r
                .type_entry(type_.id())
                .and_then(|e| e.nullable_inner)
                .map_or(type_.id(), |inner| inner.id());
            r.type_entry(id).and_then(|e| e.object.map(|form| form.class))
        })
    }

    /// Converts text to exactly `target` with the conversion from text the
    /// type states in its markup metadata (`parse:`): what the type
    /// converter of the type does in the managed original, where every
    /// conversion of a value to a type (`TypeUtilities.TryConvert`, the
    /// default value converter) consults it. `target` is any handle of a
    /// type with metadata, the nullable form of a value type, or a handle
    /// of a class of the object model (the conversion of the nearest class
    /// that states one applies, as a converter attribute is inherited).
    /// `None` if `value` is not text, the type states no conversion, the
    /// text does not parse or the parsed value is not a value of `target`.
    pub fn try_parse_text(value: &BoxedValue, target: ValueType) -> Option<BoxedValue> {
        use crate::metadata::MarkupType;

        if !value.is::<String>() {
            return None;
        }
        let parse = match Self::class_of(target) {
            Some(class) => {
                let mut current = Some(class);
                let mut found = None;
                while let Some(class) = current {
                    if let Some(parse) = class.markup().and_then(|markup| markup.parse) {
                        found = Some(parse);
                        break;
                    }
                    current = class.base_type();
                }
                found?
            }
            None => {
                let mut current = MarkupType::find_by_handle(target.id())
                    .or_else(|| MarkupType::find_by_nullable_handle(target.id()));
                let mut seen: Vec<&'static MarkupType> = Vec::new();
                let mut found = None;
                while let Some(markup) = current {
                    if seen.iter().any(|known| std::ptr::eq(*known, markup)) {
                        break;
                    }
                    if let Some(parse) = markup.parse {
                        found = Some(parse);
                        break;
                    }
                    seen.push(markup);
                    current = markup.base_type();
                }
                found?
            }
        };
        // A failing conversion is no conversion.
        let parsed = parse(&[Some(value.clone())]).ok()??;
        if ValueType::of_value(&*parsed) == target {
            return Some(parsed);
        }
        Self::try_cast(&parsed, target)
    }

    /// Whether a value of type `from` can be assigned to a location of type
    /// `to` without converting it: the two types are the same, `to` is the
    /// "any value" type, `to` is the nullable form of a type `from` is
    /// assignable to, `from` is a handle of a class derived from the class of
    /// the handle `to`, or a cast between the two is registered
    /// ([`register_cast`](Self::register_cast), [`register_upcast`](Self::register_upcast),
    /// [`register_reference`](Self::register_reference)). A cast registered
    /// for one form of a reference type (the object `A`, its handle `Rc<A>`)
    /// applies to its other forms, and to the forms of its target (`Rc<B>`,
    /// `B`, `Option<Rc<B>>`). Numeric conversions, parsing and conversion to
    /// text are not assignability.
    pub fn is_assignable(from: ValueType, to: ValueType) -> bool {
        if from == to || to.is_object() {
            return true;
        }
        let (direct, from_class, to_class, from_inner, to_inner) = with_registry(|r| {
            let from_entry = r.type_entry(from.id());
            let to_entry = r.type_entry(to.id());
            (
                r.pair_entry((from.id(), to.id())).is_some_and(|p| p.cast.is_some())
                    || r.reference_cast(from.id(), to.id()).is_some(),
                from_entry.and_then(|e| e.object.map(|form| form.class)),
                to_entry.and_then(|e| e.object.map(|form| form.class)),
                from_entry.and_then(|e| e.nullable_inner),
                to_entry.and_then(|e| e.nullable_inner),
            )
        });
        if direct {
            return true;
        }
        if let (Some(from_class), Some(to_class)) = (from_class, to_class) {
            return to_class.is_assignable_from(from_class);
        }
        if let Some(from_class) = from_class {
            // A handle is assignable to the interface handles its class
            // declares.
            if with_registry(|r| r.interface_cast(to.id(), from_class).is_some()) {
                return true;
            }
        }
        match (from_inner, to_inner) {
            // Null stays null, a value is assigned as the contained type.
            (Some(inner), Some(_)) => Self::is_assignable(inner, to),
            (None, Some(inner)) => Self::is_assignable(from, inner),
            _ => false,
        }
    }

    /// What a cast to the "any value" type ([`ValueType::object`]) holds: null or the contents of
    /// a nullable, and the object itself for a model handle. Without the box of the cast, for one
    /// who takes the contents out of it at once.
    pub fn untyped_contents(value: &BoxedValue) -> Option<BoxedValue> {
        Self::unwrapped(value.clone())
    }

    /// [`untyped_contents`](Self::untyped_contents) of a box that is of no use after that: each getter of a declaration boxes its value and ends with this, so
    /// this is one function that drops the box, and they have the box alone (docs/binary-size.md, section 4.44).
    #[inline(never)]
    pub(crate) fn unwrapped(value: BoxedValue) -> Option<BoxedValue> {
        let held = value.as_any();
        let id = held.type_id();
        if id == TypeId::of::<Option<BoxedValue>>() {
            return held.downcast_ref::<Option<BoxedValue>>().cloned().flatten();
        }
        // A value that is none of these is its own untyped form, which one registry
        // access says (the boxing of every item of a source comes here).
        if !is_untyped_wrapper(id) && with_registry(|r| r.is_own_untyped_form(id)) {
            Some(value)
        } else {
            Self::untyped_object_form(&value)
        }
    }

    /// Casts a value to exactly `target`, performing only the casts that
    /// [`is_assignable`](Self::is_assignable) describes. Returns `None` if
    /// the type of the value is not assignable to `target`, or if the value
    /// is null and `target` is the non-null "any value" type.
    pub fn try_cast(value: &BoxedValue, target: ValueType) -> Option<BoxedValue> {
        let id = value_type_id(&**value);
        if id == target.id() {
            return Some(value.clone());
        }
        if target.is_object() {
            let untyped = Self::untyped_contents(value);
            return if target.is::<Option<BoxedValue>>() {
                Some(Rc::new(untyped))
            } else {
                untyped.map(|v| Rc::new(v) as BoxedValue)
            };
        }
        let (direct, from_class, to_class, from_nullable, to_inner) = with_registry(|r| {
            let from_entry = r.type_entry(id);
            let to_entry = r.type_entry(target.id());
            (
                r.pair_entry((id, target.id())).and_then(|p| p.cast.clone()),
                from_entry.and_then(|e| e.object.map(|form| form.class)),
                to_entry.and_then(|e| e.object.map(|form| form.class)),
                from_entry.is_some_and(|e| e.nullable_inner.is_some()),
                to_entry.and_then(|e| e.nullable_inner),
            )
        });
        if let Some(cast) = direct {
            return cast.apply(value);
        }
        if let Some((before, cast, after)) = with_registry(|r| r.reference_cast(id, target.id())) {
            let source = match before {
                Some(before) => before.apply(value)?,
                None => value.clone(),
            };
            let result = cast.apply(&source)?;
            return match after {
                Some(after) => after.apply(&result),
                None => Some(result),
            };
        }
        if let (Some(from_class), Some(to_class)) = (from_class, to_class) {
            if !to_class.is_assignable_from(from_class) {
                return None;
            }
            // Handles are cast through the root handle.
            return Self::from_object(target.id(), Self::as_object(&**value)?);
        }
        if from_class.is_some() {
            if let Some(v) = Self::as_object(&**value).and_then(|o| Self::object_to_interface(&o, target)) {
                return Some(v);
            }
        }
        let inner = to_inner?;
        if from_nullable {
            return match Self::normalize(value.clone()) {
                Some(contents) => Self::try_cast(&contents, target),
                None => Self::null_value(target),
            };
        }
        let contents = Self::try_cast(value, inner)?;
        let wrap = with_registry(|r| r.pair_entry((inner.id(), target.id())).and_then(|p| p.cast.clone()))?;
        wrap.apply(&contents)
    }

    /// Compares two untyped values: nulls are equal to each other, values are
    /// equal if they hold the same type and compare equal (handles compare by
    /// identity).
    pub fn identity_equals(a: Option<&BoxedValue>, b: Option<&BoxedValue>) -> bool {
        match (a, b) {
            (None, None) => true,
            (Some(a), Some(b)) => Rc::ptr_eq(a, b) || (**a).value_eq(&**b),
            _ => false,
        }
    }

    /// Registers the order of the values of `T` (the `IComparable` of the
    /// managed original) as its [`PartialOrd`], for [`compare`](Self::compare).
    ///
    /// Like every registration of this table, it applies to the calling
    /// thread; register from a function given to
    /// [`register_global`](Self::register_global) for every thread. The
    /// numbers, booleans, characters, text, the decimal, dates and time
    /// spans are registered by default.
    #[optimize(size)]
    pub fn register_ordering<T: PartialOrd + 'static>() {
        Self::register_ordering_by::<T>(|a, b| a.partial_cmp(b));
    }

    /// Registers the order of the values of `T` as `compare` (the
    /// `CompareTo` of the managed original), for [`compare`](Self::compare).
    /// `None` from `compare` means the two values are not comparable.
    #[optimize(size)]
    pub fn register_ordering_by<T: 'static>(compare: impl Fn(&T, &T) -> Option<std::cmp::Ordering> + 'static) {
        let compare: OrderingFn = Rc::new(move |a: &dyn AnyValue, b: &dyn AnyValue| {
            compare(a.downcast_ref::<T>()?, b.downcast_ref::<T>()?)
        });
        insert_ordering(TypeId::of::<T>(), compare);
    }

    /// Whether the values of `type_` have an order for [`compare`](Self::compare):
    /// a registered order, a built-in ordered type, or an enumeration with markup metadata.
    pub fn is_ordered(type_: ValueType) -> bool {
        is_default_ordered(type_.id())
            || with_registry(|r| r.type_entry(type_.id()).is_some_and(|e| e.ordering.is_some()))
            || Self::is_enumeration(type_.id())
    }

    /// Orders two untyped values, as the managed original orders two
    /// `IComparable` operands: the right operand is converted to the type of
    /// the left one (`Convert.ChangeType(right, left.GetType())`) and the
    /// left one compares itself with the result (`left.CompareTo(right)`).
    /// `None` when the values are not comparable: either one is null or of
    /// a type without an order, or the right operand does not convert.
    ///
    /// - Numbers of any primitive type (and the decimal) compare
    ///   numerically: the right operand converts with the rules of
    ///   `Convert.ChangeType` (an integer when it is in range, a floating
    ///   point number rounded to the nearest integer, midpoints to even);
    ///   when it does not convert to the type of the left operand (it is out
    ///   of its range, or not a number for an integer) both compare as
    ///   64-bit floating point numbers. Not-a-number is less than every
    ///   number and equal to itself, as in the managed original.
    /// - Text compares ordinally, by character code.
    /// - Booleans (false before true) and characters compare with each
    ///   other and with the numbers they convert to and from.
    /// - A value of an enumeration with markup metadata compares by its
    ///   numeric value with a value of the same enumeration only.
    /// - A type that registers an order ([`register_ordering`](Self::register_ordering))
    ///   compares with values of its own type, and with values that convert
    ///   to it ([`try_convert`](Self::try_convert)) and have an order too.
    ///
    /// Nullable values compare by their contents.
    // Deviation (DEVIATIONS.md, Bindings): two numbers whose right operand does not convert
    // to the type of the left one compare as 64-bit floating point numbers, where the
    // managed `Convert.ChangeType` fails (an overflow) and the operands are not comparable.
    pub fn compare(a: &BoxedValue, b: &BoxedValue) -> Option<std::cmp::Ordering> {
        let a = Self::ordering_operand(a)?;
        let b = Self::ordering_operand(b)?;
        let a_id = value_type_id(&*a);
        let b_id = value_type_id(&*b);

        if a_id == b_id
            && !CUSTOM_DEFAULT_ORDERING_REGISTERED.load(std::sync::atomic::Ordering::Relaxed)
        {
            if let Some(ord) = compare_default(a_id, &*a, &*b) {
                return Some(ord);
            }
        }

        // `Convert.ChangeType` to an enumeration type succeeds for a value of
        // that enumeration only.
        if Self::is_enumeration(a_id) {
            if a_id != b_id {
                return None;
            }
            return Some(Self::enumeration_value(&a, a_id)?.cmp(&Self::enumeration_value(&b, b_id)?));
        }

        let (custom_compare, right_custom_ordered) = with_registry(|r| {
            (
                r.type_entry(a_id).and_then(|e| e.ordering.clone()),
                r.type_entry(b_id).is_some_and(|e| e.ordering.is_some()),
            )
        });
        let left_default = custom_compare.is_none() && is_default_ordered(a_id);
        if custom_compare.is_none() && !left_default {
            return None;
        }
        let run_compare = |lhs: &dyn AnyValue, rhs: &dyn AnyValue| -> Option<std::cmp::Ordering> {
            match &custom_compare {
                Some(compare) => compare.run(lhs, rhs),
                None => compare_default(a_id, lhs, rhs),
            }
        };
        if a_id == b_id {
            return run_compare(&*a, &*b);
        }
        let right_is_ordered = right_custom_ordered || is_default_ordered(b_id);
        if !right_is_ordered && !Self::is_enumeration(b_id) {
            return None;
        }
        match Self::try_convert(Some(&b), ValueType::of_value(&*a)) {
            Some(Some(converted)) => run_compare(&*a, &*converted),
            _ => Some(float_order(number_as_f64(&*a)?, number_as_f64(&*b)?)),
        }
    }

    /// An operand of [`compare`](Self::compare): the contents of a nullable
    /// or of an "any value" box, text as `String`; `None` for null.
    fn ordering_operand(value: &BoxedValue) -> Option<BoxedValue> {
        let mut value = Self::normalize(value.clone())?;
        if let Some(inner) = value.downcast_ref::<BoxedValue>() {
            let inner = inner.clone();
            value = Self::normalize(inner)?;
        }
        if let Some(text) = value.downcast_ref::<&'static str>() {
            return Some(Rc::new((*text).to_string()));
        }
        Some(value)
    }

    /// Whether `id` is the type of an enumeration with markup metadata.
    fn is_enumeration(id: TypeId) -> bool {
        crate::metadata::MarkupType::find_by_handle(id)
            .is_some_and(|markup| markup.kind == crate::metadata::MarkupTypeKind::Enum)
    }

    /// The numeric value of a value of the enumeration `id`.
    fn enumeration_value(value: &BoxedValue, id: TypeId) -> Option<i64> {
        crate::metadata::MarkupType::find_by_handle(id)?.enum_to_value(&**value)
    }
}

/// The order of two floating point numbers of the managed original
/// (`Double.CompareTo`): not-a-number is less than every number and equal to
/// itself.
fn float_order(a: f64, b: f64) -> std::cmp::Ordering {
    a.partial_cmp(&b).unwrap_or_else(|| a.is_nan().cmp(&b.is_nan()).reverse())
}

/// A number of a primitive numeric type, or the decimal, as a 64-bit floating
/// point number.
fn number_as_f64(value: &dyn AnyValue) -> Option<f64> {
    macro_rules! numbers {
        ($($ty:ty),*) => {
            $(
                if let Some(v) = value.downcast_ref::<$ty>() {
                    return Some(*v as f64);
                }
            )*
        };
    }
    numbers!(f64, f32, i8, i16, i32, i64, u8, u16, u32, u64, isize, usize);
    value.downcast_ref::<crate::utilities::Decimal>().map(|v| v.to_f64())
}

#[cfg(test)]
#[path = "model_reference_view_tests.rs"]
mod model_reference_view_tests;

#[cfg(test)]
#[path = "reference_conversion_tests.rs"]
mod reference_conversion_tests;

/// The implicit numeric conversions of the managed original
/// (`TypeUtilities.ImplicitConversions`), for the numeric types of the port:
/// each source type converts to the wider types listed for it, and every
/// integer to the decimal. A floating point number does not convert to the
/// decimal implicitly, nor the decimal to anything else.
///
/// The character row of that table names the unsigned 16-bit integer, the
/// 32-bit integers, the signed 64-bit integer, the floating point numbers
/// and the decimal. `Convert.ChangeType` fails for a character and a
/// floating point number or a decimal, and a conversion that fails is no
/// conversion: a character converts to those four integer types. The
/// boolean row names the boolean alone.
fn implicit_numeric(value: &dyn std::any::Any, target: TypeId) -> Option<BoxedValue> {
    use crate::utilities::Decimal;

    if let Some(v) = value.downcast_ref::<char>() {
        let code = u32::from(*v);
        // A character above the 16-bit range is no character of the managed
        // original: it has no 16-bit form.
        if target == TypeId::of::<u16>() {
            return u16::try_from(code).ok().map(|code| Rc::new(code) as BoxedValue);
        }
        if target == TypeId::of::<i32>() {
            return i32::try_from(code).ok().map(|code| Rc::new(code) as BoxedValue);
        }
        if target == TypeId::of::<u32>() {
            return Some(Rc::new(code) as BoxedValue);
        }
        if target == TypeId::of::<i64>() {
            return Some(Rc::new(i64::from(code)) as BoxedValue);
        }
        return None;
    }
    if target == TypeId::of::<Decimal>() {
        macro_rules! integers {
            ($($from:ty),*) => {
                $(
                    if let Some(v) = value.downcast_ref::<$from>() {
                        return Some(Rc::new(Decimal::from(*v)) as BoxedValue);
                    }
                )*
            };
        }
        integers!(i8, u8, i16, u16, i32, u32, i64, u64);
        return None;
    }
    macro_rules! widen {
        ($($from:ty => [$($to:ty),*]);* $(;)?) => {
            $(
                if let Some(v) = value.downcast_ref::<$from>() {
                    $(
                        if target == TypeId::of::<$to>() {
                            return Some(Rc::new(*v as $to) as BoxedValue);
                        }
                    )*
                    return None;
                }
            )*
        };
    }
    widen! {
        i8 => [i16, i32, i64, f32, f64];
        u8 => [i16, u16, i32, u32, i64, u64, f32, f64];
        i16 => [i32, i64, f32, f64];
        u16 => [i32, u32, i64, u64, f32, f64];
        i32 => [i64, f32, f64];
        u32 => [i64, u64, f32, f64];
        i64 => [f32, f64];
        u64 => [f32, f64];
        f32 => [f64];
    }
    None
}

/// Built-in scalar types participating in managed `Convert.ChangeType` conversions, parsing,
/// default display, and default ordering without per-pair monomorphized adapters.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ScalarKind {
    I8,
    I16,
    I32,
    I64,
    U8,
    U16,
    U32,
    U64,
    Isize,
    Usize,
    F32,
    F64,
    Bool,
    Char,
    Decimal,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct ScalarTarget {
    kind: ScalarKind,
    nullable: bool,
}

impl ScalarKind {
    #[inline]
    fn is_numeric(self) -> bool {
        matches!(
            self,
            Self::I8
                | Self::I16
                | Self::I32
                | Self::I64
                | Self::U8
                | Self::U16
                | Self::U32
                | Self::U64
                | Self::Isize
                | Self::Usize
                | Self::F32
                | Self::F64
        )
    }

    #[inline]
    fn is_bool_convertible(self) -> bool {
        matches!(
            self,
            Self::I8
                | Self::U8
                | Self::I16
                | Self::U16
                | Self::I32
                | Self::U32
                | Self::I64
                | Self::U64
                | Self::F32
                | Self::F64
                | Self::Decimal
        )
    }

    #[inline]
    fn is_char_convertible(self) -> bool {
        matches!(
            self,
            Self::I8 | Self::U8 | Self::I16 | Self::U16 | Self::I32 | Self::U32 | Self::I64 | Self::U64
        )
    }

    fn from_id(id: TypeId) -> Option<Self> {
        use crate::utilities::Decimal;
        const TABLE: &[(TypeId, ScalarKind)] = &[
            (TypeId::of::<i8>(), ScalarKind::I8),
            (TypeId::of::<i16>(), ScalarKind::I16),
            (TypeId::of::<i32>(), ScalarKind::I32),
            (TypeId::of::<i64>(), ScalarKind::I64),
            (TypeId::of::<u8>(), ScalarKind::U8),
            (TypeId::of::<u16>(), ScalarKind::U16),
            (TypeId::of::<u32>(), ScalarKind::U32),
            (TypeId::of::<u64>(), ScalarKind::U64),
            (TypeId::of::<isize>(), ScalarKind::Isize),
            (TypeId::of::<usize>(), ScalarKind::Usize),
            (TypeId::of::<f32>(), ScalarKind::F32),
            (TypeId::of::<f64>(), ScalarKind::F64),
            (TypeId::of::<bool>(), ScalarKind::Bool),
            (TypeId::of::<char>(), ScalarKind::Char),
            (TypeId::of::<Decimal>(), ScalarKind::Decimal),
        ];
        TABLE.iter().find(|&&(tid, _)| tid == id).map(|&(_, kind)| kind)
    }

    fn can_convert_to(self, to: Self) -> bool {
        if self.is_numeric() && to.is_numeric() {
            return true;
        }
        match (self, to) {
            (Self::Bool, other) | (other, Self::Bool) => other.is_bool_convertible(),
            (Self::Char, other) | (other, Self::Char) => other.is_char_convertible(),
            (Self::Decimal, other) | (other, Self::Decimal) => other.is_numeric(),
            _ => false,
        }
    }
}

impl ScalarTarget {
    fn from_id(id: TypeId) -> Option<Self> {
        if let Some(kind) = ScalarKind::from_id(id) {
            return Some(Self { kind, nullable: false });
        }
        use crate::utilities::Decimal;
        const NULLABLE_TABLE: &[(TypeId, ScalarKind)] = &[
            (TypeId::of::<Option<i8>>(), ScalarKind::I8),
            (TypeId::of::<Option<i16>>(), ScalarKind::I16),
            (TypeId::of::<Option<i32>>(), ScalarKind::I32),
            (TypeId::of::<Option<i64>>(), ScalarKind::I64),
            (TypeId::of::<Option<u8>>(), ScalarKind::U8),
            (TypeId::of::<Option<u16>>(), ScalarKind::U16),
            (TypeId::of::<Option<u32>>(), ScalarKind::U32),
            (TypeId::of::<Option<u64>>(), ScalarKind::U64),
            (TypeId::of::<Option<isize>>(), ScalarKind::Isize),
            (TypeId::of::<Option<usize>>(), ScalarKind::Usize),
            (TypeId::of::<Option<f32>>(), ScalarKind::F32),
            (TypeId::of::<Option<f64>>(), ScalarKind::F64),
            (TypeId::of::<Option<bool>>(), ScalarKind::Bool),
            (TypeId::of::<Option<char>>(), ScalarKind::Char),
            (TypeId::of::<Option<Decimal>>(), ScalarKind::Decimal),
        ];
        NULLABLE_TABLE
            .iter()
            .find(|&&(tid, _)| tid == id)
            .map(|&(_, kind)| Self { kind, nullable: true })
    }
}

enum ScalarVal {
    Signed(i64),
    Unsigned(u64),
    F32(f32),
    F64(f64),
    Bool(bool),
    Char(char),
    Decimal(crate::utilities::Decimal),
}

#[inline]
fn float_to_int_checked(value: f64, min: f64, max: f64) -> Option<f64> {
    let rounded = value.round_ties_even();
    (rounded.is_finite() && rounded >= min && rounded <= max).then_some(rounded)
}

#[optimize(size)]
fn box_scalar<T: PropertyValue>(value: T, nullable: bool) -> BoxedValue
where
    Option<T>: PropertyValue,
{
    if nullable { Rc::new(Some(value)) } else { Rc::new(value) }
}

/// Checked scalar conversion with the managed `Convert.ChangeType` rules:
/// integers convert when in range, floating point values round to the nearest even integer,
/// booleans map `true` <-> `1` / `false` <-> `0` (NaN is `true`), and characters convert with
/// 16-bit code units in range.
#[inline(never)]
#[optimize(size)]
fn convert_scalar(from: ScalarKind, to: ScalarTarget, value: &dyn std::any::Any) -> Option<BoxedValue> {
    use crate::utilities::Decimal;

    let val = match from {
        ScalarKind::I8 => ScalarVal::Signed(i64::from(*value.downcast_ref::<i8>()?)),
        ScalarKind::I16 => ScalarVal::Signed(i64::from(*value.downcast_ref::<i16>()?)),
        ScalarKind::I32 => ScalarVal::Signed(i64::from(*value.downcast_ref::<i32>()?)),
        ScalarKind::I64 => ScalarVal::Signed(*value.downcast_ref::<i64>()?),
        ScalarKind::Isize => ScalarVal::Signed(*value.downcast_ref::<isize>()? as i64),
        ScalarKind::U8 => ScalarVal::Unsigned(u64::from(*value.downcast_ref::<u8>()?)),
        ScalarKind::U16 => ScalarVal::Unsigned(u64::from(*value.downcast_ref::<u16>()?)),
        ScalarKind::U32 => ScalarVal::Unsigned(u64::from(*value.downcast_ref::<u32>()?)),
        ScalarKind::U64 => ScalarVal::Unsigned(*value.downcast_ref::<u64>()?),
        ScalarKind::Usize => ScalarVal::Unsigned(*value.downcast_ref::<usize>()? as u64),
        ScalarKind::F32 => ScalarVal::F32(*value.downcast_ref::<f32>()?),
        ScalarKind::F64 => ScalarVal::F64(*value.downcast_ref::<f64>()?),
        ScalarKind::Bool => ScalarVal::Bool(*value.downcast_ref::<bool>()?),
        ScalarKind::Char => ScalarVal::Char(*value.downcast_ref::<char>()?),
        ScalarKind::Decimal => ScalarVal::Decimal(*value.downcast_ref::<Decimal>()?),
    };

    macro_rules! to_int {
        ($ty:ty) => {{
            let out: Option<$ty> = match val {
                ScalarVal::Signed(n) => <$ty>::try_from(n).ok(),
                ScalarVal::Unsigned(n) => <$ty>::try_from(n).ok(),
                ScalarVal::F32(f) => float_to_int_checked(f64::from(f), <$ty>::MIN as f64, <$ty>::MAX as f64).map(|r| r as $ty),
                ScalarVal::F64(f) => float_to_int_checked(f, <$ty>::MIN as f64, <$ty>::MAX as f64).map(|r| r as $ty),
                ScalarVal::Bool(b) => Some(u8::from(b) as $ty),
                ScalarVal::Char(c) => <$ty>::try_from(u32::from(c)).ok(),
                ScalarVal::Decimal(d) => <$ty>::try_from(d.round_to_integer()).ok(),
            };
            out.map(|v| box_scalar(v, to.nullable))
        }};
    }

    match to.kind {
        ScalarKind::I8 => to_int!(i8),
        ScalarKind::I16 => to_int!(i16),
        ScalarKind::I32 => to_int!(i32),
        ScalarKind::I64 => to_int!(i64),
        ScalarKind::U8 => to_int!(u8),
        ScalarKind::U16 => to_int!(u16),
        ScalarKind::U32 => to_int!(u32),
        ScalarKind::U64 => to_int!(u64),
        ScalarKind::Isize => to_int!(isize),
        ScalarKind::Usize => to_int!(usize),
        ScalarKind::F32 => {
            let out = match val {
                ScalarVal::Signed(n) => n as f32,
                ScalarVal::Unsigned(n) => n as f32,
                ScalarVal::F32(f) => f,
                ScalarVal::F64(f) => f as f32,
                ScalarVal::Bool(b) => u8::from(b) as f32,
                ScalarVal::Decimal(d) => d.to_f32(),
                ScalarVal::Char(_) => return None,
            };
            Some(box_scalar(out, to.nullable))
        }
        ScalarKind::F64 => {
            let out = match val {
                ScalarVal::Signed(n) => n as f64,
                ScalarVal::Unsigned(n) => n as f64,
                ScalarVal::F32(f) => f64::from(f),
                ScalarVal::F64(f) => f,
                ScalarVal::Bool(b) => u8::from(b) as f64,
                ScalarVal::Decimal(d) => d.to_f64(),
                ScalarVal::Char(_) => return None,
            };
            Some(box_scalar(out, to.nullable))
        }
        ScalarKind::Bool => {
            let out = match val {
                ScalarVal::Signed(n) => n != 0,
                ScalarVal::Unsigned(n) => n != 0,
                ScalarVal::F32(f) => f != 0.0,
                ScalarVal::F64(f) => f != 0.0,
                ScalarVal::Decimal(d) => !d.is_zero(),
                ScalarVal::Bool(_) | ScalarVal::Char(_) => return None,
            };
            Some(box_scalar(out, to.nullable))
        }
        ScalarKind::Char => {
            let code = match val {
                ScalarVal::Signed(n) => u32::try_from(n).ok()?,
                ScalarVal::Unsigned(n) => u32::try_from(n).ok()?,
                _ => return None,
            };
            character_of_code(code).map(|c| box_scalar(c, to.nullable))
        }
        ScalarKind::Decimal => {
            let out = match val {
                ScalarVal::Signed(n) => Decimal::from(n),
                ScalarVal::Unsigned(n) => Decimal::from(n),
                ScalarVal::F32(f) => Decimal::try_from_f32(f)?,
                ScalarVal::F64(f) => Decimal::try_from_f64(f)?,
                ScalarVal::Bool(b) => if b { Decimal::ONE } else { Decimal::ZERO },
                ScalarVal::Char(_) | ScalarVal::Decimal(_) => return None,
            };
            Some(box_scalar(out, to.nullable))
        }
    }
}

/// Parses a `String` (or `&'static str` for `Decimal`) into a built-in scalar target (`T` or `Option<T>`).
#[inline(never)]
#[optimize(size)]
fn parse_scalar(from_static_str: bool, target: ScalarTarget, value: &dyn std::any::Any) -> Option<BoxedValue> {
    let text: &str = if from_static_str {
        *value.downcast_ref::<&'static str>()?
    } else {
        value.downcast_ref::<String>()?.as_str()
    };
    let trimmed = text.trim();
    match target.kind {
        ScalarKind::I8 => trimmed.parse::<i8>().ok().map(|v| box_scalar(v, target.nullable)),
        ScalarKind::I16 => trimmed.parse::<i16>().ok().map(|v| box_scalar(v, target.nullable)),
        ScalarKind::I32 => trimmed.parse::<i32>().ok().map(|v| box_scalar(v, target.nullable)),
        ScalarKind::I64 => trimmed.parse::<i64>().ok().map(|v| box_scalar(v, target.nullable)),
        ScalarKind::U8 => trimmed.parse::<u8>().ok().map(|v| box_scalar(v, target.nullable)),
        ScalarKind::U16 => trimmed.parse::<u16>().ok().map(|v| box_scalar(v, target.nullable)),
        ScalarKind::U32 => trimmed.parse::<u32>().ok().map(|v| box_scalar(v, target.nullable)),
        ScalarKind::U64 => trimmed.parse::<u64>().ok().map(|v| box_scalar(v, target.nullable)),
        ScalarKind::Isize => trimmed.parse::<isize>().ok().map(|v| box_scalar(v, target.nullable)),
        ScalarKind::Usize => trimmed.parse::<usize>().ok().map(|v| box_scalar(v, target.nullable)),
        ScalarKind::F32 => trimmed.parse::<f32>().ok().map(|v| box_scalar(v, target.nullable)),
        ScalarKind::F64 => trimmed.parse::<f64>().ok().map(|v| box_scalar(v, target.nullable)),
        ScalarKind::Char => trimmed.parse::<char>().ok().map(|v| box_scalar(v, target.nullable)),
        ScalarKind::Bool => parse_bool(text).map(|v| box_scalar(v, target.nullable)),
        ScalarKind::Decimal => crate::utilities::Decimal::parse(text).ok().map(|v| box_scalar(v, target.nullable)),
    }
}

/// Non-generic default display formatting for built-in scalars, `Decimal`, `SignedDuration`, and `Duration`.
#[inline(never)]
#[optimize(size)]
fn display_default(value: &dyn AnyValue, id: TypeId) -> Option<String> {
    macro_rules! fmt_of {
        ($($ty:ty),* $(,)?) => {
            $(if id == TypeId::of::<$ty>() {
                return value.downcast_ref::<$ty>().map(ToString::to_string);
            })*
        };
    }
    if id == TypeId::of::<bool>() {
        // The managed runtime shows booleans as "True"/"False".
        return value.downcast_ref::<bool>().map(|&b| if b { "True" } else { "False" }.to_string());
    }
    if id == TypeId::of::<std::time::Duration>() {
        return value
            .downcast_ref::<std::time::Duration>()
            .map(|duration| crate::animation::SignedDuration::from(*duration).to_string());
    }
    fmt_of!(
        i8, i16, i32, i64, u8, u16, u32, u64, isize, usize, f32, f64, char,
        crate::utilities::Decimal, crate::animation::SignedDuration,
    );
    None
}

/// Whether `id` is one of the built-in ordered types (`IComparable` primitives, dates, durations).
fn is_default_ordered(id: TypeId) -> bool {
    const ORDERED: &[TypeId] = &[
        TypeId::of::<i8>(),
        TypeId::of::<i16>(),
        TypeId::of::<i32>(),
        TypeId::of::<i64>(),
        TypeId::of::<u8>(),
        TypeId::of::<u16>(),
        TypeId::of::<u32>(),
        TypeId::of::<u64>(),
        TypeId::of::<isize>(),
        TypeId::of::<usize>(),
        TypeId::of::<f32>(),
        TypeId::of::<f64>(),
        TypeId::of::<bool>(),
        TypeId::of::<char>(),
        TypeId::of::<String>(),
        TypeId::of::<crate::utilities::Decimal>(),
        TypeId::of::<crate::utilities::DateTime>(),
        TypeId::of::<crate::utilities::DateTimeOffset>(),
        TypeId::of::<crate::animation::SignedDuration>(),
        TypeId::of::<std::time::Duration>(),
    ];
    ORDERED.contains(&id)
}

/// Non-generic default ordering for the built-in `IComparable` types.
#[inline]
#[optimize(speed)]
fn compare_default(id: TypeId, a: &dyn AnyValue, b: &dyn AnyValue) -> Option<std::cmp::Ordering> {
    if id == TypeId::of::<f64>() {
        return Some(float_order(*a.downcast_ref::<f64>()?, *b.downcast_ref::<f64>()?));
    }
    if id == TypeId::of::<i32>() {
        return a.downcast_ref::<i32>()?.partial_cmp(b.downcast_ref::<i32>()?);
    }
    if id == TypeId::of::<i64>() {
        return a.downcast_ref::<i64>()?.partial_cmp(b.downcast_ref::<i64>()?);
    }
    if id == TypeId::of::<String>() {
        return a.downcast_ref::<String>()?.partial_cmp(b.downcast_ref::<String>()?);
    }
    if id == TypeId::of::<bool>() {
        return a.downcast_ref::<bool>()?.partial_cmp(b.downcast_ref::<bool>()?);
    }
    if id == TypeId::of::<f32>() {
        return Some(float_order(f64::from(*a.downcast_ref::<f32>()?), f64::from(*b.downcast_ref::<f32>()?)));
    }
    macro_rules! cmp_of {
        ($($ty:ty),* $(,)?) => {
            $(if id == TypeId::of::<$ty>() {
                return a.downcast_ref::<$ty>()?.partial_cmp(b.downcast_ref::<$ty>()?);
            })*
        };
    }
    cmp_of!(
        i8, i16, u8, u16, u32, u64, isize, usize, char,
        crate::utilities::Decimal, crate::utilities::DateTime, crate::utilities::DateTimeOffset,
        crate::animation::SignedDuration, std::time::Duration,
    );
    None
}

/// The character of a 16-bit code.
// Deviation (DEVIATIONS.md, Bindings): a code of the surrogate range, which the managed
// original holds as a character, is no character here.
fn character_of_code(code: u32) -> Option<char> {
    if code > 0xFFFF {
        return None;
    }
    char::from_u32(code)
}

/// Whether the text form of a value of the type depends on the culture: the numbers and
/// the dates.
fn is_formatted_with_culture(id: TypeId) -> bool {
    macro_rules! any_of {
        ($($type_:ty),*) => { $(id == TypeId::of::<$type_>())||* };
    }
    any_of!(
        i8, i16, i32, i64, u8, u16, u32, u64, isize, usize, f32, f64,
        crate::utilities::Decimal, crate::utilities::DateTime, crate::utilities::DateTimeOffset
    )
}

/// How the text of a number of a type is read.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NumberKind {
    /// `NumberStyles.Integer`: a sign and digits.
    Integer,
    /// `NumberStyles.Float | NumberStyles.AllowThousands` (the floating point types) and
    /// `NumberStyles.Number` (the decimal): a sign, group separators and a decimal separator.
    Fraction,
}

fn number_kind(id: TypeId) -> Option<NumberKind> {
    macro_rules! any_of {
        ($($type_:ty),*) => { $(id == TypeId::of::<$type_>())||* };
    }
    if any_of!(i8, i16, i32, i64, u8, u16, u32, u64, isize, usize) {
        Some(NumberKind::Integer)
    } else if any_of!(f32, f64, crate::utilities::Decimal) {
        Some(NumberKind::Fraction)
    } else {
        None
    }
}

/// The text of a number written with the symbols of `info`, rewritten with the symbols of
/// the invariant culture; `None` when the text holds an invariant symbol that means
/// something else in the culture (a `.` that is neither its decimal separator nor its group
/// separator), which the culture does not read as a number.
fn number_text_to_invariant(text: &str, kind: NumberKind, info: &crate::utilities::NumberFormatInfo) -> Option<String> {
    let mut text = text.trim().to_string();
    let decimal = info.number_decimal_separator();
    let group = info.number_group_separator();
    let negative = info.negative_sign();
    let positive = info.positive_sign();

    if kind == NumberKind::Fraction {
        if decimal != "." && group != "." && text.contains('.') {
            return None;
        }
        if !group.is_empty() && group != decimal {
            text = text.replace(group, "");
        }
        if decimal != "." && !decimal.is_empty() {
            text = text.replace(decimal, ".");
        }
    }
    if negative != "-" && !negative.is_empty() {
        if text.contains('-') {
            return None;
        }
        text = text.replace(negative, "-");
    }
    if positive != "+" && !positive.is_empty() {
        text = text.replace(positive, "+");
    }
    Some(text)
}

/// Whether `id` is `BoxedValue` or `Option<BoxedValue>`: an untyped value boxed once more, whose
/// contents are its value.
#[inline]
fn is_untyped_wrapper(id: TypeId) -> bool {
    id == TypeId::of::<BoxedValue>() || id == TypeId::of::<Option<BoxedValue>>()
}

/// The name of the runtime library type a primitive mirrors.
/// Whether `id` is a primitive value (a number, a boolean, a character or a string): such a value
/// is never a reference handle, view or nullable reference, so a binding source of one needs no
/// lookup of the reference tables.
pub(crate) fn is_primitive_value(id: TypeId) -> bool {
    primitive_full_name(id).is_some()
}

fn primitive_full_name(id: TypeId) -> Option<&'static str> {
    macro_rules! names {
        ($($type_:ty => $name:literal),* $(,)?) => {
            $(if id == TypeId::of::<$type_>() { return Some($name); })*
        };
    }
    names!(
        bool => "System.Boolean", i8 => "System.SByte", u8 => "System.Byte", i16 => "System.Int16",
        u16 => "System.UInt16", i32 => "System.Int32", u32 => "System.UInt32", i64 => "System.Int64",
        u64 => "System.UInt64", isize => "System.IntPtr", usize => "System.UIntPtr", f32 => "System.Single",
        f64 => "System.Double", char => "System.Char", String => "System.String", &'static str => "System.String",
    );
    None
}

fn parse_bool(s: &str) -> Option<bool> {
    let s = s.trim();
    if s.eq_ignore_ascii_case("true") {
        Some(true)
    } else if s.eq_ignore_ascii_case("false") {
        Some(false)
    } else {
        None
    }
}

#[optimize(size)]
fn register_defaults() {
    macro_rules! nullable_primitives {
        ($($ty:ty),* $(,)?) => {
            $( ValueTypes::register_nullable::<$ty>(); )*
        };
    }
    // Conversions, parsing, display, and ordering for scalars, booleans, characters,
    // `Decimal`, dates, and durations are handled centrally by `Conversion::Scalar`,
    // `Conversion::ParseScalar`, `display_default`, and `compare_default`.
    nullable_primitives!(i8, i16, i32, i64, u8, u16, u32, u64, isize, usize, f32, f64, char, bool, String);

    ValueTypes::register_conversion::<&'static str, String>(|s| Some((*s).to_string()));
    ValueTypes::register_conversion::<&'static str, Option<String>>(|s| Some(Some((*s).to_string())));

    ValueTypes::register_object::<FerroObject>();
    ValueTypes::register_object::<StyledElement>();
    ValueTypes::register_upcast::<StyledElement, FerroObject>();
    // Every class registers its handle type when it is initialised (see
    // `ObjectType::register_class`). The base classes that are used as
    // property types are also registered here, so that a null can be
    // converted to their nullable handle on a thread where the class was
    // not initialised yet. Conversions from a derived handle to a base
    // handle go through the root handle.
    ValueTypes::register_object::<crate::animation::Animatable>();
    ValueTypes::register_object::<crate::Visual>();
    ValueTypes::register_object::<crate::layout::Layoutable>();
    ValueTypes::register_object::<crate::interactivity::Interactive>();
    ValueTypes::register_object::<crate::input::InputElement>();
    ValueTypes::register_object::<crate::media::Brush>();
    ValueTypes::register_object::<crate::media::SolidColorBrush>();
    ValueTypes::register_object::<crate::media::GradientBrush>();
    ValueTypes::register_object::<crate::media::Transform>();
    ValueTypes::register_object::<crate::media::Geometry>();

    ValueTypes::register_display::<crate::metadata::MarkupDelegate>();
    ValueTypes::register_nullable::<crate::metadata::MarkupDelegate>();
    ValueTypes::register_nullable::<Rc<dyn crate::input::ICommand>>();
    ValueTypes::register_nullable::<crate::data::core::plugins::ObservableValue>();

    crate::markup_types::register_decimal_value_type();

    // A `Duration` is the other Rust form of `System.TimeSpan` (C5 of #423, decision O2 of
    // docs/idiomatic-rust-signatures.md): a non-negative time span is a duration, a negative
    // one is refused (never clamped), and a duration is a time span, saturating at the
    // largest one. Its text and its order are the ones of the time span (handled by
    // `display_default` and `compare_default`).
    ValueTypes::register_nullable::<std::time::Duration>();
    ValueTypes::register_try_cast::<crate::animation::SignedDuration, std::time::Duration>(|span| {
        std::time::Duration::try_from(*span).map_err(|error| error.to_string())
    });
    ValueTypes::register_cast::<std::time::Duration, crate::animation::SignedDuration>(|duration| {
        crate::animation::SignedDuration::from(*duration)
    });
    // Text converts to a duration as it converts to a time span, and a negative one does not
    // convert.
    fn parse_duration(text: &str) -> Option<std::time::Duration> {
        crate::animation::SignedDuration::parse(text).ok()?.to_duration()
    }
    ValueTypes::register_parse::<std::time::Duration>(parse_duration);
    ValueTypes::register_conversion::<String, Option<std::time::Duration>>(|text| parse_duration(text).map(Some));

    // `UriRef` and `url::Url` are the other Rust forms of `System.Uri` (C5 of #423, section 3.5
    // of docs/idiomatic-rust-signatures.md). A `Uri` is the reference of the same text, and an
    // absolute `Uri` or `UriRef` the URL of its text; a relative reference is not a URL, and a
    // text the URL parser rejects is neither: the casts refuse them with their error. A
    // reference and a URL are the `Uri` of the same text. Their text is the one of their
    // `Display`, and text converts to them with the rule of markup (`UriRef::parse`).
    fn uri_is_relative(uri: &dyn fmt::Display) -> String {
        format!("The URI {uri} is relative and cannot be converted to a Url.")
    }
    fn uri_is_not_a_url(uri: &dyn fmt::Display, error: ::url::ParseError) -> String {
        format!("The URI {uri} is not a valid Url: {error}.")
    }
    ValueTypes::register_nullable::<crate::utilities::UriRef>();
    ValueTypes::register_nullable::<::url::Url>();
    ValueTypes::register_display::<crate::utilities::UriRef>();
    ValueTypes::register_display::<::url::Url>();
    ValueTypes::register_try_cast::<crate::utilities::Uri, crate::utilities::UriRef>(|uri| {
        crate::utilities::UriRef::try_from(uri).map_err(|error| uri_is_not_a_url(uri, error))
    });
    ValueTypes::register_try_cast::<crate::utilities::Uri, ::url::Url>(|uri| match ::url::Url::try_from(uri) {
        Ok(url) => Ok(url),
        Err(crate::utilities::UriToUrlError::Relative) => Err(uri_is_relative(uri)),
        Err(crate::utilities::UriToUrlError::Invalid(error)) => Err(uri_is_not_a_url(uri, error)),
    });
    ValueTypes::register_try_cast::<crate::utilities::UriRef, ::url::Url>(|reference| {
        reference.as_url().cloned().ok_or_else(|| uri_is_relative(reference))
    });
    ValueTypes::register_cast::<crate::utilities::UriRef, crate::utilities::Uri>(|reference| {
        crate::utilities::Uri::from(reference)
    });
    ValueTypes::register_cast::<::url::Url, crate::utilities::Uri>(|url| crate::utilities::Uri::from(url.clone()));
    ValueTypes::register_cast::<::url::Url, crate::utilities::UriRef>(|url| crate::utilities::UriRef::Absolute(url.clone()));
    fn parse_uri_ref(text: &str) -> Option<crate::utilities::UriRef> {
        crate::utilities::UriRef::parse(text).ok()
    }
    fn parse_url(text: &str) -> Option<::url::Url> {
        parse_uri_ref(text)?.as_url().cloned()
    }
    ValueTypes::register_parse::<crate::utilities::UriRef>(parse_uri_ref);
    ValueTypes::register_parse::<::url::Url>(parse_url);
    ValueTypes::register_conversion::<String, Option<crate::utilities::UriRef>>(|text| parse_uri_ref(text).map(Some));
    ValueTypes::register_conversion::<String, Option<::url::Url>>(|text| parse_url(text).map(Some));

    // A `Locale` is the other Rust form of `System.Globalization.CultureInfo` (C5 of #423,
    // docs/idiomatic-rust-signatures.md section 3.4): the identity of a culture. A locale is
    // the culture made from it; a culture is a locale unless its name is not a BCP-47
    // language tag (`es-ES_tradnl`, `x-custom`, a culture made from a name in code), which
    // the cast refuses with its error. Text converts to a locale as it converts to a culture
    // in markup (an IETF language tag parsed into a locale, the empty text the invariant
    // culture, the unknown locale `und`), and the text of a locale is its tag.
    ValueTypes::register_display::<Locale>();
    ValueTypes::register_nullable::<Locale>();
    ValueTypes::register_cast::<Locale, CultureInfo>(|locale: &Locale| CultureInfo::from(locale));
    ValueTypes::register_try_cast::<CultureInfo, Locale>(|culture| {
        Locale::try_from(culture).map_err(|error| {
            format!("The culture name '{}' is not a BCP-47 language tag and cannot be converted to a Locale: {error}.", culture.name())
        })
    });
    fn parse_locale(text: &str) -> Option<Locale> {
        crate::data::CultureInfoIetfLanguageTagConverter::convert_to_locale(text).ok()
    }
    ValueTypes::register_parse::<Locale>(parse_locale);
    ValueTypes::register_conversion::<String, Option<Locale>>(|text| parse_locale(text).map(Some));
}

impl ValueTypes {
    /// Registers a conversion that needs the shared box itself (for reference
    /// types, whose box is the object).
    /// Registers an assignability cast that needs the shared box itself: the
    /// counterpart of [`register_cast`](Self::register_cast) for reference
    /// types, whose box is the object (for example the cast of a reference
    /// object to the handle of a contract it implements). A cast is also a
    /// conversion.
    #[optimize(size)]
    pub fn register_boxed_cast<TFrom: 'static, TTo: PropertyValue>(cast: impl Fn(&BoxedValue) -> Option<TTo> + 'static) {
        let cast: BoxedClosure = Rc::new(move |v: &BoxedValue| cast(v).map(|v| Rc::new(v) as BoxedValue));
        insert_cast((TypeId::of::<TFrom>(), TypeId::of::<TTo>()), ErasedConversion::BoxedClosure(cast));
    }

    #[optimize(size)]
    pub fn register_boxed_conversion<TFrom: 'static, TTo: PropertyValue>(
        convert: impl Fn(&BoxedValue) -> Option<TTo> + 'static,
    ) {
        insert_conversion(
            (TypeId::of::<TFrom>(), TypeId::of::<TTo>()),
            ErasedConversion::BoxedClosure(Rc::new(move |v: &BoxedValue| convert(v).map(|v| Rc::new(v) as BoxedValue))),
        );
    }
}

#[cfg(test)]
#[path = "value_type_nullable_operation_tests.rs"]
mod nullable_operation_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata::{MarkupDelegate, MarkupType, MarkupTyped};
    use crate::{ferro_markup_enum, ferro_markup_type};

    trait IShape {
        fn sides(&self) -> i32;
    }

    impl PartialEq for dyn IShape {
        fn eq(&self, other: &Self) -> bool {
            std::ptr::addr_eq(self as *const Self, other as *const Self)
        }
    }

    struct ShapeBase {
        sides: i32,
    }

    impl PartialEq for ShapeBase {
        fn eq(&self, other: &Self) -> bool {
            std::ptr::eq(self, other)
        }
    }

    impl IShape for ShapeBase {
        fn sides(&self) -> i32 {
            self.sides
        }
    }

    struct Square {
        base: Rc<ShapeBase>,
    }

    impl PartialEq for Square {
        fn eq(&self, other: &Self) -> bool {
            std::ptr::eq(self, other)
        }
    }

    struct Circle {
        base: Rc<ShapeBase>,
    }

    impl PartialEq for Circle {
        fn eq(&self, other: &Self) -> bool {
            std::ptr::eq(self, other)
        }
    }

    struct Unrelated;

    impl PartialEq for Unrelated {
        fn eq(&self, other: &Self) -> bool {
            std::ptr::eq(self, other)
        }
    }

    fn register_shapes() {
        ValueTypes::register_reference::<ShapeBase>();
        ValueTypes::register_reference::<Square>();
        ValueTypes::register_reference::<Circle>();
        ValueTypes::register_reference::<Unrelated>();
        ValueTypes::register_nullable::<Rc<dyn IShape>>();
        // Registered for the object form, with the box.
        ValueTypes::register_boxed_cast::<Square, Rc<ShapeBase>>(|object| {
            let any: Rc<dyn std::any::Any> = object.clone();
            any.downcast::<Square>().ok().map(|square| square.base.clone())
        });
        ValueTypes::register_cast::<Square, Rc<dyn IShape>>(|square| square.base.clone() as Rc<dyn IShape>);
        // Registered for the handle form.
        ValueTypes::register_cast::<Rc<Circle>, Rc<ShapeBase>>(|circle| circle.base.clone());
        ValueTypes::register_cast::<Rc<Circle>, Rc<dyn IShape>>(|circle| circle.base.clone() as Rc<dyn IShape>);
    }

    fn sides_of(value: &BoxedValue) -> i32 {
        if let Some(base) = value.downcast_ref::<ShapeBase>() {
            return base.sides;
        }
        if let Some(base) = value.downcast_ref::<Rc<ShapeBase>>() {
            return base.sides;
        }
        if let Some(Some(base)) = value.downcast_ref::<Option<Rc<ShapeBase>>>() {
            return base.sides;
        }
        if let Some(shape) = value.downcast_ref::<Rc<dyn IShape>>() {
            return shape.sides();
        }
        if let Some(Some(shape)) = value.downcast_ref::<Option<Rc<dyn IShape>>>() {
            return shape.sides();
        }
        panic!("unexpected type {}", (**value).type_name());
    }

    /// What is asked of nearly every value a binding or a template passes on, against the same with a question for each type.
    #[test]
    fn what_most_values_are_is_said_by_their_type_alone() {
        use crate::ferro_property::PLACES_ASKED;
        let asked = |run: &dyn Fn()| {
            let before = PLACES_ASKED.get();
            run();
            PLACES_ASKED.get() - before
        };
        let object = crate::styling::test_support::Class1::new();
        let root: Ref<FerroObject> = object.clone().upcast();
        let inner: BoxedValue = Rc::new(5.0f64);
        let plain: [BoxedValue; 5] = [Rc::new(5i32), Rc::new(5.0f64), Rc::new(true), Rc::new("text".to_string()), Rc::new(Some(5i32))];
        for value in &plain {
            assert_eq!(asked(&|| assert!(ValueTypes::as_object(&**value).is_none())), 0, "{value:?}");
        }
        for value in &plain[..4] {
            assert_eq!(asked(&|| assert!(Rc::ptr_eq(&ValueTypes::unwrapped(value.clone()).unwrap(), value))), 0, "{value:?}");
        }
        // An object in the form of all objects and in that of its class. One that may be none is not looked into.
        let objects: [BoxedValue; 2] = [Rc::new(root.clone()), Rc::new(object.clone())];
        for value in [Rc::new(Some(root.clone())) as BoxedValue, Rc::new(Some(object.clone()))] {
            assert!(ValueTypes::as_object(&*value).is_none(), "{value:?}");
        }
        for value in &objects {
            assert!(ValueTypes::as_object(&**value).is_some_and(|found| found == root), "{value:?}");
        }
        assert_eq!(asked(&|| assert!(ValueTypes::as_object(&*objects[0]).is_some())), 0);
        let none: BoxedValue = Rc::new(None::<Ref<FerroObject>>);
        assert!(ValueTypes::as_object(&*none).is_none());
        // What a value for any holds, however often it is in one.
        let held: BoxedValue = Rc::new(Some(inner.clone()));
        assert!(Rc::ptr_eq(&ValueTypes::unwrapped(held).unwrap(), &inner));
        assert!(ValueTypes::unwrapped(Rc::new(None::<BoxedValue>)).is_none());
        assert!(Rc::ptr_eq(&ValueTypes::unwrapped(Rc::new(inner.clone())).unwrap(), &inner));
    }

    #[test]
    fn registered_casts_of_reference_types_apply_to_every_form() {
        register_shapes();
        let square = Rc::new(Square { base: Rc::new(ShapeBase { sides: 4 }) });
        let circle = Rc::new(Circle { base: Rc::new(ShapeBase { sides: 0 }) });
        let targets = [
            ValueType::of::<Rc<ShapeBase>>(),
            ValueType::of::<Option<Rc<ShapeBase>>>(),
            ValueType::of::<ShapeBase>(),
            ValueType::of::<Rc<dyn IShape>>(),
            ValueType::of::<Option<Rc<dyn IShape>>>(),
        ];
        let sources: [(BoxedValue, ValueType, i32); 6] = [
            (square.clone(), ValueType::of::<Square>(), 4),
            (Rc::new(square.clone()), ValueType::of::<Rc<Square>>(), 4),
            (Rc::new(Some(square.clone())), ValueType::of::<Option<Rc<Square>>>(), 4),
            (circle.clone(), ValueType::of::<Circle>(), 0),
            (Rc::new(circle.clone()), ValueType::of::<Rc<Circle>>(), 0),
            (Rc::new(Some(circle.clone())), ValueType::of::<Option<Rc<Circle>>>(), 0),
        ];
        for (value, type_, sides) in &sources {
            for target in targets {
                // A nullable handle is assignable to what takes null only.
                let from_nullable = type_.name().contains("Option<");
                if from_nullable && !target.name().contains("Option<") {
                    assert!(!ValueTypes::is_assignable(*type_, target), "{type_} -> {target}");
                    assert!(ValueTypes::try_cast(value, target).is_none(), "{type_} -> {target}");
                    continue;
                }
                assert!(ValueTypes::is_assignable(*type_, target), "{type_} -> {target}");
                let cast = ValueTypes::try_cast(value, target).unwrap_or_else(|| panic!("{type_} -> {target}"));
                assert_eq!(ValueType::of_value(&*cast), target, "{type_} -> {target}");
                assert_eq!(sides_of(&cast), *sides, "{type_} -> {target}");
            }
        }
        // The cast keeps the identity of the base object.
        let cast = ValueTypes::try_cast(&(square.clone() as BoxedValue), ValueType::of::<Rc<ShapeBase>>()).unwrap();
        assert!(Rc::ptr_eq(cast.downcast_ref::<Rc<ShapeBase>>().unwrap(), &square.base));
        // A null nullable handle stays null.
        let null: BoxedValue = Rc::new(Option::<Rc<Square>>::None);
        let cast = ValueTypes::try_cast(&null, ValueType::of::<Option<Rc<ShapeBase>>>()).unwrap();
        assert_eq!(cast.downcast_ref::<Option<Rc<ShapeBase>>>().map(Option::is_none), Some(true));
    }

    #[test]
    fn reference_casts_make_nothing_else_assignable() {
        register_shapes();
        let base = Rc::new(ShapeBase { sides: 3 });
        let unrelated = Rc::new(Unrelated);
        // Not the reverse direction, not unrelated types.
        for target in [ValueType::of::<Rc<Square>>(), ValueType::of::<Square>(), ValueType::of::<Option<Rc<Square>>>()] {
            assert!(!ValueTypes::is_assignable(ValueType::of::<ShapeBase>(), target), "{target}");
            assert!(!ValueTypes::is_assignable(ValueType::of::<Rc<ShapeBase>>(), target), "{target}");
            assert!(ValueTypes::try_cast(&(base.clone() as BoxedValue), target).is_none(), "{target}");
            assert!(ValueTypes::try_cast(&(Rc::new(base.clone()) as BoxedValue), target).is_none(), "{target}");
        }
        for target in [ValueType::of::<Rc<ShapeBase>>(), ValueType::of::<Rc<dyn IShape>>(), ValueType::of::<Circle>()] {
            assert!(!ValueTypes::is_assignable(ValueType::of::<Unrelated>(), target), "{target}");
            assert!(!ValueTypes::is_assignable(ValueType::of::<Rc<Unrelated>>(), target), "{target}");
            assert!(ValueTypes::try_cast(&(unrelated.clone() as BoxedValue), target).is_none(), "{target}");
        }
        assert!(!ValueTypes::is_assignable(ValueType::of::<Square>(), ValueType::of::<Rc<Circle>>()));
        // Conversions are still not assignability.
        assert!(!ValueTypes::is_assignable(ValueType::of::<i32>(), ValueType::of::<f64>()));
        assert!(!ValueTypes::is_assignable(ValueType::of::<String>(), ValueType::of::<i32>()));
        assert!(!ValueTypes::is_assignable(ValueType::of::<Square>(), ValueType::of::<String>()));
        assert!(ValueTypes::try_cast(&(Rc::new(1i32) as BoxedValue), ValueType::of::<f64>()).is_none());
        assert!(ValueTypes::try_cast(&(Rc::new("1".to_string()) as BoxedValue), ValueType::of::<i32>()).is_none());
        // The forms of one type remain assignable to each other.
        assert!(ValueTypes::is_assignable(ValueType::of::<Square>(), ValueType::of::<Rc<Square>>()));
        assert!(ValueTypes::is_assignable(ValueType::of::<Rc<Square>>(), ValueType::of::<Square>()));
    }

    #[test]
    fn reference_object_is_the_object_form_of_a_handle() {
        register_shapes();
        let base = Rc::new(ShapeBase { sides: 3 });
        let handle: BoxedValue = Rc::new(base.clone());
        let object = ValueTypes::reference_object(&handle).expect("the object form");
        assert!(std::ptr::eq(object.downcast_ref::<ShapeBase>().unwrap(), &*base));
        assert!(ValueTypes::reference_object(&object).is_none());
        assert!(ValueTypes::reference_object(&(Rc::new(1i32) as BoxedValue)).is_none());
    }

    pub struct NamedVm;

    impl PartialEq for NamedVm {
        fn eq(&self, other: &Self) -> bool {
            std::ptr::eq(self, other)
        }
    }

    ferro_markup_type!(class NamedVm as "Outer+NamedVm" {
        namespace: "Tests.Display",
        handles: [NamedVm, Rc<NamedVm>, Option<Rc<NamedVm>>],
    });

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct NamedSize(i32);

    ferro_markup_type!(struct NamedSize { namespace: "Tests.Display", handles: [NamedSize] });

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub enum NamedMode {
        First,
        Second,
    }

    ferro_markup_enum!(NamedMode { First, Second }, { namespace: "Tests.Display" });

    struct Unknown;

    impl PartialEq for Unknown {
        fn eq(&self, _: &Self) -> bool {
            true
        }
    }

    /// Registers the types of these tests, and the namespaces of the crate first: the full
    /// name of a class of the crate (`FerroUI.StyledElement`, `StyledElement` before they are
    /// known) is read for the expected value and again by the code under test, and a test of
    /// another thread may register them between the two.
    fn register_named() {
        crate::register_types();
        MarkupType::register_all(&[
            <NamedVm as MarkupTyped>::MARKUP,
            <NamedSize as MarkupTyped>::MARKUP,
            <NamedMode as MarkupTyped>::MARKUP,
        ]);
    }

    bitflags::bitflags! {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub struct NamedFlags: u32 {
            const ONE = 1;
            const TWO = 2;
        }
    }

    ferro_markup_enum!(flags NamedFlags { One = NamedFlags::ONE, Two = NamedFlags::TWO }, { namespace: "Tests.Display" });

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub enum TableMode {
        Low = 2,
        High = 5,
    }

    ferro_markup_enum!(TableMode { Low, High }, { namespace: "Tests.Display" });

    /// A value that stands for another one, as a member of an enumeration and a resource of another language do, and counts how often it is asked
    /// for it.
    struct StandsFor(BoxedValue, std::cell::Cell<u32>);

    impl AnyValue for StandsFor {
        fn any_value_held(&self) -> Option<&dyn std::any::Any> {
            self.1.set(self.1.get() + 1);
            Some(self.0.as_any())
        }

        fn any_value_eq(&self, other: &dyn AnyValue) -> bool {
            self.0.value_eq(other)
        }

        fn any_value_type_name(&self) -> &'static str {
            "stands for"
        }
    }

    trait IHasObject {
        fn object(&self) -> Option<Ref<FerroObject>>;
    }

    impl PartialEq for dyn IHasObject {
        fn eq(&self, other: &Self) -> bool {
            std::ptr::addr_eq(self as *const Self, other as *const Self)
        }
    }

    struct HasObject(Option<Ref<FerroObject>>);

    impl IHasObject for HasObject {
        fn object(&self) -> Option<Ref<FerroObject>> {
            self.0.clone()
        }
    }

    /// Whatever the type of a value is, and whether the value is there itself or another one stands for it: the object is the same one, and so are
    /// the types whose members it has.
    #[test]
    fn the_object_of_a_value_is_found_through_whatever_stands_for_it() {
        register_named();
        ValueTypes::register_object::<StyledElement>();
        ValueTypes::register_element_ref::<StyledElement>();
        ValueTypes::register_interface_object::<Rc<dyn IHasObject>>(|handle| handle.object());
        ValueTypes::register_nullable_enum::<NamedMode>();
        let element = StyledElement::new();
        let object = FerroObject::to_ref(&element);
        let gone = crate::ElementRef::of(&StyledElement::new());
        let member = <NamedMode as MarkupTyped>::MARKUP.enum_from_value(1).expect("the member");
        assert_eq!(member.downcast_ref::<NamedMode>(), Some(&NamedMode::Second));
        let nullable_member =
            ValueTypes::try_convert(Some(&member), ValueType::of::<Option<NamedMode>>()).flatten().expect("the nullable member");
        let with_object = |value: BoxedValue| (value, true);
        let without = |value: BoxedValue| (value, false);
        let values = [
            with_object(Rc::new(object.clone())),
            with_object(Rc::new(element.clone())),
            with_object(Rc::new(crate::ElementRef::of(&element))),
            with_object(Rc::new(Rc::new(HasObject(Some(object.clone()))) as Rc<dyn IHasObject>)),
            // The nullable form of a handle is in no table: it is unwrapped before.
            without(Rc::new(Some(element.clone()))),
            without(Rc::new(None::<Ref<StyledElement>>)),
            without(Rc::new(gone)),
            without(Rc::new(Rc::new(HasObject(None)) as Rc<dyn IHasObject>)),
            without(member),
            without(nullable_member),
            without(Rc::new(NamedSize(3))),
            without(Rc::new(Rc::new(NamedVm))),
            without(Rc::new(5i32)),
            without(Rc::new("text".to_string())),
        ];
        for (value, is_object) in values {
            let type_ = ValueType::of_value(&*value);
            assert_eq!(ValueTypes::as_object(&*value), is_object.then(|| object.clone()), "{type_}");
            let stands: BoxedValue = Rc::new(StandsFor(value.clone(), std::cell::Cell::new(0)));
            assert_eq!(ValueType::of_value(&*stands), type_);
            assert_eq!(ValueTypes::as_object(&*stands), ValueTypes::as_object(&*value), "{type_}");
            // One that stands for one that stands for it.
            let twice: BoxedValue = Rc::new(StandsFor(stands.clone(), std::cell::Cell::new(0)));
            assert_eq!(ValueTypes::as_object(&*twice), ValueTypes::as_object(&*value), "{type_}");
            let types = |value: &BoxedValue| {
                crate::metadata::markup_types_of(&**value).into_iter().map(std::ptr::from_ref).collect::<Vec<_>>()
            };
            assert_eq!(types(&stands), types(&value), "{type_}");
            assert_eq!(types(&value).is_empty(), !is_object && crate::metadata::MarkupType::find_by_handle(value.value_type_id()).is_none(), "{type_}");
            // The same object is one whatever holds it; any other value is itself alone.
            assert_eq!(ValueTypes::reference_equals(&value, &(Rc::new(object.clone()) as BoxedValue)), is_object, "{type_}");
            assert_eq!(ValueTypes::reference_equals(&stands, &(Rc::new(object.clone()) as BoxedValue)), is_object, "{type_}");
        }
    }

    /// To ask a value for its type may be a call into another language, and is two calls through its table: once is enough for its object, and once
    /// for its object and the types of its members.
    #[test]
    fn a_value_is_asked_for_its_type_once() {
        register_named();
        // The function that is given the type asks again to compare, where such checks are on.
        let compared = u32::from(cfg!(debug_assertions));
        for value in [Rc::new(NamedSize(3)) as BoxedValue, Rc::new(5i32), Rc::new(Rc::new(NamedVm))] {
            let stands = StandsFor(value, std::cell::Cell::new(0));
            assert_eq!(ValueTypes::as_object(&stands), None);
            assert_eq!(stands.1.replace(0), 1 + compared, "for its object");
            crate::metadata::markup_types_of(&stands);
            assert_eq!(stands.1.replace(0), 1 + compared, "for the types of its members");
        }
    }

    /// The nullable form of an enumeration registered with its tables: a member wraps into a box
    /// of a static value of the nullable form, a null is one too, and a nullable member (whichever
    /// box holds it) unwraps to the member; the values are the same as boxes of their own.
    #[test]
    fn the_nullable_form_of_an_enumeration_converts_through_its_tables() {
        register_named();
        MarkupType::register_all(&[<TableMode as MarkupTyped>::MARKUP]);
        ValueTypes::register_nullable_enum::<TableMode>();
        let nullable = ValueType::of::<Option<TableMode>>();
        assert_eq!(ValueTypes::nullable_inner(nullable), Some(ValueType::of::<TableMode>()));
        assert!(ValueTypes::accepts_null(nullable));

        let high: BoxedValue = Rc::new(TableMode::High);
        let wrapped = ValueTypes::try_convert(Some(&high), nullable).flatten().expect("the nullable member");
        assert_eq!(wrapped.downcast_ref::<Option<TableMode>>(), Some(&Some(TableMode::High)));
        assert_eq!(wrapped.type_name(), std::any::type_name::<Option<TableMode>>());
        let own: BoxedValue = Rc::new(Some(TableMode::High));
        assert!(wrapped.value_eq(&*own));
        assert!(own.value_eq(&*wrapped));
        assert!(!wrapped.value_eq(&*(Rc::new(Some(TableMode::Low)) as BoxedValue)));
        assert!(!wrapped.value_eq(&*(Rc::new(None::<TableMode>) as BoxedValue)));

        let null = ValueTypes::null_value(nullable).expect("the null");
        assert_eq!(null.downcast_ref::<Option<TableMode>>(), Some(&None));
        assert!(null.value_eq(&*(Rc::new(None::<TableMode>) as BoxedValue)));

        let low = ValueTypes::normalize(Rc::new(Some(TableMode::Low))).expect("the member");
        assert_eq!(low.downcast_ref::<TableMode>(), Some(&TableMode::Low));
        let high = ValueTypes::normalize(wrapped).expect("the member");
        assert_eq!(high.downcast_ref::<TableMode>(), Some(&TableMode::High));
        assert!(ValueTypes::normalize(null).is_none());
        assert!(ValueTypes::normalize(Rc::new(None::<TableMode>)).is_none());
    }

    /// `TypeUtilities.TryConvert`: a value of an enumeration converts to a numeric type, and
    /// a value that converts to the underlying type of an enumeration converts to it.
    #[test]
    fn enumerations_convert_to_numbers_and_numbers_to_enumerations() {
        register_named();
        MarkupType::register_all(&[<NamedFlags as MarkupTyped>::MARKUP]);
        ValueTypes::register_nullable::<NamedMode>();
        let convert = |value: BoxedValue, target: ValueType| ValueTypes::try_convert(Some(&value), target).flatten();

        let number = convert(Rc::new(NamedMode::Second), ValueType::of::<i32>()).expect("a number");
        assert_eq!(number.downcast_ref::<i32>(), Some(&1));
        let number = convert(Rc::new(NamedMode::Second), ValueType::of::<f64>()).expect("a number");
        assert_eq!(number.downcast_ref::<f64>(), Some(&1.0));
        let number = convert(Rc::new(NamedFlags::ONE | NamedFlags::TWO), ValueType::of::<i32>()).expect("a number");
        assert_eq!(number.downcast_ref::<i32>(), Some(&3));
        // The nullable form of an enumeration converts as its contents.
        let number = convert(Rc::new(Some(NamedMode::Second)), ValueType::of::<i32>()).expect("a number");
        assert_eq!(number.downcast_ref::<i32>(), Some(&1));

        let mode = convert(Rc::new(1i32), ValueType::of::<NamedMode>()).expect("a member");
        assert_eq!(mode.downcast_ref::<NamedMode>(), Some(&NamedMode::Second));
        let mode = convert(Rc::new(0i32), ValueType::of::<Option<NamedMode>>()).expect("a member");
        assert_eq!(mode.downcast_ref::<Option<NamedMode>>(), Some(&Some(NamedMode::First)));
        let mode = convert(Rc::new(String::from("1")), ValueType::of::<NamedMode>()).expect("a member");
        assert_eq!(mode.downcast_ref::<NamedMode>(), Some(&NamedMode::Second));
        let flags = convert(Rc::new(3i32), ValueType::of::<NamedFlags>()).expect("flags");
        assert_eq!(flags.downcast_ref::<NamedFlags>(), Some(&(NamedFlags::ONE | NamedFlags::TWO)));

        // A number that is the value of no member is no value of the enumeration.
        assert!(convert(Rc::new(7i32), ValueType::of::<NamedMode>()).is_none());
        // An enumeration does not convert to what is not a number.
        assert!(convert(Rc::new(NamedMode::Second), ValueType::of::<bool>()).is_none());
        // An enumeration does not convert to another one.
        assert!(convert(Rc::new(NamedMode::Second), ValueType::of::<NamedFlags>()).is_none());
    }

    /// `EnumConverter`: text converts to an enumeration that states no conversion of its own by
    /// the names of its members (any case, comma-separated flags) once that is registered for
    /// the enumeration, and by the number of a member always.
    #[test]
    fn text_converts_to_an_enumeration_by_its_member_names() {
        register_named();
        MarkupType::register_all(&[<NamedFlags as MarkupTyped>::MARKUP]);
        ValueTypes::register_nullable::<NamedMode>();
        let convert = |text: &str, target: ValueType| ValueTypes::try_convert(Some(&(Rc::new(text.to_owned()) as BoxedValue)), target).flatten();

        assert!(convert("Second", ValueType::of::<NamedMode>()).is_none(), "names convert only once registered");
        assert!(convert("1", ValueType::of::<NamedMode>()).is_some(), "the number of a member");
        ValueTypes::register_enum_text_conversion::<NamedMode>();
        ValueTypes::register_enum_text_conversion::<NamedFlags>();

        for text in ["Second", "second", " SECOND ", "1"] {
            let mode = convert(text, ValueType::of::<NamedMode>()).unwrap_or_else(|| panic!("{text:?}"));
            assert_eq!(mode.downcast_ref::<NamedMode>(), Some(&NamedMode::Second), "{text:?}");
        }
        let mode = convert("First", ValueType::of::<Option<NamedMode>>()).expect("a member");
        assert_eq!(mode.downcast_ref::<Option<NamedMode>>(), Some(&Some(NamedMode::First)));
        let flags = convert("One, two", ValueType::of::<NamedFlags>()).expect("flags");
        assert_eq!(flags.downcast_ref::<NamedFlags>(), Some(&(NamedFlags::ONE | NamedFlags::TWO)));
        // A name of no member, an empty text and a number of no member are no value.
        for text in ["Third", "", "7", "First,Third"] {
            assert!(convert(text, ValueType::of::<NamedMode>()).is_none(), "{text:?}");
        }
    }

    #[test]
    fn values_without_a_display_form_print_the_full_name_of_their_type() {
        register_named();
        let vm = Rc::new(NamedVm);
        // Both forms of a type with metadata.
        let object: BoxedValue = vm.clone();
        let handle: BoxedValue = Rc::new(vm.clone());
        for value in [&object, &handle] {
            assert_eq!(ValueTypes::to_display_string(Some(value)), "Tests.Display.Outer+NamedVm");
            assert_eq!(ValueTypes::try_to_string(&**value).as_deref(), Some("Tests.Display.Outer+NamedVm"));
        }
        let size: BoxedValue = Rc::new(NamedSize(1));
        assert_eq!(ValueTypes::to_display_string(Some(&size)), "Tests.Display.NamedSize");
        // A value of an enumeration prints its member.
        let mode: BoxedValue = Rc::new(NamedMode::Second);
        assert_eq!(ValueTypes::to_display_string(Some(&mode)), "Second");

        // An object of the class hierarchy: its run-time class, whatever the handle type.
        let element = crate::StyledElement::new();
        let as_element: BoxedValue = Rc::new(element.clone());
        let as_object: BoxedValue = Rc::new(crate::FerroObject::to_ref(&element));
        let expected = crate::StyledElement::TYPE.full_name();
        assert_eq!(ValueTypes::to_display_string(Some(&as_element)), expected);
        assert_eq!(ValueTypes::to_display_string(Some(&as_object)), expected);

        // A registered display form wins; text and null are unchanged.
        assert_eq!(ValueTypes::to_display_string(Some(&(Rc::new(5i32) as BoxedValue))), "5");
        assert_eq!(ValueTypes::to_display_string(Some(&(Rc::new(true) as BoxedValue))), "True");
        assert_eq!(ValueTypes::to_display_string(Some(&(Rc::new("x".to_string()) as BoxedValue))), "x");
        assert_eq!(ValueTypes::to_display_string(None), "(null)");
        let delegate: BoxedValue = Rc::new(MarkupDelegate::new(|_| None));
        assert_eq!(ValueTypes::to_display_string(Some(&delegate)), "System.Delegate");

        // Nothing is known about the type: the Rust type name, and no text form.
        let unknown: BoxedValue = Rc::new(Unknown);
        assert_eq!(ValueTypes::to_display_string(Some(&unknown)), std::any::type_name::<Unknown>());
        assert_eq!(ValueTypes::try_to_string(&*unknown), None);
        assert!(ValueTypes::try_convert(Some(&unknown), ValueType::of::<String>()).is_none());
        // A value with a name converts to text.
        let text = ValueTypes::try_convert(Some(&object), ValueType::of::<String>()).flatten().expect("text");
        assert_eq!(text.downcast_ref::<String>().map(String::as_str), Some("Tests.Display.Outer+NamedVm"));
    }

    #[test]
    fn types_print_their_full_name() {
        register_named();
        let name = |type_: ValueType| ValueTypes::type_full_name(type_);
        assert_eq!(name(ValueType::of::<i32>()), "System.Int32");
        assert_eq!(name(ValueType::of::<String>()), "System.String");
        assert_eq!(name(ValueType::of::<Option<String>>()), "System.String");
        assert_eq!(name(ValueType::of::<bool>()), "System.Boolean");
        assert_eq!(name(ValueType::of::<f64>()), "System.Double");
        assert_eq!(name(ValueType::of::<Option<i32>>()), "System.Nullable`1[System.Int32]");
        assert_eq!(name(ValueType::object()), "System.Object");
        assert_eq!(name(ValueType::of::<BoxedValue>()), "System.Object");
        assert_eq!(name(ValueType::of::<NamedVm>()), "Tests.Display.Outer+NamedVm");
        assert_eq!(name(ValueType::of::<Rc<NamedVm>>()), "Tests.Display.Outer+NamedVm");
        assert_eq!(name(ValueType::of::<Option<Rc<NamedVm>>>()), "Tests.Display.Outer+NamedVm");
        assert_eq!(name(ValueType::of::<NamedSize>()), "Tests.Display.NamedSize");
        assert_eq!(name(ValueType::of::<Option<NamedSize>>()), "System.Nullable`1[Tests.Display.NamedSize]");
        assert_eq!(name(ValueType::of::<Option<NamedMode>>()), "System.Nullable`1[Tests.Display.NamedMode]");
        let element = crate::StyledElement::TYPE.full_name();
        assert_eq!(name(ValueType::of::<Ref<StyledElement>>()), element);
        assert_eq!(name(ValueType::of::<Option<Ref<StyledElement>>>()), element);
        assert_eq!(name(ValueType::of::<Unknown>()), std::any::type_name::<Unknown>());
    }

    // Not upstream tests: the conversions between numbers and text with a culture
    // (`TypeUtilities.TryConvert(to, value, culture)`).
    fn comma_culture() -> CultureInfo {
        let numbers = crate::utilities::NumberFormatInfo::new()
            .with_number_decimal_separator(",")
            .with_number_group_separator(".");
        CultureInfo::get_culture_info("de-DE").with_number_format(numbers)
    }

    #[test]
    fn a_number_becomes_text_as_the_culture_formats_it() {
        let culture = comma_culture();
        let value: BoxedValue = Rc::new(1.5f64);

        let text = ValueTypes::try_convert_with_culture(Some(&value), ValueType::of::<String>(), &culture);
        assert_eq!(text.flatten().and_then(|text| text.downcast_ref::<String>().cloned()).as_deref(), Some("1,5"));

        let nullable: BoxedValue = Rc::new(Some(2.25f64));
        let text = ValueTypes::try_convert_with_culture(Some(&nullable), ValueType::of::<Option<String>>(), &culture);
        let text = text.flatten().and_then(|text| text.downcast_ref::<Option<String>>().cloned()).flatten();
        assert_eq!(text.as_deref(), Some("2,25"));

        // The invariant culture is the conversion without a culture.
        let invariant = CultureInfo::invariant_culture();
        let text = ValueTypes::try_convert_with_culture(Some(&value), ValueType::of::<String>(), &invariant);
        assert_eq!(text.flatten().and_then(|text| text.downcast_ref::<String>().cloned()).as_deref(), Some("1.5"));
    }

    #[test]
    fn text_becomes_a_number_as_the_culture_writes_it() {
        let culture = comma_culture();
        let convert = |text: &str, target: ValueType| {
            let text: BoxedValue = Rc::new(text.to_string());
            ValueTypes::try_convert_with_culture(Some(&text), target, &culture).flatten()
        };

        let number = convert("1.234,5", ValueType::of::<f64>()).expect("a number");
        assert_eq!(number.downcast_ref::<f64>(), Some(&1234.5));
        let number = convert(" 2,5 ", ValueType::of::<Option<f64>>()).expect("a nullable number");
        assert_eq!(number.downcast_ref::<Option<f64>>(), Some(&Some(2.5)));
        // An integer has no separators.
        let number = convert("12", ValueType::of::<i32>()).expect("an integer");
        assert_eq!(number.downcast_ref::<i32>(), Some(&12));
        assert!(convert("1,5", ValueType::of::<i32>()).is_none());
        assert!(convert("x", ValueType::of::<f64>()).is_none());

        // Values that are not numbers or text convert as without a culture.
        let flag: BoxedValue = Rc::new(true);
        let text = ValueTypes::try_convert_with_culture(Some(&flag), ValueType::of::<String>(), &culture);
        assert_eq!(text.flatten().and_then(|text| text.downcast_ref::<String>().cloned()).as_deref(), Some("True"));
    }

    // Not upstream tests (upstream has none for the table of `TypeUtilities`): the
    // conversions between the numeric types, `TypeUtilities.Conversions` with
    // `Convert.ChangeType`.
    fn convert_number<TFrom: PartialEq + 'static, TTo: Clone + 'static>(value: TFrom) -> Option<TTo> {
        let value: BoxedValue = Rc::new(value);
        let converted = ValueTypes::try_convert(Some(&value), ValueType::of::<TTo>()).flatten()?;
        Some(converted.downcast_ref::<TTo>().expect("a value of the target type").clone())
    }

    #[track_caller]
    fn assert_number_converts<TFrom, TTo>(value: TFrom, expected: TTo)
    where
        TFrom: Clone + PartialEq + fmt::Debug + 'static,
        TTo: Clone + PartialEq + fmt::Debug + 'static,
    {
        // To the type and to its nullable form, from the type and from its nullable form.
        assert_eq!(convert_number::<TFrom, TTo>(value.clone()), Some(expected.clone()), "from {value:?}");
        assert_eq!(convert_number::<TFrom, Option<TTo>>(value.clone()), Some(Some(expected.clone())), "from {value:?}");
        assert_eq!(convert_number::<Option<TFrom>, TTo>(Some(value.clone())), Some(expected.clone()), "from {value:?}");
        assert_eq!(
            convert_number::<Option<TFrom>, Option<TTo>>(Some(value.clone())),
            Some(Some(expected)),
            "from {value:?}"
        );
    }

    #[test]
    fn every_number_converts_to_every_numeric_type() {
        use crate::utilities::Decimal;

        macro_rules! pairs {
            (@from $from:expr => [$($to:expr),*]) => {
                $( assert_number_converts($from, $to); )*
            };
            ($($from:expr),* => $all:tt) => {
                $( pairs!(@from $from => $all); )*
            };
        }
        pairs!(
            1i8, 1i16, 1i32, 1i64, 1u8, 1u16, 1u32, 1u64, 1isize, 1usize, 1f32, 1f64, Decimal::ONE
            => [1i8, 1i16, 1i32, 1i64, 1u8, 1u16, 1u32, 1u64, 1isize, 1usize, 1f32, 1f64, Decimal::ONE]
        );
    }

    #[test]
    fn floating_point_numbers_and_decimals_convert_to_each_other() {
        use crate::utilities::Decimal;

        let decimal = |text: &str| Decimal::parse(text).expect("a decimal");

        assert_number_converts(2.5f64, decimal("2.5"));
        assert_number_converts(-0.1f64, decimal("-0.1"));
        assert_number_converts(2.5f32, decimal("2.5"));
        // A float has seven digits, a double fifteen.
        assert_number_converts(0.1f32, decimal("0.1"));
        assert_number_converts(1.0f64 / 3.0, decimal("0.333333333333333"));
        assert_number_converts(decimal("2.5"), 2.5f64);
        assert_number_converts(decimal("2.50"), 2.5f32);
        assert_number_converts(decimal("-0.1"), -0.1f64);

        // `Convert.ToDecimal` fails outside the range of the type: no conversion.
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e30, -1e30] {
            assert_eq!(convert_number::<f64, Decimal>(value), None, "{value}");
            assert_eq!(convert_number::<f64, Option<Decimal>>(value), None, "{value}");
        }
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e30] {
            assert_eq!(convert_number::<f32, Decimal>(value), None, "{value}");
            assert_eq!(convert_number::<f32, Option<Decimal>>(value), None, "{value}");
        }

        // A null converts to the nullable form alone.
        assert_eq!(convert_number::<Option<f64>, Option<Decimal>>(None), Some(None));
        assert_eq!(convert_number::<Option<f64>, Decimal>(None), None);
        assert_eq!(convert_number::<Option<Decimal>, Option<f64>>(None), Some(None));
        assert_eq!(convert_number::<Option<Decimal>, f64>(None), None);
    }

    #[test]
    fn a_decimal_converts_to_an_integer_rounded_and_in_range() {
        use crate::utilities::Decimal;

        let decimal = |text: &str| Decimal::parse(text).expect("a decimal");

        // Midpoints go to the even integer (`Convert.ToInt32(decimal)`).
        assert_number_converts(decimal("2.5"), 2i32);
        assert_number_converts(decimal("3.5"), 4i32);
        assert_number_converts(decimal("-2.5"), -2i64);
        assert_number_converts(decimal("2.6"), 3u8);
        assert_number_converts(decimal("255.4"), 255u8);
        assert_number_converts(decimal("-0.5"), 0u32);
        assert_number_converts(Decimal::from(u64::MAX), u64::MAX);
        assert_number_converts(Decimal::from(i64::MIN), i64::MIN);

        // Out of the range of the target: no conversion.
        assert_eq!(convert_number::<Decimal, u8>(decimal("255.5")), None);
        assert_eq!(convert_number::<Decimal, Option<u8>>(decimal("256")), None);
        assert_eq!(convert_number::<Decimal, u32>(decimal("-1")), None);
        assert_eq!(convert_number::<Decimal, i8>(decimal("-129")), None);
        assert_eq!(convert_number::<Decimal, i64>(Decimal::MAX_VALUE), None);
        assert_eq!(convert_number::<Decimal, u64>(Decimal::MIN_VALUE), None);

        // The integers convert exactly.
        assert_number_converts(i64::MIN, Decimal::from(i64::MIN));
        assert_number_converts(u64::MAX, Decimal::from(u64::MAX));
    }

    #[test]
    fn numbers_convert_between_the_other_types_as_the_runtime_converts_them() {
        // A floating point number becomes an integer rounded to even, in range.
        assert_number_converts(2.5f64, 2i32);
        assert_number_converts(3.5f32, 4i32);
        assert_eq!(convert_number::<f64, i32>(f64::NAN), None);
        assert_eq!(convert_number::<f64, u8>(256.0), None);
        assert_eq!(convert_number::<f64, u8>(-1.0), None);
        // An integer becomes an integer in range.
        assert_number_converts(255i32, 255u8);
        assert_eq!(convert_number::<i32, u8>(256), None);
        assert_eq!(convert_number::<i32, Option<u8>>(-1), None);
        assert_eq!(convert_number::<u64, i64>(u64::MAX), None);
        // A double narrows to a float without a range check.
        assert_eq!(convert_number::<f64, f32>(1e300), Some(f32::INFINITY));
    }

    #[test]
    fn booleans_and_numbers_convert_to_each_other() {
        use crate::utilities::Decimal;

        // `Convert.ToInt32(bool)` and its siblings: true is one, false is zero.
        macro_rules! from_boolean {
            ($($one:expr, $zero:expr);* $(;)?) => {
                $(
                    assert_number_converts(true, $one);
                    assert_number_converts(false, $zero);
                )*
            };
        }
        from_boolean!(
            1i8, 0i8; 1u8, 0u8; 1i16, 0i16; 1u16, 0u16; 1i32, 0i32; 1u32, 0u32; 1i64, 0i64; 1u64, 0u64;
            1f32, 0f32; 1f64, 0f64; Decimal::ONE, Decimal::ZERO;
        );

        // `Convert.ToBoolean(number)`: true unless the number is zero.
        macro_rules! to_boolean {
            ($($value:expr => $expected:expr),* $(,)?) => {
                $( assert_number_converts($value, $expected); )*
            };
        }
        to_boolean!(
            0i8 => false, -1i8 => true, 0u8 => false, 2u8 => true, 0i16 => false, -3i16 => true,
            0u16 => false, 4u16 => true, 0i32 => false, i32::MIN => true, 0u32 => false, 5u32 => true,
            0i64 => false, i64::MAX => true, 0u64 => false, u64::MAX => true,
            0f32 => false, 0.5f32 => true, 0f64 => false, -0f64 => false, -0.25f64 => true,
            Decimal::ZERO => false, Decimal::from(-7) => true,
        );
        // Not-a-number and the infinities are not zero.
        assert_eq!(convert_number::<f64, bool>(f64::NAN), Some(true));
        assert_eq!(convert_number::<f64, Option<bool>>(f64::INFINITY), Some(Some(true)));
        assert_eq!(convert_number::<f32, bool>(f32::NAN), Some(true));

        // No cell of the table joins the boolean and the character.
        assert_eq!(convert_number::<bool, char>(true), None);
        assert_eq!(convert_number::<bool, Option<char>>(true), None);
        assert_eq!(convert_number::<char, bool>('1'), None);
        assert_eq!(convert_number::<char, Option<bool>>('1'), None);
        // The text of a boolean, in both directions, is as before.
        assert_eq!(convert_number::<bool, String>(true), Some("True".to_string()));
        assert_eq!(convert_number::<String, bool>("false".to_string()), Some(false));
    }

    #[test]
    fn characters_and_integers_convert_to_each_other() {
        use crate::utilities::Decimal;

        // In both directions for every integer type of the table.
        macro_rules! codes {
            ($($code:expr),*) => {
                $(
                    assert_number_converts('A', $code);
                    assert_number_converts($code, 'A');
                )*
            };
        }
        codes!(65i8, 65u8, 65i16, 65u16, 65i32, 65u32, 65i64, 65u64);

        // `Convert.ToSByte(char)` and its siblings fail outside the range of the integer.
        assert_eq!(convert_number::<char, i8>('\u{e9}'), None);
        assert_number_converts('\u{e9}', 0xE9u8);
        assert_eq!(convert_number::<char, u8>('\u{100}'), None);
        assert_eq!(convert_number::<char, Option<u8>>('\u{100}'), None);
        assert_eq!(convert_number::<char, i16>('\u{8000}'), None);
        assert_number_converts('\u{8000}', 0x8000u16);
        assert_number_converts('\u{ffff}', 0xFFFFi32);
        assert_number_converts('\u{ffff}', 0xFFFFu64);

        // `Convert.ToChar(integer)` fails outside the range of the 16-bit characters.
        assert_eq!(convert_number::<i8, char>(-1), None);
        assert_eq!(convert_number::<i16, char>(-1), None);
        assert_eq!(convert_number::<i32, char>(-1), None);
        assert_eq!(convert_number::<i32, char>(0x1_0000), None);
        assert_eq!(convert_number::<u32, Option<char>>(0x1_0000), None);
        assert_eq!(convert_number::<i64, char>(i64::MAX), None);
        assert_eq!(convert_number::<u64, char>(u64::MAX), None);
        assert_number_converts(0xFFFFu16, '\u{ffff}');
        assert_number_converts(0u8, '\0');
        // A code of the surrogate range is no character here.
        assert_eq!(convert_number::<u16, char>(0xD800), None);
        // A character of more than 16 bits, which the managed original does not have, has
        // no 16-bit code.
        assert_eq!(convert_number::<char, u16>('\u{1F600}'), None);
        assert_number_converts('\u{1F600}', 0x1F600u32);

        // No cell of the table joins the character and the floating point numbers or
        // the decimal.
        assert_eq!(convert_number::<char, f32>('A'), None);
        assert_eq!(convert_number::<char, f64>('A'), None);
        assert_eq!(convert_number::<char, Option<f64>>('A'), None);
        assert_eq!(convert_number::<char, Decimal>('A'), None);
        assert_eq!(convert_number::<f32, char>(65.0), None);
        assert_eq!(convert_number::<f64, char>(65.0), None);
        assert_eq!(convert_number::<Decimal, char>(Decimal::from(65)), None);
        // The text of a character, in both directions, is as before.
        assert_eq!(convert_number::<char, String>('A'), Some("A".to_string()));
        assert_eq!(convert_number::<String, char>("A".to_string()), Some('A'));
    }

    #[test]
    fn numbers_and_text_convert_to_each_other() {
        use crate::utilities::Decimal;

        let decimal = |text: &str| Decimal::parse(text).expect("a decimal");

        assert_number_converts(decimal("1.50"), "1.50".to_string());
        assert_number_converts(2.5f64, "2.5".to_string());
        assert_number_converts(7i32, "7".to_string());
        assert_number_converts("1.50".to_string(), decimal("1.50"));
        assert_number_converts("2.5".to_string(), 2.5f64);
        assert_number_converts("7".to_string(), 7i32);
        assert_eq!(convert_number::<String, Decimal>("x".to_string()), None);
        assert_eq!(convert_number::<String, Option<Decimal>>("x".to_string()), None);

        // With a culture: its decimal separator.
        let culture = comma_culture();
        let value: BoxedValue = Rc::new(decimal("1.5"));
        let text = ValueTypes::try_convert_with_culture(Some(&value), ValueType::of::<String>(), &culture);
        assert_eq!(text.flatten().and_then(|text| text.downcast_ref::<String>().cloned()).as_deref(), Some("1,5"));
        let text: BoxedValue = Rc::new("2,5".to_string());
        let number = ValueTypes::try_convert_with_culture(Some(&text), ValueType::of::<Option<Decimal>>(), &culture);
        assert_eq!(number.flatten().and_then(|n| n.downcast_ref::<Option<Decimal>>().cloned()), Some(Some(decimal("2.5"))));
        // The other conversions of numbers do not depend on the culture.
        let value: BoxedValue = Rc::new(2.5f64);
        let number = ValueTypes::try_convert_with_culture(Some(&value), ValueType::of::<Option<Decimal>>(), &culture);
        assert_eq!(number.flatten().and_then(|n| n.downcast_ref::<Option<Decimal>>().cloned()), Some(Some(decimal("2.5"))));
    }

    #[test]
    fn the_implicit_conversions_of_numbers_are_those_of_the_language() {
        use crate::utilities::Decimal;

        let implicit = |value: &dyn std::any::Any, target: TypeId| ValueTypes::try_convert_implicit(value, target);
        let decimal_of = |value: &dyn std::any::Any| {
            implicit(value, TypeId::of::<Decimal>()).map(|v| *v.downcast_ref::<Decimal>().expect("a decimal"))
        };

        // Every integer converts to the decimal.
        assert_eq!(decimal_of(&7i8), Some(Decimal::from(7)));
        assert_eq!(decimal_of(&7u8), Some(Decimal::from(7)));
        assert_eq!(decimal_of(&7i16), Some(Decimal::from(7)));
        assert_eq!(decimal_of(&7u16), Some(Decimal::from(7)));
        assert_eq!(decimal_of(&7i32), Some(Decimal::from(7)));
        assert_eq!(decimal_of(&7u32), Some(Decimal::from(7)));
        assert_eq!(decimal_of(&i64::MIN), Some(Decimal::from(i64::MIN)));
        assert_eq!(decimal_of(&u64::MAX), Some(Decimal::from(u64::MAX)));
        // A floating point number does not, nor the decimal to anything else.
        assert_eq!(decimal_of(&2.5f64), None);
        assert_eq!(decimal_of(&2.5f32), None);
        assert!(implicit(&Decimal::ONE, TypeId::of::<f64>()).is_none());
        assert!(implicit(&Decimal::ONE, TypeId::of::<i32>()).is_none());
        // The implicit conversion gives the type itself, not its nullable form.
        assert!(implicit(&7i32, TypeId::of::<Option<Decimal>>()).is_none());

        // The widening conversions, and no narrowing one.
        assert!(implicit(&7i32, TypeId::of::<f64>()).is_some_and(|v| v.downcast_ref::<f64>() == Some(&7.0)));
        assert!(implicit(&7i32, TypeId::of::<i64>()).is_some_and(|v| v.downcast_ref::<i64>() == Some(&7)));
        assert!(implicit(&7.5f32, TypeId::of::<f64>()).is_some_and(|v| v.downcast_ref::<f64>() == Some(&7.5)));
        assert!(implicit(&7i64, TypeId::of::<i32>()).is_none());
        assert!(implicit(&7.0f64, TypeId::of::<f32>()).is_none());
        assert!(implicit(&7i32, TypeId::of::<u32>()).is_none());
        assert!(implicit(&7.0f64, TypeId::of::<i32>()).is_none());
    }

    #[test]
    fn the_implicit_conversions_of_a_character_and_of_a_boolean_are_those_of_the_table() {
        use crate::utilities::Decimal;

        let implicit = |value: &dyn std::any::Any, target: TypeId| ValueTypes::try_convert_implicit(value, target);

        // A character converts to the integer types of its row.
        assert!(implicit(&'A', TypeId::of::<u16>()).is_some_and(|v| v.downcast_ref::<u16>() == Some(&65)));
        assert!(implicit(&'A', TypeId::of::<i32>()).is_some_and(|v| v.downcast_ref::<i32>() == Some(&65)));
        assert!(implicit(&'A', TypeId::of::<u32>()).is_some_and(|v| v.downcast_ref::<u32>() == Some(&65)));
        assert!(implicit(&'A', TypeId::of::<i64>()).is_some_and(|v| v.downcast_ref::<i64>() == Some(&65)));
        // The row leaves the other integers out.
        assert!(implicit(&'A', TypeId::of::<i8>()).is_none());
        assert!(implicit(&'A', TypeId::of::<u8>()).is_none());
        assert!(implicit(&'A', TypeId::of::<i16>()).is_none());
        assert!(implicit(&'A', TypeId::of::<u64>()).is_none());
        // It names the floating point numbers and the decimal, for which the conversion
        // of the runtime fails.
        assert!(implicit(&'A', TypeId::of::<f32>()).is_none());
        assert!(implicit(&'A', TypeId::of::<f64>()).is_none());
        assert!(implicit(&'A', TypeId::of::<Decimal>()).is_none());
        assert!(implicit(&'A', TypeId::of::<bool>()).is_none());
        // Nothing converts to a character implicitly.
        assert!(implicit(&65u16, TypeId::of::<char>()).is_none());
        assert!(implicit(&65i32, TypeId::of::<char>()).is_none());

        // The row of the boolean names the boolean alone, and no row names it.
        assert!(implicit(&true, TypeId::of::<i32>()).is_none());
        assert!(implicit(&true, TypeId::of::<f64>()).is_none());
        assert!(implicit(&true, TypeId::of::<Decimal>()).is_none());
        assert!(implicit(&1i32, TypeId::of::<bool>()).is_none());
        assert!(implicit(&1.0f64, TypeId::of::<bool>()).is_none());
    }

    /// `ValueTypes::compare`: the order of two `IComparable` operands of the managed original,
    /// the right one converted to the type of the left one (`Convert.ChangeType`).
    #[test]
    fn values_are_ordered_with_the_right_operand_converted_to_the_type_of_the_left_one() {
        use std::cmp::Ordering::{Equal, Greater, Less};

        fn b<T: PartialEq + 'static>(value: T) -> BoxedValue {
            Rc::new(value)
        }
        let compare = |a: BoxedValue, b: BoxedValue| ValueTypes::compare(&a, &b);

        // Numbers of the same type and across types.
        assert_eq!(compare(b(1i32), b(2i32)), Some(Less));
        assert_eq!(compare(b(2u8), b(2i64)), Some(Equal));
        assert_eq!(compare(b(3i32), b(2.5f64)), Some(Greater));
        assert_eq!(compare(b(5.4f64), b(5i32)), Some(Greater));
        // The right operand becomes an integer of the left type, midpoints to even.
        assert_eq!(compare(b(5i32), b(5.4f64)), Some(Equal));
        assert_eq!(compare(b(2i32), b(2.5f64)), Some(Equal));
        assert_eq!(compare(b(3i32), b(2.5f64)), Some(Greater));
        // Out of the range of the left type: both as floating point numbers.
        assert_eq!(compare(b(1i32), b(1e20f64)), Some(Less));
        assert_eq!(compare(b(1u8), b(-1i32)), Some(Greater));
        // Not-a-number is less than every number and equal to itself.
        assert_eq!(compare(b(f64::NAN), b(1.0f64)), Some(Less));
        assert_eq!(compare(b(f64::NAN), b(f64::NAN)), Some(Equal));
        assert_eq!(compare(b(1.0f32), b(f64::NAN)), Some(Greater));
        assert_eq!(compare(b(5i32), b(f64::NAN)), Some(Greater));
        assert_eq!(compare(b(crate::utilities::Decimal::ONE), b(2i32)), Some(Less));

        // Text, ordinally; text converts to the number on the left and the reverse.
        assert_eq!(compare(b("a".to_string()), b("b".to_string())), Some(Less));
        assert_eq!(compare(b("B".to_string()), b("a".to_string())), Some(Less));
        assert_eq!(compare(b("a"), b("a".to_string())), Some(Equal));
        assert_eq!(compare(b(42i32), b("41".to_string())), Some(Greater));
        assert_eq!(compare(b("5".to_string()), b(5i32)), Some(Equal));
        assert_eq!(compare(b(42i32), b("not-an-integer".to_string())), None);
        assert_eq!(compare(b(42i32), b("999999999999999999999999999999".to_string())), None);

        // Booleans and characters, with the numbers they convert to and from.
        assert_eq!(compare(b(false), b(true)), Some(Less));
        assert_eq!(compare(b(true), b(1.5f64)), Some(Equal));
        assert_eq!(compare(b(1i32), b(true)), Some(Equal));
        assert_eq!(compare(b('a'), b('b')), Some(Less));
        assert_eq!(compare(b(65i32), b('A')), Some(Equal));
        assert_eq!(compare(b('A'), b(1.0f64)), None);

        // Nullable values by their contents; null and values without an order are not comparable.
        assert_eq!(compare(b(Some(3i32)), b(2i32)), Some(Greater));
        assert_eq!(compare(b(None::<i32>), b(1i32)), None);
        assert_eq!(compare(b(1i32), b(None::<BoxedValue>)), None);
        assert_eq!(compare(b(Unknown), b(Unknown)), None);
        assert_eq!(compare(b(1i32), b(Unknown)), None);
        assert!(ValueTypes::is_ordered(ValueType::of::<i32>()));
        assert!(!ValueTypes::is_ordered(ValueType::of::<Unknown>()));

        // An enumeration by its value, with values of the same enumeration only.
        register_named();
        assert_eq!(compare(b(NamedMode::First), b(NamedMode::Second)), Some(Less));
        assert_eq!(compare(b(NamedMode::Second), b(NamedMode::Second)), Some(Equal));
        assert_eq!(compare(b(NamedMode::First), b(0i32)), None);
        assert_eq!(compare(b(1i32), b(NamedMode::Second)), Some(Equal));
        assert!(ValueTypes::is_ordered(ValueType::of::<NamedMode>()));
    }

    /// A type registers its order; values that convert to it compare with it.
    #[test]
    fn registered_orderings_compare_values_of_the_type() {
        #[derive(Clone, Debug, PartialEq, PartialOrd)]
        struct Rank(i32);
        #[derive(Clone, Debug, PartialEq)]
        struct Reversed(i32);

        let rank = |value: i32| -> BoxedValue { Rc::new(Rank(value)) };
        assert_eq!(ValueTypes::compare(&rank(1), &rank(2)), None);

        ValueTypes::register_ordering::<Rank>();
        assert_eq!(ValueTypes::compare(&rank(1), &rank(2)), Some(std::cmp::Ordering::Less));
        assert_eq!(ValueTypes::compare(&rank(2), &rank(2)), Some(std::cmp::Ordering::Equal));
        // A number has an order but no conversion to the type: not comparable.
        assert_eq!(ValueTypes::compare(&rank(1), &(Rc::new(2i32) as BoxedValue)), None);
        ValueTypes::register_conversion::<i32, Rank>(|value| Some(Rank(*value)));
        assert_eq!(ValueTypes::compare(&rank(1), &(Rc::new(2i32) as BoxedValue)), Some(std::cmp::Ordering::Less));

        ValueTypes::register_ordering_by::<Reversed>(|a, b| Some(b.0.cmp(&a.0)));
        let reversed = |value: i32| -> BoxedValue { Rc::new(Reversed(value)) };
        assert_eq!(ValueTypes::compare(&reversed(1), &reversed(2)), Some(std::cmp::Ordering::Greater));
    }

    /// Not from upstream (C5 of #423, decision O2): `SignedDuration` and `Duration` are the
    /// two Rust forms of a time span. A duration is a time span; a time span is a duration
    /// unless it is negative, which the cast refuses with its error instead of clamping it.
    #[test]
    fn signed_durations_and_durations_are_two_forms_of_a_time_span() {
        use crate::animation::SignedDuration;
        use std::time::Duration;

        let b = |value: SignedDuration| -> BoxedValue { Rc::new(value) };
        let duration = ValueType::of::<Duration>();
        let span = ValueType::of::<SignedDuration>();
        assert!(ValueTypes::is_assignable(span, duration));
        assert!(ValueTypes::is_assignable(duration, span));
        assert!(ValueTypes::is_assignable(span, ValueType::of::<Option<Duration>>()));

        // A time span that is not negative casts and converts to the duration of the same value.
        let cast = ValueTypes::try_cast(&b(SignedDuration::from_seconds(1.5)), duration).expect("a duration");
        assert_eq!(cast.downcast_ref::<Duration>(), Some(&Duration::from_millis(1500)));
        let converted = ValueTypes::try_convert(Some(&b(SignedDuration::ZERO)), duration).flatten().expect("a duration");
        assert_eq!(converted.downcast_ref::<Duration>(), Some(&Duration::ZERO));
        let nullable = ValueTypes::try_cast(&b(SignedDuration::from_seconds(2.0)), ValueType::of::<Option<Duration>>());
        assert_eq!(nullable.expect("a nullable duration").downcast_ref::<Option<Duration>>(), Some(&Some(Duration::from_secs(2))));
        let implicit = ValueTypes::try_convert_implicit(&SignedDuration::from_seconds(3.0), duration.id()).expect("a duration");
        assert_eq!(implicit.downcast_ref::<Duration>(), Some(&Duration::from_secs(3)));
        assert_eq!(ValueTypes::cast_error(&b(SignedDuration::from_seconds(1.0)), duration), None);

        // A negative one is refused by every route, with the error of the cast.
        let negative = b(SignedDuration::from_seconds(-1.0));
        assert!(ValueTypes::try_cast(&negative, duration).is_none());
        assert!(ValueTypes::try_convert(Some(&negative), duration).is_none());
        assert!(ValueTypes::try_cast(&negative, ValueType::of::<Option<Duration>>()).is_none());
        assert!(ValueTypes::try_convert_implicit(&SignedDuration::from_seconds(-1.0), duration.id()).is_none());
        assert_eq!(
            ValueTypes::cast_error(&negative, duration).as_deref(),
            Some("The TimeSpan -00:00:01 is negative and cannot be converted to a Duration.")
        );
        assert_eq!(ValueTypes::cast_error(&negative, ValueType::of::<String>()), None);

        // A duration is the time span of the same value, saturating at the largest one.
        let back = ValueTypes::try_cast(&(Rc::new(Duration::from_millis(250)) as BoxedValue), span).expect("a time span");
        assert_eq!(back.downcast_ref::<SignedDuration>(), Some(&SignedDuration::from_seconds(0.25)));
        let longest = ValueTypes::try_cast(&(Rc::new(Duration::MAX) as BoxedValue), span).expect("a time span");
        assert_eq!(longest.downcast_ref::<SignedDuration>(), Some(&SignedDuration::MAX_VALUE));

        // Its text and its order are the ones of the time span, and text converts to it as
        // to a time span.
        let text = ValueTypes::to_display_string(Some(&(Rc::new(Duration::from_millis(1500)) as BoxedValue)));
        assert_eq!(text, "00:00:01.5000000");
        let parsed = ValueTypes::try_convert(Some(&(Rc::new(text) as BoxedValue)), duration).flatten().expect("a duration");
        assert_eq!(parsed.downcast_ref::<Duration>(), Some(&Duration::from_millis(1500)));
        let nullable_text: BoxedValue = Rc::new("0:0:2".to_string());
        let parsed = ValueTypes::try_convert(Some(&nullable_text), ValueType::of::<Option<Duration>>()).flatten();
        assert_eq!(parsed.expect("a nullable duration").downcast_ref::<Option<Duration>>(), Some(&Some(Duration::from_secs(2))));
        assert!(ValueTypes::try_convert(Some(&(Rc::new("-0:0:1".to_string()) as BoxedValue)), duration).is_none());
        let shorter: BoxedValue = Rc::new(Duration::from_secs(1));
        let longer: BoxedValue = Rc::new(Duration::from_secs(2));
        assert_eq!(ValueTypes::compare(&shorter, &longer), Some(std::cmp::Ordering::Less));
        assert_eq!(ValueTypes::compare(&shorter, &b(SignedDuration::from_seconds(1.0))), Some(std::cmp::Ordering::Equal));
        assert_eq!(ValueTypes::compare(&b(SignedDuration::from_seconds(-1.0)), &longer), Some(std::cmp::Ordering::Less));
    }

    /// Not from upstream (C5 of #423, section 3.5 of docs/idiomatic-rust-signatures.md): `Uri`,
    /// `UriRef` and `url::Url` are the three Rust forms of `System.Uri`. A `Uri` is the reference
    /// of the same text, and an absolute one the URL of it; a relative reference is not a URL,
    /// and the casts refuse it with their error.
    #[test]
    fn uris_uri_refs_and_urls_are_three_forms_of_a_uri() {
        use crate::utilities::{Uri, UriKind, UriRef};

        let uri = |text: &str| -> BoxedValue { Rc::new(Uri::new(text, UriKind::RelativeOrAbsolute).unwrap()) };
        let reference = |text: &str| -> BoxedValue { Rc::new(UriRef::parse(text).unwrap()) };
        let address = |text: &str| -> BoxedValue { Rc::new(::url::Url::parse(text).unwrap()) };
        let (uri_type, reference_type, url_type) = (ValueType::of::<Uri>(), ValueType::of::<UriRef>(), ValueType::of::<::url::Url>());
        for (from, to) in [
            (uri_type, reference_type),
            (uri_type, url_type),
            (reference_type, uri_type),
            (reference_type, url_type),
            (url_type, uri_type),
            (url_type, reference_type),
        ] {
            assert!(ValueTypes::is_assignable(from, to), "{} to {}", from.name(), to.name());
        }
        assert!(ValueTypes::is_assignable(uri_type, ValueType::of::<Option<UriRef>>()));
        assert!(ValueTypes::is_assignable(uri_type, ValueType::of::<Option<::url::Url>>()));

        // A `Uri` is the reference of the same text, relative or absolute.
        let cast = ValueTypes::try_cast(&uri("/Styles/Base.xaml"), reference_type).expect("a reference");
        assert_eq!(cast.downcast_ref::<UriRef>(), Some(&UriRef::Relative("/Styles/Base.xaml".into())));
        let cast = ValueTypes::try_cast(&uri("fonts:SystemFonts#Inter"), reference_type).expect("a reference");
        assert_eq!(cast.downcast_ref::<UriRef>(), Some(&UriRef::parse("fonts:SystemFonts#Inter").unwrap()));
        let nullable = ValueTypes::try_cast(&uri("Values.xaml"), ValueType::of::<Option<UriRef>>()).expect("a nullable reference");
        assert_eq!(nullable.downcast_ref::<Option<UriRef>>(), Some(&Some(UriRef::Relative("Values.xaml".into()))));

        // An absolute `Uri` or reference is its URL, a relative one is refused with its error.
        let cast = ValueTypes::try_cast(&uri("https://example.com/a"), url_type).expect("a URL");
        assert_eq!(cast.downcast_ref::<::url::Url>().map(::url::Url::as_str), Some("https://example.com/a"));
        let cast = ValueTypes::try_cast(&reference("ferres://app/a.xaml"), url_type).expect("a URL");
        assert_eq!(cast.downcast_ref::<::url::Url>().map(::url::Url::as_str), Some("ferres://app/a.xaml"));
        for relative in [uri("Values.xaml"), reference("Values.xaml")] {
            assert!(ValueTypes::try_cast(&relative, url_type).is_none());
            assert!(ValueTypes::try_convert(Some(&relative), url_type).is_none());
            assert!(ValueTypes::try_cast(&relative, ValueType::of::<Option<::url::Url>>()).is_none());
            let expected = Some("The URI Values.xaml is relative and cannot be converted to a Url.");
            assert_eq!(ValueTypes::cast_error(&relative, url_type).as_deref(), expected);
            // The nullable form of the target refuses it with the same error.
            assert_eq!(ValueTypes::cast_error(&relative, ValueType::of::<Option<::url::Url>>()).as_deref(), expected);
        }
        // A text the URL parser rejects is neither a reference nor a URL.
        let invalid = uri("http://host:99999/");
        assert!(ValueTypes::try_cast(&invalid, reference_type).is_none());
        assert_eq!(
            ValueTypes::cast_error(&invalid, reference_type).as_deref(),
            Some("The URI http://host:99999/ is not a valid Url: invalid port number.")
        );
        assert_eq!(ValueTypes::cast_error(&uri("https://example.com/"), url_type), None);

        // A reference and a URL are the `Uri` of the same text.
        let cast = ValueTypes::try_cast(&reference("../Fonts/#Name"), uri_type).expect("a URI");
        assert_eq!(cast.downcast_ref::<Uri>().map(Uri::original_string), Some("../Fonts/#Name"));
        let cast = ValueTypes::try_cast(&address("fonts:SystemFonts"), uri_type).expect("a URI");
        assert_eq!(cast.downcast_ref::<Uri>(), Some(&Uri::absolute("fonts:SystemFonts").unwrap()));
        let cast = ValueTypes::try_cast(&address("fonts:SystemFonts"), reference_type).expect("a reference");
        assert_eq!(cast.downcast_ref::<UriRef>(), Some(&UriRef::parse("fonts:SystemFonts").unwrap()));

        // Their text, and text converts to them with the rule of markup.
        assert_eq!(ValueTypes::to_display_string(Some(&reference("/Styles/Base.xaml"))), "/Styles/Base.xaml");
        assert_eq!(ValueTypes::to_display_string(Some(&address("http://host"))), "http://host/");
        let text = |text: &str| -> BoxedValue { Rc::new(text.to_string()) };
        let parsed = ValueTypes::try_convert(Some(&text("/Styles/Base.xaml")), reference_type).flatten().expect("a reference");
        assert_eq!(parsed.downcast_ref::<UriRef>(), Some(&UriRef::Relative("/Styles/Base.xaml".into())));
        let parsed = ValueTypes::try_convert(Some(&text("fonts:SystemFonts")), url_type).flatten().expect("a URL");
        assert_eq!(parsed.downcast_ref::<::url::Url>().map(::url::Url::as_str), Some("fonts:SystemFonts"));
        let parsed = ValueTypes::try_convert(Some(&text("fonts:SystemFonts")), ValueType::of::<Option<::url::Url>>()).flatten();
        assert!(parsed.expect("a nullable URL").downcast_ref::<Option<::url::Url>>().is_some_and(Option::is_some));
        assert!(ValueTypes::try_convert(Some(&text("/Styles/Base.xaml")), url_type).is_none());
    }

    /// Not from upstream (C5 of #423): `CultureInfo` and `Locale` are the two Rust forms of
    /// `System.Globalization.CultureInfo`. A locale is the culture of its name; a culture is
    /// a locale unless its name is not a BCP-47 language tag, which the cast refuses with its
    /// error.
    #[test]
    fn cultures_and_locales_are_two_forms_of_a_culture() {
        use icu_locale_core::locale;

        let culture = |name: &str| -> BoxedValue { Rc::new(CultureInfo::get_culture_info(name)) };
        let locale_type = ValueType::of::<Locale>();
        let culture_type = ValueType::of::<CultureInfo>();
        assert!(ValueTypes::is_assignable(culture_type, locale_type));
        assert!(ValueTypes::is_assignable(locale_type, culture_type));

        // A culture of a language tag casts to its locale, the invariant culture to `und`.
        let cast = ValueTypes::try_cast(&culture("ja-JP"), locale_type).expect("a locale");
        assert_eq!(cast.downcast_ref::<Locale>(), Some(&locale!("ja-JP")));
        let invariant: BoxedValue = Rc::new(CultureInfo::invariant_culture());
        let cast = ValueTypes::try_cast(&invariant, locale_type).expect("a locale");
        assert_eq!(cast.downcast_ref::<Locale>(), Some(&Locale::UNKNOWN));
        let nullable = ValueTypes::try_cast(&culture("de-DE"), ValueType::of::<Option<Locale>>()).expect("a nullable locale");
        assert_eq!(nullable.downcast_ref::<Option<Locale>>(), Some(&Some(locale!("de-DE"))));
        assert_eq!(ValueTypes::cast_error(&culture("de-DE"), locale_type), None);

        // A culture whose name is no language tag is refused, with the error of the cast.
        let custom = culture("es-ES_tradnl");
        assert!(ValueTypes::try_cast(&custom, locale_type).is_none());
        assert!(ValueTypes::try_convert(Some(&custom), locale_type).is_none());
        let error = ValueTypes::cast_error(&custom, locale_type).expect("the error of the cast");
        assert!(error.starts_with("The culture name 'es-ES_tradnl' is not a BCP-47 language tag"), "{error}");

        // A locale is the culture of its name.
        let back = ValueTypes::try_cast(&(Rc::new(locale!("zh-Hant-TW")) as BoxedValue), culture_type).expect("a culture");
        assert_eq!(back.downcast_ref::<CultureInfo>(), Some(&CultureInfo::get_culture_info("zh-Hant-TW")));
        let back = ValueTypes::try_cast(&(Rc::new(Locale::UNKNOWN) as BoxedValue), culture_type).expect("a culture");
        assert!(back.downcast_ref::<CultureInfo>().is_some_and(CultureInfo::is_invariant));

        // Text converts to a locale as to a culture in markup; the text of a locale is its tag.
        let text = |text: &str| -> BoxedValue { Rc::new(text.to_string()) };
        let parsed = ValueTypes::try_convert(Some(&text("ko-KR")), locale_type).flatten().expect("a locale");
        assert_eq!(parsed.downcast_ref::<Locale>(), Some(&locale!("ko-KR")));
        let parsed = ValueTypes::try_convert(Some(&text("")), locale_type).flatten().expect("the unknown locale");
        assert_eq!(parsed.downcast_ref::<Locale>(), Some(&Locale::UNKNOWN));
        let parsed = ValueTypes::try_convert(Some(&text("en-GB")), ValueType::of::<Option<Locale>>()).flatten();
        assert_eq!(parsed.expect("a nullable locale").downcast_ref::<Option<Locale>>(), Some(&Some(locale!("en-GB"))));
        for invalid in ["zh-CHT", "x-private", "en_US"] {
            assert!(ValueTypes::try_convert(Some(&text(invalid)), locale_type).is_none(), "{invalid}");
        }
        let shown = ValueTypes::to_display_string(Some(&(Rc::new(locale!("pt-BR")) as BoxedValue)));
        assert_eq!(shown, "pt-BR");
    }
}

#[cfg(test)]
mod erased_reference_tests {
    use super::*;
    use std::cell::Cell;
    struct Payload(Cell<i32>);
    impl PartialEq for Payload {
        fn eq(&self, other: &Self) -> bool {
            std::ptr::eq(self, other)
        }
    }
    #[test]
    fn erased_registered_reference_keeps_allocation_type_mutation_casts_and_lifetime() {
        ValueTypes::register_reference::<Payload>();
        ValueTypes::register_erased_value::<Payload>();
        let value = Rc::new(Payload(Cell::new(3)));
        let weak = Rc::downgrade(&value);
        let erased: Rc<dyn std::any::Any> = value.clone();
        let boxed = ValueTypes::box_erased(erased.clone()).unwrap();
        let same: Rc<dyn std::any::Any> = boxed.clone();
        assert!(Rc::ptr_eq(&same, &erased));
        boxed.downcast_ref::<Payload>().unwrap().0.set(9);
        assert_eq!(value.0.get(), 9);
        let converted = ValueTypes::try_cast(&boxed, ValueType::of::<Rc<Payload>>()).unwrap();
        assert!(Rc::ptr_eq(
            converted.downcast_ref::<Rc<Payload>>().unwrap(),
            &value
        ));
        drop(value);
        drop(erased);
        drop(same);
        drop(converted);
        assert!(weak.upgrade().is_some());
        drop(boxed);
        assert!(weak.upgrade().is_none());
    }
    #[test]
    fn built_in_and_nullable_values_recover_without_copying_or_normalizing() {
        // A nullable registration installs no boxer: the types opt in.
        let unregistered: Rc<dyn std::any::Any> = Rc::new(Option::<f32>::Some(1.0));
        assert!(ValueTypes::box_erased(unregistered).is_err());
        ValueTypes::register_erased_value::<String>();
        ValueTypes::register_erased_value::<Option<String>>();
        let value: Rc<dyn std::any::Any> = Rc::new(String::from("same"));
        let boxed = ValueTypes::box_erased(value.clone()).unwrap();
        let same: Rc<dyn std::any::Any> = boxed.clone();
        assert!(Rc::ptr_eq(&same, &value));
        assert_eq!(boxed.downcast_ref::<String>().unwrap(), "same");
        let none: Rc<dyn std::any::Any> = Rc::new(Option::<String>::None);
        let boxed = ValueTypes::box_erased(none.clone()).unwrap();
        let same: Rc<dyn std::any::Any> = boxed.clone();
        assert!(Rc::ptr_eq(&same, &none));
        assert!(boxed.downcast_ref::<Option<String>>().unwrap().is_none());
    }
    #[test]
    fn unknown_returns_original_reference_then_explicit_registration_can_retry() {
        struct Unknown;
        impl PartialEq for Unknown {
            fn eq(&self, other: &Self) -> bool {
                std::ptr::eq(self, other)
            }
        }
        let value: Rc<dyn std::any::Any> = Rc::new(Unknown);
        let returned = ValueTypes::box_erased(value.clone()).err().unwrap();
        assert!(Rc::ptr_eq(&value, &returned));
        ValueTypes::register_erased_value::<Unknown>();
        let boxed = ValueTypes::box_erased(returned).unwrap();
        let same: Rc<dyn std::any::Any> = boxed;
        assert!(Rc::ptr_eq(&same, &value));
    }
    #[test]
    fn object_registration_recovers_same_native_object_without_notifications() {
        let object = FerroObject::new();
        let changes = Rc::new(Cell::new(0));
        let changed = changes.clone();
        object.add_property_changed_handler(Rc::new(move |_| changed.set(changed.get() + 1)));
        let erased: Rc<dyn std::any::Any> = Rc::new(object.clone());
        assert!(ValueTypes::box_erased(erased.clone()).is_err(), "object handles opt in");
        ValueTypes::register_erased_value::<Ref<FerroObject>>();
        let boxed = ValueTypes::box_erased(erased.clone()).unwrap();
        assert_eq!(ValueTypes::as_object(&*boxed), Some(object));
        let same: Rc<dyn std::any::Any> = boxed;
        assert!(Rc::ptr_eq(&same, &erased));
        assert_eq!(changes.get(), 0);
    }
}

#[cfg(test)]
#[path = "conditional_reference_view_tests.rs"]
mod conditional_reference_view_tests;
