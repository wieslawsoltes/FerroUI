use crate::data::{BindingMode, BindingValue};
use crate::direct_property::DirectInput;
use crate::ferro_property_metadata::{CoerceValueCallback, Coercion};
use crate::property_store::{EffectiveValue, EffectiveValueDyn};
use crate::stored_call::Call1;
use crate::styled_property::{StoredProperty, ValueForm};
use crate::reactive::{Disposable, Subscription};
use crate::utilities::HandlerList;
use crate::type_system::{ChangeHandlerLayer, InheritedReaction};
use crate::{
    AttachedProperty, DirectProperty, DirectPropertyMetadata, EnumMembers, FerroObject, FerroPropertyChangedEventArgs,
    FerroPropertyMetadata, FerroPropertyRegistry, ObjectType, StaticType, StyledProperty, StyledPropertyMetadata,
    StyledValue, TypeIdentity, TypeInfo,
};
use std::any::{Any, TypeId};
use ferroui_system::cell::RefCell;
use std::cell::{Cell, OnceCell};
use std::collections::HashMap;
use std::fmt;
use std::hash::{BuildHasherDefault, Hash, Hasher};
use std::marker::PhantomData;
use std::rc::Rc;

/// The bounds every property value type must satisfy.
pub trait PropertyValue: Clone + PartialEq + 'static {}

impl<T: Clone + PartialEq + 'static> PropertyValue for T {}

/// A value of any property value type, for untyped access to properties.
///
/// Implemented for every type that can be a property value. Unlike
/// [`Any`], it supports equality, so untyped values can themselves be
/// property values (for example a data context).
pub trait AnyValue: Any {
    /// The value this one stands for, if it is not the value itself: the member of
    /// a table of an enumeration, or what a probe is asked about. Call
    /// [`as_any`](trait.AnyValue.html#method.as_any) on `dyn AnyValue` instead.
    ///
    /// Every other value is its own [`Any`], by upcasting, so that no type has a
    /// function or a method table for it (docs/binary-size.md, section 4.40).
    ///
    /// The trait is implemented for every `PartialEq` type, which includes
    /// `Rc<dyn AnyValue>` itself. The trait methods therefore have names that
    /// cannot be reached by accident on a boxed value: the inherent methods
    /// of `dyn AnyValue` are the API, and they dereference through the box.
    #[doc(hidden)]
    fn any_value_held(&self) -> Option<&dyn Any> {
        None
    }

    /// Compares with another untyped value: equal if both hold the same type
    /// and the values are equal. Use `==` on `dyn AnyValue` instead.
    #[doc(hidden)]
    fn any_value_eq(&self, other: &dyn AnyValue) -> bool;

    /// The Rust type name of the contained value, empty with the feature
    /// `original-names`. Use `type_name` on `dyn AnyValue` instead.
    #[doc(hidden)]
    fn any_value_type_name(&self) -> &'static str;
}

impl<T: PartialEq + 'static> AnyValue for T {
    fn any_value_eq(&self, other: &dyn AnyValue) -> bool {
        // SAFETY: the operations are those of `self`, the comparison is that of its type, and the implementation is this one.
        unsafe { equals_of_one_type(std::ptr::from_ref(self).cast(), other, Parts::of(self).operations, same_value::<T>) }
    }

    fn any_value_type_name(&self) -> &'static str {
        crate::type_names::stored_name::<T>()
    }
}

/// An untyped value in its two parts, as a pointer to one has them: where it is, and its table of operations. Two values with one table are of
/// one type; one type may have its table more than once.
#[derive(Clone, Copy)]
#[repr(C)]
struct Parts {
    place: *const (),
    operations: *const (),
}

impl Parts {
    #[inline(always)]
    const fn of(value: &dyn AnyValue) -> Self {
        // SAFETY: the two words of the pointer, in this order, which the constant below makes sure of.
        unsafe { std::mem::transmute::<*const dyn AnyValue, Parts>(value) }
    }

    /// # Safety
    /// The operations are those of the value at `place`, which lives for `'a`.
    #[inline(always)]
    unsafe fn whole<'a>(self) -> &'a dyn AnyValue {
        // SAFETY: the caller's, and as in `of`.
        unsafe { &*std::mem::transmute::<Parts, *const dyn AnyValue>(self) }
    }
}

/// The language does not say which of the two words of such a pointer comes first. With a compiler that has them the other way round this does not
/// build: a value is read here from the word that is its place, and the compiler reads no value from a table of operations.
const _: () = {
    const KNOWN: u64 = 0x0123_4567_89ab_cdef;
    // SAFETY: the place of a value that is there for the whole program.
    assert!(unsafe { *Parts::of(&KNOWN).place.cast::<u64>() } == KNOWN);
};

/// The comparison of two values of the type `T`: all that is left of [`AnyValue::any_value_eq`] for each type. Types that compare in the same way
/// (the handles of every class compare their addresses) have one body, because it names no type. It is handed along and has no entry in the table of
/// each type: there are about 800 of those tables in the smallest program.
///
/// # Safety
/// `value` and `other` point to values of `T` that live for the call.
unsafe fn same_value<T: PartialEq + 'static>(value: *const (), other: *const ()) -> bool {
    // SAFETY: the caller's.
    unsafe { value_equals(&*value.cast::<T>(), &*other.cast::<T>()) }
}

/// Whether `other` holds a value of the type of the value at `place` that equals it: the type check of [`AnyValue::any_value_eq`], out of
/// line, so that each of its copies is this call (#566). Nearly all are of one type, which their table of operations says. Otherwise `other` is of
/// another type, or of the same one with a table that is there more than once, or stands for a value elsewhere (`EnumMemberValue`), which is asked last.
///
/// # Safety
/// The operations are those of the value at `place`, by the implementation for every `PartialEq` type, which is the value itself. `same` compares
/// two values of its type.
#[inline(never)]
unsafe fn equals_of_one_type(place: *const (), other: &dyn AnyValue, operations: *const (), same: unsafe fn(*const (), *const ()) -> bool) -> bool {
    let others = Parts::of(other);
    if others.operations == operations {
        // SAFETY: one table of operations, and so one type.
        return unsafe { same(place, others.place) };
    }
    // SAFETY: the caller's.
    let own: &dyn Any = unsafe { Parts { place, operations }.whole() };
    let id = own.type_id();
    if (other as &dyn Any).type_id() == id {
        // SAFETY: of the type of the value.
        return unsafe { same(place, others.place) };
    }
    match other.any_value_held() {
        // SAFETY: the caller's.
        Some(held) => unsafe { equals_what_is_held(place, held, &id, same) },
        None => false,
    }
}

/// [`equals_of_one_type`] with the value that the other one stands for. By itself, so that nothing is kept for it where there is none.
///
/// # Safety
/// `id` is the type of the value at `place`, and `same` compares two values of it.
#[cold]
#[inline(never)]
unsafe fn equals_what_is_held(place: *const (), held: &dyn Any, id: &TypeId, same: unsafe fn(*const (), *const ()) -> bool) -> bool {
    // SAFETY: the caller's, and what is held is of this type.
    held.type_id() == *id && unsafe { same(place, std::ptr::from_ref(held).cast()) }
}

/// Deviation (DEVIATIONS.md, Property system): the comparer of the reference
/// in place of `PartialEq` alone.
///
/// Whether two property values are equal as the reference compares them
/// (`EqualityComparer<T>.Default.Equals`, and `object.Equals` for boxed
/// values): `==`, and a floating-point value that is not a number equals
/// another that is not a number, bare or nullable. With `==` alone a value
/// store whose value is NaN (a `Width` that is not set) reports a change
/// every time the value is set again.
#[inline]
pub fn value_equals<T: PartialEq + 'static>(a: &T, b: &T) -> bool {
    a == b || both_not_a_number(a, b)
}

#[inline(always)]
fn both_not_a_number<T: 'static>(a: &T, b: &T) -> bool {
    // Compare `TypeId` directly before touching values: for every non-float type (99.9% of
    // monomorphizations) the compiler constant-folds this to `false` without constructing
    // `&dyn Any` fat pointers or vtables (previously 7.2% of unoptimized LLVM IR).
    let tid = TypeId::of::<T>();
    if tid == TypeId::of::<f64>() {
        // SAFETY: `tid == TypeId::of::<f64>()`.
        let (a, b) = unsafe { (&*(a as *const T as *const f64), &*(b as *const T as *const f64)) };
        return a.is_nan() && b.is_nan();
    }
    if tid == TypeId::of::<f32>() {
        // SAFETY: `tid == TypeId::of::<f32>()`.
        let (a, b) = unsafe { (&*(a as *const T as *const f32), &*(b as *const T as *const f32)) };
        return a.is_nan() && b.is_nan();
    }
    if tid == TypeId::of::<Option<f64>>() {
        // SAFETY: `tid == TypeId::of::<Option<f64>>()`.
        let (a, b) = unsafe { (&*(a as *const T as *const Option<f64>), &*(b as *const T as *const Option<f64>)) };
        return matches!((a, b), (Some(a), Some(b)) if a.is_nan() && b.is_nan());
    }
    if tid == TypeId::of::<Option<f32>>() {
        // SAFETY: `tid == TypeId::of::<Option<f32>>()`.
        let (a, b) = unsafe { (&*(a as *const T as *const Option<f32>), &*(b as *const T as *const Option<f32>)) };
        return matches!((a, b), (Some(a), Some(b)) if a.is_nan() && b.is_nan());
    }
    false
}

#[cfg(test)]
crate::ferro_thread_local! {
    /// How often a value was asked where it has one of a type.
    pub(crate) static PLACES_ASKED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

impl dyn AnyValue {
    /// The contained value as [`Any`], for downcasting.
    #[inline]
    pub fn as_any(&self) -> &dyn Any {
        match self.any_value_held() {
            Some(held) => held,
            None => self,
        }
    }

    /// Where the contained value is if it is of the type `id`, or null: the one body of
    /// [`is`](Self::is) and [`downcast_ref`](Self::downcast_ref) for every type. The type of the
    /// value itself is asked first, so a value of the type is found with one call through its table.
    #[inline(never)]
    pub(crate) fn place_of(&self, id: TypeId) -> *const () {
        #[cfg(test)]
        PLACES_ASKED.set(PLACES_ASKED.get() + 1);
        let own: &dyn Any = self;
        if own.type_id() == id {
            return std::ptr::from_ref(own).cast();
        }
        match self.any_value_held() {
            Some(held) if held.type_id() == id => std::ptr::from_ref(held).cast(),
            _ => std::ptr::null(),
        }
    }

    /// The [`TypeId`] of the contained value.
    #[inline]
    pub fn value_type_id(&self) -> TypeId {
        self.as_any().type_id()
    }

    /// The name of the type of the contained value: the one Rust has for it,
    /// or the one of the original with the feature `original-names`.
    #[inline]
    pub fn type_name(&self) -> &'static str {
        match self.any_value_type_name() {
            "" => crate::type_names::name_of(self.value_type_id(), ""),
            name => name,
        }
    }

    /// Whether the contained value is of type `T`.
    #[inline]
    pub fn is<T: 'static>(&self) -> bool {
        !self.place_of(TypeId::of::<T>()).is_null()
    }

    /// The contained value, if it is of type `T`.
    #[inline]
    pub fn downcast_ref<T: 'static>(&self) -> Option<&T> {
        // SAFETY: a place that is not null is that of a value of the type, which `self` holds.
        unsafe { self.place_of(TypeId::of::<T>()).cast::<T>().as_ref() }
    }

    /// Compares with another untyped value: equal if both hold the same type
    /// and the values are equal.
    #[inline]
    pub fn value_eq(&self, other: &dyn AnyValue) -> bool {
        self.any_value_eq(other)
    }
}

impl PartialEq for dyn AnyValue {
    fn eq(&self, other: &Self) -> bool {
        self.value_eq(other)
    }
}

impl fmt::Debug for dyn AnyValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "AnyValue<{}>", self.type_name())
    }
}

/// An untyped, shared property value. The contained value is always exactly
/// of the property's value type (or one of the marker types
/// [`UnsetValueType`] and [`DoNothingType`]).
pub type BoxedValue = Rc<dyn AnyValue>;

/// A member of an enumeration as an untyped value: the member at `index` of the table of the
/// enumeration ([`EnumMembers`]), the static values of its type. Boxing a member from its numeric
/// value ([`box_enum_member`]) is then the same code for every enumeration, with no instance of
/// [`AnyValue`] for each type.
///
/// For every untyped operation the box is the member itself: [`as_any`](dyn AnyValue::as_any)
/// is the static value, a value of the enumeration type, so that `downcast_ref`, `is` and
/// `value_type_id` see the type of the enumeration, and a value of the type compares equal to it.
/// Two values of an enumeration are equal when their numeric values are, as the property store
/// compares them ([`EnumValue`](crate::EnumValue)).
///
/// It implements no `PartialEq` of its own: it is a value of the enumeration, not a type of its
/// own, and [`AnyValue`] is implemented here instead of by the implementation for every
/// `PartialEq` type.
struct EnumMemberValue {
    members: &'static EnumMembers,
    index: u32,
}

impl AnyValue for EnumMemberValue {
    #[inline]
    fn any_value_held(&self) -> Option<&dyn Any> {
        // SAFETY: `box_enum_member` checks the index.
        Some(unsafe { self.members.get_unchecked(self.index as usize) })
    }

    fn any_value_eq(&self, other: &dyn AnyValue) -> bool {
        self.members.number_of(other.as_any()) == self.members.number(self.index as usize)
    }

    fn any_value_type_name(&self) -> &'static str {
        if cfg!(feature = "original-names") {
            ""
        } else {
            self.members.type_name()
        }
    }
}

/// The member at `index` of the table of an enumeration as an untyped value, a box of the member
/// itself (see `EnumMemberValue`), one for the thread: the same code for every enumeration. `None`
/// for an index that is no member.
#[inline(never)]
pub(crate) fn box_enum_member(members: &'static EnumMembers, index: usize) -> Option<BoxedValue> {
    let index = u32::try_from(index).ok().filter(|&index| (index as usize) < members.len())?;
    let make = || -> BoxedValue { Rc::new(EnumMemberValue { members, index }) };
    Some(crate::property_store::shared_boxes::enum_member(std::ptr::from_ref(members).cast::<()>().addr(), index, make))
}

/// Lends the member with `number` of the table of an enumeration to `f` as an untyped value: the
/// same code for every enumeration, as for [`box_enum_member`].
#[inline(never)]
pub(crate) fn lend_enum_member(members: &'static EnumMembers, number: i64, f: &mut dyn FnMut(&dyn AnyValue)) {
    let index = members.index_of(number).expect("a stored number of an enumeration is one of a member");
    f(&EnumMemberValue { members, index: index as u32 });
}

/// The type of the marker value that represents an unset property value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnsetValueType;

impl fmt::Display for UnsetValueType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("(unset)")
    }
}

/// The type of the marker value that tells a binding target to do nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DoNothingType;

impl fmt::Display for DoNothingType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("(do nothing)")
    }
}

/// A callback invoked before and after a property change notification is
/// raised on an object (`true` before, `false` after).
pub type NotifyingCallback = Box<dyn Fn(&FerroObject, bool)>;

// Installed only by an explicit inheritance registration. The property owns
// this capability; its metadata may be overridden without changing whether
// the property inherits or which Rust value type its entries contain.
pub(crate) type InheritedValueChanged = fn(
    &dyn EffectiveValueDyn,
    &FerroObject,
    Option<&dyn EffectiveValueDyn>,
    Option<&dyn EffectiveValueDyn>,
);

/// The destination of an untyped value: a box of its own, which takes
/// a copy of the payload when it is of the property's value type. The slot of
/// the type-erased binding observers, which keep their values boxed; the copy
/// is the [`route_box_value`](PropertyRoutes::route_box_value) of the
/// property.
pub(crate) struct BoxedPayloadSlot {
    routes: &'static dyn PropertyRoutes,
    value: Option<BoxedValue>,
}

impl BoxedPayloadSlot {
    #[inline]
    pub(crate) fn new(property: &FerroProperty) -> Self {
        Self { routes: property.routes(), value: None }
    }

    /// The copy of the payload, if there is one.
    #[inline]
    pub(crate) fn into_value(self) -> Option<BoxedValue> {
        self.value
    }

    /// Stores a copy of `value` if it is of the value type of the property (and nothing
    /// otherwise); whether it was.
    pub(crate) fn copy_payload(&mut self, value: &dyn Any) -> bool {
        self.value = self.routes.route_box_value(value);
        self.value.is_some()
    }
}

/// `value` in a box that holds the value itself, if it is a value of the value type of `property`: the box as it is, or, for a value the
/// box holds elsewhere (the static member of an enumeration made from its numeric value, `EnumMemberValue`), a copy in a box of the value
/// type. What hands a box on to [`take_boxed_value`] calls it, compiled once. The type of the box itself is asked first, which is that of
/// the property for nearly every value: one call through its table.
#[inline]
pub(crate) fn own_box(property: &FerroProperty, value: &BoxedValue) -> Option<BoxedValue> {
    let own: &dyn Any = &**value;
    if own.type_id() == property.property_type { Some(value.clone()) } else { copy_held_value(property, value) }
}

// A styled property of an enumeration reads the member wherever it is.
#[inline(never)]
fn copy_held_value(property: &FerroProperty, value: &BoxedValue) -> Option<BoxedValue> {
    // Asked of the value and not of its handle, which is a value as well and stands for none.
    let held = (**value).any_value_held().filter(|held| (**held).type_id() == property.property_type)?;
    if property.members.is_some() && !property.is_direct {
        return Some(value.clone());
    }
    Some(property.routes().route_box_value(held).unwrap_or_else(|| value.clone()))
}

/// The value of `value` if it holds exactly a `T`: moved out of the box when
/// no one else holds it, else a clone. The typed end of the type-erased
/// binding observers, which hand a box they made themselves (the copy of a
/// converted or notified value) without a second copy, or a box of the value
/// type ([`own_box`]).
pub(crate) fn take_boxed_value<T: PropertyValue>(value: BoxedValue) -> Option<T> {
    let value: Rc<dyn Any> = value;
    let value = value.downcast::<T>().ok()?;
    Some(Rc::try_unwrap(value).unwrap_or_else(|value| T::clone(&value)))
}

/// The parts of `value` if it is a `BindingValue<T>`, with its value copied
/// into a box of its own: the binding value case of an untyped binding, the
/// one that names `T` (see
/// [`route_unpack_binding_value`](PropertyRoutes::route_unpack_binding_value)).
pub(crate) fn unpack_binding_value<T: PropertyValue>(value: &dyn Any) -> Option<BindingValue<BoxedValue>> {
    let value = value.downcast_ref::<BindingValue<T>>()?;
    let payload = value.has_value().then(|| Rc::new(value.value().clone()) as BoxedValue);
    Some(BindingValue::from_notification_parts(value.value_type(), payload, value.error().cloned()))
}

/// Copies `value`, converted to the value type of `property`: the implicit conversion (the `TryConvert` of the property, see
/// [`ValueTypes::try_convert_implicit`](crate::data::core::ValueTypes::try_convert_implicit)) and what becomes of its box, once.
#[inline(never)]
pub(crate) fn copy_converted_property_value(
    property: &FerroProperty,
    value: &dyn Any,
    copy_value: &mut BoxedPayloadSlot,
) -> bool {
    let Some(converted) = crate::data::core::ValueTypes::try_convert_implicit(value, property.property_type()) else {
        return false;
    };
    let copied = copy_value.copy_payload(converted.as_any());
    // A converter's temporary may have an observable destructor. Release it
    // before validation, coercion or publication; it also drops if Clone panics.
    drop(converted);
    copied
}

/// Untyped operations that a property routes to its typed implementation: only what depends on the value type. What the untyped access to a
/// property does beside them is written once, for the styled properties and for the direct ones (`crate::direct_property`).
pub(crate) trait PropertyRoutes {
    fn route_get_value(&'static self, o: &FerroObject) -> BoxedValue;
    fn route_get_default_value(&'static self, type_: &'static TypeInfo) -> BoxedValue;
    fn route_get_metadata(&'static self, type_: &'static TypeInfo) -> FerroPropertyMetadata;
    fn route_unregister(&'static self, type_: &'static TypeInfo);
    /// Clones `value`, which must hold exactly the property's value type `T`,
    /// into `out`, which must be an `&mut Option<S>`: `S` is the type the value
    /// store keeps values of `T` as ([`StyledValue::Storage`](crate::StyledValue::Storage)),
    /// `T` itself for a direct property. Returns false if either has a
    /// different type.
    fn route_copy_value(&'static self, value: &dyn Any, out: &mut dyn Any) -> bool;
    /// Calls `f` with `old` and `new`, values of the type the value store
    /// keeps values of the property as, as values of the property's value
    /// type: the values of a change notification of a styled property whose
    /// value type is kept as a value of another type
    /// ([`StyledValue::SHARED_STORAGE`](crate::StyledValue::SHARED_STORAGE)).
    fn route_with_values(
        &'static self,
        old: Option<&dyn Any>,
        new: &dyn Any,
        f: &mut dyn FnMut(Option<&dyn Any>, &dyn Any),
    ) {
        f(old, new)
    }
    /// Clones `value`, which must hold exactly the property's value type `T`,
    /// into a box of its own. `None` if it has a different type.
    fn route_box_value(&'static self, value: &dyn Any) -> Option<BoxedValue>;
    /// Whether the metadata of the property for the type of `owner` enables
    /// data validation; read without copying the metadata. The binding
    /// observers of untyped sources read it once, when they are created.
    fn route_enable_data_validation(&'static self, owner: &FerroObject) -> Option<bool>;
    /// The parts of `value` if it is a `BindingValue<T>` of the property's
    /// value type `T`, with the value in a box of its own; `None` if it is not.
    fn route_unpack_binding_value(&'static self, value: &dyn Any) -> Option<BindingValue<BoxedValue>>;
    /// Sets the local value of a styled property from a box that holds exactly
    /// the property's value type: the typed `set_local_value` of the store,
    /// for an untyped local binding. Only supported by styled properties.
    fn route_set_local_value(&'static self, _o: &FerroObject, _value: BoxedValue) {
        crate::refuse!(NotSupported, return, "not supported for direct properties");
    }
    /// Calls the setter of a direct property with what `input` names; `false` where that has no value of the value type of the property, and
    /// nothing is done. Only supported by direct properties.
    fn route_write_direct(&'static self, _o: &FerroObject, _input: DirectInput<'_>) -> bool {
        crate::refuse!(NotSupported, return false, "not supported for styled properties");
    }
}

type ChangedHandler = dyn for<'a, 'b> Call1<&'a FerroPropertyChangedEventArgs<'b>, ()>;

/// The stream of change notifications of a property across all objects.
pub struct PropertyChangedObservable {
    /// The handlers, made with the first one: a thread has every property of the types it uses, and most of them never have a handler.
    known: OnceCell<Box<PropertyHandlers>>,
    /// Who hears a change of the property that reaches an object from an ancestor: kept for a
    /// property that inherits only.
    hearing: Option<Box<Hearing>>,
    /// What a change does to the objects of a class, `None` where somebody hears it: kept as the routes are.
    #[cfg(feature = "language-binding")]
    settled: ByClass<Option<Settled>>,
    /// The change handlers of a class that do something with a change (`language_binding::find_layers`), for the classes whose objects had one that is
    /// not settled.
    #[cfg(feature = "language-binding")]
    layers: ByClass<Option<Rc<[crate::language_binding::Handler]>>>,
}

/// The handlers of a property that has any, or had.
struct PropertyHandlers {
    handlers: HandlerList<ChangedHandler>,
    /// The class each handler is for, `None` for one that hears every object.
    targets: RefCell<smallvec::SmallVec<[(u64, Option<&'static TypeIdentity>); 4]>>,
    /// Change routes: for a class of the objects that changed, the handlers that are for it, in their order. Made the
    /// first time an object of the class changes and kept until a handler comes or goes. An addition (FerroUI, a
    /// deviation of cost only): the reference asks every handler whether the object is of its class.
    routes: ByClass<Rc<[Rc<ChangedHandler>]>>,
    /// The handlers by their tokens, the class each is for and what it does, 0 where that is not known.
    #[cfg(feature = "language-binding")]
    effects: RefCell<Vec<(u64, Option<&'static TypeIdentity>, u8)>>,
}

#[cfg(test)]
crate::ferro_thread_local! {
    static ROUTES_MADE: Cell<u32> = const { Cell::new(0) };
}

/// How often this thread made the route of a property for a class.
#[cfg(test)]
pub(crate) fn routes_made() -> u32 {
    ROUTES_MADE.with(Cell::get)
}

/// What a property knows by class, in the order of the addresses of the classes: an application changes a property as the bounds of an element on
/// objects of a hundred classes, and each change looks for its class.
struct ByClass<T>(RefCell<Vec<(&'static TypeInfo, T)>>);

impl<T: Clone> ByClass<T> {
    const fn new() -> Self {
        Self(RefCell::new(Vec::new()))
    }

    #[inline]
    fn place(known: &[(&'static TypeInfo, T)], class: &'static TypeInfo) -> Result<usize, usize> {
        known.binary_search_by_key(&std::ptr::from_ref(class).addr(), |(class, _)| std::ptr::from_ref(*class).addr())
    }

    #[inline]
    fn get(&self, class: &'static TypeInfo) -> Option<T> {
        let known = self.0.borrow();
        Self::place(&known, class).ok().map(|at| known[at].1.clone())
    }

    fn keep(&self, class: &'static TypeInfo, value: T) {
        let mut known = self.0.borrow_mut();
        match Self::place(&known, class) {
            Ok(at) => known[at].1 = value,
            Err(at) => known.insert(at, (class, value)),
        }
    }

    fn clear(&self) {
        self.0.borrow_mut().clear();
    }
}

/// All that a change of a property does to an object of a class that does not hear it.
#[cfg(feature = "language-binding")]
#[derive(Clone, Copy)]
pub(crate) struct Settled {
    /// What it has an effect on (`language_binding::MEASURE` and its neighbours).
    pub effects: u8,
    /// Where a class reacts to it for some of its objects: whether it does for one.
    pub unless: Option<Question>,
    /// The objects below inherit the value: who writes it without a change that is raised would leave them out.
    pub is_inherited: bool,
}

#[cfg(feature = "language-binding")]
impl Settled {
    /// The effects, where neither the object nor the value has to be asked for them, and no other object has the value.
    pub fn plain_effects(self) -> Option<u8> {
        (self.unless.is_none() && !self.is_inherited && self.effects & (crate::language_binding::FOLLOWED | crate::language_binding::PLACED) == 0).then_some(self.effects)
    }
}

/// Whether a change of an inherited property that reaches an object from an ancestor is heard
/// by an object of a class.
#[derive(Clone, Copy)]
enum Heard {
    /// No handler of the class reacts to the property and the property has no handler for it.
    No,
    Yes,
    /// Only while the question is `true` for the object (`InheritedReaction::While`, a class
    /// handler with a condition).
    One(Question),
    /// Only while one of several questions is: their place in `Hearing::asked`.
    While(u16),
}

/// A place of `Hearing::recent`: a class and its answer in two words.
#[derive(Clone, Copy)]
struct Place {
    /// The address of the class, 0 where there is none, and which answer it has in the 16 bits above that no address of a static uses. A class whose
    /// address does use them equals no place, and is answered by the map.
    class: u64,
    /// The one question of the class.
    question: Option<Question>,
}

impl Place {
    const EMPTY: Self = Self { class: 0, question: None };
    const ADDRESS_BITS: u32 = 48;
    /// The answers that are not a place in `Hearing::asked`: no, yes and one question.
    const PLAIN: u16 = 3;

    fn new(class: *const TypeInfo, heard: Heard) -> Self {
        let (answer, question) = match heard {
            Heard::No => (0, None),
            Heard::Yes => (1, None),
            Heard::One(question) => (2, Some(question)),
            Heard::While(questions) => (Self::PLAIN + questions, None),
        };
        Self { class: Self::address(class.addr() as u64) | u64::from(answer) << Self::ADDRESS_BITS, question }
    }

    #[inline]
    fn address(class: u64) -> u64 {
        class & ((1 << Self::ADDRESS_BITS) - 1)
    }

    #[inline]
    fn is_empty(self) -> bool {
        self.class == 0
    }

    #[inline]
    fn is_of(self, class: *const TypeInfo) -> bool {
        Self::address(self.class) == class.addr() as u64
    }

    #[inline]
    fn heard(self) -> Heard {
        match (self.class >> Self::ADDRESS_BITS) as u16 {
            0 => Heard::No,
            1 => Heard::Yes,
            2 => self.question.map_or(Heard::Yes, Heard::One),
            several => Heard::While(several - Self::PLAIN),
        }
    }
}

/// A question to an object about a property.
pub(crate) type Question = fn(&FerroObject, &'static FerroProperty) -> bool;

/// The questions kept for a class: more than these are answered with yes.
pub(crate) type Questions = [Option<Question>; 3];

/// What is known of who hears a change of an inherited property (FerroUI deviation,
/// desktop-performance.md section 9.101). The answers are for a class; they are made when a
/// class is first asked for and dropped when a handler of the property comes or goes.
struct Hearing {
    /// The class each handler of the property is for, with its token (`None` for a handler of
    /// every class), and the question it asks an object before it runs, where it has one.
    targets: RefCell<Vec<(u64, Option<&'static TypeIdentity>, Option<Question>)>>,
    /// The answers for the classes asked last: a walk over a tree asks for a handful of classes
    /// in turn. A class sits at the place made of a few bits of its address times `salt`, or at
    /// the next one, which are compared inline. When a class finds both of its places taken by
    /// others, another multiplier is chosen that gives every class known a place of its own two
    /// (#1736), so which classes share a place does not depend on where the link puts their type
    /// information, and up to `PLACED` classes never reach `by_class` again (#1059). The first class
    /// after those that finds both of its places taken empties the places once, and from then on
    /// every class sits at one of its own two, on the path it had before.
    recent: [Cell<Place>; RECENT],
    /// The multiplier of the addresses of the classes that makes their places.
    salt: Cell<u64>,
    by_class: RefCell<HashMap<*const TypeInfo, Heard, BuildHasherDefault<ClassHasher>>>,
    /// More classes are known than there are places: each class sits at one of its own two.
    spilled: Cell<bool>,
    /// The questions of the classes that have some.
    asked: RefCell<Vec<Questions>>,
    /// The questions that reached `by_class`.
    #[cfg(test)]
    past_recent: Cell<u32>,
}

/// The places of `Hearing::recent`.
const RECENT: usize = 16;

/// So many classes get a place of their own two each.
const PLACED: usize = 12;

/// The multiplier a `Hearing` starts with (the golden ratio, odd).
const FIRST_SALT: u64 = 0x9E37_79B9_7F4A_7C15;

/// How many other multipliers are tried for a class whose two places are taken. With `PLACED`
/// classes, about one multiplier in eleven places each at one of its own two in turn; with
/// fewer, more do. With as many classes as places it would be one in two thousand.
const SALTS_TRIED: u64 = 1024;

/// The first place of a class in `Hearing::recent`: the top bits of its address times `salt`.
#[inline]
fn recent_place(class: *const TypeInfo, salt: u64) -> usize {
    place_of_address(class.addr() as u64, salt)
}

#[inline]
fn place_of_address(class: u64, salt: u64) -> usize {
    (class.wrapping_mul(salt) >> (u64::BITS - RECENT.trailing_zeros())) as usize
}

/// The second place of a class whose first place is `place`.
#[inline]
fn second_recent_place(place: usize) -> usize {
    (place + 1) & (RECENT - 1)
}

/// The hash of the address of the type information of a class: the addresses of statics, which
/// differ above their alignment.
#[derive(Default)]
struct ClassHasher(u64);

impl Hasher for ClassHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 = (self.0 << 8) | u64::from(*byte);
        }
    }

    fn write_usize(&mut self, address: usize) {
        self.0 = (address as u64 >> 3).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
}

impl Hearing {
    fn new() -> Self {
        Self {
            targets: RefCell::new(Vec::new()),
            recent: std::array::from_fn(|_| Cell::new(Place::EMPTY)),
            salt: Cell::new(FIRST_SALT),
            by_class: RefCell::new(HashMap::default()),
            spilled: Cell::new(false),
            asked: RefCell::new(Vec::new()),
            #[cfg(test)]
            past_recent: Cell::new(0),
        }
    }

    /// Empties the places of `recent`.
    #[inline(never)]
    fn empty_places(&self) {
        for recent in &self.recent {
            recent.set(Place::EMPTY);
        }
    }

    /// Forgets every class: called where the handlers of the property change. One copy, out of
    /// line: its callers are not on a path that runs often.
    #[inline(never)]
    fn forget(&self) {
        self.empty_places();
        self.by_class.borrow_mut().clear();
        self.spilled.set(false);
        self.asked.borrow_mut().clear();
    }

    fn handler_added(&self, token: u64, target: Option<&'static TypeIdentity>, question: Option<Question>) {
        self.targets.borrow_mut().push((token, target, question));
        self.forget();
    }

    fn handler_removed(&self, token: u64) {
        self.targets.borrow_mut().retain(|(candidate, _, _)| *candidate != token);
        self.forget();
    }

    /// The answer for a class: one comparison when it sits at its first place, a second one
    /// when it sits at the next. Both stay inline, since a walk over a tree whose classes share
    /// a place finds one of them at its second place at every step.
    #[inline]
    fn of_class(&self, class: &'static TypeInfo, property: &'static FerroProperty) -> Heard {
        let place = recent_place(class, self.salt.get());
        let recent = self.recent[place].get();
        if recent.is_of(class) {
            return recent.heard();
        }
        let recent = self.recent[second_recent_place(place)].get();
        if recent.is_of(class) {
            return recent.heard();
        }
        self.past_recent(place, class, property)
    }

    #[cold]
    #[inline(never)]
    fn past_recent(&self, place: usize, class: &'static TypeInfo, property: &'static FerroProperty) -> Heard {
        if !self.spilled.get() {
            return self.among_the_places(class, property);
        }
        #[cfg(test)]
        self.past_recent.set(self.past_recent.get() + 1);
        let known = self.by_class.borrow().get(&std::ptr::from_ref(class)).copied();
        let heard = known.unwrap_or_else(|| {
            let heard = self.find(class, property);
            self.by_class.borrow_mut().insert(class, heard);
            heard
        });
        self.remember(place, class, heard);
        heard
    }

    /// The answer for a class asked for the first time while every class known has a place:
    /// each sits at one of its own two, so a class at neither is new. It goes to an empty one of
    /// its places; where both are taken, another multiplier gives every class a place of its own
    /// two ([`place_anew`](Self::place_anew)). Past `PLACED` classes, or where no multiplier
    /// tried does, the places are emptied once, and from then on [`past_recent`](Self::past_recent)
    /// answers from the map.
    #[inline(never)]
    fn among_the_places(&self, class: &'static TypeInfo, property: &'static FerroProperty) -> Heard {
        #[cfg(test)]
        self.past_recent.set(self.past_recent.get() + 1);
        let heard = self.find(class, property);
        self.by_class.borrow_mut().insert(class, heard);
        if !self.take_place(class, heard) && !self.place_anew() {
            self.spilled.set(true);
            self.empty_places();
            // At its first place: every place is empty.
            self.take_place(class, heard);
        }
        heard
    }

    /// Puts a class at an empty one of its two places for the multiplier of the table; `false`
    /// where both are taken.
    #[inline(never)]
    fn take_place(&self, class: *const TypeInfo, heard: Heard) -> bool {
        let first = recent_place(class, self.salt.get());
        let second = second_recent_place(first);
        let place = if self.recent[first].get().is_empty() {
            first
        } else if self.recent[second].get().is_empty() {
            second
        } else {
            return false;
        };
        self.recent[place].set(Place::new(class, heard));
        true
    }

    /// Looks for a multiplier that gives every class known a place of its own two, taken in turn
    /// (its first where that is free, else its second), and places them so. The map holds every
    /// class known, the one that found both of its places taken included. `false` where there are
    /// more classes than `PLACED` or none of the multipliers tried does.
    #[cold]
    #[inline(never)]
    fn place_anew(&self) -> bool {
        let by_class = self.by_class.borrow();
        if by_class.len() > PLACED {
            return false;
        }
        for _ in 0..SALTS_TRIED {
            self.salt.set(self.salt.get().wrapping_add(FIRST_SALT << 1) | 1);
            self.empty_places();
            if by_class.iter().all(|(class, heard)| self.take_place(*class, *heard)) {
                return true;
            }
        }
        false
    }

    /// Keeps the answer for a class at an empty one of its two places, else at the first. What
    /// the first place held moves to the second when that is a place of its class too; a class
    /// visiting from the place before could not be found there, and is dropped.
    fn remember(&self, place: usize, class: *const TypeInfo, heard: Heard) {
        let first = &self.recent[place];
        let second = &self.recent[second_recent_place(place)];
        let (held, new) = (first.get(), Place::new(class, heard));
        if held.is_empty() {
            first.set(new);
        } else if second.get().is_empty() {
            second.set(new);
        } else {
            if place_of_address(Place::address(held.class), self.salt.get()) == place {
                second.set(held);
            }
            first.set(new);
        }
    }

    #[cold]
    #[inline(never)]
    fn ask(&self, questions: u16, object: &FerroObject, property: &'static FerroProperty) -> bool {
        let [first, second, third] = self.asked.borrow()[usize::from(questions)];
        let says = |question: Option<Question>| question.is_some_and(|question| question(object, property));
        says(first) || says(second) || says(third)
    }

    #[inline(never)]
    fn find(&self, class: &'static TypeInfo, property: &'static FerroProperty) -> Heard {
        let mut questions: Questions = [None; 3];
        let mut asked = 0;
        let mut ask = |question: Question| {
            let kept = asked < questions.len();
            if kept {
                questions[asked] = Some(question);
                asked += 1;
            }
            kept
        };
        // The handlers of the property for the class, or for every class.
        for (_, target, question) in self.targets.borrow().iter() {
            if target.is_none_or(|target| class.derives_from(target)) {
                match question {
                    Some(question) if ask(*question) => {}
                    _ => return Heard::Yes,
                }
            }
        }
        // The change handlers of the class and of its base classes.
        let mut current = Some(class);
        while let Some(layer) = current {
            match layer.change_handler_layer() {
                ChangeHandlerLayer::Absent => {}
                ChangeHandlerLayer::Unknown => return Heard::Yes,
                ChangeHandlerLayer::Stated(reactions) => match reactions.reaction_to(property) {
                    InheritedReaction::Never => {}
                    InheritedReaction::Always => return Heard::Yes,
                    InheritedReaction::While(question) => {
                        if !ask(question) {
                            return Heard::Yes;
                        }
                    }
                },
            }
            current = layer.base_type();
        }
        match (asked, questions[0]) {
            (0, _) => return Heard::No,
            (1, Some(question)) => return Heard::One(question),
            _ => {}
        }
        let mut kept = self.asked.borrow_mut();
        let place = kept.iter().position(|candidate| *candidate == questions).unwrap_or_else(|| {
            kept.push(questions);
            kept.len() - 1
        });
        u16::try_from(place).ok().filter(|place| place.checked_add(Place::PLAIN).is_some()).map_or(Heard::Yes, Heard::While)
    }
}

impl PropertyChangedObservable {
    fn new(inherits: bool) -> Self {
        Self {
            known: OnceCell::new(),
            hearing: inherits.then(|| Box::new(Hearing::new())),
            #[cfg(feature = "language-binding")]
            settled: ByClass::new(),
            #[cfg(feature = "language-binding")]
            layers: ByClass::new(),
        }
    }

    /// Whether a change of the property that reaches `object` from an ancestor has anything to
    /// reach there but the listeners of the object: a handler of the property for the class of
    /// the object, or a change handler of the class that reacts to the property. `true` where
    /// that is not known.
    #[inline(always)]
    pub(crate) fn hears_inherited(&self, object: &FerroObject, property: &'static FerroProperty) -> bool {
        let Some(hearing) = &self.hearing else {
            return true;
        };
        match hearing.of_class(object.get_type(), property) {
            Heard::Yes => true,
            Heard::No => false,
            Heard::One(question) => question(object, property),
            Heard::While(questions) => hearing.ask(questions, object, property),
        }
    }

    /// Whether an object of `class` may hear a change of the property that reaches it from an ancestor, as far as the class goes: where it may,
    /// [`hears_inherited`](Self::hears_inherited) is asked for the object. `asks` answers for a condition of a class or of a handler: whether an object
    /// has to be asked it.
    #[cfg(feature = "language-binding")]
    pub(crate) fn may_hear_inherited(&self, class: &'static TypeInfo, property: &'static FerroProperty, asks: impl Fn(Question) -> bool) -> bool {
        self.questions_to(class, property).is_none_or(|questions| questions.into_iter().flatten().any(asks))
    }

    /// The questions to an object of `class` that say whether it hears such a change, one of which is enough; `None` where it hears it in any case.
    #[cfg(feature = "language-binding")]
    pub(crate) fn questions_to(&self, class: &'static TypeInfo, property: &'static FerroProperty) -> Option<Questions> {
        let hearing = self.hearing.as_ref()?;
        match hearing.of_class(class, property) {
            Heard::Yes => None,
            Heard::No => Some(Questions::default()),
            Heard::One(question) => Some([Some(question), None, None]),
            Heard::While(questions) => Some(hearing.asked.borrow()[usize::from(questions)]),
        }
    }

    fn subscribe_for(
        &'static self,
        target: Option<&'static TypeIdentity>,
        question: Option<Question>,
        handler: Rc<ChangedHandler>,
    ) -> Subscription {
        let known = self.known.get_or_init(PropertyHandlers::none);
        let token = known.add(target, handler);
        if let Some(hearing) = &self.hearing {
            hearing.handler_added(token, target, question);
        }
        #[cfg(feature = "language-binding")]
        {
            self.settled.clear();
            crate::language_binding::advance_hearing();
        }
        Subscription::new(Disposable::create(move || {
            known.remove(token);
            #[cfg(feature = "language-binding")]
            {
                self.settled.clear();
                crate::language_binding::advance_hearing();
            }
            if let Some(hearing) = &self.hearing {
                hearing.handler_removed(token);
            }
        }))
    }

    /// Whether the property has class-wide observers. Controls with expensive
    /// computed values can avoid materializing notification values when no
    /// object or property observer exists.
    pub fn has_observers(&self) -> bool {
        self.known.get().is_some_and(|known| !known.handlers.is_empty())
    }

    /// Whether a handler ever came.
    #[cfg(test)]
    pub(crate) fn has_room_for_handlers(&self) -> bool {
        self.known.get().is_some()
    }

    /// Subscribes to changes of the property on any object.
    ///
    /// Dropping the returned guard removes the handler; call
    /// [`detach`](Subscription::detach) to keep it for the life of the
    /// property.
    pub fn subscribe(&'static self, handler: impl Fn(&FerroPropertyChangedEventArgs<'_>) + 'static) -> Subscription {
        self.subscribe_for(None, None, Rc::new(handler))
    }

    /// Subscribes a handler that is only invoked for objects of class
    /// `TTarget` (or classes derived from it).
    ///
    /// Dropping the returned guard removes the handler; call
    /// [`detach`](Subscription::detach) to keep it for the life of the
    /// property, as a class handler registered once for its class does.
    pub fn add_class_handler<TTarget: ObjectType>(
        &'static self,
        handler: impl Fn(&TTarget, &FerroPropertyChangedEventArgs<'_>) + 'static,
    ) -> Subscription {
        self.subscribe_for(
            Some(TTarget::IDENTITY),
            None,
            Rc::new(move |e: &FerroPropertyChangedEventArgs<'_>| {
                if let Some(target) = e.sender().downcast_ref::<TTarget>() {
                    handler(target, e);
                }
            }),
        )
    }

    /// As [`add_class_handler`](Self::add_class_handler), for a handler that does nothing but make something of the
    /// object invalid: `effect` (`language_binding::MEASURE` and its neighbours) says what: 1 the measure, 2 the arrangement, 4 the drawing, 8 what
    /// the compositor reads. With `FOLLOWED` (0x80) where it also looks at the value, and `PLACED` (16) where it takes note of new bounds.
    pub(crate) fn add_class_effect<TTarget: ObjectType>(
        &'static self,
        effect: u8,
        handler: impl Fn(&TTarget, &FerroPropertyChangedEventArgs<'_>) + 'static,
    ) -> Subscription {
        let added = self.add_class_handler::<TTarget>(handler);
        #[cfg(feature = "language-binding")]
        if self.state_effect(effect) {
            self.settled.clear();
        }
        #[cfg(not(feature = "language-binding"))]
        let _ = effect;
        added
    }

    /// As [`add_class_handler`](Self::add_class_handler), for the objects of a class a language binding made, which has its type at run time
    /// only. `effect` says what the handler makes of an object invalid (`language_binding::MEASURE` and its neighbours) where that is all it
    /// does, and is 0 where it does anything else.
    #[cfg(feature = "language-binding")]
    #[doc(hidden)]
    pub fn add_handler_of_class(&'static self, class: &'static crate::TypeInfo, effect: u8, handler: impl Fn(&FerroPropertyChangedEventArgs<'_>) + 'static) -> Subscription {
        let identity = class.identity();
        let added = self.subscribe_for(
            identity,
            None,
            Rc::new(move |e: &FerroPropertyChangedEventArgs<'_>| {
                if identity.is_some_and(|identity| e.sender().get_type().derives_from(identity)) {
                    handler(e);
                }
            }),
        );
        self.state_effect(effect);
        added
    }

    /// Notes what the handler that came last has an effect on. Whether there is one.
    #[cfg(feature = "language-binding")]
    fn state_effect(&self, effect: u8) -> bool {
        self.known.get().is_some_and(|known| known.effects.borrow_mut().last_mut().map(|last| last.2 = effect).is_some())
    }

    /// What the handlers of the property make invalid on an object of a class, `None` where one of them may do anything else.
    #[cfg(feature = "language-binding")]
    pub(crate) fn effects_on(&self, class: &'static TypeInfo) -> Option<u8> {
        let mut effects = 0;
        let Some(known) = self.known.get() else { return Some(effects) };
        for (_, target, effect) in known.effects.borrow().iter() {
            if target.is_none_or(|target| class.derives_from(target)) {
                if *effect == 0 {
                    return None;
                }
                effects |= effect;
            }
        }
        Some(effects)
    }

    /// What a change of `property`, whose observers these are, has an effect on for the objects of a class
    /// (`language_binding::effects_on`), kept until a handler comes or goes.
    #[cfg(feature = "language-binding")]
    #[inline]
    pub(crate) fn effects_on_class(&self, class: &'static crate::TypeInfo, property: &'static FerroProperty, is_own: fn(&crate::TypeInfo) -> bool) -> Option<u8> {
        self.settled_on_class(class, property, is_own).and_then(Settled::plain_effects)
    }

    /// As [`effects_on_class`](Self::effects_on_class), also where a handler looks at the value, or a class at the object.
    #[cfg(feature = "language-binding")]
    #[inline]
    pub(crate) fn settled_on_class(&self, class: &'static crate::TypeInfo, property: &'static FerroProperty, is_own: fn(&crate::TypeInfo) -> bool) -> Option<Settled> {
        self.settled.get(class).unwrap_or_else(|| self.find_settled_on(class, property, is_own))
    }

    /// The change handlers of a class that do something with a change of `property`, whose observers these are (`language_binding::find_layers`).
    #[cfg(feature = "language-binding")]
    #[inline]
    pub(crate) fn layers_on_class(&self, class: &'static crate::TypeInfo, property: &'static FerroProperty, is_own: fn(&crate::TypeInfo) -> bool) -> Option<Rc<[crate::language_binding::Handler]>> {
        self.layers.get(class).unwrap_or_else(|| {
            let found = crate::language_binding::find_layers(class, property, is_own);
            self.layers.keep(class, found.clone());
            found
        })
    }

    #[cfg(feature = "language-binding")]
    #[cold]
    fn find_settled_on(&self, class: &'static crate::TypeInfo, property: &'static FerroProperty, is_own: fn(&crate::TypeInfo) -> bool) -> Option<Settled> {
        let found = crate::language_binding::find_settled(class, property, is_own);
        self.settled.keep(class, found);
        found
    }

    /// Subscribes a handler that is only invoked for the objects of class `TTarget` (or of
    /// classes derived from it) that `concerns` is `true` for when the change is raised: a class
    /// handler that looks at a state of the object first and leaves where it is not concerned
    /// states that as its condition. An inherited value that reaches an object the handler is
    /// not concerned with need not be raised there for it (FerroUI addition,
    /// desktop-performance.md section 9.101). `concerns` is only asked for objects of class
    /// `TTarget`.
    pub fn add_class_handler_where<TTarget: ObjectType>(
        &'static self,
        concerns: fn(&FerroObject, &'static FerroProperty) -> bool,
        handler: impl Fn(&TTarget, &FerroPropertyChangedEventArgs<'_>) + 'static,
    ) -> Subscription {
        self.subscribe_for(
            Some(TTarget::IDENTITY),
            Some(concerns),
            Rc::new(move |e: &FerroPropertyChangedEventArgs<'_>| {
                if let Some(target) = e.sender().downcast_ref::<TTarget>() {
                    if concerns(e.sender(), e.property()) {
                        handler(target, e);
                    }
                }
            }),
        )
    }

    /// Runs the handlers of the property.
    #[inline(always)]
    pub(crate) fn notify(&self, e: &FerroPropertyChangedEventArgs<'_>) {
        if let Some(known) = self.known.get() {
            known.run_handlers(e);
        }
    }
}

impl PropertyHandlers {
    /// By itself, because a handler is added in many places.
    #[inline(never)]
    fn none() -> Box<Self> {
        Box::new(Self {
            handlers: HandlerList::new(),
            targets: RefCell::new(smallvec::SmallVec::new()),
            routes: ByClass::new(),
            #[cfg(feature = "language-binding")]
            effects: RefCell::new(Vec::new()),
        })
    }

    fn add(&self, target: Option<&'static TypeIdentity>, handler: Rc<ChangedHandler>) -> u64 {
        let token = self.handlers.add(handler);
        self.targets.borrow_mut().push((token, target));
        self.routes.clear();
        #[cfg(feature = "language-binding")]
        self.effects.borrow_mut().push((token, target, 0));
        token
    }

    fn remove(&self, token: u64) {
        self.handlers.remove(token);
        self.targets.borrow_mut().retain(|(candidate, _)| *candidate != token);
        self.routes.clear();
        #[cfg(feature = "language-binding")]
        self.effects.borrow_mut().retain(|(candidate, _, _)| *candidate != token);
    }

    #[inline(never)]
    fn run_handlers(&self, e: &FerroPropertyChangedEventArgs<'_>) {
        if self.handlers.is_empty() {
            return;
        }
        crate::perf_count!(PropertyChangesWithPropertyHandlers);
        let class = e.sender().get_type();
        let route = self.routes.get(class).unwrap_or_else(|| self.route_of(class));
        for handler in route.iter() {
            handler.run(e);
        }
    }

    /// The handlers of the property for objects of `class`, in their order, kept as its route.
    #[cold]
    fn route_of(&self, class: &'static crate::TypeInfo) -> Rc<[Rc<ChangedHandler>]> {
        #[cfg(test)]
        ROUTES_MADE.with(|made| made.set(made.get() + 1));
        let snapshot = self.handlers.snapshot();
        let route: Rc<[Rc<ChangedHandler>]> = {
            let targets = self.targets.borrow();
            snapshot
                .iter()
                .filter(|(token, _)| {
                    let target = targets.iter().find(|(candidate, _)| candidate == *token).and_then(|(_, target)| *target);
                    target.is_none_or(|target| class.derives_from(target))
                })
                .map(|(_, handler)| handler.clone())
                .collect()
        };
        self.routes.keep(class, route.clone());
        route
    }
}

crate::ferro_thread_local! {
    static NEXT_ID: Cell<u32> = const { Cell::new(0) };
}

/// The number of a new property. A property cannot leave the thread it is registered on, so each thread numbers its own from the start: the store of an
/// object has 16 bits for the number of a property with a slot, and one counter for a process ran out of them where many threads had registered theirs.
/// All crates of the framework together declare about 3,700.
///
/// The binding of .NET keeps these numbers once for a program (`PropertyPlace` in `bindings/dotnet/native/src/slots.rs`), not for each thread. That is
/// sound because a process has one UI thread for the library, which is set once (`UI_THREAD` in `src/FerroUI.CApi/thread.rs`), and every other thread is
/// refused. If the library ever gets a second UI thread, those places must not be shared between the two: two properties could have one number, and a slot
/// would be read as a value of another type. With one counter for the process the number of another thread matched no property, and nothing was read.
fn next_id() -> u32 {
    let id = NEXT_ID.get();
    debug_assert!(id < u32::from(u16::MAX), "a thread has more properties than the slots of an object tell apart");
    NEXT_ID.set(id + 1);
    id
}

/// As if the thread had registered `count` properties more.
#[cfg(test)]
pub(crate) fn skip_ids(count: u32) {
    NEXT_ID.set(NEXT_ID.get() + count);
}

/// The state of a property that the properties added to other owners share with it.
struct SharedState {
    /// The value stores that hold an effective value of the property, when it inherits: while
    /// none does, every element inherits its default, and a lookup need not walk the ancestors.
    /// An addition (FerroUI deviation, desktop-performance.md section 9.21).
    holders: Cell<u32>,
    /// The classes whose `on_property_changed` reacts to a change of the property, a bit for
    /// each ([`PropertyChangeHandler`](crate::PropertyChangeHandler)). An addition (FerroUI
    /// deviation, desktop-performance.md section 9.59).
    change_handlers: Cell<u32>,
}

/// Base class for properties: the untyped identity and description of a
/// property that can be set on a [`FerroObject`].
pub struct FerroProperty {
    name: Box<str>,
    property_type: TypeId,
    property_type_name: &'static str,
    owner_type: &'static TypeInfo,
    id: u32,
    inherits: bool,
    inherited_value_changed: Cell<Option<InheritedValueChanged>>,
    /// What the property has in common with the properties added to other owners: they are the
    /// same property.
    shared: Rc<SharedState>,
    is_attached: bool,
    is_direct: bool,
    is_read_only: bool,
    assign_binding: Cell<bool>,
    host_type: Cell<Option<&'static TypeInfo>>,
    notifying: Option<Rc<dyn Fn(&FerroObject, bool)>>,
    changed: Rc<PropertyChangedObservable>,
    routes: OnceCell<&'static dyn PropertyRoutes>,
    /// The operations of a styled property that depend on its value type
    /// ([`StyledCodec`](crate::styled_property::StyledCodec)): what its routes and the store ask
    /// of the typed property. Empty for a direct property.
    styled_codec: OnceCell<&'static dyn crate::styled_property::StyledCodec>,
    /// The members of the value type when it is an enumeration the store keeps as an
    /// [`EnumValue`](crate::EnumValue) ([`StyledValue::MEMBERS`]): what a change notification
    /// hands out for a stored member. `None` otherwise.
    members: Option<&'static EnumMembers>,
    /// Whether the property validates its values (a styled property with a validation callback):
    /// [`is_valid_value`](Self::is_valid_value) asks its routes only then.
    validates: bool,
    /// The classes whose metadata coerces the values of the property, for them and what derives
    /// from them; the root class where the property itself does. Few properties have any.
    coerced_for: OnceCell<Box<RefCell<Vec<&'static TypeInfo>>>>,
    /// Cached 1-based index into the thread-local `PropertyVTable` table for `CompactValueStore`
    /// inline slots (`0` until first inline store write).
    inline_vtable_idx: Cell<u16>,
}

pub(crate) struct FerroPropertyInit {
    pub inherits: bool,
    pub is_attached: bool,
    pub is_direct: bool,
    pub is_read_only: bool,
}

impl FerroProperty {
    pub(crate) fn new<T: 'static>(
        name: &str,
        owner_type: &'static TypeInfo,
        init: FerroPropertyInit,
        notifying: Option<NotifyingCallback>,
    ) -> Self {
        Self::new_core(name, owner_type, init, notifying, TypeId::of::<T>(), crate::type_names::stored_name::<T>())
    }

    // Identity, allocation and notification setup are independent of the value
    // type. Keep one copy while preserving the original typed property facade.
    #[inline(never)]
    pub(crate) fn new_core(
        name: &str,
        owner_type: &'static TypeInfo,
        init: FerroPropertyInit,
        notifying: Option<NotifyingCallback>,
        property_type: TypeId,
        property_type_name: &'static str,
    ) -> Self {
        assert!(!name.contains('.'), "'name' may not contain periods.");
        Self {
            name: name.into(),
            property_type,
            property_type_name,
            owner_type,
            id: next_id(),
            inherits: init.inherits,
            inherited_value_changed: Cell::new(None),
            shared: Rc::new(SharedState { holders: Cell::new(0), change_handlers: Cell::new(0) }),
            is_attached: init.is_attached,
            is_direct: init.is_direct,
            is_read_only: init.is_read_only,
            assign_binding: Cell::new(false),
            host_type: Cell::new(None),
            notifying: notifying.map(Rc::from),
            changed: Rc::new(PropertyChangedObservable::new(init.inherits)),
            routes: OnceCell::new(),
            styled_codec: OnceCell::new(),
            members: None,
            validates: false,
            coerced_for: OnceCell::new(),
            inline_vtable_idx: Cell::new(0),
        }
    }

    /// The property with the members of its value type ([`StyledValue::MEMBERS`]).
    pub(crate) fn with_members(mut self, members: Option<&'static EnumMembers>) -> Self {
        self.members = members;
        self
    }

    /// The property with a validation callback or without.
    pub(crate) fn with_validation(mut self, validates: bool) -> Self {
        self.validates = validates;
        self
    }

    /// The metadata of a class coerces the values of the property.
    pub(crate) fn coerce_values_of(&self, class: &'static TypeInfo) {
        self.coerced_for.get_or_init(Default::default).borrow_mut().push(class);
    }

    /// Whether the values of the property are coerced, for some class.
    #[inline]
    pub(crate) fn has_coercion(&self) -> bool {
        self.coerced_for.get().is_some()
    }

    /// Whether the values of the property are coerced on the objects of a class. A class that lost its metadata still counts.
    #[inline]
    pub(crate) fn coerces(&self, class: impl FnOnce() -> &'static TypeInfo) -> bool {
        self.coerced_for.get().is_some_and(|classes| Self::is_among(classes, class()))
    }

    #[inline(never)]
    fn is_among(classes: &RefCell<Vec<&'static TypeInfo>>, class: &'static TypeInfo) -> bool {
        classes.borrow().iter().any(|coerced| coerced.is_assignable_from(class))
    }

    /// Whether the property refuses some values.
    #[cfg(feature = "language-binding")]
    pub(crate) fn validates_values(&self) -> bool {
        self.validates
    }

    /// The members of the value type, when it is an enumeration kept as an
    /// [`EnumValue`](crate::EnumValue).
    #[inline]
    #[doc(hidden)]
    pub fn members(&self) -> Option<&'static EnumMembers> {
        self.members
    }

    #[inline]
    pub(crate) fn inline_vtable_idx(&self) -> u16 {
        self.inline_vtable_idx.get()
    }

    #[inline]
    pub(crate) fn set_inline_vtable_idx(&self, idx: u16) {
        self.inline_vtable_idx.set(idx);
    }

    /// Creates the base of a property that shares its identity with `source`
    /// but has a different owner.
    pub(crate) fn for_added_owner(source: &FerroProperty, owner_type: &'static TypeInfo, is_read_only: bool) -> Self {
        Self {
            name: source.name.clone(),
            property_type: source.property_type,
            property_type_name: source.property_type_name,
            owner_type,
            id: source.id,
            inherits: source.inherits,
            inherited_value_changed: source.inherited_value_changed.clone(),
            shared: source.shared.clone(),
            is_attached: source.is_attached,
            is_direct: source.is_direct,
            is_read_only,
            assign_binding: source.assign_binding.clone(),
            host_type: source.host_type.clone(),
            notifying: source.notifying.clone(),
            changed: source.changed.clone(),
            routes: OnceCell::new(),
            styled_codec: OnceCell::new(),
            members: source.members,
            validates: source.validates,
            coerced_for: OnceCell::new(),
            inline_vtable_idx: Cell::new(source.inline_vtable_idx.get()),
        }
    }

    pub(crate) fn set_styled_codec(&self, codec: &'static dyn crate::styled_property::StyledCodec) {
        if self.styled_codec.set(codec).is_err() {
            panic!("the codec of the property is already set");
        }
    }

    /// The [styled codec](crate::styled_property::StyledCodec), when the property has one.
    #[inline]
    pub(crate) fn styled_codec_if_any(&self) -> Option<&'static dyn crate::styled_property::StyledCodec> {
        self.styled_codec.get().copied()
    }

    pub(crate) fn styled_codec(&self) -> &'static dyn crate::styled_property::StyledCodec {
        *ferroui_system::expected!(self.styled_codec.get(), "a styled property has a codec")
    }

    pub(crate) fn set_routes(&self, routes: &'static dyn PropertyRoutes) {
        if self.routes.set(routes).is_err() {
            panic!("property routes are already set");
        }
    }

    // Registration fills this after construction and before exposing the
    // property through the registry. Private inheriting constructors must do
    // the same explicitly; a universal typed constructor must not name the
    // algorithm and thereby retain it for non-inheriting value types.
    pub(crate) fn set_inherited_value_changed(&self, callback: Option<InheritedValueChanged>) {
        debug_assert_eq!(self.inherits, callback.is_some());
        debug_assert!(self.inherited_value_changed.get().is_none());
        self.inherited_value_changed.set(callback);
    }

    pub(crate) fn inherited_value_changed(&self) -> InheritedValueChanged {
        self.inherited_value_changed.get().expect("inheriting property has no change notifier")
    }

    #[inline]
    pub(crate) fn routes(&self) -> &'static dyn PropertyRoutes {
        *ferroui_system::expected!(self.routes.get(), "property is not fully registered")
    }

    /// The class an attached property is declared for: the `THost` of its
    /// registration, the type of the objects its accessors (`GetX`/`SetX`)
    /// take. `None` for properties that are not attached.
    #[inline]
    pub fn host_type(&self) -> Option<&'static TypeInfo> {
        self.host_type.get()
    }

    /// The name of the property.
    #[inline]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The name of the property in a text for people. A binding of another language keeps some of its properties beside one of FerroUI that has
    /// the name already, and names them after their class: `Class:Name`.
    pub(crate) fn shown_name(&self) -> &str {
        #[cfg(feature = "language-binding")]
        let name = self.name.rsplit(':').next().unwrap_or_default();
        #[cfg(not(feature = "language-binding"))]
        let name = self.name();
        name
    }

    /// The type of the property's value.
    #[inline]
    pub fn property_type(&self) -> TypeId {
        self.property_type
    }

    /// The Rust type name of the property's value type.
    #[inline]
    pub fn property_type_name(&self) -> &'static str {
        crate::type_names::name_of(self.property_type, self.property_type_name)
    }

    /// What is stored of that name (`type_names`).
    #[inline]
    pub(crate) fn stored_type_name(&self) -> &'static str {
        self.property_type_name
    }

    // The errors of the typed property routes. They only depend on the
    // property, so they are compiled once instead of once per value type.

    /// The message of a value that is not of the value type of the property.
    #[cold]
    pub(crate) fn invalid_value_message(&self) -> String {
        format!("Invalid value for property '{}': expected {}.", self.name(), self.property_type_name())
    }

    /// Refuses a value that is not of the value type of the property.
    #[cold]
    #[track_caller]
    pub(crate) fn invalid_value_type(&self) {
        crate::refuse!(Argument, (), "Invalid value for property '{}': expected {}.", self.name(), self.property_type_name())
    }

    /// Refuses a value that the validation of the property rejects.
    #[cold]
    #[track_caller]
    pub(crate) fn value_not_valid(&self) {
        crate::refuse!(Argument, (), "the value is not valid for property '{}'", self.name())
    }

    /// The class that registered the property.
    #[inline]
    pub fn owner_type(&self) -> &'static TypeInfo {
        self.owner_type
    }

    /// Whether the property inherits its value.
    #[inline]
    pub fn inherits(&self) -> bool {
        self.inherits
    }

    /// The value stores that hold an effective value of the property (inheriting properties).
    pub(crate) fn holders(&self) -> u32 {
        self.shared.holders.get()
    }

    /// Says that no class of FerroUI knows the property: one a language binding registered. No handler of a class has
    /// to hear its changes (`language_binding::concerns_classes`).
    #[cfg(feature = "language-binding")]
    pub fn mark_foreign(&self) {
        self.add_change_handlers(Self::FOREIGN);
    }

    #[cfg(feature = "language-binding")]
    pub(crate) fn is_foreign(&self) -> bool {
        self.change_handlers() & Self::FOREIGN != 0
    }

    /// Above the bits of the classes.
    #[cfg(feature = "language-binding")]
    const FOREIGN: u32 = 1 << 31;

    /// Says that a selector asks what the property is.
    pub(crate) fn mark_tested(&self) {
        self.add_change_handlers(Self::TESTED);
    }

    /// Whether a selector asks what the property is: while a change of it is told, some who hear of it know the value of before.
    #[inline]
    pub(crate) fn is_tested(&self) -> bool {
        self.change_handlers() & Self::TESTED != 0
    }

    /// Above the bits of the classes too.
    const TESTED: u32 = 1 << 30;

    pub(crate) fn add_holder(&self) {
        self.shared.holders.set(self.shared.holders.get() + 1);
    }

    pub(crate) fn remove_holder(&self) {
        self.shared.holders.set(self.shared.holders.get().saturating_sub(1));
    }

    /// The classes whose `on_property_changed` reacts to the property, a bit for each.
    #[inline]
    pub(crate) fn change_handlers(&self) -> u32 {
        self.shared.change_handlers.get()
    }

    pub(crate) fn add_change_handlers(&self, bits: u32) {
        self.shared.change_handlers.set(self.shared.change_handlers.get() | bits);
    }

    /// Whether the `on_property_changed` of a class said that it reacts to a change of this
    /// property ([`PropertyChangeHandler::reacts_to`](crate::PropertyChangeHandler::reacts_to)).
    #[inline]
    pub fn has_change_handler(&self, handler: crate::PropertyChangeHandler) -> bool {
        self.change_handlers() & handler.bit() != 0
    }

    /// Whether this is an attached property.
    #[inline]
    pub fn is_attached(&self) -> bool {
        self.is_attached
    }

    /// Whether this is a direct property.
    #[inline]
    pub fn is_direct(&self) -> bool {
        self.is_direct
    }

    /// Whether this is a readonly property.
    #[inline]
    pub fn is_read_only(&self) -> bool {
        self.is_read_only
    }

    /// Whether a binding given for this property in markup is assigned to
    /// the property as its value rather than bound to it (the "assign
    /// binding" attribute of the managed property). The property's value
    /// type is then a binding type. A fact about the definition: it is the
    /// same for every owner and is not part of the metadata.
    #[inline]
    pub fn assign_binding(&self) -> bool {
        self.assign_binding.get()
    }

    /// Marks the property as one that bindings are assigned to. Part of the
    /// definition of the property: call it where the property is registered
    /// (styled and attached properties state it through
    /// [`StyledPropertyOptions::assign_binding`]).
    pub fn set_assign_binding(&self, value: bool) {
        self.assign_binding.set(value);
    }

    /// An integer ID that uniquely identifies the property; shared by all
    /// owners added with `add_owner`.
    #[inline]
    pub fn id(&self) -> u32 {
        self.id
    }

    /// Notifications of changes to this property on any object.
    ///
    /// The handlers are invoked after the object's own change handling.
    #[inline]
    pub fn changed(&'static self) -> &'static PropertyChangedObservable {
        // The observable is shared between a property and its added owners.
        &self.changed
    }

    #[inline]
    pub(crate) fn notify_changed(&self, e: &FerroPropertyChangedEventArgs<'_>) {
        self.changed.notify(e)
    }

    #[inline]
    pub(crate) fn notifying(&self) -> Option<&dyn Fn(&FerroObject, bool)> {
        self.notifying.as_deref()
    }

    /// Gets the base metadata of the property on the specified type.
    pub fn get_metadata(&self, type_: &'static TypeInfo) -> FerroPropertyMetadata {
        self.routes().route_get_metadata(type_)
    }

    /// Gets the base metadata of the property on the type of `owner`.
    pub fn get_metadata_for(&self, owner: &FerroObject) -> FerroPropertyMetadata {
        self.routes().route_get_metadata(owner.get_type())
    }

    /// The default value of the property for `type_`, untyped: the default of
    /// the metadata of a styled or attached property (upstream's internal
    /// `IStyledPropertyAccessor.GetDefaultValue(Type)`), the unset value of a
    /// direct property. For tests only: the snapshot of the property defaults
    /// (`property_defaults_tests` of `ferroui-controls`) reads it.
    #[cfg(feature = "testing")]
    #[doc(hidden)]
    pub fn default_value_boxed(&self, type_: &'static TypeInfo) -> BoxedValue {
        self.routes().route_get_default_value(type_)
    }

    /// Removes the metadata registered for the property on the specified
    /// type.
    pub fn unregister(&self, type_: &'static TypeInfo) {
        self.routes().route_unregister(type_)
    }

    /// Whether the property has a validation callback (`validates` flag).
    #[inline]
    pub(crate) fn has_validation(&self) -> bool {
        self.validates
    }

    /// Checks whether `value` is valid for the property: of the property's
    /// value type and accepted by its validation callback.
    pub fn is_valid_value(&self, value: &dyn Any) -> bool {
        // Without a validation callback a value is valid when it is of the value type, which is
        // what the codec would answer.
        if !self.validates {
            return value.type_id() == self.property_type;
        }
        self.styled_codec().is_valid_value(value)
    }

    /// Whether the validation of the property accepts `value`, a value of its value type: for one whose type is known already
    /// ([`is_valid_value`](Self::is_valid_value) checks it too).
    #[inline]
    pub(crate) fn accepts(&self, value: &BoxedValue) -> bool {
        !self.validates || self.styled_codec().is_valid_value(value.as_any())
    }

    /// The property as a styled (or attached) property with value type `T`:
    /// the typed view needed to read, set and bind it without boxing.
    /// `None` for direct properties and when `T` is not the property's value
    /// type.
    pub fn as_styled<T: StyledValue>(&'static self) -> Option<&'static StyledProperty<T>> {
        // The codec of the property is the property, which has values of its value type: no call.
        // A typed write of the declarative layer asks this for every value it sets.
        let codec = *self.styled_codec.get()?;
        // SAFETY: the codec of a property of the value type `T`.
        (self.property_type == TypeId::of::<T>()).then(|| unsafe { StyledProperty::from_codec(codec) })
    }

    /// The property as a direct property with value type `T`: the typed view needed to set it
    /// without boxing. `None` for styled properties and when `T` is not the property's value
    /// type.
    pub fn as_direct<T: crate::PropertyValue>(&'static self) -> Option<&'static crate::DirectPropertyBase<T>> {
        if !self.is_direct || self.property_type != TypeId::of::<T>() {
            return None;
        }
        let property = *self.routes.get()? as *const dyn PropertyRoutes;
        // SAFETY: the routes of a direct property are the property itself (`DirectPropertyBase::leak`), and its value type is `T`.
        Some(unsafe { &*property.cast::<crate::DirectPropertyBase<T>>() })
    }

    /// The marker value that represents an unset property value.
    pub fn unset_value() -> BoxedValue {
        crate::ferro_thread_local! {
            static UNSET: BoxedValue = Rc::new(UnsetValueType);
        }
        UNSET.with(Rc::clone)
    }

    /// Registers a styled property with a default value.
    #[inline]
    pub fn register<TOwner: ObjectType, TValue: StyledValue>(
        name: &str,
        default_value: TValue,
    ) -> &'static StyledProperty<TValue> {
        let form = ValueForm::of::<TValue>();
        StyledProperty::from_stored(register_plain(TOwner::TYPE, None, name, form, default_value.into_storage()))
    }

    /// Registers a styled property.
    #[inline]
    pub fn register_with<TOwner: ObjectType, TValue: StyledValue>(
        name: &str,
        options: StyledPropertyOptions<TValue>,
    ) -> &'static StyledProperty<TValue> {
        StyledProperty::from_stored(register_stored(TOwner::TYPE, None, name, options.stored, ValueForm::of::<TValue>()))
    }

    /// Registers an attached property with a default value.
    ///
    /// `TOwner` is the class that registers the property and `THost` the class
    /// of objects the property can be set on.
    #[inline]
    pub fn register_attached<TOwner: StaticType, THost: ObjectType, TValue: StyledValue>(
        name: &str,
        default_value: TValue,
    ) -> &'static AttachedProperty<TValue> {
        let form = ValueForm::of::<TValue>();
        AttachedProperty::from_stored(register_plain(TOwner::TYPE, Some(THost::TYPE), name, form, default_value.into_storage()))
    }

    /// Registers an attached property.
    #[inline]
    pub fn register_attached_with<TOwner: StaticType, THost: ObjectType, TValue: StyledValue>(
        name: &str,
        options: StyledPropertyOptions<TValue>,
    ) -> &'static AttachedProperty<TValue> {
        Self::register_attached_with_core(TOwner::TYPE, THost::TYPE, name, options)
    }

    #[inline]
    pub(crate) fn register_attached_with_core<TValue: StyledValue>(
        owner_type: &'static TypeInfo,
        host_type: &'static TypeInfo,
        name: &str,
        options: StyledPropertyOptions<TValue>,
    ) -> &'static AttachedProperty<TValue> {
        AttachedProperty::from_stored(register_stored(owner_type, Some(host_type), name, options.stored, ValueForm::of::<TValue>()))
    }

    /// Registers a direct property: a property whose value is stored in a
    /// field of the owner and accessed through a getter and setter.
    pub fn register_direct<TOwner: ObjectType, TValue: PropertyValue>(
        name: &str,
        getter: fn(&TOwner) -> TValue,
        setter: Option<fn(&TOwner, TValue)>,
        unset_value: TValue,
    ) -> &'static DirectProperty<TOwner, TValue> {
        Self::register_direct_with(name, getter, setter, DirectPropertyMetadata::new(Some(unset_value)))
    }

    /// Registers a direct property with explicit metadata.
    pub fn register_direct_with<TOwner: ObjectType, TValue: PropertyValue>(
        name: &str,
        getter: fn(&TOwner) -> TValue,
        setter: Option<fn(&TOwner, TValue)>,
        metadata: DirectPropertyMetadata<TValue>,
    ) -> &'static DirectProperty<TOwner, TValue> {
        DirectProperty::register(name, getter, setter, metadata)
    }
}

// Ownership is descriptor data, and the value type has its form. Only the metadata, the validation
// and the coercion of the storage type specialize this installation path; every property whose
// values are kept in that form shares it (docs/binary-size.md, section 4.40).
#[inline(never)]
fn register_stored<S: StyledValue>(
    owner_type: &'static TypeInfo,
    attached_to: Option<&'static TypeInfo>,
    name: &str,
    options: StoredPropertyOptions<S>,
    form: &'static ValueForm<S>,
) -> &'static StoredProperty<S> {
    let assign_binding = options.assign_binding;
    let inherited_value_changed = options.inherited_value_changed;
    let (metadata, inherits, validate, notifying) = options.into_parts();
    let host_type = attached_to.unwrap_or(owner_type);
    let result = StoredProperty::create(
        name, owner_type, host_type, metadata, inherits, validate, notifying, attached_to.is_some(), form,
    );
    publish_styled(result.as_property(), owner_type, attached_to, inherited_value_changed, assign_binding);
    result
}

/// [`register_stored`] for a property that has a default value and no other option, as four in five have: the options are written here, not
/// where each property is declared.
#[inline(never)]
fn register_plain<S: StyledValue>(
    owner_type: &'static TypeInfo,
    attached_to: Option<&'static TypeInfo>,
    name: &str,
    form: &'static ValueForm<S>,
    default_value: S,
) -> &'static StoredProperty<S> {
    register_stored(owner_type, attached_to, name, StoredPropertyOptions::new(default_value), form)
}

/// The end of the registration of a styled property, compiled once.
#[inline(never)]
fn publish_styled(
    property: &'static FerroProperty,
    owner_type: &'static TypeInfo,
    attached_to: Option<&'static TypeInfo>,
    inherited_value_changed: Option<InheritedValueChanged>,
    assign_binding: bool,
) {
    property.set_inherited_value_changed(inherited_value_changed);
    property.set_assign_binding(assign_binding);
    let registry = FerroPropertyRegistry::instance();
    if let Some(host_type) = attached_to {
        property.host_type.set(Some(host_type));
        registry.register_core(owner_type, property);
        registry.register_attached_core(host_type, property);
    } else {
        registry.register_core(owner_type, property);
    }
}

impl PartialEq for FerroProperty {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for FerroProperty {}

impl Hash for FerroProperty {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state)
    }
}

impl fmt::Debug for FerroProperty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name)
    }
}

impl fmt::Display for FerroProperty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.shown_name())
    }
}

/// Options for registering a styled or attached property.
pub struct StyledPropertyOptions<T: StyledValue> {
    stored: StoredPropertyOptions<T::Storage>,
    values: PhantomData<T>,
}

/// The options with values of the storage type `S` of the value type of the property, as the
/// property keeps them: they are converted where they are given, so that the registration is the
/// same code for every value type of a storage type.
struct StoredPropertyOptions<S: 'static> {
    default_value: S,
    inherits: bool,
    inherited_value_changed: Option<InheritedValueChanged>,
    default_binding_mode: BindingMode,
    validate: Option<Box<dyn Fn(&S) -> bool>>,
    coerce: Option<Coercion<S>>,
    enable_data_validation: bool,
    assign_binding: bool,
    notifying: Option<NotifyingCallback>,
    binding_writeback_uses_change_value: Option<bool>,
}

impl<T: StyledValue> StyledPropertyOptions<T> {
    pub fn new(default_value: T) -> Self {
        Self { stored: StoredPropertyOptions::new(default_value.into_storage()), values: PhantomData }
    }

    /// Whether the property inherits its value from the parent object.
    pub fn inherits(mut self, inherits: bool) -> Self {
        self.stored.inherits = inherits;
        self.stored.inherited_value_changed = if inherits {
            Some(EffectiveValue::<T::Storage>::notify_inherited_value_changed)
        } else {
            None
        };
        self
    }

    /// The default binding mode for the property.
    pub fn default_binding_mode(mut self, mode: BindingMode) -> Self {
        self.stored.default_binding_mode = mode;
        self
    }

    /// A value validation callback. Setting a value for which it returns
    /// false is rejected.
    pub fn validate(mut self, validate: impl Fn(&T) -> bool + 'static) -> Self {
        // SAFETY: the property keeps values `T::into_storage` made.
        self.stored.validate = Some(Box::new(move |value| unsafe { T::with_storage_trusted(value, |value| validate(value)) }));
        self
    }

    /// A value coercion callback.
    pub fn coerce(mut self, coerce: impl Fn(&FerroObject, T) -> T + 'static) -> Self {
        // SAFETY: as above.
        let coerce: CoerceValueCallback<T::Storage> =
            Rc::new(move |owner, value| T::into_storage(coerce(owner, unsafe { T::from_storage_trusted(value) })));
        self.stored.coerce = Some(Coercion::new(coerce));
        self
    }

    /// Whether the property is interested in data validation.
    pub fn enable_data_validation(mut self, enable: bool) -> Self {
        self.stored.enable_data_validation = enable;
        self
    }

    /// Overrides immediate PropertyChanged binding writeback: a notification
    /// snapshot (`true`) or the current effective target value (`false`).
    /// Without an override the existing binding implementation policy is kept.
    pub fn binding_writeback_uses_change_value(mut self, value: bool) -> Self {
        self.stored.binding_writeback_uses_change_value = Some(value);
        self
    }

    /// Whether a binding given for the property in markup is assigned to the
    /// property instead of bound to it; see [`FerroProperty::assign_binding`].
    pub fn assign_binding(mut self, assign_binding: bool) -> Self {
        self.stored.assign_binding = assign_binding;
        self
    }

    /// A callback invoked before and after change notifications are raised.
    pub fn notifying(mut self, notifying: impl Fn(&FerroObject, bool) + 'static) -> Self {
        self.stored.notifying = Some(Box::new(notifying));
        self
    }
}

impl<S: StyledValue> StoredPropertyOptions<S> {
    fn new(default_value: S) -> Self {
        Self {
            default_value,
            inherits: false,
            inherited_value_changed: None,
            default_binding_mode: BindingMode::OneWay,
            validate: None,
            coerce: None,
            enable_data_validation: false,
            assign_binding: false,
            notifying: None,
            binding_writeback_uses_change_value: None,
        }
    }

    #[allow(clippy::type_complexity)]
    fn into_parts(self) -> (StyledPropertyMetadata<S>, bool, Option<Box<dyn Fn(&S) -> bool>>, Option<NotifyingCallback>) {
        let mut metadata = StyledPropertyMetadata::new(Some(self.default_value))
            .with_default_binding_mode(self.default_binding_mode)
            .with_enable_data_validation(self.enable_data_validation);
        if let Some(coerce) = self.coerce {
            // Transfer the already registered callback and algorithm. Naming
            // the algorithm here would root it for every options value type,
            // including properties that never supplied a coercer.
            metadata = metadata.with_registered_coercion(coerce);
        }
        if let Some(value) = self.binding_writeback_uses_change_value {
            metadata = metadata.with_binding_writeback_uses_change_value(value);
        }
        (metadata, self.inherits, self.validate, self.notifying)
    }
}

#[cfg(test)]
mod boxed_equality_tests {
    // Not from upstream (#566): what comparing two boxed values means.
    use super::*;
    use std::mem::MaybeUninit;

    fn boxed<T: PartialEq + 'static>(value: T) -> BoxedValue {
        Rc::new(value)
    }

    /// Whether two values are equal, by each way to ask: the last one does not look at the tables of operations, as for a type whose table is
    /// there more than once.
    fn equal(a: &BoxedValue, b: &BoxedValue) -> bool {
        let equal = a.value_eq(&**b);
        assert_eq!(equal, **a == **b);
        assert_eq!(equal, (**a).any_value_eq(&**b));
        equal
    }

    #[test]
    fn the_parts_of_a_value_are_its_place_and_its_operations() {
        let (a, b, c) = (1i32, 2i32, 3u32);
        let of = |value: &dyn AnyValue| Parts::of(value);
        assert_eq!(of(&a).place, std::ptr::from_ref(&a).cast());
        assert_eq!(of(&c).place, std::ptr::from_ref(&c).cast());
        assert_ne!(of(&a).operations, of(&c).operations);
        // SAFETY: the operations of one number for another one.
        let whole = unsafe { Parts { place: of(&b).place, ..of(&a) }.whole() };
        assert_eq!(whole.downcast_ref::<i32>(), Some(&2));
    }

    #[test]
    fn values_of_one_type_compare_by_value() {
        assert!(equal(&boxed(7i32), &boxed(7i32)));
        assert!(!equal(&boxed(7i32), &boxed(8i32)));
        assert!(equal(&boxed("text".to_string()), &boxed("text".to_string())));
    }

    #[test]
    fn values_of_two_types_are_not_equal() {
        assert!(!equal(&boxed(1i32), &boxed(1i64)));
        assert!(!equal(&boxed(1.0f64), &boxed(1.0f32)));
        assert!(!equal(&boxed(Some(1.0f64)), &boxed(1.0f64)));
    }

    #[test]
    fn floating_point_values_compare_as_the_reference_does() {
        assert!(equal(&boxed(f64::NAN), &boxed(f64::NAN)));
        assert!(equal(&boxed(f32::NAN), &boxed(f32::NAN)));
        assert!(!equal(&boxed(f64::NAN), &boxed(1.0f64)));
        // `==`: the two zeros are equal, though their bits differ.
        assert!(equal(&boxed(0.0f64), &boxed(-0.0f64)));
        assert!(equal(&boxed(0.0f32), &boxed(-0.0f32)));
    }

    #[test]
    fn nullable_values_compare_by_their_contents() {
        assert!(equal(&boxed(Some(f64::NAN)), &boxed(Some(f64::NAN))));
        assert!(equal(&boxed(Some(0.0f64)), &boxed(Some(-0.0f64))));
        assert!(equal(&boxed(None::<f64>), &boxed(None::<f64>)));
        assert!(!equal(&boxed(Some(f64::NAN)), &boxed(None::<f64>)));
        assert!(!equal(&boxed(Some(1.0f64)), &boxed(Some(2.0f64))));
    }

    /// Only a number by itself and a nullable one are looked at; what a structure has in it is compared as the structure says.
    #[test]
    fn a_structure_with_a_value_that_is_not_a_number_equals_none() {
        #[derive(PartialEq)]
        struct Both(f64, f32);
        assert!(!equal(&boxed(Both(f64::NAN, 1.0)), &boxed(Both(f64::NAN, 1.0))));
        assert!(!equal(&boxed(Both(1.0, f32::NAN)), &boxed(Both(1.0, f32::NAN))));
        assert!(equal(&boxed(Both(1.0, -0.0)), &boxed(Both(1.0, 0.0))));
        assert!(!equal(&boxed((f64::NAN, 1i32)), &boxed((f64::NAN, 1i32))));
        assert!(equal(&boxed(Some(f32::NAN)), &boxed(Some(f32::NAN))));
        assert!(!equal(&boxed(Some(Some(f64::NAN))), &boxed(Some(Some(f64::NAN)))));
    }

    /// The value on the left is asked, whose comparison need not be that of the other one.
    #[test]
    fn a_comparison_that_is_not_symmetric_is_that_of_the_value_on_the_left() {
        struct AtMost(i32);
        impl PartialEq for AtMost {
            fn eq(&self, other: &Self) -> bool {
                self.0 <= other.0
            }
        }
        let (one, two) = (boxed(AtMost(1)), boxed(AtMost(2)));
        assert!(equal(&one, &two) && !equal(&two, &one) && equal(&one, &one));
        // Also where the other one is held elsewhere.
        let probe = |of: &BoxedValue| -> BoxedValue { Rc::new(Probe(of.clone())) };
        assert!(equal(&one, &probe(&two)) && !equal(&two, &probe(&one)));
    }

    #[test]
    fn padding_takes_no_part() {
        #[derive(Clone, Copy, PartialEq)]
        #[repr(C)]
        struct Padded {
            small: u8,
            large: u32,
        }
        let with_padding = |fill: u8| {
            let mut value = MaybeUninit::<Padded>::uninit();
            // SAFETY: the bytes are written, then both fields are given valid values.
            unsafe {
                value.as_mut_ptr().write_bytes(fill, 1);
                std::ptr::addr_of_mut!((*value.as_mut_ptr()).small).write(1);
                std::ptr::addr_of_mut!((*value.as_mut_ptr()).large).write(2);
                value.assume_init()
            }
        };
        assert!(equal(&boxed(with_padding(0x00)), &boxed(with_padding(0xFF))));
    }

    /// A value that answers for another one, as the probes of the Dock crates do: its own
    /// comparison decides, across types.
    struct Probe(BoxedValue);

    impl AnyValue for Probe {
        fn any_value_held(&self) -> Option<&dyn Any> {
            Some(self.0.as_any())
        }

        fn any_value_eq(&self, other: &dyn AnyValue) -> bool {
            std::ptr::addr_eq(self.0.as_any(), other.as_any())
        }

        fn any_value_type_name(&self) -> &'static str {
            "probe"
        }
    }

    #[test]
    fn a_value_with_its_own_comparison_keeps_it() {
        let held = boxed(5i32);
        let probe: Rc<dyn AnyValue> = Rc::new(Probe(held.clone()));
        assert!(probe.value_eq(&*held));
        assert!(!probe.value_eq(&*boxed(5i32)));
        // The other way round the typed comparison reads the value the probe holds.
        assert!(held.value_eq(&*probe));
    }

    #[test]
    fn values_that_stand_for_others_are_compared_from_both_sides() {
        let held = boxed(5i32);
        let (probe, other): (BoxedValue, BoxedValue) = (Rc::new(Probe(held.clone())), Rc::new(Probe(boxed(5i32))));
        // A number on the left reads what the other one stands for, if that is of its type.
        assert!(equal(&held, &probe) && equal(&held, &other) && equal(&boxed(5i32), &probe));
        assert!(!equal(&boxed(6i32), &probe) && !equal(&boxed(5i64), &probe) && !equal(&boxed(Some(5i32)), &probe));
        // One that stands for another on the left decides by itself, also against one with the same table of operations.
        assert!(equal(&probe, &held) && !equal(&probe, &boxed(5i32)) && !equal(&other, &held));
        assert!(equal(&probe, &probe) && !equal(&probe, &other));
        // An enumeration's member that was made from its number.
        let members = <crate::layout::HorizontalAlignment as StyledValue>::members().expect("an enumeration");
        let member = box_enum_member(members, 1).expect("a member");
        let same = boxed(*member.downcast_ref::<crate::layout::HorizontalAlignment>().expect("a value of the enumeration"));
        let next = box_enum_member(members, 2).expect("a member");
        assert!(equal(&member, &same) && equal(&same, &member) && equal(&member, &member));
        assert!(!equal(&next, &same) && !equal(&same, &next) && !equal(&member, &next) && !equal(&member, &boxed(1i32)));
    }

    #[test]
    fn a_value_that_stands_for_another_is_cast_as_that_one() {
        let probe = Probe(boxed(5i32));
        let probe: &dyn AnyValue = &probe;
        assert_eq!(probe.downcast_ref::<i32>(), Some(&5));
        assert!(probe.is::<i32>() && !probe.is::<i64>());
        assert_eq!(probe.value_type_id(), TypeId::of::<i32>());
        assert!(probe.as_any().is::<i32>());
        // A value of its own type.
        let own = boxed(5i32);
        assert_eq!(own.downcast_ref::<i32>(), Some(&5));
        assert!(own.downcast_ref::<Option<i32>>().is_none());
        assert!(std::ptr::addr_eq(own.as_any(), Rc::as_ptr(&own)));
    }
}

#[cfg(test)]
mod hearing_tests {
    use super::*;
    use crate::StyledElement;

    /// Two classes at one first place: of seventeen addresses, two share one of the sixteen places.
    fn two_classes_at_one_place() -> (&'static TypeInfo, &'static TypeInfo) {
        let classes = classes_at_one_place(2);
        (classes[0], classes[1])
    }

    /// `count` classes at one first place.
    fn classes_at_one_place(count: usize) -> Vec<&'static TypeInfo> {
        let mut seen: [Vec<&'static TypeInfo>; RECENT] = std::array::from_fn(|_| Vec::new());
        loop {
            let class: &'static TypeInfo = Box::leak(Box::new(TypeInfo::new("AtOnePlace", None)));
            let place = recent_place(class, FIRST_SALT);
            seen[place].push(class);
            if seen[place].len() == count {
                return std::mem::take(&mut seen[place]);
            }
        }
    }

    #[test]
    fn a_place_keeps_the_class_and_its_answer() {
        fn question(_: &FerroObject, _: &'static FerroProperty) -> bool {
            false
        }
        let class: &'static TypeInfo = Box::leak(Box::new(TypeInfo::new("Kept", None)));
        for heard in [Heard::No, Heard::Yes, Heard::One(question), Heard::While(0), Heard::While(u16::MAX - Place::PLAIN)] {
            let place = Place::new(class, heard);
            assert!(place.is_of(class) && !place.is_empty() && !place.is_of(std::ptr::null()));
            match (heard, place.heard()) {
                (Heard::No, Heard::No) | (Heard::Yes, Heard::Yes) => {}
                (Heard::One(one), Heard::One(other)) => assert!(std::ptr::fn_addr_eq(one, other)),
                (Heard::While(one), Heard::While(other)) => assert_eq!(one, other),
                _ => panic!("another answer"),
            }
        }
        assert!(Place::EMPTY.is_empty());
        // An address that uses the bits of the answer is never taken for another one.
        #[cfg(target_pointer_width = "64")]
        {
            let tagged = std::ptr::without_provenance::<TypeInfo>(std::ptr::from_ref(class).addr() | 1 << 60);
            assert!(!Place::new(tagged, Heard::No).is_of(tagged) && !Place::new(class, Heard::No).is_of(tagged));
        }
    }

    #[test]
    fn two_classes_at_one_place_stay_known_across_alternating_questions() {
        let property: &'static FerroProperty = StyledElement::data_context_property();
        let (one, other) = two_classes_at_one_place();
        assert_eq!(recent_place(one, FIRST_SALT), recent_place(other, FIRST_SALT));
        let hearing = Hearing::new();
        hearing.of_class(one, property);
        hearing.of_class(other, property);
        assert_eq!(hearing.past_recent.get(), 2);
        for _ in 0..100 {
            hearing.of_class(one, property);
            hearing.of_class(other, property);
        }
        assert_eq!(hearing.past_recent.get(), 2, "neither class left its two places");
    }

    #[test]
    fn a_class_moved_to_its_second_place_is_found_there_with_both_places_taken() {
        let property: &'static FerroProperty = StyledElement::data_context_property();
        let (one, other) = two_classes_at_one_place();
        let hearing = Hearing::new();
        // Past the classes with places of their own: each class sits at one of its own two places.
        hearing.spilled.set(true);
        let place = recent_place(one, FIRST_SALT);
        let stranger: &'static TypeInfo = Box::leak(Box::new(TypeInfo::new("Stranger", None)));
        for step in 1..RECENT {
            hearing.recent[(place + step) & (RECENT - 1)].set(Place::new(stranger, Heard::No));
        }
        hearing.recent[place].set(Place::new(one, Heard::No));
        hearing.of_class(other, property);
        assert_eq!(hearing.past_recent.get(), 1);
        assert!(matches!(hearing.of_class(one, property), Heard::No), "moved with its answer");
        hearing.of_class(other, property);
        assert_eq!(hearing.past_recent.get(), 1, "both are at their places");
    }

    #[test]
    fn forgetting_empties_both_places() {
        let property: &'static FerroProperty = StyledElement::data_context_property();
        let (one, other) = two_classes_at_one_place();
        let hearing = Hearing::new();
        hearing.of_class(one, property);
        hearing.of_class(other, property);
        hearing.forget();
        hearing.of_class(one, property);
        hearing.of_class(other, property);
        assert_eq!(hearing.past_recent.get(), 4);
    }

    #[test]
    fn three_classes_at_one_place_reach_the_map_once() {
        let property: &'static FerroProperty = StyledElement::data_context_property();
        let classes = classes_at_one_place(3);
        let hearing = Hearing::new();
        for class in &classes {
            hearing.of_class(class, property);
        }
        assert_eq!(hearing.past_recent.get(), 3);
        for _ in 0..100 {
            for class in &classes {
                hearing.of_class(class, property);
            }
        }
        assert_eq!(hearing.past_recent.get(), 3, "each class keeps a place");
    }

    #[test]
    fn as_many_classes_as_get_places_reach_the_map_once() {
        let property: &'static FerroProperty = StyledElement::data_context_property();
        let classes = classes_at_one_place(PLACED);
        let hearing = Hearing::new();
        for _ in 0..100 {
            for class in &classes {
                hearing.of_class(class, property);
            }
        }
        assert_eq!(hearing.past_recent.get(), PLACED as u32, "a place for each");
    }

    #[test]
    fn more_classes_than_places_are_answered_by_the_map_and_keep_the_last_asked() {
        let property: &'static FerroProperty = StyledElement::data_context_property();
        let classes = classes_at_one_place(RECENT + 4);
        let hearing = Hearing::new();
        for _ in 0..10 {
            for class in &classes {
                let expected = hearing.find(class, property);
                let heard = hearing.of_class(class, property);
                assert_eq!(std::mem::discriminant(&heard), std::mem::discriminant(&expected));
            }
        }
        assert_eq!(hearing.by_class.borrow().len(), RECENT + 4, "the map knows every class");
        let last = classes[RECENT + 3];
        let reached = hearing.past_recent.get();
        hearing.of_class(last, property);
        assert_eq!(hearing.past_recent.get(), reached, "the class asked last is at its first place");
    }

    /// #1736: classes at one place for the first multiplier, as a link can put them, each
    /// get a place of their own two from another multiplier, so every walk finds them inline.
    #[test]
    fn classes_at_one_place_get_places_of_their_own_two_from_another_multiplier() {
        let property: &'static FerroProperty = StyledElement::data_context_property();
        for count in [3, 5, 8, PLACED] {
            let classes = classes_at_one_place(count);
            let hearing = Hearing::new();
            for class in &classes {
                hearing.of_class(class, property);
            }
            assert_ne!(hearing.salt.get(), FIRST_SALT, "{count}: another multiplier");
            let salt = hearing.salt.get();
            for class in &classes {
                let place = recent_place(*class, salt);
                let at = |place: usize| hearing.recent[place].get().is_of(*class);
                assert!(at(place) || at(second_recent_place(place)), "{count}: a place of its own two");
            }
            let misses = hearing.past_recent.get();
            for _ in 0..100 {
                for class in &classes {
                    hearing.of_class(class, property);
                }
            }
            assert_eq!(hearing.past_recent.get(), misses, "{count}: no class reaches the map again");
        }
    }

    /// The misses of the two-place logic on a walk over `classes`, from empty places at the class
    /// `start`: `warm` walks are not counted, the `walks` after them are.
    fn two_place_misses(classes: &[&'static TypeInfo], salt: u64, start: usize, warm: usize, walks: usize) -> u32 {
        let mut places: [*const TypeInfo; RECENT] = [std::ptr::null(); RECENT];
        let mut misses = 0;
        for walk in 0..warm + walks {
            let from = if walk == 0 { start } else { 0 };
            for class in &classes[from..] {
                let class = std::ptr::from_ref(*class);
                let place = recent_place(class, salt);
                let second = second_recent_place(place);
                if std::ptr::eq(places[place], class) || std::ptr::eq(places[second], class) {
                    continue;
                }
                if walk >= warm {
                    misses += 1;
                }
                if places[place].is_null() {
                    places[place] = class;
                } else if places[second].is_null() {
                    places[second] = class;
                } else {
                    if recent_place(places[place], salt) == place {
                        places[second] = places[place];
                    }
                    places[place] = class;
                }
            }
        }
        misses
    }

    /// What a walk over `classes` costs a `Hearing` once it is warm, its multiplier, and the class of the first walk at which the places were emptied:
    /// one past those with a place for certain, which may have found one free.
    fn misses_of_walks(classes: &[&'static TypeInfo], warm: usize, walks: usize) -> (u32, u64, usize) {
        let property: &'static FerroProperty = StyledElement::data_context_property();
        let hearing = Hearing::new();
        let mut emptied = None;
        for _ in 0..warm {
            for (index, class) in classes.iter().enumerate() {
                hearing.of_class(class, property);
                if hearing.spilled.get() {
                    emptied.get_or_insert(index);
                }
            }
        }
        let before = hearing.past_recent.get();
        for _ in 0..walks {
            for class in classes {
                hearing.of_class(class, property);
            }
        }
        let emptied = emptied.expect("more classes than places");
        assert!((PLACED..=RECENT).contains(&emptied), "emptied at the class {emptied}");
        (hearing.past_recent.get() - before, hearing.salt.get(), emptied)
    }

    #[test]
    fn past_the_classes_with_places_a_walk_misses_as_the_two_place_logic_does() {
        const CLASSES: usize = RECENT + 1;
        let any: Vec<&'static TypeInfo> =
            (0..CLASSES).map(|_| &*Box::leak(Box::new(TypeInfo::new("AnyPlace", None)))).collect();
        // The places are emptied once, so the two-place logic starts there, with the
        // multiplier the classes before left. Both sides see the same addresses, so the counts match
        // whatever the allocator returns; how many misses that is depends on the addresses.
        let (misses, salt, emptied) = misses_of_walks(&any, 3, 20);
        assert_eq!(misses, two_place_misses(&any, salt, emptied, 3, 20));
        let at_one_place = classes_at_one_place(CLASSES);
        let (misses, salt, emptied) = misses_of_walks(&at_one_place, 3, 20);
        assert_eq!(misses, two_place_misses(&at_one_place, salt, emptied, 3, 20));
    }

    #[test]
    fn no_class_stays_at_a_further_place_past_the_classes_with_places() {
        let property: &'static FerroProperty = StyledElement::data_context_property();
        let classes = classes_at_one_place(RECENT + 1);
        let hearing = Hearing::new();
        // The first class that finds no place: past those with a place for certain, one may be free.
        let emptied = classes.iter().position(|class| {
            hearing.of_class(class, property);
            hearing.spilled.get()
        });
        let emptied = emptied.expect("more classes than places");
        assert!(emptied >= PLACED, "emptied at the class {emptied}");
        let last = classes[emptied];
        let place = recent_place(last, hearing.salt.get());
        for (index, recent) in hearing.recent.iter().enumerate() {
            let held = recent.get();
            if index == place {
                assert!(held.is_of(last), "the class that came last is at its first place");
            } else {
                assert!(held.is_empty(), "the place {index} was emptied");
            }
        }
    }
}

#[cfg(test)]
mod styled_property_options_tests {
    use super::*;

    #[test]
    fn registration_transfers_the_original_coercer() {
        let options = StyledPropertyOptions::new(0_i32).coerce(|_, n| n.max(0));
        let registered = options.stored.coerce.as_ref().unwrap().callback().clone();
        let (metadata, _, _, _) = options.stored.into_parts();
        assert!(Rc::ptr_eq(&registered, metadata.coerce_value().unwrap()));
    }
}

/// Records the accessor `$name` of `$owner` returning `$property`
/// (`metadata::record_property_accessor`) with the `compiler-metadata`
/// feature of this crate; expands to nothing without it.
#[cfg(feature = "compiler-metadata")]
#[doc(hidden)]
#[macro_export]
macro_rules! __record_property_accessor {
    ($owner:ident, $vis:vis, $name:ident, $property:expr) => {
        $crate::metadata::record_property_accessor(
            <$owner as $crate::StaticType>::TYPE,
            ::std::any::TypeId::of::<Self>(),
            ::std::stringify!($name),
            ::std::stringify!($vis),
            $crate::Registrable::as_registered_property($property),
        )
    };
}

/// Records the accessor `$name` of `$owner` returning `$property` with the
/// `compiler-metadata` feature of this crate; expands to nothing without it.
#[cfg(not(feature = "compiler-metadata"))]
#[doc(hidden)]
#[macro_export]
macro_rules! __record_property_accessor {
    ($owner:ident, $vis:vis, $name:ident, $property:expr) => {};
}

/// Declares the accessor of a single property definition.
///
/// ```ignore
/// impl Border {
///     ferro_property!(pub fn background_property() -> StyledProperty<Option<Ref<Brush>>> {
///         FerroProperty::register::<Border, _>("Background", None)
///     });
/// }
/// ```
///
/// The property is registered the first time the accessor is called on a
/// thread. Property definitions, like the objects that use them, belong to
/// the thread that created them.
///
/// On its own the macro registers nothing until the accessor is called, so a
/// lookup by name can miss the property. Declare the properties of a type in
/// a [`ferro_properties!`] block instead, which also registers them when the
/// type is initialised.
///
/// Where an accessor cannot be written inside the block (it is generated by
/// a local macro, or declared between other items), name the type whose
/// initialisation it belongs to and list it in the block of that type:
///
/// ```ignore
/// ferro_property!(for XYFocus; pub fn left_property() -> AttachedProperty<..> { .. });
///
/// ferro_properties! { impl XYFocus, also [XYFocus::left_property] {} }
/// ```
///
/// An accessor of this form that the block lists under `on_first_use`
/// instead is registered on its first call and not when the type is
/// initialised, so that an application that never uses the property does not
/// link it; reflection still finds it with the tables of types (see
/// [`ferro_properties!`]).
#[macro_export]
macro_rules! ferro_property {
    // An accessor that belongs to the static initialisation of `$owner`: the
    // first call on a thread first initialises the owner (as reading a
    // static field of a class runs its static initialisation), which
    // registers the properties of the owner in declaration order, this one
    // included.
    (for $owner:ident; $(#[$meta:meta])* $vis:vis fn $name:ident() -> $ty:ty $body:block) => {
        $(#[$meta])*
        #[inline]
        $vis fn $name() -> &'static $ty {
            $crate::ferro_thread_local! {
                static CELL: ::std::cell::Cell<::std::option::Option<&'static $ty>> =
                    const { ::std::cell::Cell::new(::std::option::Option::None) };
            }
            CELL.with(|cell| match cell.get() {
                ::std::option::Option::Some(property) => property,
                // The first call on the thread, out of line (`__property_first_use`).
                ::std::option::Option::None => $crate::__property_first_use(cell, || $crate::__FirstUse::<$ty> {
                    owner: ::std::option::Option::Some(<$owner as $crate::StaticType>::TYPE),
                    register: || {
                        let property: &'static $ty = $body;
                        $crate::__record_property_accessor!($owner, $vis, $name, property);
                        property
                    },
                    value_type: $crate::__used_value_type!($ty),
                }),
            })
        }
    };

    ($(#[$meta:meta])* $vis:vis fn $name:ident() -> $ty:ty $body:block) => {
        $(#[$meta])*
        #[inline]
        $vis fn $name() -> &'static $ty {
            $crate::ferro_thread_local! {
                static CELL: ::std::cell::Cell<::std::option::Option<&'static $ty>> =
                    const { ::std::cell::Cell::new(::std::option::Option::None) };
            }
            CELL.with(|cell| match cell.get() {
                ::std::option::Option::Some(property) => property,
                // The first call on the thread, out of line (`__property_first_use`).
                ::std::option::Option::None => $crate::__property_first_use(cell, || $crate::__FirstUse::<$ty> {
                    owner: ::std::option::Option::None,
                    register: || {
                        let property: &'static $ty = $body;
                        property
                    },
                    value_type: $crate::__used_value_type!($ty),
                }),
            })
        }
    };
}

/// What is made on the first use of a property accessor (or of the accessor of a routed event) on a thread.
#[doc(hidden)]
pub struct __FirstUse<T: 'static> {
    /// The class whose static initialisation the accessor belongs to.
    pub owner: Option<&'static TypeInfo>,
    /// Registers it.
    pub register: fn() -> &'static T,
    /// What the type of its values registers after it.
    pub value_type: __UsedValueType,
}

/// What becomes known of the type of the values of a property with its first property ([`__used_value_type!`](crate::__used_value_type)).
#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct __UsedValueType {
    pub markup: Option<fn() -> &'static crate::metadata::MarkupType>,
    pub conversions: Option<fn()>,
}

/// The first use of a property accessor on a thread: the registration, out of line and cold.
///
/// An accessor is inlined wherever a property is read or written; only its first call on a thread
/// registers the property. Called through this function, the registration is one copy per
/// property rather than a copy at every place the accessor is inlined, and the inlined part is the
/// read of the thread's cell and a call (docs/binary-size.md, section 10, rule 6).
///
/// The copy only says what there is to do, in the registers of a call: `parts` is a constant, and the cell is the one that was just read.
/// [`first_use`] does it for every property.
#[doc(hidden)]
#[cold]
#[inline(never)]
pub fn __property_first_use<T: 'static>(
    cell: &Cell<Option<&'static T>>,
    parts: impl FnOnce() -> __FirstUse<T>,
) -> &'static T {
    let __FirstUse { owner, register, value_type } = parts();
    // SAFETY: a reference to a value of a known size is one pointer, and `None` of it is null, so the cell has the layout of one of a pointer,
    // and a function that returns the one is called as one that returns the other.
    let (cell, register) = unsafe {
        (
            &*(cell as *const Cell<Option<&'static T>>).cast::<Cell<*const ()>>(),
            std::mem::transmute::<fn() -> &'static T, fn() -> *const ()>(register),
        )
    };
    // SAFETY: what is in the cell, or what `register` gave: a `&'static T`.
    unsafe { &*first_use(cell, owner, register, value_type.markup, value_type.conversions).cast::<T>() }
}

#[inline(never)]
fn first_use(
    cell: &Cell<*const ()>,
    owner: Option<&'static TypeInfo>,
    register: fn() -> *const (),
    markup: Option<fn() -> &'static crate::metadata::MarkupType>,
    conversions: Option<fn()>,
) -> *const () {
    if let Some(owner) = owner {
        owner.ensure_class_init();
        // Null while the owner is being initialised (this is the registration in declaration order), and for an owner whose runtime type has no
        // initialisation.
        let registered = cell.get();
        if !registered.is_null() {
            return registered;
        }
    }
    let registered = register();
    cell.set(registered);
    if let Some(markup) = markup {
        crate::metadata::MarkupType::register_used(markup());
    }
    if let Some(conversions) = conversions {
        crate::data::core::ValueTypes::register_global(conversions);
    }
    registered
}

/// What the value type of a property registers when the property is: its markup metadata
/// ([`MarkupType::register_used`](crate::metadata::MarkupType::register_used)), when the value
/// type has metadata ([`MarkupTyped`](crate::metadata::MarkupTyped)); nothing otherwise. The
/// choice is made where the property is declared, by the method a reference to a reference to
/// the probe resolves to: the implementation for a value type with metadata (on `&Probe`) takes
/// that receiver as it is and is found first; the one of every type (on `Probe`) is found after
/// one dereference.
///
/// In the same way it makes the value type a used type of the untyped value conversions
/// ([`ValueTypes::register_used`](crate::data::core::ValueTypes::register_used)) when the type
/// (`T`, `Option<T>`, `Rc<T>`, `Option<Rc<T>>`) has registrations
/// ([`ValueTypeRegistration`](crate::data::core::ValueTypeRegistration), #566): its nullable
/// form and its casts are registered with its first property.
#[doc(hidden)]
#[macro_export]
macro_rules! __used_value_type {
    ($ty:ty) => {{
        #[allow(unused_imports)]
        use $crate::{__NoValueConversions as _, __NoValueMarkup as _, __ValueConversions as _, __ValueMarkup as _};
        let probe = $crate::__PropertyProbe::<$ty>(::std::marker::PhantomData);
        $crate::__UsedValueType { markup: (&&probe).__value_markup(), conversions: (&&probe).__value_conversions() }
    }};
}

/// Stands for a property of the type `P`, for the methods that say what its value type has.
#[doc(hidden)]
pub struct __PropertyProbe<P>(pub PhantomData<P>);

#[doc(hidden)]
pub trait __ValueMarkup {
    fn __value_markup(&self) -> Option<fn() -> &'static crate::metadata::MarkupType>;
}

#[doc(hidden)]
pub trait __NoValueMarkup {
    #[inline(always)]
    fn __value_markup(&self) -> Option<fn() -> &'static crate::metadata::MarkupType> {
        None
    }
}

impl<P> __NoValueMarkup for __PropertyProbe<P> {}

/// The registration of the value type of a property with the untyped value conversions
/// ([`__used_value_type!`](crate::__used_value_type)): for a property of `T`,
/// `Option<T>`, `Rc<T>` or `Option<Rc<T>>` of a type `T` with registrations.
#[doc(hidden)]
pub trait __ValueConversions {
    fn __value_conversions(&self) -> Option<fn()>;
}

#[doc(hidden)]
pub trait __NoValueConversions {
    #[inline(always)]
    fn __value_conversions(&self) -> Option<fn()> {
        None
    }
}

impl<P> __NoValueConversions for __PropertyProbe<P> {}

/// The implementations for the kinds of properties, with the parameter for their owner if they have one.
macro_rules! value_types_of {
    ($([$($owner:ident)?] $property:ident: $bound:ident;)*) => {$(
        value_types_of!(@markup [$($owner)?] $property $bound; T);
        // A nullable value type (`Option<T>`) is found by its metadata too (the nullable form of the type).
        value_types_of!(@markup [$($owner)?] $property $bound; Option<T>);
        value_types_of!(@conversions [$($owner)?] $property $bound; T);
        value_types_of!(@conversions [$($owner)?] $property $bound; Option<T>);
        value_types_of!(@shared [$($owner)?] $property $bound; Rc<T>);
        value_types_of!(@shared [$($owner)?] $property $bound; Option<Rc<T>>);
    )*};
    (@markup [$($owner:ident)?] $property:ident $bound:ident; $value:ty) => {
        impl<$($owner: ObjectType,)? T: $bound + crate::metadata::MarkupTyped> __ValueMarkup
            for &__PropertyProbe<$property<$($owner,)? $value>>
        {
            #[inline(always)]
            fn __value_markup(&self) -> Option<fn() -> &'static crate::metadata::MarkupType> {
                crate::metadata::MarkupType::used::<T>()
            }
        }
    };
    (@conversions [$($owner:ident)?] $property:ident $bound:ident; $value:ty) => {
        impl<$($owner: ObjectType,)? T: $bound + crate::data::core::ValueTypeRegistration> __ValueConversions
            for &__PropertyProbe<$property<$($owner,)? $value>>
        {
            #[inline(always)]
            fn __value_conversions(&self) -> Option<fn()> {
                crate::data::core::ValueTypes::used::<T>()
            }
        }
    };
    (@shared [$($owner:ident)?] $property:ident $bound:ident; $value:ty) => {
        impl<$($owner: ObjectType,)? T: ?Sized + crate::data::core::ValueTypeRegistration> __ValueConversions
            for &__PropertyProbe<$property<$($owner,)? $value>>
        where
            Rc<T>: $bound,
        {
            #[inline(always)]
            fn __value_conversions(&self) -> Option<fn()> {
                crate::data::core::ValueTypes::used::<T>()
            }
        }
    };
}

value_types_of! {
    [] StyledProperty: StyledValue;
    [] AttachedProperty: StyledValue;
    [O] DirectProperty: PropertyValue;
}

/// Declares the property definitions of a type: the accessors, as
/// [`ferro_property!`] declares them one by one, and their registration as
/// part of the static initialisation of the type.
///
/// ```ignore
/// ferro_properties! {
///     impl Border {
///         /// Defines the `Background` property.
///         pub fn background_property() -> StyledProperty<Option<Ref<Brush>>> {
///             FerroProperty::register::<Border, _>("Background", None)
///         }
///
///         /// Defines the `Child` property (declared by another class).
///         pub fn child_property() -> StyledProperty<Option<Ref<Control>>> {
///             Decorator::child_property().add_owner::<Border>()
///         }
///     }
/// }
/// ```
///
/// All the properties are registered, in declaration order (the order of the
/// static field initialisers of the managed class), when the type is
/// initialised on a thread: when the first instance of the class or of a
/// class deriving from it is created, when one of the accessors is first
/// called, or when the property registry is asked about the type, whichever
/// comes first. A lookup by name therefore finds every property, whether or
/// not its accessor was called and whether or not an instance exists. After
/// that an accessor is a thread-local read, exactly as with
/// [`ferro_property!`].
///
/// The owner is a class ([`ferro_class!`](crate::ferro_class)) or a type
/// declared with [`ferro_static_type!`](crate::ferro_static_type).
///
/// Existing `ferro_property!(..);` invocations can be wrapped in the block
/// unchanged:
///
/// ```ignore
/// ferro_properties! { impl Border {
///     ferro_property!(pub fn background_property() -> StyledProperty<Option<Ref<Brush>>> {
///         FerroProperty::register::<Border, _>("Background", None)
///     });
/// } }
/// ```
///
/// A type has one such block. Properties of the type that are declared
/// elsewhere are named by it: `impl Owner, also [path, ..] { .. }` registers
/// the properties of the block first and then calls the listed functions in
/// order. A listed function is either
///
/// * the registration function of another block of accessors, declared with
///   `ferro_properties! { impl Owner, fn name { .. } }` (an upstream partial
///   class in a second file): `also [InputElement::register_gesture_properties]`;
/// * or a single accessor declared with `ferro_property!(for Owner; ..)`
///   (accessors generated by a local macro or interleaved with other items):
///   `also [XYFocus::left_property, XYFocus::right_property]`.
///
/// A property of the type that only some applications use can be left out of
/// the initialisation, so that the others do not link its registration and
/// what the registration names: its accessor is declared with
/// `ferro_property!(for Owner; ..)` outside the block and listed under
/// `on_first_use` after the `also` list (or in its place):
///
/// ```ignore
/// ferro_properties! { impl TopLevel, also [
///     TopLevel::auto_safe_area_padding_property,
/// ], on_first_use [
///     TopLevel::auto_input_pane_padding_property,
/// ] {
///     ..
/// } }
/// ```
///
/// Such a property is registered on the first call of its accessor, not when
/// the type is initialised: creating an instance does not register it. With
/// the tables of types (the feature `full-reflection`) the runtime type of
/// the owner keeps the list ([`TypeInfo::with_first_use_properties`](crate::TypeInfo::with_first_use_properties)),
/// and the lookups of the property registry register the listed properties of
/// a type and its base types before they answer
/// ([`TypeInfo::ensure_first_use_properties`](crate::TypeInfo::ensure_first_use_properties)):
/// markup loaded at run time, the run-time type system (its `<Name>Property`
/// field and, for an attached property, the static `Get<Name>` / `Set<Name>`),
/// bindings by name and the tools find it as they find the others, and the
/// build-time type system, which reads the declaration, agrees with them.
/// Without the tables nothing names the list, and a lookup by name finds such
/// a property once it has been used; code that names the property uses its
/// accessor, which registers it.
#[macro_export]
macro_rules! ferro_properties {
    (@accessors $owner:ident { $( $(#[$meta:meta])* $vis:vis fn $name:ident() -> $ty:ty $body:block )* }) => {
        $(
            $crate::ferro_property!(for $owner; $(#[$meta])* $vis fn $name() -> $ty $body);
        )*
    };

    // The registration of the properties of the `on_first_use` list, which the
    // runtime type keeps with the tables of types only
    // (`TypeInfo::with_first_use_properties`). Without the list the type has
    // the default of `ClassDefaults`, no registration.
    (@first_use) => {};

    (@first_use $($first:path),+) => {
        /// Registers the properties the type registers on their first use, in
        /// the order of the list: what reflection calls with the tables of
        /// types (`TypeInfo::ensure_first_use_properties`).
        #[doc(hidden)]
        pub const __FIRST_USE_PROPERTIES: ::std::option::Option<fn()> = ::std::option::Option::Some(|| {
            $( let _ = $first(); )+
        });
    };

    // The main block, wrapping `ferro_property!(..);` invocations. The
    // accessors are declared through the macro name written at the call
    // site, so the block works with the import the file already has.
    (
        impl $owner:ident $(, also [$($more:path),* $(,)?])? $(, on_first_use [$($first:path),+ $(,)?])? {
            $( $macro_:ident ! ( $(#[$meta:meta])* $vis:vis fn $name:ident() -> $ty:ty $body:block ) ; )+
        }
    ) => {
        impl $owner {
            $( $macro_!(for $owner; $(#[$meta])* $vis fn $name() -> $ty $body); )+

            /// Registers the properties of the type in declaration order.
            /// Called by the static initialisation of the type.
            #[doc(hidden)]
            pub fn __register_properties() {
                $( let _ = <$owner>::$name(); )+
                $($( $more(); )*)?
            }

            $crate::ferro_properties!(@first_use $($($first),+)?);
        }
    };

    // A part of the properties of a type, wrapping `ferro_property!(..);`.
    (
        impl $owner:ident, fn $part:ident {
            $( $macro_:ident ! ( $(#[$meta:meta])* $vis:vis fn $name:ident() -> $ty:ty $body:block ) ; )+
        }
    ) => {
        impl $owner {
            $( $macro_!(for $owner; $(#[$meta])* $vis fn $name() -> $ty $body); )+

            /// Registers a part of the properties of the type; named by its
            /// main `ferro_properties!` block.
            #[doc(hidden)]
            pub fn $part() {
                $( let _ = <$owner>::$name(); )+
            }
        }
    };

    // A part of the properties of a type.
    (
        impl $owner:ident, fn $part:ident {
            $( $(#[$meta:meta])* $vis:vis fn $name:ident() -> $ty:ty $body:block )*
        }
    ) => {
        impl $owner {
            $crate::ferro_properties!(@accessors $owner { $( $(#[$meta])* $vis fn $name() -> $ty $body )* });

            /// Registers a part of the properties of the type; named by its
            /// main `ferro_properties!` block.
            #[doc(hidden)]
            pub fn $part() {
                $( let _ = <$owner>::$name(); )*
            }
        }
    };

    // The main block.
    (
        impl $owner:ident $(, also [$($more:path),* $(,)?])? $(, on_first_use [$($first:path),+ $(,)?])? {
            $( $(#[$meta:meta])* $vis:vis fn $name:ident() -> $ty:ty $body:block )*
        }
    ) => {
        impl $owner {
            $crate::ferro_properties!(@accessors $owner { $( $(#[$meta])* $vis fn $name() -> $ty $body )* });

            /// Registers the properties of the type in declaration order.
            /// Called by the static initialisation of the type.
            #[doc(hidden)]
            pub fn __register_properties() {
                $( let _ = <$owner>::$name(); )*
                $($( $more(); )*)?
            }

            $crate::ferro_properties!(@first_use $($($first),+)?);
        }
    };
}
