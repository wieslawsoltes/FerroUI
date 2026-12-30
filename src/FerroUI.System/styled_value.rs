//! The form a property store keeps a value in ([`StyledValue`]).
//!
//! The property store of FerroUI (`ferroui_base`) is compiled once for each type it keeps values
//! as, the storage type of a value type, and not once for each value type of a property: the
//! members of every enumeration and every set of flags are kept as one [`EnumValue`] and an optional
//! member as an `Option<EnumValue>`, the values of the types few properties have as one
//! [`StoredShared`]. Every other type is its own storage type. The trait is here, beside the
//! other items without a user interface, so that a library that has no user interface (a model
//! of the application) states it for its own types; `ferroui_base` re-exports it with the
//! impls of its own types.
//!
//! What a property hands out is always a value of its value type: a read converts the stored
//! value back ([`StyledValue::from_storage`]), and a boxed value, a binding value or a change
//! notification holds the value type.
//!
//! The members of an enumeration are also kept once as static values of its type, in one table for
//! each enumeration ([`EnumMembers`]), which the macros make in the crate that declares the type.
//! What hands out a member as a value of its type, or converts between a member and its numeric
//! value, reads that table with code that every enumeration shares.

use std::alloc::Layout;
use std::any::{Any, TypeId};
use std::cell::Cell;
use std::marker::PhantomData;
use std::mem::{ManuallyDrop, MaybeUninit};
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::Arc;

/// Whether a clone of a `T` runs no code of a program ([`StyledValue::CLONE_RUNS_NO_PROGRAM_CODE`]).
///
/// The store reads such a value where it is, with nothing that keeps it there. That is sound for
/// this reason alone: only code of a program could write or release the value while its clone is
/// made. It says nothing about what a clone costs: that of a text copies its bytes.
///
/// A type may state the same of its comparison. A counted reference cannot, because it compares what
/// it refers to: a brush, whose comparison a program can write.
///
/// Because memory is read by it, a type can state it with `unsafe` alone, and for itself alone: the
/// answer of one type is no answer for another.
#[doc(hidden)]
pub struct CloneRunsNoProgramCode<T> {
    of_clone: bool,
    of_comparison: bool,
    of: PhantomData<fn(T) -> T>,
}

impl<T> CloneRunsNoProgramCode<T> {
    /// The answer of a type that says nothing about its clone.
    pub const NOT_STATED: Self = Self::new(false, false);

    const fn new(of_clone: bool, of_comparison: bool) -> Self {
        Self { of_clone, of_comparison, of: PhantomData }
    }

    /// The clone of a `T` runs no code of a program.
    ///
    /// # Safety
    /// `T::clone` calls nothing that a program can write: no `Clone`, `Drop` or other method of a
    /// type of a program, and no function a program gives. It may add to a count, take memory and
    /// copy bytes. A generic type that clones a value of its parameter, as `Vec<T>` does, cannot
    /// state it.
    pub const unsafe fn stated() -> Self {
        Self::new(true, false)
    }

    /// Neither the clone of a `T` nor the comparison of two runs code of a program.
    ///
    /// # Safety
    /// As for [`stated`](Self::stated), and `T::eq` calls nothing of the kind either.
    pub const unsafe fn stated_with_comparison() -> Self {
        Self::new(true, true)
    }

    pub const fn is_stated(&self) -> bool {
        self.of_clone
    }

    pub const fn is_stated_with_comparison(&self) -> bool {
        self.of_clone && self.of_comparison
    }
}

impl<T> CloneRunsNoProgramCode<Option<T>> {
    /// The clone of an optional value is that of the value, and so is its comparison.
    const fn of_option(value: &CloneRunsNoProgramCode<T>) -> Self {
        Self::new(value.of_clone, value.of_comparison)
    }
}

/// A value type of a styled or attached property: the type its values are kept as by the
/// property store, and the conversions to and from it.
///
/// Implemented for the standard types, `Option<T>`, `Rc<T>`, `Arc<T>`, `Vec<T>`, and in
/// `ferroui_base` for object handles (`Ref<T>`, `ElementRef<T>`) and the enumerations declared
/// with its `ferro_markup_enum!`. A type of an application that is the value type of a styled
/// property implements it with [`styled_value!`](crate::styled_value), which keeps the values as
/// they are:
///
/// ```ignore
/// #[derive(Clone, PartialEq)]
/// pub struct Margins { pub inner: f64, pub outer: f64 }
///
/// ferroui_base::styled_value!(Margins);
/// ```
///
/// An enumeration without markup metadata is kept with the members of every other enumeration
/// with [`styled_enum!`](crate::styled_enum).
pub trait StyledValue: Clone + PartialEq + 'static {
    /// The type the property store keeps values of this type as.
    type Storage: StyledValue;

    /// Whether values of other types are kept as values of this type: `true` for the shared
    /// storage types ([`EnumValue`], `Option<EnumValue>`), whose values
    /// the store converts back to the value type of the property before it hands them to a
    /// change notification. A type that is only its own storage type keeps `false`.
    #[doc(hidden)]
    const SHARED_STORAGE: bool = false;

    /// Whether a clone of a value runs no code of a program ([`CloneRunsNoProgramCode`]). The store
    /// reads such a value where it is, without a lock and without holding the object it is of. A
    /// type that does not state it, which is every type of a program, is read with both.
    #[doc(hidden)]
    const CLONE_RUNS_NO_PROGRAM_CODE: CloneRunsNoProgramCode<Self> = CloneRunsNoProgramCode::NOT_STATED;

    /// The value as the property store keeps it.
    fn into_storage(self) -> Self::Storage;

    /// [`into_storage`](Self::into_storage) for a value that is written now. One that the store keeps as a [`StoredShared`] is given to `write` first, where
    /// it is; `write` returns `true` if it took the value (or refused it), `false` if it needs memory of its own. `None` if `write` took it.
    #[doc(hidden)]
    #[inline(always)]
    fn into_storage_unless(self, write: impl FnOnce(&mut UnboxedShared<'_>) -> bool) -> Option<Self::Storage> {
        let _ = write;
        Some(self.into_storage())
    }

    /// The value a stored value stands for. `storage` was made by
    /// [`into_storage`](Self::into_storage) of a value of this type.
    fn from_storage(storage: Self::Storage) -> Self;

    /// The members of an enumeration kept as an [`EnumValue`]: the table of its members, static
    /// values of the type, which is one static of the crate that declares the type. A change
    /// notification of such a property hands the member out as it is, without converting the
    /// stored value back. `None` for other types.
    ///
    /// Only the crate that declares the type reads the constant (its markup metadata names the
    /// table in a static). Another crate calls [`members`](Self::members): in the browser build
    /// a static of one crate that only another crate names can lose its definition at the link,
    /// so the table is reached through a function of the declaring crate there.
    #[doc(hidden)]
    const MEMBERS: Option<&'static EnumMembers> = None;

    /// The members of the nullable form of an enumeration kept as an [`EnumValue`]: the table of
    /// `Option<Self>`, its `None` and then `Some` of each member, static values of that type, which
    /// the conversions of the nullable form read (`ValueTypes::register_nullable_enum` of
    /// `ferroui_base`). `None` for other types, and for an enumeration whose nullable form is wider
    /// than the enumeration (one that uses every value of its representation). As with
    /// [`MEMBERS`](Self::MEMBERS), another crate calls
    /// [`nullable_members`](Self::nullable_members).
    #[doc(hidden)]
    const NULLABLE_MEMBERS: Option<&'static EnumMembers> = None;

    /// Whether the type has the table of its members ([`MEMBERS`](Self::MEMBERS) is `Some`): what
    /// generic code of another crate decides when it is compiled.
    #[doc(hidden)]
    const HAS_MEMBERS: bool = false;

    /// Whether the type has the table of its nullable form ([`NULLABLE_MEMBERS`](Self::NULLABLE_MEMBERS)
    /// is `Some`): what generic code of another crate decides when it is compiled.
    #[doc(hidden)]
    const HAS_NULLABLE_MEMBERS: bool = false;

    /// [`MEMBERS`](Self::MEMBERS), for a crate that does not declare the type.
    #[doc(hidden)]
    #[inline(always)]
    fn members() -> Option<&'static EnumMembers> {
        None
    }

    /// [`NULLABLE_MEMBERS`](Self::NULLABLE_MEMBERS), for a crate that does not declare the type.
    #[doc(hidden)]
    #[inline(always)]
    fn nullable_members() -> Option<&'static EnumMembers> {
        None
    }

    /// The static value a stored value of a storage type stands for, found in `members` (the
    /// [`MEMBERS`](Self::MEMBERS) of the value type): the member of an enumeration. `None` for
    /// every other storage type.
    #[doc(hidden)]
    #[inline(always)]
    fn member_of(&self, members: Option<&'static EnumMembers>) -> Option<&'static dyn Any> {
        let _ = members;
        None
    }

    /// Calls `read` with the value a stored value stands for: borrowed where the type is its
    /// own storage type, a converted copy otherwise.
    #[inline]
    fn with_storage<R>(storage: &Self::Storage, read: impl FnOnce(&Self) -> R) -> R {
        read(&Self::from_storage(storage.clone()))
    }

    /// Converts a stored value produced by [`into_storage`](Self::into_storage) back to `Self`
    /// without re-checking invariants already enforced by the property store.
    ///
    /// # Safety
    /// `storage` must have been produced by `Self::into_storage` for this exact `Self` type.
    #[doc(hidden)]
    #[inline(always)]
    unsafe fn from_storage_trusted(storage: Self::Storage) -> Self {
        Self::from_storage(storage)
    }

    /// Borrows a stored value as `&Self` without re-checking invariants already enforced by
    /// the property store.
    ///
    /// # Safety
    /// `storage` must have been produced by `Self::into_storage` for this exact `Self` type.
    #[doc(hidden)]
    #[inline(always)]
    unsafe fn with_storage_trusted<R>(storage: &Self::Storage, read: impl FnOnce(&Self) -> R) -> R {
        Self::with_storage(storage, read)
    }
}

/// Implements [`StyledValue`] for types whose values the property store keeps as they are (the
/// storage type of each is the type itself).
///
/// ```ignore
/// ferroui_base::styled_value!(Thickness, CornerRadius);
/// // A generic type:
/// ferroui_base::styled_value!(impl<T> for Selector<T>);
/// ```
///
/// Each storage type is a copy of the property store, about 20 kB. A type few properties have is kept with the values of
/// all such types, as one [`StoredShared`]: a value is then on the heap, and its property costs no copy.
///
/// ```ignore
/// ferroui_base::styled_value!(shared ErrorConverter, TickList);
/// ferroui_base::styled_value!(shared impl<T> for Selector<T>);
/// ```
///
/// A set of flags (a `bitflags!` type of at most 64 bits) is kept as its number, with the members of the enumerations:
///
/// ```ignore
/// ferroui_base::styled_value!(flags KeyModifiers);
/// ```
#[macro_export]
macro_rules! styled_value {
    (shared impl<$($param:ident),* $(,)?> for $type_:ty) => {
        impl<$($param: 'static),*> $crate::StyledValue for $type_
        where
            $type_: ::core::clone::Clone + ::core::cmp::PartialEq,
        {
            $crate::__shared_storage!();
        }
    };
    (shared $($type_:ty),* $(,)?) => {
        $(
            impl $crate::StyledValue for $type_ {
                $crate::__shared_storage!();
            }
        )*
    };
    (flags $($type_:ty),* $(,)?) => {
        $(
            impl $crate::StyledValue for $type_ {
                type Storage = $crate::EnumValue;

                #[inline(always)]
                fn into_storage(self) -> $crate::EnumValue {
                    $crate::EnumValue::new(self.bits() as i64)
                }

                // A value may hold bits no member names, which are kept.
                #[inline(always)]
                fn from_storage(storage: $crate::EnumValue) -> Self {
                    <$type_>::from_bits_retain(storage.value() as _)
                }
            }
        )*
    };
    (impl<$($param:ident),* $(,)?> for $type_:ty) => {
        impl<$($param: 'static),*> $crate::StyledValue for $type_
        where
            $type_: ::core::clone::Clone + ::core::cmp::PartialEq,
        {
            $crate::__own_storage!();
        }
    };
    (unsafe shared_stated_with_comparison $($type_:ty),* $(,)?) => {
        $(
            impl $crate::StyledValue for $type_ {
                // SAFETY: caller vouches that neither `Clone` nor `PartialEq` runs arbitrary program code.
                const CLONE_RUNS_NO_PROGRAM_CODE: $crate::CloneRunsNoProgramCode<Self> =
                    unsafe { $crate::CloneRunsNoProgramCode::stated_with_comparison() };
                $crate::__shared_pure_storage!();
            }
        )*
    };
    // `$stated` is a function of `CloneRunsNoProgramCode`, whose safety rules whoever writes `unsafe` here vouches for.
    (unsafe $stated:ident $($type_:ty),* $(,)?) => {
        $(
            impl $crate::StyledValue for $type_ {
                // SAFETY: as above.
                const CLONE_RUNS_NO_PROGRAM_CODE: $crate::CloneRunsNoProgramCode<Self> = unsafe { $crate::CloneRunsNoProgramCode::$stated() };
                $crate::__own_storage!();
            }
        )*
    };
    ($($type_:ty),* $(,)?) => {
        $(
            impl $crate::StyledValue for $type_ {
                $crate::__own_storage!();
            }
        )*
    };
}

/// The items of [`StyledValue`] for a type whose values are kept as they are.
#[doc(hidden)]
#[macro_export]
macro_rules! __own_storage {
    () => {
        type Storage = Self;

        #[inline(always)]
        fn into_storage(self) -> Self {
            self
        }

        #[inline(always)]
        fn from_storage(storage: Self) -> Self {
            storage
        }

        #[inline(always)]
        fn with_storage<R>(storage: &Self, read: impl FnOnce(&Self) -> R) -> R {
            read(storage)
        }
    };
}

/// The items of [`StyledValue`] for a type kept as a [`StoredShared`].
#[doc(hidden)]
#[macro_export]
macro_rules! __shared_storage {
    () => {
        type Storage = $crate::StoredShared;

        #[inline]
        fn into_storage(self) -> $crate::StoredShared {
            $crate::StoredShared::new(self)
        }

        #[inline]
        fn into_storage_unless(
            self,
            write: impl FnOnce(&mut $crate::UnboxedShared<'_>) -> bool,
        ) -> ::core::option::Option<$crate::StoredShared> {
            $crate::StoredShared::new_unless(self, write)
        }

        #[inline]
        fn from_storage(storage: $crate::StoredShared) -> Self {
            ::core::clone::Clone::clone(storage.get::<Self>())
        }

        #[inline]
        fn with_storage<R>(storage: &$crate::StoredShared, read: impl FnOnce(&Self) -> R) -> R {
            read(storage.get::<Self>())
        }

        #[inline]
        unsafe fn from_storage_trusted(storage: $crate::StoredShared) -> Self {
            // SAFETY: the caller's: the value was made by `into_storage` of this type.
            ::core::clone::Clone::clone(unsafe { storage.get_trusted::<Self>() })
        }

        #[inline]
        unsafe fn with_storage_trusted<R>(storage: &$crate::StoredShared, read: impl FnOnce(&Self) -> R) -> R {
            // SAFETY: as above.
            read(unsafe { storage.get_trusted::<Self>() })
        }
    };
}

/// The items of [`StyledValue`] for a framework value type kept in [`StoredSharedPure`] whose
/// `Clone` and `PartialEq` run no arbitrary program code.
#[doc(hidden)]
#[macro_export]
macro_rules! __shared_pure_storage {
    () => {
        type Storage = $crate::StoredSharedPure;

        #[inline]
        fn into_storage(self) -> $crate::StoredSharedPure {
            // SAFETY: caller of `styled_value!(unsafe shared_stated_with_comparison ...)` vouched
            // that `Clone` and `PartialEq` on `Self` run no program code.
            unsafe { $crate::StoredSharedPure::new(self) }
        }

        #[inline]
        fn into_storage_unless(
            self,
            write: impl FnOnce(&mut $crate::UnboxedShared<'_>) -> bool,
        ) -> ::core::option::Option<$crate::StoredSharedPure> {
            // SAFETY: as above.
            unsafe { $crate::StoredSharedPure::new_unless(self, write) }
        }

        #[inline]
        fn from_storage(storage: $crate::StoredSharedPure) -> Self {
            ::core::clone::Clone::clone(storage.get::<Self>())
        }

        #[inline]
        fn with_storage<R>(storage: &$crate::StoredSharedPure, read: impl FnOnce(&Self) -> R) -> R {
            read(storage.get::<Self>())
        }

        #[inline]
        unsafe fn from_storage_trusted(storage: $crate::StoredSharedPure) -> Self {
            // SAFETY: the caller's: the value was made by `into_storage` of this type.
            ::core::clone::Clone::clone(unsafe { storage.get_trusted::<Self>() })
        }

        #[inline]
        unsafe fn with_storage_trusted<R>(storage: &$crate::StoredSharedPure, read: impl FnOnce(&Self) -> R) -> R {
            // SAFETY: as above.
            read(unsafe { storage.get_trusted::<Self>() })
        }
    };
}

/// Implements [`StyledValue`] for a fieldless enumeration, kept as an [`EnumValue`] with the
/// members of every other enumeration. Every variant is listed: the conversions are a `match`
/// each way, and one that misses a variant does not compile.
///
/// ```ignore
/// ferroui_base::styled_enum!(Placement { Top, Bottom, Left, Right });
/// ```
///
/// An enumeration declared with `ferro_markup_enum!` (`ferroui_base`) has the implementation
/// already.
#[macro_export]
macro_rules! styled_enum {
    ($type_:ident { $($member:ident $(= $variant:ident)?),* $(,)? }) => {
        $crate::__styled_enum!($type_ { $($member $(= $variant)?),* });
    };
}

/// The implementation of [`StyledValue`] for a fieldless enumeration, with the members in the
/// syntax of `ferro_markup_enum!` (`Member` or `Member = Variant`).
#[doc(hidden)]
#[macro_export]
macro_rules! __styled_enum {
    ($type_:ident { $($member:ident $(= $variant:ident)?),* $(,)? }) => {
        impl $crate::StyledValue for $type_ {
            type Storage = $crate::EnumValue;

            // One table of the members for the type, a static of the crate that declares it: every
            // crate that reads it (the properties of the type, its markup metadata) refers to that
            // static, and none has a copy of the members of its own.
            const MEMBERS: ::core::option::Option<&'static $crate::EnumMembers> = {
                static MEMBERS: $crate::EnumMembers = $crate::EnumMembers::new(
                    &[$($crate::__styled_enum_variant!($type_, $member $(, $variant)?),)*],
                    &[$($crate::__styled_enum_variant!($type_, $member $(, $variant)?) as i64,)*],
                    ::core::any::type_name::<$type_>,
                );
                ::core::option::Option::Some(&MEMBERS)
            };

            // The nullable form, `None` and each member, in a table of its own, which only the
            // registration of the nullable form names.
            const NULLABLE_MEMBERS: ::core::option::Option<&'static $crate::EnumMembers> = {
                static MEMBERS: $crate::EnumMembers = $crate::EnumMembers::nullable(
                    &[
                        ::core::option::Option::None,
                        $(::core::option::Option::Some($crate::__styled_enum_variant!($type_, $member $(, $variant)?)),)*
                    ],
                    ::core::any::type_name::<::core::option::Option<$type_>>,
                );
                if $crate::EnumMembers::keeps_nullable::<$type_>() {
                    ::core::option::Option::Some(&MEMBERS)
                } else {
                    ::core::option::Option::None
                }
            };

            const HAS_MEMBERS: bool = true;

            const HAS_NULLABLE_MEMBERS: bool = $crate::EnumMembers::keeps_nullable::<$type_>();

            // The tables for another crate: functions of this crate in the browser build, where a
            // static that only another crate names can lose its definition at the link; inlined
            // elsewhere, where the reference to the static is all they are.
            #[cfg_attr(target_family = "wasm", inline(never))]
            #[cfg_attr(not(target_family = "wasm"), inline)]
            fn members() -> ::core::option::Option<&'static $crate::EnumMembers> {
                <Self as $crate::StyledValue>::MEMBERS
            }

            #[cfg_attr(target_family = "wasm", inline(never))]
            #[cfg_attr(not(target_family = "wasm"), inline)]
            fn nullable_members() -> ::core::option::Option<&'static $crate::EnumMembers> {
                <Self as $crate::StyledValue>::NULLABLE_MEMBERS
            }

            #[inline(always)]
            #[allow(unreachable_patterns)]
            fn into_storage(self) -> $crate::EnumValue {
                // The match names every variant: an enumeration with one more does not compile
                // here, so `from_storage` below knows every value it can be given.
                $crate::EnumValue::new(match self {
                    $(
                        $crate::__styled_enum_variant!($type_, $member $(, $variant)?) => {
                            $crate::__styled_enum_variant!($type_, $member $(, $variant)?) as i64
                        }
                    )*
                })
            }

            #[inline(always)]
            fn from_storage(storage: $crate::EnumValue) -> Self {
                let value = storage.value();
                $(
                    if value == $crate::__styled_enum_variant!($type_, $member $(, $variant)?) as i64 {
                        return $crate::__styled_enum_variant!($type_, $member $(, $variant)?);
                    }
                )*
                $crate::EnumValue::foreign()
            }

            // The number of a member is its representation (checked by `EnumMembers::new`): no
            // comparison with each member.
            #[inline(always)]
            unsafe fn from_storage_trusted(storage: $crate::EnumValue) -> Self {
                // SAFETY: the caller's: the number of a member of this enumeration.
                unsafe { storage.member_trusted::<Self>() }
            }

            #[inline(always)]
            unsafe fn with_storage_trusted<R>(storage: &$crate::EnumValue, read: impl FnOnce(&Self) -> R) -> R {
                // SAFETY: as above.
                read(&unsafe { storage.member_trusted::<Self>() })
            }
        }
    };
}

/// The variant of an enumeration member written `Member` or `Member = Variant`.
#[doc(hidden)]
#[macro_export]
macro_rules! __styled_enum_variant {
    ($type_:ident, $member:ident) => {
        $type_::$member
    };
    ($type_:ident, $member:ident, $variant:ident) => {
        $type_::$variant
    };
}

/// The form the property store keeps a member of an enumeration in: its numeric value. One
/// storage type for every enumeration, so that the store is compiled once for all of them; what
/// a property hands out is the member itself ([`StyledValue::from_storage`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EnumValue(i64);

impl EnumValue {
    /// The stored form of the member whose numeric value is `value`.
    #[inline]
    pub const fn new(value: i64) -> Self {
        Self(value)
    }

    /// The numeric value of the member.
    #[inline]
    pub const fn value(self) -> i64 {
        self.0
    }

    /// The member of the enumeration `T` whose numeric value this is.
    ///
    /// # Safety
    /// `T` is an enumeration without fields that has a member with this number, and the
    /// representation of its members is their numeric value ([`EnumMembers::new`]).
    #[doc(hidden)]
    #[inline(always)]
    pub unsafe fn member_trusted<T>(self) -> T {
        let bytes = self.0.to_ne_bytes();
        // The low bytes of the number.
        let first = if cfg!(target_endian = "big") { bytes.len() - core::mem::size_of::<T>() } else { 0 };
        // SAFETY: the caller's: the representation of a member, which has at most eight bytes.
        unsafe { bytes.as_ptr().add(first).cast::<T>().read_unaligned() }
    }

    /// A stored value that is no member of the enumeration it is read as: a value of another
    /// enumeration given to the store of a property. The store never does that.
    #[cold]
    #[inline(never)]
    #[track_caller]
    pub fn foreign<T>() -> T {
        panic!("a stored enumeration value is read as another enumeration")
    }
}

impl StyledValue for EnumValue {
    type Storage = Self;
    const SHARED_STORAGE: bool = true;
    // SAFETY: a clone is a copy of the number, and two are compared by it.
    const CLONE_RUNS_NO_PROGRAM_CODE: CloneRunsNoProgramCode<Self> =
        unsafe { CloneRunsNoProgramCode::stated_with_comparison() };

    #[inline(always)]
    fn member_of(&self, members: Option<&'static EnumMembers>) -> Option<&'static dyn Any> {
        members?.member(self.0)
    }

    #[inline(always)]
    fn into_storage(self) -> Self {
        self
    }

    #[inline(always)]
    fn from_storage(storage: Self) -> Self {
        storage
    }

    #[inline(always)]
    fn with_storage<R>(storage: &Self, read: impl FnOnce(&Self) -> R) -> R {
        read(storage)
    }
}

/// The form the property store keeps the values of the types in that few properties have
/// ([`styled_value!`](crate::styled_value) with `shared`): one word for a value of any of them, so that the
/// store is compiled once for all.
///
/// The value is on the heap with the number of those who have it. A copy is the same value, and a read borrows it. Nobody writes it, but for the store
/// that is the only one who has it ([`UnboxedShared::swap`]).
pub struct StoredShared(NonNull<SharedHead>);

#[repr(C)]
struct SharedHead {
    owners: Cell<usize>,
    form: &'static SharedForm,
}

#[repr(C)]
struct SharedValue<T> {
    head: SharedHead,
    value: T,
}

/// What the shared code cannot know of a value without its type.
struct SharedForm {
    type_id: TypeId,
    /// Whether two values of the type are equal.
    equals: unsafe fn(NonNull<SharedHead>, NonNull<SharedHead>) -> bool,
    /// Drops a value nobody has any more, and leaves its memory.
    drop_value: unsafe fn(NonNull<SharedHead>),
    /// The memory of a value with its head.
    layout: Layout,
}

impl SharedForm {
    const fn of<T: PartialEq + 'static>() -> Self {
        /// # Safety
        /// Both are heads of a `SharedValue<T>`.
        unsafe fn equals<T: PartialEq>(this: NonNull<SharedHead>, other: NonNull<SharedHead>) -> bool {
            // SAFETY: the caller's.
            unsafe { this.cast::<SharedValue<T>>().as_ref().value == other.cast::<SharedValue<T>>().as_ref().value }
        }
        /// # Safety
        /// The head is that of a `SharedValue<T>`, which nobody has.
        unsafe fn drop_value<T>(this: NonNull<SharedHead>) {
            // SAFETY: the caller's.
            unsafe { std::ptr::drop_in_place(&raw mut (*this.cast::<SharedValue<T>>().as_ptr()).value) };
        }
        Self { type_id: TypeId::of::<T>(), equals: equals::<T>, drop_value: drop_value::<T>, layout: Layout::new::<SharedValue<T>>() }
    }

    /// Whether both are the form of one type, which may have more than one.
    #[inline]
    fn is_of_type_of(&'static self, other: &'static Self) -> bool {
        std::ptr::eq(self, other) || self.type_id == other.type_id
    }
}

impl StoredShared {
    /// The stored form of a value.
    #[inline]
    pub fn new<T: PartialEq + 'static>(value: T) -> Self {
        let head = SharedHead { owners: Cell::new(1), form: const { &SharedForm::of::<T>() } };
        // The address of the whole value: that of its head, which is its first field.
        Self(NonNull::from(Box::leak(Box::new(SharedValue { head, value }))).cast())
    }

    /// The stored form of a value that is written now, unless `write` takes the value ([`StyledValue::into_storage_unless`]).
    #[doc(hidden)]
    #[inline]
    pub fn new_unless<T: PartialEq + 'static>(
        value: T,
        write: impl FnOnce(&mut UnboxedShared<'_>) -> bool,
    ) -> Option<Self> {
        let head = SharedHead { owners: Cell::new(1), form: const { &SharedForm::of::<T>() } };
        let mut place = ManuallyDrop::new(SharedValue { head, value });
        let ptr: *mut SharedValue<T> = &mut *place;
        struct DropPlace<T>(*mut SharedValue<T>);
        impl<T> Drop for DropPlace<T> {
            #[inline(always)]
            fn drop(&mut self) {
                // SAFETY: `ptr` points to the initialized `SharedValue<T>` in `place`, dropped once.
                unsafe { std::ptr::drop_in_place(self.0) };
            }
        }
        let guard = DropPlace(ptr);
        // SAFETY: `ptr` is a non-null stack address.
        let mut unboxed = UnboxedShared { head: unsafe { NonNull::new_unchecked(ptr.cast()) }, place: PhantomData };
        if write(&mut unboxed) {
            // SAFETY: `ptr` is still initialized and `unboxed` is no longer used.
            debug_assert!(unsafe { (*ptr).head.owners.get() } == 1, "a value is lent no longer than it is there");
            drop(guard);
            None
        } else {
            // SAFETY: `ptr` is still initialized and `unboxed` is moved into heap memory below.
            debug_assert!(unsafe { (*ptr).head.owners.get() } == 1, "a value is lent no longer than it is there");
            std::mem::forget(guard);
            // SAFETY: ownership of the bytes at `ptr` transfers to the heap allocation without running `DropPlace`.
            Some(unsafe { unboxed.into_shared() })
        }
    }

    #[inline]
    fn head(&self) -> &SharedHead {
        // SAFETY: the value lives as long as somebody has it.
        unsafe { self.0.as_ref() }
    }

    /// How many have the value.
    #[doc(hidden)]
    #[inline]
    pub fn owners(&self) -> usize {
        self.head().owners.get()
    }

    /// The value, which is one of the type `T`: the store gives a property the values it was given.
    #[inline]
    pub fn get<T: 'static>(&self) -> &T {
        if self.head().form.type_id != TypeId::of::<T>() {
            Self::foreign();
        }
        // SAFETY: the value is of the type `T`.
        unsafe { self.get_trusted() }
    }

    /// [`get`](Self::get) without asking for the type.
    ///
    /// # Safety
    /// The value is of the type `T`.
    #[doc(hidden)]
    #[inline]
    pub unsafe fn get_trusted<T: 'static>(&self) -> &T {
        debug_assert!(self.head().form.type_id == TypeId::of::<T>());
        // SAFETY: the caller's; the value lives as long as `self` has it.
        unsafe { &self.0.cast::<SharedValue<T>>().as_ref().value }
    }

    #[cold]
    #[inline(never)]
    #[track_caller]
    fn foreign() -> ! {
        panic!("a stored value is read as one of another type")
    }
}

impl Clone for StoredShared {
    #[inline]
    fn clone(&self) -> Self {
        let owners = &self.head().owners;
        owners.set(crate::expected!(owners.get().checked_add(1), "a stored value has too many owners"));
        Self(self.0)
    }
}

impl Drop for StoredShared {
    #[inline]
    fn drop(&mut self) {
        let head = self.head();
        let left = head.owners.get() - 1;
        head.owners.set(left);
        if left == 0 {
            // SAFETY: nobody else has the value.
            unsafe { free(self.0) };
        }
    }
}

/// Drops a value nobody has any more, and frees its memory.
///
/// # Safety
/// The head is that of a [`StoredShared`] that nobody uses after it.
#[inline(never)]
unsafe fn free(head: NonNull<SharedHead>) {
    struct Freed(NonNull<SharedHead>, Layout);
    impl Drop for Freed {
        fn drop(&mut self) {
            // SAFETY: the memory was made with this layout, by a box or by `UnboxedShared::into_shared`.
            unsafe { std::alloc::dealloc(self.0.as_ptr().cast(), self.1) };
        }
    }
    // SAFETY: the caller's.
    let form = unsafe { head.as_ref() }.form;
    // The memory is freed as well if the drop of the value panics.
    let _freed = Freed(head, form.layout);
    // SAFETY: the caller's.
    unsafe { (form.drop_value)(head) };
}

impl PartialEq for StoredShared {
    #[inline(never)]
    fn eq(&self, other: &Self) -> bool {
        let form = self.head().form;
        // SAFETY: both values are of the type the form is of.
        form.is_of_type_of(other.head().form) && unsafe { (form.equals)(self.0, other.0) }
    }
}

/// A value on its way into the store, in the form of a [`StoredShared`] but still in the memory of who writes it. It gets memory of its own only where it
/// needs some ([`into_shared`](Self::into_shared)): the store puts it in the place of the value before otherwise ([`swap`](Self::swap)).
#[doc(hidden)]
pub struct UnboxedShared<'a> {
    head: NonNull<SharedHead>,
    place: PhantomData<&'a mut ()>,
}

impl UnboxedShared<'_> {
    #[inline]
    fn form(&self) -> &'static SharedForm {
        // SAFETY: the value is there as long as `self`.
        unsafe { self.head.as_ref() }.form
    }

    /// The value in memory of its own.
    ///
    /// # Safety
    /// Ownership of the initialized bytes at `self.head` must transfer to the returned [`StoredShared`]
    /// without the caller dropping them in place.
    #[inline(never)]
    unsafe fn into_shared(self) -> StoredShared {
        let layout = self.form().layout;
        // SAFETY: the layout is not that of nothing: a head is in it.
        let Some(block) = NonNull::new(unsafe { std::alloc::alloc(layout) }) else { std::alloc::handle_alloc_error(layout) };
        // SAFETY: a value with its head is in the one place, and the other one is as large.
        unsafe { self.head.cast::<u8>().copy_to_nonoverlapping(block, layout.size()) };
        StoredShared(block.cast())
    }

    /// Whether the value that is `stored` equals this one; `None` if it is of another type.
    #[inline]
    pub fn is_equal_to(&self, stored: &StoredShared) -> Option<bool> {
        let form = stored.head().form;
        // SAFETY: both values are of the type the form is of.
        form.is_of_type_of(self.form()).then(|| unsafe { (form.equals)(stored.0, self.head) })
    }

    /// Puts the value in the place of the one that is `stored`, which this one is then.
    ///
    /// # Safety
    /// Both are of one type ([`is_equal_to`](Self::is_equal_to)), and nobody reads the value that is `stored` while this runs.
    #[inline]
    pub unsafe fn swap(&mut self, stored: &StoredShared) {
        debug_assert!(self.form().is_of_type_of(stored.head().form));
        let words = (self.form().layout.size() - size_of::<SharedHead>()) / size_of::<usize>();
        // What is behind a head: the value, and before it what its alignment leaves free. The size is a multiple of the alignment, which is that of a word at
        // least.
        // SAFETY: the values are as large, and are not one: this one has no owner that the store knows.
        unsafe {
            let [this, other] = [self.head, stored.0].map(|head| head.add(1).cast::<MaybeUninit<usize>>().as_ptr());
            std::ptr::swap_nonoverlapping(this, other, words);
        }
    }

    /// The value as the store has one, to lend it to who is told of it: one more has it as long as that is there.
    ///
    /// # Safety
    /// What it gives is dropped before `self`, and so are its clones.
    #[inline]
    pub unsafe fn as_stored(&self) -> StoredShared {
        // The value has itself, so that no drop of a clone finds that nobody has it.
        StoredShared::clone(&ManuallyDrop::new(StoredShared(self.head)))
    }
}

impl StyledValue for StoredShared {
    type Storage = Self;
    const SHARED_STORAGE: bool = true;
    // SAFETY: a clone adds one to the count beside the value.
    const CLONE_RUNS_NO_PROGRAM_CODE: CloneRunsNoProgramCode<Self> = unsafe { CloneRunsNoProgramCode::stated() };

    #[inline(always)]
    fn into_storage(self) -> Self {
        self
    }

    #[inline(always)]
    fn from_storage(storage: Self) -> Self {
        storage
    }

    #[inline(always)]
    fn with_storage<R>(storage: &Self, read: impl FnOnce(&Self) -> R) -> R {
        read(storage)
    }
}

/// A [`StoredShared`] restricted by its `unsafe` constructors to framework value types whose
/// `Clone` and `PartialEq` run no arbitrary program code.
///
/// Cold framework value types (`Rect`, `Matrix`, `RelativePoint`, `BoxShadows`, `FontFamily`,
/// `Transitions`, `NameScopeRef`, etc.) share this single storage type so the property store
/// monomorphizes once across all of them while retaining [`CloneRunsNoProgramCode::stated_with_comparison`]
/// in-place comparison semantics.
#[repr(transparent)]
#[derive(Clone, PartialEq)]
pub struct StoredSharedPure(StoredShared);

impl StoredSharedPure {
    /// Boxes `value` into shared pure storage.
    ///
    /// # Safety
    /// Neither `T::clone` nor `T::eq` may execute arbitrary program code or re-enter the property store.
    #[inline]
    pub unsafe fn new<T: PartialEq + 'static>(value: T) -> Self {
        Self(StoredShared::new(value))
    }

    /// Writes `value` in place via `write` when possible, otherwise boxes it into shared pure storage.
    ///
    /// # Safety
    /// Neither `T::clone` nor `T::eq` may execute arbitrary program code or re-enter the property store.
    #[inline]
    pub unsafe fn new_unless<T: PartialEq + 'static>(
        value: T,
        write: impl FnOnce(&mut UnboxedShared<'_>) -> bool,
    ) -> Option<Self> {
        StoredShared::new_unless(value, write).map(Self)
    }

    /// Re-wraps a [`StoredShared`] already known to hold a pure framework value.
    ///
    /// # Safety
    /// `shared` must have originated from [`StoredSharedPure::new`] / [`StoredSharedPure::new_unless`].
    #[inline(always)]
    pub unsafe fn from_shared_unchecked(shared: StoredShared) -> Self {
        Self(shared)
    }

    /// Borrows the underlying [`StoredShared`].
    #[inline(always)]
    pub fn as_shared(&self) -> &StoredShared {
        &self.0
    }

    /// Borrows the held `T`, checking its runtime type.
    #[inline]
    pub fn get<T: 'static>(&self) -> &T {
        self.0.get::<T>()
    }

    /// Borrows the held `T` without a runtime type check.
    ///
    /// # Safety
    /// `self` must hold a value of type `T`.
    #[inline]
    pub unsafe fn get_trusted<T: 'static>(&self) -> &T {
        // SAFETY: forwarded to caller's invariant.
        unsafe { self.0.get_trusted::<T>() }
    }
}

impl StyledValue for StoredSharedPure {
    type Storage = Self;
    const SHARED_STORAGE: bool = true;
    // SAFETY: `StoredSharedPure` is only constructed via `unsafe` constructors for types whose
    // `Clone` and `PartialEq` run no arbitrary program code, and cloning only increments the refcount.
    const CLONE_RUNS_NO_PROGRAM_CODE: CloneRunsNoProgramCode<Self> =
        unsafe { CloneRunsNoProgramCode::stated_with_comparison() };

    #[inline(always)]
    fn into_storage(self) -> Self {
        self
    }

    #[inline(always)]
    fn from_storage(storage: Self) -> Self {
        storage
    }

    #[inline(always)]
    fn with_storage<R>(storage: &Self, read: impl FnOnce(&Self) -> R) -> R {
        read(storage)
    }
}

/// The members of an enumeration as static values of its type: one table for each enumeration, a
/// static of the crate that declares the type ([`styled_enum!`](crate::styled_enum), and the
/// `ferro_markup_enum!` of `ferroui_base`, make it; [`StyledValue::MEMBERS`] names it).
///
/// What hands out a member as a value of its type (`&'static dyn Any`), finds the member of a
/// numeric value or reads the numeric value of a value reads the table with the code below, which
/// every enumeration shares: an enumeration costs its data, and no code of its own
/// (docs/binary-size.md, section 4.36).
///
/// The members are an array of values of the type, in the order of the declaration. The
/// representation of a member is its numeric value, the discriminant (the table checks that when it
/// is made, at compile time), so the numeric value of a value of the type is read from the value
/// itself.
pub struct EnumMembers {
    /// The first member, as `dyn Any`, with the provenance of the whole array: member `i` is
    /// `i * size` bytes after it.
    first: *const dyn Any,
    /// The name of the Rust type (`core::any::type_name`).
    type_name: fn() -> &'static str,
    /// The number of members.
    len: u16,
    /// The size of the type: 0, 1, 2, 4 or 8 bytes.
    size: u8,
    /// [`SIGNED`](Self::SIGNED) and [`SEQUENTIAL`](Self::SEQUENTIAL).
    flags: u8,
    /// The numeric value of the member of a type of size zero, which has no representation to
    /// read it from (an enumeration of one member with a discriminant of its own); 0 otherwise.
    zero_size_number: i32,
}

// SAFETY: the table only reads an immutable static array of values of a type that is `Sync`
// (`EnumMembers::new` requires it).
unsafe impl Sync for EnumMembers {}
// SAFETY: as above.
unsafe impl Send for EnumMembers {}

impl EnumMembers {
    /// The table of the members `values` of an enumeration, whose numeric values are `numbers`
    /// (the discriminants, `Member as i64`, in the same order). Made at compile time, in the
    /// static the macros declare; it fails to compile when the representation of a member is not
    /// its numeric value (a type that is not an enumeration without fields) or is wider than
    /// 64 bits.
    #[doc(hidden)]
    pub const fn new<T: Any + Sync>(values: &'static [T], numbers: &[i64], type_name: fn() -> &'static str) -> Self {
        let size = core::mem::size_of::<T>();
        assert!(values.len() == numbers.len(), "an enumeration lists a numeric value for each member");
        assert!(values.len() <= u16::MAX as usize, "an enumeration has at most 65535 members");
        assert!(matches!(size, 0 | 1 | 2 | 4 | 8), "the representation of an enumeration is 0, 1, 2, 4 or 8 bytes");
        let mut signed = false;
        let mut i = 0;
        while i < numbers.len() {
            if numbers[i] < 0 {
                signed = true;
            }
            i += 1;
        }
        // A type of size zero has one member (or none): its number is kept, as it cannot be read.
        let zero_size_number = match (size, numbers.len()) {
            (0, 0) => 0,
            (0, _) => {
                assert!(numbers[0] >= i32::MIN as i64 && numbers[0] <= i32::MAX as i64, "the member of an enumeration of size zero has a 32-bit value");
                numbers[0] as i32
            }
            _ => 0,
        };
        let mut sequential = true;
        let mut i = 0;
        while i < values.len() {
            let representation = (&values[i]) as *const T as *const u8;
            // SAFETY: `representation` points to a value of `T`: `size` initialized bytes.
            let number = unsafe { read_number(representation, size, signed) } + zero_size_number as i64;
            assert!(number == numbers[i], "the representation of a member of an enumeration is its numeric value");
            if number != i as i64 {
                sequential = false;
            }
            i += 1;
        }
        let flags = (if signed { Self::SIGNED } else { 0 }) | (if sequential { Self::SEQUENTIAL } else { 0 });
        Self { first: values.as_ptr() as *const dyn Any, type_name, len: values.len() as u16, size: size as u8, flags, zero_size_number }
    }

    /// A representation is read as a signed integer: an enumeration with a negative member.
    const SIGNED: u8 = 1;
    /// The members are numbered from zero in order (member `i` has the numeric value `i`), as most
    /// are: the place of a member is then its numeric value, with nothing to read.
    const SEQUENTIAL: u8 = 2;

    #[inline]
    fn sequential(&self) -> bool {
        self.flags & Self::SEQUENTIAL != 0
    }

    /// Whether the nullable form of `T` (`Option<T>`) has a table of its members: a form no wider
    /// than `T` (the null is a value no member has) or of a type of size zero, whose
    /// representation is then initialized in every byte, and at most 64 bits wide.
    #[doc(hidden)]
    pub const fn keeps_nullable<T>() -> bool {
        let size = core::mem::size_of::<Option<T>>();
        (size == core::mem::size_of::<T>() || core::mem::size_of::<T>() == 0) && matches!(size, 1 | 2 | 4 | 8)
    }

    /// The table of the nullable form of an enumeration, `values` (`None` and then `Some` of each
    /// member, in the order of the members), with the name of `Option<T>`. Made at compile time,
    /// in the static the macros declare. The numeric value of an entry is its representation, which
    /// is the identity of the value: the table only finds and compares entries. Empty when the form
    /// has no table ([`keeps_nullable`](Self::keeps_nullable)).
    #[doc(hidden)]
    pub const fn nullable<T: Any + Sync>(values: &'static [Option<T>], type_name: fn() -> &'static str) -> Self {
        assert!(values.len() <= u16::MAX as usize, "an enumeration has at most 65535 members");
        let (len, size) = match Self::keeps_nullable::<T>() {
            true => (values.len(), core::mem::size_of::<Option<T>>()),
            false => (0, 0),
        };
        Self {
            first: values.as_ptr() as *const dyn Any,
            type_name,
            len: len as u16,
            size: size as u8,
            flags: 0,
            zero_size_number: 0,
        }
    }

    /// The number of members.
    #[inline]
    pub fn len(&self) -> usize {
        self.len as usize
    }

    /// Whether the enumeration has no members.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The type of the members.
    #[inline]
    pub fn type_id(&self) -> TypeId {
        // SAFETY: `first` points to the first of the `len` values of the static array, or, with no
        // member, is the dangling, aligned pointer of an empty array of a type of size zero (an
        // enumeration without members): a value of the type either way.
        unsafe { &*self.first }.type_id()
    }

    /// The name of the Rust type of the members (`core::any::type_name`).
    #[inline]
    pub fn type_name(&self) -> &'static str {
        (self.type_name)()
    }

    /// The member at `index` in the order of the declaration, as a value of the type.
    #[inline]
    pub fn get(&self, index: usize) -> Option<&'static dyn Any> {
        // SAFETY: `index` is checked.
        (index < self.len()).then(|| unsafe { self.get_unchecked(index) })
    }

    /// The member at `index`, as [`get`](Self::get), without the check of the index.
    ///
    /// # Safety
    /// `index` is less than [`len`](Self::len).
    #[doc(hidden)]
    #[inline]
    pub unsafe fn get_unchecked(&self, index: usize) -> &'static dyn Any {
        // SAFETY: `first` has the provenance of the array of `len` values, and member `index` of
        // it is `index * size` bytes after the first (the caller checked `index`).
        unsafe { &*self.first.byte_add(index * self.size as usize) }
    }

    /// The numeric value of the member at `index`.
    #[inline]
    pub fn number(&self, index: usize) -> Option<i64> {
        // SAFETY: `index` is checked.
        (index < self.len()).then(|| unsafe { self.number_unchecked(index) })
    }

    /// The numeric value of the member at `index`: its place for members numbered in order, else
    /// read from its representation.
    ///
    /// # Safety
    /// `index` is less than [`len`](Self::len).
    #[inline]
    unsafe fn number_unchecked(&self, index: usize) -> i64 {
        if self.sequential() {
            return index as i64;
        }
        // SAFETY: member `index` of the array is `size` initialized bytes, `index * size` bytes
        // after the first (the caller checked `index`).
        unsafe { self.read((self.first as *const u8).add(index * self.size as usize)) }
    }

    /// The numeric value a value of the type at `representation` stands for.
    ///
    /// # Safety
    /// `representation` points to a value of the type of the members.
    #[inline(never)]
    unsafe fn read(&self, representation: *const u8) -> i64 {
        // SAFETY: a value of the type is `size` initialized bytes whose representation is its
        // numeric value (checked by `new`).
        let number = unsafe { read_number(representation, self.size as usize, self.flags & Self::SIGNED != 0) };
        number + self.zero_size_number as i64
    }

    /// The numeric value of `value`, read from its representation: `None` for a value that is not
    /// of the type of the members.
    #[inline(never)]
    pub fn number_of(&self, value: &dyn Any) -> Option<i64> {
        if value.type_id() != self.type_id() {
            return None;
        }
        // SAFETY: `value` is a value of the type of the members.
        Some(unsafe { self.read(value as *const dyn Any as *const u8) })
    }

    /// [`number_of`](Self::number_of) for a value that is known to be of the type of the members:
    /// the read of one byte, which most enumerations are, is part of its caller.
    ///
    /// # Safety
    /// `value` is of the type of the members.
    #[doc(hidden)]
    #[inline(always)]
    pub unsafe fn number_trusted(&self, value: &dyn Any) -> i64 {
        let representation = value as *const dyn Any as *const u8;
        // SAFETY: the caller's: a value of the type of the members.
        unsafe {
            if self.size == 1 && self.flags & Self::SIGNED == 0 {
                representation.read() as i64
            } else {
                self.read(representation)
            }
        }
    }

    /// The place of a member whose numeric value is `number`, in the order of the declaration
    /// (two names of one member are the same value). `None` when no member has it.
    #[inline]
    pub fn index_of(&self, number: i64) -> Option<usize> {
        // The members are usually numbered from zero in order: the place is the number (a
        // negative number is a large unsigned one).
        if self.sequential() {
            return ((number as u64) < self.len as u64).then_some(number as usize);
        }
        self.find(number)
    }

    /// How many members there are where they are numbered from zero in order, so that every
    /// smaller number is one; `None` for an enumeration with other numbers.
    #[inline]
    pub fn count_in_order(&self) -> Option<u16> {
        self.sequential().then_some(self.len)
    }

    /// [`index_of`](Self::index_of) for an enumeration whose members are not numbered in order.
    #[inline(never)]
    fn find(&self, number: i64) -> Option<usize> {
        // SAFETY: `i` is less than `len`.
        (0..self.len()).find(|&i| unsafe { self.number_unchecked(i) } == number)
    }

    /// The member whose numeric value is `number`, as a value of the type.
    #[inline]
    pub fn member(&self, number: i64) -> Option<&'static dyn Any> {
        // SAFETY: `index_of` returns the place of a member.
        self.index_of(number).map(|index| unsafe { self.get_unchecked(index) })
    }
}

/// The numeric value an enumeration value of `size` bytes at `representation` stands for: its
/// bytes as an integer of the target's byte order, extended with its sign when `signed`.
///
/// # Safety
/// `size` is 0, 1, 2, 4 or 8, and `representation` points to `size` initialized bytes.
#[inline]
const unsafe fn read_number(representation: *const u8, size: usize, signed: bool) -> i64 {
    // SAFETY: the caller guarantees the size and `size` initialized bytes; the reads are
    // unaligned.
    unsafe {
        match (size, signed) {
            (0, _) => 0,
            (1, false) => representation.read() as i64,
            (1, true) => representation.cast::<i8>().read() as i64,
            (2, false) => representation.cast::<u16>().read_unaligned() as i64,
            (2, true) => representation.cast::<i16>().read_unaligned() as i64,
            (4, false) => representation.cast::<u32>().read_unaligned() as i64,
            (4, true) => representation.cast::<i32>().read_unaligned() as i64,
            (8, _) => representation.cast::<i64>().read_unaligned(),
            _ => core::hint::unreachable_unchecked(),
        }
    }
}

/// An `Option` is kept as an `Option` of the storage type of its value: an optional member of an
/// enumeration as `Option<EnumValue>`, and an optional value of any other type as it is.
impl<T: StyledValue> StyledValue for Option<T> {
    type Storage = Option<T::Storage>;
    const SHARED_STORAGE: bool = T::SHARED_STORAGE;
    const CLONE_RUNS_NO_PROGRAM_CODE: CloneRunsNoProgramCode<Self> = CloneRunsNoProgramCode::of_option(&T::CLONE_RUNS_NO_PROGRAM_CODE);

    #[inline]
    fn into_storage(self) -> Option<T::Storage> {
        self.map(T::into_storage)
    }

    #[inline(always)]
    fn into_storage_unless(self, write: impl FnOnce(&mut UnboxedShared<'_>) -> bool) -> Option<Self::Storage> {
        match self {
            Some(value) => value.into_storage_unless(write).map(Some),
            None => Some(None),
        }
    }

    #[inline]
    fn from_storage(storage: Option<T::Storage>) -> Self {
        storage.map(T::from_storage)
    }

    #[inline]
    fn with_storage<R>(storage: &Option<T::Storage>, read: impl FnOnce(&Self) -> R) -> R {
        // An `Option` of a type that is its own storage type is its own storage type too: the
        // stored value is borrowed (the check is decided when the function is compiled).
        if core::any::TypeId::of::<Self>() == core::any::TypeId::of::<Option<T::Storage>>() {
            // SAFETY: `Self` and `Option<T::Storage>` are the exact same type.
            return read(unsafe { &*(storage as *const Option<T::Storage> as *const Self) });
        }
        read(&Self::from_storage(storage.clone()))
    }

    #[inline(always)]
    unsafe fn from_storage_trusted(storage: Option<T::Storage>) -> Self {
        // SAFETY: caller guarantees `storage` came from `Option::<T>::into_storage`.
        storage.map(|value| unsafe { T::from_storage_trusted(value) })
    }

    #[inline]
    unsafe fn with_storage_trusted<R>(storage: &Option<T::Storage>, read: impl FnOnce(&Self) -> R) -> R {
        if core::any::TypeId::of::<Self>() == core::any::TypeId::of::<Option<T::Storage>>() {
            // SAFETY: `Self` and `Option<T::Storage>` are the exact same type.
            return read(unsafe { &*(storage as *const Option<T::Storage> as *const Self) });
        }
        match storage {
            None => read(&None),
            // SAFETY: caller guarantees `storage` came from `Option::<T>::into_storage`.
            Some(value) => read(&Some(unsafe { T::from_storage_trusted(value.clone()) })),
        }
    }
}

// SAFETY: a number is copied, and compared as one.
styled_value!(unsafe stated_with_comparison
    bool, f32, f64, i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize, (),
);
styled_value!(shared std::time::Duration);

/// A character is kept as its number, with the members of the enumerations.
impl StyledValue for char {
    type Storage = EnumValue;

    #[inline(always)]
    fn into_storage(self) -> EnumValue {
        EnumValue::new(i64::from(u32::from(self)))
    }

    #[inline]
    fn from_storage(storage: EnumValue) -> Self {
        u32::try_from(storage.value()).ok().and_then(char::from_u32).unwrap_or(char::REPLACEMENT_CHARACTER)
    }
}

// The value types of other crates that properties of FerroUI hold.
#[cfg(feature = "locale")]
styled_value!(shared icu_locale_core::Locale);
#[cfg(feature = "url")]
styled_value!(shared url::Url);

#[repr(C)]
struct StoredRcVTable {
    type_id: TypeId,
    clone: unsafe fn([usize; 2]) -> [usize; 2],
    drop: unsafe fn([usize; 2]),
    eq: unsafe fn([usize; 2], [usize; 2]) -> bool,
}

impl StoredRcVTable {
    const fn of<T: ?Sized + 'static>() -> Self
    where
        Rc<T>: PartialEq,
    {
        const {
            assert!(
                core::mem::size_of::<Rc<T>>() <= 2 * core::mem::size_of::<usize>()
                    && core::mem::align_of::<Rc<T>>() <= core::mem::align_of::<usize>(),
                "Rc<T> layout exceeds StoredRc inline storage",
            );
        }
        unsafe fn clone_erased<T: ?Sized>(words: [usize; 2]) -> [usize; 2] {
            let src = unsafe { &*(&raw const words).cast::<Rc<T>>() };
            let cloned = ManuallyDrop::new(src.clone());
            let mut out = [0usize; 2];
            unsafe {
                std::ptr::copy_nonoverlapping(
                    (&raw const cloned).cast::<u8>(),
                    (&raw mut out).cast::<u8>(),
                    core::mem::size_of::<Rc<T>>(),
                );
            }
            out
        }
        unsafe fn drop_erased<T: ?Sized>(mut words: [usize; 2]) {
            unsafe { std::ptr::drop_in_place((&raw mut words).cast::<Rc<T>>()) };
        }
        unsafe fn eq_erased<T: ?Sized>(a: [usize; 2], b: [usize; 2]) -> bool
        where
            Rc<T>: PartialEq,
        {
            let a = unsafe { &*(&raw const a).cast::<Rc<T>>() };
            let b = unsafe { &*(&raw const b).cast::<Rc<T>>() };
            *a == *b
        }
        Self {
            type_id: TypeId::of::<Rc<T>>(),
            clone: clone_erased::<T>,
            drop: drop_erased::<T>,
            eq: eq_erased::<T>,
        }
    }
}

/// Zero-allocation canonical property-store storage for all `Rc<T>` and `Rc<dyn Trait>` values.
///
/// Stores the 1-word (`T: Sized`) or 2-word (`T: ?Sized`) `Rc<T>` directly inline alongside a
/// static witness table, collapsing all 20–37+ `EffectiveValue<Option<Rc<...>>>` and
/// `ValueStore` / `StyledCodec` monomorphizations into a single instantiation without heap double-boxing.
pub struct StoredRc {
    words: [usize; 2],
    vtable: &'static StoredRcVTable,
}

impl StoredRc {
    #[inline]
    pub fn from_rc<T: ?Sized + 'static>(rc: Rc<T>) -> Self
    where
        Rc<T>: PartialEq,
    {
        let mut words = [0usize; 2];
        let md = ManuallyDrop::new(rc);
        unsafe {
            std::ptr::copy_nonoverlapping(
                (&raw const md).cast::<u8>(),
                (&raw mut words).cast::<u8>(),
                core::mem::size_of::<Rc<T>>(),
            );
        }
        Self { words, vtable: const { &StoredRcVTable::of::<T>() } }
    }

    #[cold]
    #[inline(never)]
    #[track_caller]
    fn foreign() -> ! {
        panic!("a stored Rc value is read as another Rc type")
    }

    #[inline]
    pub fn into_rc<T: ?Sized + 'static>(self) -> Rc<T> {
        if self.vtable.type_id != TypeId::of::<Rc<T>>() {
            Self::foreign();
        }
        unsafe { self.into_rc_trusted() }
    }

    #[inline(always)]
    pub unsafe fn into_rc_trusted<T: ?Sized + 'static>(self) -> Rc<T> {
        debug_assert!(self.vtable.type_id == TypeId::of::<Rc<T>>());
        let md = ManuallyDrop::new(self);
        unsafe { (&raw const md.words).cast::<Rc<T>>().read() }
    }

    #[inline]
    pub fn with_rc<T: ?Sized + 'static, R>(&self, read: impl FnOnce(&Rc<T>) -> R) -> R {
        if self.vtable.type_id != TypeId::of::<Rc<T>>() {
            Self::foreign();
        }
        unsafe { self.with_rc_trusted(read) }
    }

    #[inline(always)]
    pub unsafe fn with_rc_trusted<T: ?Sized + 'static, R>(&self, read: impl FnOnce(&Rc<T>) -> R) -> R {
        debug_assert!(self.vtable.type_id == TypeId::of::<Rc<T>>());
        read(unsafe { &*(&raw const self.words).cast::<Rc<T>>() })
    }
}

impl Clone for StoredRc {
    #[inline]
    fn clone(&self) -> Self {
        let words = unsafe { (self.vtable.clone)(self.words) };
        Self { words, vtable: self.vtable }
    }
}

impl PartialEq for StoredRc {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        (std::ptr::eq(self.vtable, other.vtable) || self.vtable.type_id == other.vtable.type_id)
            && unsafe { (self.vtable.eq)(self.words, other.words) }
    }
}

impl Drop for StoredRc {
    #[inline]
    fn drop(&mut self) {
        unsafe { (self.vtable.drop)(self.words) };
    }
}

impl StyledValue for StoredRc {
    type Storage = Self;
    const SHARED_STORAGE: bool = true;
    // SAFETY: a clone of a counted reference adds one to the count.
    const CLONE_RUNS_NO_PROGRAM_CODE: CloneRunsNoProgramCode<Self> = unsafe { CloneRunsNoProgramCode::stated() };

    #[inline(always)]
    fn into_storage(self) -> Self {
        self
    }

    #[inline(always)]
    fn from_storage(storage: Self) -> Self {
        storage
    }

    #[inline(always)]
    fn with_storage<R>(storage: &Self, read: impl FnOnce(&Self) -> R) -> R {
        read(storage)
    }
}

/// The store keeps every `Rc<T>` / `Rc<dyn Trait>` in one zero-allocation [`StoredRc`].
impl<T: ?Sized + 'static> StyledValue for Rc<T>
where
    Rc<T>: PartialEq,
{
    type Storage = StoredRc;
    // SAFETY: a clone of a counted reference adds one to the count.
    const CLONE_RUNS_NO_PROGRAM_CODE: CloneRunsNoProgramCode<Self> = unsafe { CloneRunsNoProgramCode::stated() };

    #[inline(always)]
    fn into_storage(self) -> StoredRc {
        StoredRc::from_rc(self)
    }

    #[inline]
    fn from_storage(storage: StoredRc) -> Self {
        storage.into_rc()
    }

    #[inline]
    fn with_storage<R>(storage: &StoredRc, read: impl FnOnce(&Self) -> R) -> R {
        storage.with_rc(read)
    }

    #[inline(always)]
    unsafe fn from_storage_trusted(storage: StoredRc) -> Self {
        unsafe { storage.into_rc_trusted() }
    }

    #[inline(always)]
    unsafe fn with_storage_trusted<R>(storage: &StoredRc, read: impl FnOnce(&Self) -> R) -> R {
        unsafe { storage.with_rc_trusted(read) }
    }
}

impl StyledValue for String {
    type Storage = Self;
    // SAFETY: a clone takes memory and copies the bytes of the text, and two are compared by them.
    const CLONE_RUNS_NO_PROGRAM_CODE: CloneRunsNoProgramCode<Self> =
        unsafe { CloneRunsNoProgramCode::stated_with_comparison() };

    #[inline(always)]
    fn into_storage(self) -> Self {
        self
    }

    #[inline(always)]
    fn from_storage(storage: Self) -> Self {
        storage
    }

    #[inline(always)]
    fn with_storage<R>(storage: &Self, read: impl FnOnce(&Self) -> R) -> R {
        read(storage)
    }
}

/// The generic types few properties have.
macro_rules! generic_styled_values {
    ($(impl<$($param:ident $(: ?$sized:ident)?),*> for $type_:ty;)*) => {
        $(
            impl<$($param: $(?$sized +)? 'static),*> StyledValue for $type_
            where
                $type_: Clone + PartialEq,
            {
                __shared_storage!();
            }
        )*
    };
}

generic_styled_values! {
    impl<T: ?Sized> for Arc<T>;
    impl<T: ?Sized> for &'static T;
    impl<T> for Vec<T>;
    impl<T> for Box<T>;
    impl<A, B> for (A, B);
    impl<A, B, C> for (A, B, C);
    impl<A, B, C, D> for (A, B, C, D);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Side {
        Left,
        Right = 7,
        Top = -3,
    }

    styled_enum!(Side { Left, Right, Top });

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Renamed {
        First,
        Self_,
    }

    styled_enum!(Renamed { First, Self = Self_ });

    #[test]
    fn an_enumeration_is_kept_as_its_numeric_value_and_read_back() {
        for side in [Side::Left, Side::Right, Side::Top] {
            let stored = side.into_storage();
            assert_eq!(side as i64, stored.value());
            assert_eq!(side, Side::from_storage(stored));
        }
        assert_eq!(Some(EnumValue::new(7)), Some(Side::Right).into_storage());
        assert_eq!(None, Option::<Side>::from_storage(None));
        assert_eq!(Renamed::Self_, Renamed::from_storage(Renamed::Self_.into_storage()));
    }

    #[test]
    fn the_members_of_an_enumeration_are_found_by_their_stored_value() {
        for side in [Side::Left, Side::Right, Side::Top] {
            let member = side.into_storage().member_of(Side::MEMBERS).expect("a member");
            assert_eq!(Some(&side), member.downcast_ref::<Side>());
        }
        assert!(EnumValue::new(1).member_of(Side::MEMBERS).is_none());
        assert!(f64::MEMBERS.is_none());
    }

    #[test]
    fn a_member_is_read_from_its_number() {
        #[derive(Clone, Copy, Debug, PartialEq)]
        #[repr(i32)]
        enum Wide {
            Below = -5,
            Zero = 0,
            Above = 100_000,
        }
        styled_enum!(Wide { Below, Zero, Above });
        #[derive(Clone, Copy, Debug, PartialEq)]
        enum One {
            Only = 7,
        }
        styled_enum!(One { Only });
        fn check<T: StyledValue<Storage = EnumValue> + std::fmt::Debug>(members: &[T]) {
            let table = T::members().expect("a table");
            for member in members {
                let stored = member.clone().into_storage();
                // SAFETY: the numbers of members of `T`, and values of `T`.
                unsafe {
                    assert_eq!(T::from_storage_trusted(stored), *member);
                    T::with_storage_trusted(&stored, |read| assert_eq!(read, member));
                    assert_eq!(table.number_trusted(member), stored.value());
                }
            }
            assert!(T::HAS_MEMBERS);
        }
        check(&[Side::Left, Side::Right]);
        check(&[Wide::Below, Wide::Zero, Wide::Above]);
        check(&[One::Only]);
        assert!(!f64::HAS_MEMBERS && !Option::<Side>::HAS_MEMBERS);
    }

    #[test]
    fn the_table_of_an_enumeration_is_one_static_of_its_members() {
        let members = Side::MEMBERS.expect("a table");
        assert!(std::ptr::eq(members, Side::MEMBERS.expect("a table")));
        // The functions another crate calls give the same statics.
        assert!(std::ptr::eq(members, Side::members().expect("a table")));
        assert!(std::ptr::eq(Side::NULLABLE_MEMBERS.unwrap(), Side::nullable_members().unwrap()));
        assert!(Side::HAS_NULLABLE_MEMBERS);
        assert!(!Full::HAS_NULLABLE_MEMBERS && Full::nullable_members().is_none());
        assert!(f64::members().is_none() && !f64::HAS_NULLABLE_MEMBERS);
        assert_eq!(3, members.len());
        assert_eq!(std::any::TypeId::of::<Side>(), members.type_id());
        assert_eq!(std::any::type_name::<Side>(), members.type_name());
        let values: Vec<Side> = (0..3).map(|i| *members.get(i).unwrap().downcast_ref::<Side>().unwrap()).collect();
        assert_eq!(vec![Side::Left, Side::Right, Side::Top], values);
        assert!(members.get(3).is_none());
        assert_eq!(vec![Some(0), Some(7), Some(-3)], (0..3).map(|i| members.number(i)).collect::<Vec<_>>());
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Ordered {
        Zero,
        One,
        Two,
    }

    styled_enum!(Ordered { Zero, One, Two });

    #[test]
    fn members_numbered_in_order_are_found_by_their_place() {
        let members = Ordered::MEMBERS.unwrap();
        assert_eq!(Some(2), members.index_of(2));
        assert_eq!(None, members.index_of(3));
        assert_eq!(None, members.index_of(-1));
        assert_eq!(Some(1), members.number(1));
        assert_eq!(Some(1), members.number_of(&Ordered::One));
        assert_eq!(Some(&Ordered::Two), members.member(2).and_then(|member| member.downcast_ref::<Ordered>()));
    }

    #[test]
    fn the_numeric_value_of_a_member_is_read_from_its_representation() {
        let members = Side::MEMBERS.unwrap();
        assert_eq!(Some(-3), members.number_of(&Side::Top));
        assert_eq!(Some(7), members.number_of(&Side::Right));
        assert_eq!(None, members.number_of(&7i64));
        assert_eq!(Some(2), members.index_of(-3));
        assert_eq!(Some(0), members.index_of(0));
        assert_eq!(None, members.index_of(1));
        assert_eq!(Some(&Side::Right), members.member(7).and_then(|member| member.downcast_ref::<Side>()));
        let renamed = Renamed::MEMBERS.unwrap();
        assert_eq!(Some(&Renamed::Self_), renamed.member(1).and_then(|member| member.downcast_ref::<Renamed>()));
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    #[repr(u16)]
    enum Wide {
        Low = 1,
        High = 40_000,
    }

    styled_enum!(Wide { Low, High });

    #[derive(Clone, Copy, Debug, PartialEq)]
    #[repr(i64)]
    enum Widest {
        Least = i64::MIN,
        Most = i64::MAX,
    }

    styled_enum!(Widest { Least, Most });

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Only {
        One,
    }

    styled_enum!(Only { One });

    #[test]
    fn the_nullable_form_of_an_enumeration_is_a_table_of_its_own() {
        let nullable = Side::NULLABLE_MEMBERS.expect("a table of the nullable form");
        assert!(std::ptr::eq(nullable, Side::NULLABLE_MEMBERS.unwrap()));
        assert_eq!(4, nullable.len());
        assert_eq!(std::any::TypeId::of::<Option<Side>>(), nullable.type_id());
        assert_eq!(std::any::type_name::<Option<Side>>(), nullable.type_name());
        let values: Vec<Option<Side>> =
            (0..4).map(|i| *nullable.get(i).unwrap().downcast_ref::<Option<Side>>().unwrap()).collect();
        assert_eq!(vec![None, Some(Side::Left), Some(Side::Right), Some(Side::Top)], values);
        // An entry is found by its representation.
        for (index, value) in values.iter().enumerate() {
            assert_eq!(Some(index), nullable.index_of(nullable.number_of(value).unwrap()));
        }
        assert_eq!(None, nullable.number_of(&Side::Left));
        assert!(f64::NULLABLE_MEMBERS.is_none());
        // A type of size zero has a nullable form of one byte.
        let only = Only::NULLABLE_MEMBERS.unwrap();
        assert_eq!(Some(&Some(Only::One)), only.get(1).and_then(|value| value.downcast_ref::<Option<Only>>()));
        assert_ne!(only.number(0), only.number(1));
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    #[repr(u8)]
    #[allow(dead_code)]
    enum Full {
        V0, V1, V2, V3, V4, V5, V6, V7, V8, V9, V10, V11, V12, V13, V14, V15, V16, V17, V18, V19, V20, V21,
        V22, V23, V24, V25, V26, V27, V28, V29, V30, V31, V32, V33, V34, V35, V36, V37, V38, V39, V40, V41,
        V42, V43, V44, V45, V46, V47, V48, V49, V50, V51, V52, V53, V54, V55, V56, V57, V58, V59, V60, V61,
        V62, V63, V64, V65, V66, V67, V68, V69, V70, V71, V72, V73, V74, V75, V76, V77, V78, V79, V80, V81,
        V82, V83, V84, V85, V86, V87, V88, V89, V90, V91, V92, V93, V94, V95, V96, V97, V98, V99, V100, V101,
        V102, V103, V104, V105, V106, V107, V108, V109, V110, V111, V112, V113, V114, V115, V116, V117, V118,
        V119, V120, V121, V122, V123, V124, V125, V126, V127, V128, V129, V130, V131, V132, V133, V134, V135,
        V136, V137, V138, V139, V140, V141, V142, V143, V144, V145, V146, V147, V148, V149, V150, V151, V152,
        V153, V154, V155, V156, V157, V158, V159, V160, V161, V162, V163, V164, V165, V166, V167, V168, V169,
        V170, V171, V172, V173, V174, V175, V176, V177, V178, V179, V180, V181, V182, V183, V184, V185, V186,
        V187, V188, V189, V190, V191, V192, V193, V194, V195, V196, V197, V198, V199, V200, V201, V202, V203,
        V204, V205, V206, V207, V208, V209, V210, V211, V212, V213, V214, V215, V216, V217, V218, V219, V220,
        V221, V222, V223, V224, V225, V226, V227, V228, V229, V230, V231, V232, V233, V234, V235, V236, V237,
        V238, V239, V240, V241, V242, V243, V244, V245, V246, V247, V248, V249, V250, V251, V252, V253, V254,
        V255,
    }

    styled_enum!(Full {
        V0, V1, V2, V3, V4, V5, V6, V7, V8, V9, V10, V11, V12, V13, V14, V15, V16, V17, V18, V19, V20, V21,
        V22, V23, V24, V25, V26, V27, V28, V29, V30, V31, V32, V33, V34, V35, V36, V37, V38, V39, V40, V41,
        V42, V43, V44, V45, V46, V47, V48, V49, V50, V51, V52, V53, V54, V55, V56, V57, V58, V59, V60, V61,
        V62, V63, V64, V65, V66, V67, V68, V69, V70, V71, V72, V73, V74, V75, V76, V77, V78, V79, V80, V81,
        V82, V83, V84, V85, V86, V87, V88, V89, V90, V91, V92, V93, V94, V95, V96, V97, V98, V99, V100, V101,
        V102, V103, V104, V105, V106, V107, V108, V109, V110, V111, V112, V113, V114, V115, V116, V117, V118,
        V119, V120, V121, V122, V123, V124, V125, V126, V127, V128, V129, V130, V131, V132, V133, V134, V135,
        V136, V137, V138, V139, V140, V141, V142, V143, V144, V145, V146, V147, V148, V149, V150, V151, V152,
        V153, V154, V155, V156, V157, V158, V159, V160, V161, V162, V163, V164, V165, V166, V167, V168, V169,
        V170, V171, V172, V173, V174, V175, V176, V177, V178, V179, V180, V181, V182, V183, V184, V185, V186,
        V187, V188, V189, V190, V191, V192, V193, V194, V195, V196, V197, V198, V199, V200, V201, V202, V203,
        V204, V205, V206, V207, V208, V209, V210, V211, V212, V213, V214, V215, V216, V217, V218, V219, V220,
        V221, V222, V223, V224, V225, V226, V227, V228, V229, V230, V231, V232, V233, V234, V235, V236, V237,
        V238, V239, V240, V241, V242, V243, V244, V245, V246, V247, V248, V249, V250, V251, V252, V253, V254,
        V255,
    });

    #[test]
    fn an_enumeration_that_uses_every_value_has_no_table_of_its_nullable_form() {
        assert_eq!(2, std::mem::size_of::<Option<Full>>());
        assert!(Full::NULLABLE_MEMBERS.is_none());
        assert_eq!(Some(255), Full::MEMBERS.unwrap().number_of(&Full::V255));
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Alone {
        Value = 100500,
    }

    styled_enum!(Alone { Value });

    #[test]
    fn the_member_of_a_type_of_size_zero_has_its_number() {
        let members = Alone::MEMBERS.unwrap();
        assert_eq!(0, std::mem::size_of::<Alone>());
        assert_eq!(Some(100500), members.number(0));
        assert_eq!(Some(100500), members.number_of(&Alone::Value));
        assert_eq!(Some(0), members.index_of(100500));
        assert_eq!(None, members.index_of(0));
        assert_eq!(Some(&Alone::Value), members.member(100500).and_then(|member| member.downcast_ref::<Alone>()));
    }

    #[test]
    fn representations_of_every_width_are_read() {
        assert_eq!(Some(40_000), Wide::MEMBERS.unwrap().number_of(&Wide::High));
        assert_eq!(Some(&Wide::High), Wide::MEMBERS.unwrap().member(40_000).and_then(|m| m.downcast_ref::<Wide>()));
        assert_eq!(Some(i64::MIN), Widest::MEMBERS.unwrap().number_of(&Widest::Least));
        assert_eq!(Some(i64::MAX), Widest::MEMBERS.unwrap().number_of(&Widest::Most));
        assert_eq!(Some(0), Only::MEMBERS.unwrap().number_of(&Only::One));
        assert_eq!(Some(&Only::One), Only::MEMBERS.unwrap().member(0).and_then(|m| m.downcast_ref::<Only>()));
    }

    #[test]
    #[should_panic(expected = "read as another enumeration")]
    fn a_value_of_another_enumeration_is_not_read() {
        let _ = Side::from_storage(EnumValue::new(1));
    }

    #[test]
    fn a_value_few_properties_have_is_one_word_and_lives_as_long_as_somebody_has_it() {
        #[derive(Clone)]
        struct Tracked(Rc<()>, f64);
        impl PartialEq for Tracked {
            fn eq(&self, other: &Self) -> bool {
                self.1 == other.1
            }
        }
        styled_value!(shared Tracked);

        assert_eq!(size_of::<Option<StoredShared>>(), size_of::<usize>());
        let owned = Rc::new(());
        let stored = Tracked(owned.clone(), 1.0).into_storage();
        let copy = stored.clone();
        assert_eq!(Rc::strong_count(&owned), 2, "a copy is the same value");
        assert!(stored == copy && stored == Tracked(owned.clone(), 1.0).into_storage());
        assert!(stored != Tracked(owned.clone(), 2.0).into_storage());
        // A value of another type is no equal one.
        assert!(stored != String::from("1").into_shared() && 1.0f64.into_shared() == 1.0f64.into_shared());
        assert_eq!(Tracked::with_storage(&stored, |value| Rc::strong_count(&value.0)), 2, "a read borrows");
        assert_eq!(Tracked::from_storage(stored).1, 1.0);
        assert_eq!(Rc::strong_count(&owned), 2);
        drop(copy);
        assert_eq!(Rc::strong_count(&owned), 1);
        // A value that is not equal to itself, as a number that is none, is no equal one here either.
        let nan = Tracked(owned, f64::NAN).into_storage();
        assert!(nan != nan.clone());
        assert!(Option::<Tracked>::from_storage(None).is_none());
        assert_eq!(Option::<Vec<i32>>::from_storage(Some(vec![1, 2]).into_storage()), Some(vec![1, 2]));
    }

    trait IntoShared: PartialEq + Sized + 'static {
        fn into_shared(self) -> StoredShared {
            StoredShared::new(self)
        }
    }
    impl<T: PartialEq + 'static> IntoShared for T {}

    #[test]
    #[should_panic(expected = "read as one of another type")]
    fn a_shared_value_of_another_type_is_not_read() {
        let _ = Vec::<i32>::from_storage(StoredShared::new(1i32));
    }

    #[test]
    fn a_character_is_kept_as_its_number() {
        for character in ['\0', 'a', '\u{10FFFF}'] {
            assert_eq!(char::from_storage(character.into_storage()), character);
        }
        assert_eq!(char::from_storage(EnumValue::new(-1)), char::REPLACEMENT_CHARACTER);
    }

    #[test]
    fn the_shared_storage_types_say_so() {
        assert!(StoredShared::SHARED_STORAGE && <Option<StoredShared> as StyledValue>::SHARED_STORAGE);
        assert!(EnumValue::SHARED_STORAGE);
        assert!(<Option<EnumValue> as StyledValue>::SHARED_STORAGE);
        assert!(!f64::SHARED_STORAGE);
        assert!(!<Option<String> as StyledValue>::SHARED_STORAGE);
    }

    #[test]
    fn a_type_states_that_its_clone_runs_no_code_of_a_program() {
        fn is_stated<T: StyledValue>() -> bool {
            let (this, of_option) = (T::CLONE_RUNS_NO_PROGRAM_CODE, <Option<T> as StyledValue>::CLONE_RUNS_NO_PROGRAM_CODE);
            let name = std::any::type_name::<T>();
            assert_eq!(of_option.is_stated(), this.is_stated(), "{name}");
            assert_eq!(of_option.is_stated_with_comparison(), this.is_stated_with_comparison(), "{name}");
            // What a counted reference refers to is compared, and that may be of a type of a program.
            assert!(this.is_stated() || !this.is_stated_with_comparison(), "{name}");
            this.is_stated()
        }
        assert!(EnumValue::CLONE_RUNS_NO_PROGRAM_CODE.is_stated_with_comparison() && String::CLONE_RUNS_NO_PROGRAM_CODE.is_stated_with_comparison());
        assert!(!StoredShared::CLONE_RUNS_NO_PROGRAM_CODE.is_stated_with_comparison());
        assert!(!<Rc<i32> as StyledValue>::CLONE_RUNS_NO_PROGRAM_CODE.is_stated_with_comparison());
        assert!(f64::CLONE_RUNS_NO_PROGRAM_CODE.is_stated_with_comparison() && bool::CLONE_RUNS_NO_PROGRAM_CODE.is_stated_with_comparison());
        #[derive(Clone, PartialEq)]
        struct OfAProgram(Rc<i32>);
        styled_value!(OfAProgram);

        assert!(is_stated::<EnumValue>() && is_stated::<StoredShared>());
        assert!(is_stated::<Rc<i32>>() && is_stated::<Rc<str>>() && is_stated::<String>());
        // What the store has of an `Arc`, a tuple or a list is a shared value, whose clone is one more who has it.
        assert!(is_stated::<<Arc<str> as StyledValue>::Storage>() && is_stated::<<Vec<OfAProgram> as StyledValue>::Storage>());
        assert!(!is_stated::<Vec<OfAProgram>>() && !is_stated::<Arc<str>>() && !is_stated::<Side>());
        assert!(!is_stated::<OfAProgram>() && is_stated::<f64>() && is_stated::<i32>());
    }

    #[test]
    fn an_option_of_a_type_that_is_its_own_storage_type_is_read_borrowed() {
        let stored = Some(String::from("text"));
        let address = Option::<String>::with_storage(&stored, |value| value as *const Option<String>);
        assert_eq!(&stored as *const Option<String>, address);
    }
}
