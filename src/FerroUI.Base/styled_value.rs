//! The value types of styled properties of this crate: the form the property store keeps them in
//! ([`StyledValue`], declared in `ferroui_system` and re-exported here).
//!
//! The property store (`EffectiveValue`, the typed paths of `ValueStore`, the entries of the
//! value frames) is compiled once for each type it keeps values as, its storage type, and not
//! once for each value type of a property: the members of every enumeration are kept as one
//! [`EnumValue`](crate::EnumValue), and an optional member as an `Option` of it
//! (docs/binary-size.md, section 4.27).

use crate::{styled_value, ElementRef, FerroObject, ObjectType, Ref, StyledValue, WeakRef};
use ferroui_system::CloneRunsNoProgramCode;

/// Shared property-store storage type for all object handles (`Ref<T>`).
///
/// Every `Ref<T>` is `#[repr(transparent)]` over `Rc<dyn Any>` and compares by pointer identity,
/// so storing all object handles under one `StoredRef` collapses `EffectiveValue<Ref<T>>`,
/// `EffectiveValue<Option<Ref<T>>>`, and `ValueStore`'s per-storage-type paths across all classes
/// into two instantiations while preserving zero-overhead reads (`from_storage_trusted` /
/// `with_storage_trusted`).
#[repr(transparent)]
#[derive(Clone, PartialEq)]
pub struct StoredRef(pub(crate) Ref<FerroObject>);

impl StyledValue for StoredRef {
    type Storage = Self;
    const SHARED_STORAGE: bool = true;
    // SAFETY: a clone adds one to the count of the object, and two are compared by the object they are of.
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

/// Shared property-store storage type for all weak object handles (`WeakRef<T>` and `ElementRef<T>`).
#[repr(transparent)]
#[derive(Clone)]
pub struct StoredWeakRef(pub(crate) WeakRef<FerroObject>);

impl PartialEq for StoredWeakRef {
    #[inline(always)]
    fn eq(&self, other: &Self) -> bool {
        self.0.ptr_eq(&other.0)
    }
}

impl StyledValue for StoredWeakRef {
    type Storage = Self;
    const SHARED_STORAGE: bool = true;
    // SAFETY: a clone adds one to the count of the weak references, and two are compared by the object they are of.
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

#[cold]
#[inline(never)]
#[track_caller]
fn foreign_stored_ref() -> ! {
    panic!("a stored object handle is read as an incompatible class")
}

impl<T: ObjectType> StyledValue for Ref<T> {
    type Storage = StoredRef;
    // SAFETY: a clone adds one to the count of the object, and two are compared by the object they are of.
    const CLONE_RUNS_NO_PROGRAM_CODE: CloneRunsNoProgramCode<Self> =
        unsafe { CloneRunsNoProgramCode::stated_with_comparison() };

    #[inline(always)]
    fn into_storage(self) -> StoredRef {
        // SAFETY: every `ObjectType` has `FerroObject` as its root base class.
        StoredRef(unsafe { Ref::from_erased_unchecked(self.into_erased()) })
    }

    #[inline]
    fn from_storage(storage: StoredRef) -> Self {
        match storage.0.downcast::<T>() {
            Ok(typed) => typed,
            Err(_) => foreign_stored_ref(),
        }
    }

    #[inline(always)]
    unsafe fn from_storage_trusted(storage: StoredRef) -> Self {
        debug_assert!(storage.0.is::<T>(), "stored Ref handle does not match property class");
        // SAFETY: caller guarantees `storage` came from `Ref::<T>::into_storage`.
        unsafe { Ref::from_erased_unchecked(storage.0.into_erased()) }
    }

    #[inline(always)]
    unsafe fn with_storage_trusted<R>(storage: &StoredRef, read: impl FnOnce(&Self) -> R) -> R {
        debug_assert!(storage.0.is::<T>(), "stored Ref handle does not match property class");
        // SAFETY: both `StoredRef` and `Ref<T>` are `#[repr(transparent)]` over `Rc<dyn Any>`,
        // and caller guarantees `storage` came from `Ref::<T>::into_storage`.
        read(unsafe { &*(storage as *const StoredRef as *const Ref<T>) })
    }
}

// The value types of this crate that are their own storage type: those many properties have, and those .NET reads in memory.
// SAFETY: a clone copies numbers and adds one to the count of what is shared. Two are compared by their numbers and texts, or by what they share.
styled_value!(unsafe stated_with_comparison
    crate::media::Color, crate::media::BoxShadow, crate::media::FontWeight, crate::media::HslColor, crate::media::HsvColor,
    crate::animation::SignedDuration, crate::numerics::Quaternion, crate::media::BoxShadows, crate::media::FontFamily,
    crate::animation::Transitions, crate::controls::NameScopeRef,
);
// SAFETY: a clone adds one to the count of the key. The key, by which two are compared, may be of a type of a program.
styled_value!(unsafe stated crate::styling::ThemeVariant);

// Those few properties have.
styled_value!(shared
    crate::input::KeyGesture, crate::media::FontVariationSettings, crate::media::text_formatting::TextTabStops,
    crate::animation::RepeatBehavior, crate::animation::TimelineDuration, crate::utilities::CultureInfo,
    crate::utilities::DateTime, crate::utilities::DateTimeOffset, crate::utilities::Decimal, crate::utilities::Uri,
    crate::utilities::UriRef, crate::interactivity::RoutedEvent, crate::data::core::ValueType,
);

styled_value!(shared impl<T> for crate::collections::FerroList<T>);
styled_value!(shared impl<K, V> for crate::collections::FerroDictionary<K, V>);

impl<T: ObjectType> StyledValue for ElementRef<T> {
    type Storage = StoredWeakRef;
    // SAFETY: a clone adds one to the count of the weak references, and two are compared by the object they are of.
    const CLONE_RUNS_NO_PROGRAM_CODE: CloneRunsNoProgramCode<Self> =
        unsafe { CloneRunsNoProgramCode::stated_with_comparison() };

    #[inline(always)]
    fn into_storage(self) -> StoredWeakRef {
        // SAFETY: every `ObjectType` has `FerroObject` as its root base class.
        StoredWeakRef(unsafe { WeakRef::from_erased_unchecked(self.into_weak().into_erased()) })
    }

    #[inline]
    fn from_storage(storage: StoredWeakRef) -> Self {
        if let Some(strong) = storage.0.upgrade() {
            if !strong.is::<T>() {
                foreign_stored_ref();
            }
        }
        // SAFETY: verified above when alive; dead weak refs never upgrade.
        ElementRef::from_weak(unsafe { WeakRef::from_erased_unchecked(storage.0.into_erased()) })
    }

    #[inline(always)]
    unsafe fn from_storage_trusted(storage: StoredWeakRef) -> Self {
        debug_assert!(
            storage.0.upgrade().is_none_or(|strong| strong.is::<T>()),
            "stored ElementRef handle does not match property class"
        );
        // SAFETY: caller guarantees `storage` came from `ElementRef::<T>::into_storage`.
        ElementRef::from_weak(unsafe { WeakRef::from_erased_unchecked(storage.0.into_erased()) })
    }

    #[inline(always)]
    unsafe fn with_storage_trusted<R>(storage: &StoredWeakRef, read: impl FnOnce(&Self) -> R) -> R {
        debug_assert!(
            storage.0.upgrade().is_none_or(|strong| strong.is::<T>()),
            "stored ElementRef handle does not match property class"
        );
        // SAFETY: `StoredWeakRef`, `WeakRef<T>`, and `ElementRef<T>` share identical layout,
        // and caller guarantees `storage` came from `ElementRef::<T>::into_storage`.
        read(unsafe { &*(storage as *const StoredWeakRef as *const ElementRef<T>) })
    }
}

impl<T: ObjectType> StyledValue for WeakRef<T>
where
    WeakRef<T>: Clone + PartialEq,
{
    type Storage = StoredWeakRef;
    // SAFETY: a clone adds one to the count of the weak references, and two are compared by the object they are of.
    const CLONE_RUNS_NO_PROGRAM_CODE: CloneRunsNoProgramCode<Self> =
        unsafe { CloneRunsNoProgramCode::stated_with_comparison() };

    #[inline(always)]
    fn into_storage(self) -> StoredWeakRef {
        // SAFETY: every `ObjectType` has `FerroObject` as its root base class.
        StoredWeakRef(unsafe { WeakRef::from_erased_unchecked(self.into_erased()) })
    }

    #[inline]
    fn from_storage(storage: StoredWeakRef) -> Self {
        if let Some(strong) = storage.0.upgrade() {
            if !strong.is::<T>() {
                foreign_stored_ref();
            }
        }
        // SAFETY: verified above when alive; dead weak refs never upgrade.
        unsafe { WeakRef::from_erased_unchecked(storage.0.into_erased()) }
    }

    #[inline(always)]
    unsafe fn from_storage_trusted(storage: StoredWeakRef) -> Self {
        debug_assert!(
            storage.0.upgrade().is_none_or(|strong| strong.is::<T>()),
            "stored WeakRef handle does not match property class"
        );
        // SAFETY: caller guarantees `storage` came from `WeakRef::<T>::into_storage`.
        unsafe { WeakRef::from_erased_unchecked(storage.0.into_erased()) }
    }

    #[inline(always)]
    unsafe fn with_storage_trusted<R>(storage: &StoredWeakRef, read: impl FnOnce(&Self) -> R) -> R {
        debug_assert!(
            storage.0.upgrade().is_none_or(|strong| strong.is::<T>()),
            "stored WeakRef handle does not match property class"
        );
        // SAFETY: `StoredWeakRef` and `WeakRef<T>` share identical layout,
        // and caller guarantees `storage` came from `WeakRef::<T>::into_storage`.
        read(unsafe { &*(storage as *const StoredWeakRef as *const WeakRef<T>) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::HorizontalAlignment;

    #[test]
    fn handles_share_storage_types() {
        assert!(<StoredRef as StyledValue>::SHARED_STORAGE);
        assert!(<Option<StoredRef> as StyledValue>::SHARED_STORAGE);
        assert!(<StoredWeakRef as StyledValue>::SHARED_STORAGE);
        assert!(<Option<StoredWeakRef> as StyledValue>::SHARED_STORAGE);
        assert!(StoredRef::CLONE_RUNS_NO_PROGRAM_CODE.is_stated() && <Option<StoredWeakRef> as StyledValue>::CLONE_RUNS_NO_PROGRAM_CODE.is_stated());
        assert_eq!(std::mem::size_of::<Ref<crate::Visual>>(), std::mem::size_of::<StoredRef>());
        assert_eq!(std::mem::size_of::<ElementRef<crate::Visual>>(), std::mem::size_of::<StoredWeakRef>());
    }

    #[test]
    fn a_markup_enumeration_is_kept_as_its_numeric_value() {
        let stored = HorizontalAlignment::Right.into_storage();
        assert_eq!(HorizontalAlignment::Right as i64, stored.value());
        assert_eq!(HorizontalAlignment::Right, HorizontalAlignment::from_storage(stored));
        let member = stored.member_of(HorizontalAlignment::MEMBERS).expect("a member");
        assert_eq!(Some(&HorizontalAlignment::Right), member.downcast_ref::<HorizontalAlignment>());
    }
}
