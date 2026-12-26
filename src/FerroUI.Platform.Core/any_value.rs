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
    fn any_value_eq(&self, other: &dyn AnyValue) -> bool {
        // SAFETY: `same_value` compares values of the type of `self`.
        unsafe { equals_of_one_type(self, other, same_value::<T>) }
    }

    fn any_value_type_name(&self) -> &'static str {
        crate::type_names::stored_name::<T>()
    }
}

/// The comparison of two values of the type `T`: all that is left of
/// [`AnyValue::any_value_eq`] for each type.
///
/// # Safety
/// `value` and `other` point to values of `T` that live for the call.
unsafe fn same_value<T: PartialEq + 'static>(value: *const (), other: *const ()) -> bool {
    // SAFETY: the caller's.
    unsafe { value_equals(&*value.cast::<T>(), &*other.cast::<T>()) }
}

/// Whether `other` has a value of the type of `value` that equals it: the type check of
/// [`AnyValue::any_value_eq`], out of line, so that each of its copies is this call (#566).
///
/// # Safety
/// `same` compares values of the type of `value`, and the implementation of [`AnyValue`] of
/// `value` is the one of every `PartialEq` type, which is the value itself.
#[inline(never)]
unsafe fn equals_of_one_type(
    value: &dyn AnyValue,
    other: &dyn AnyValue,
    same: unsafe fn(*const (), *const ()) -> bool,
) -> bool {
    let (data, table): (*const (), _) = ((value as *const dyn AnyValue).cast(), value as *const dyn AnyValue);
    let other_data: *const () = (other as *const dyn AnyValue).cast();
    let as_other = table.wrapping_byte_offset((other_data as isize).wrapping_sub(data as isize));
    #[allow(ambiguous_wide_pointer_comparisons)]
    if std::ptr::eq(as_other, other) {
        // SAFETY: a value of the type of `value`; the caller's.
        return unsafe { same(data, other_data) };
    }
    let value: &dyn Any = value;
    let other = other.as_any();
    // SAFETY: as above, after the check of the type.
    value.type_id() == other.type_id() && unsafe { same(data, (other as *const dyn Any).cast()) }
}

/// Deviation (DEVIATIONS.md, Property system): the comparer of the reference
/// in place of `PartialEq` alone.
///
/// Whether two property values are equal as the reference compares them: `==`,
/// and a floating-point value that is not a number equals another that is not
/// a number, bare or nullable.
#[inline]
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

impl dyn AnyValue {
    /// The contained value as [`Any`], for downcasting.
    #[inline]
    pub fn as_any(&self) -> &dyn Any {
        match self.any_value_held() {
            Some(held) => held,
            None => self,
        }
    }

    /// Where the contained value is if it is of the type `id`, or null.
    #[inline(never)]
    fn place_of(&self, id: TypeId) -> *const () {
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
