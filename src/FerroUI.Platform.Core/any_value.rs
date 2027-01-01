//! Untyped boxed values (`AnyValue`, `BoxedValue`) and value equality semantics shared
//! across `DispatcherTimer`, property storage, and platform contracts.

use std::any::{Any, TypeId};
use std::fmt;
use std::rc::Rc;

/// The bounds every property value type must satisfy.
pub trait PropertyValue: Clone + PartialEq + 'static {}

impl<T: Clone + PartialEq + 'static> PropertyValue for T {}

/// A value of any property value type, for untyped access to properties.
///
/// Implemented for every type that can be a property value. Unlike
/// [`Any`], it supports equality, so untyped values can themselves be
/// property values (for example a data context or a timer tag).
pub trait AnyValue: Any {
    /// The value this one stands for, if it is not the value itself: the member of
    /// a table of an enumeration, or what a probe is asked about. Call
    /// [`as_any`](trait.AnyValue.html#method.as_any) on `dyn AnyValue` instead.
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
    #[optimize(speed)]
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
#[doc(hidden)]
#[derive(Clone, Copy)]
#[repr(C)]
pub struct Parts {
    pub place: *const (),
    pub operations: *const (),
}

impl Parts {
    #[doc(hidden)]
    #[inline(always)]
    pub const fn of(value: &dyn AnyValue) -> Self {
        // SAFETY: the two words of the pointer, in this order, which the constant below makes sure of.
        unsafe { std::mem::transmute::<*const dyn AnyValue, Parts>(value) }
    }

    /// # Safety
    /// The operations are those of the value at `place`, which lives for `'a`.
    #[doc(hidden)]
    #[inline(always)]
    pub unsafe fn whole<'a>(self) -> &'a dyn AnyValue {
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

/// The comparison of two values of the type `T`: all that is left of
/// [`AnyValue::any_value_eq`] for each type.
///
/// # Safety
/// `value` and `other` point to values of `T` that live for the call.
#[optimize(speed)]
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
#[optimize(speed)]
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
/// Whether two property values are equal as the reference compares them: `==`,
/// and a floating-point value that is not a number equals another that is not
/// a number, bare or nullable.
#[inline]
#[optimize(speed)]
pub fn value_equals<T: PartialEq + 'static>(a: &T, b: &T) -> bool {
    a == b || both_not_a_number(a, b)
}

#[inline(always)]
fn both_not_a_number<T: 'static>(a: &T, b: &T) -> bool {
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

#[cfg(any(test, feature = "testing"))]
crate::ferro_thread_local! {
    /// How often a value was asked where it has one of a type.
    #[doc(hidden)]
    pub static PLACES_ASKED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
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
    #[doc(hidden)]
    pub fn place_of(&self, id: TypeId) -> *const () {
        #[cfg(any(test, feature = "testing"))]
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
        self.any_value_eq(other)
    }
}

impl fmt::Debug for dyn AnyValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "AnyValue<{}>", self.type_name())
    }
}

/// An untyped, shared value.
pub type BoxedValue = Rc<dyn AnyValue>;
