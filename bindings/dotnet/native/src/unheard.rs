//! Objects of .NET as values nobody in FerroUI has to hear at once (`changes::ferro_avalonia_quiet`), written without a change that is told: the first one a property gets, one in the
//! place of another current one, and one taken away again.
//!
//! .NET's property has the value when a function here returns, and .NET tells its change itself. The property of FerroUI beside it gets what waits beside the object
//! (`Place` in `managed_object.rs`) when FerroUI looks at what .NET noted (`store::give_beside`), as with the second object a property gets, which .NET puts there without a
//! call. What came and went before that costs FerroUI nothing.

use crate::managed::leaf;
use crate::managed_object::{Form, ManagedObject};
use crate::records::record_of;
use crate::store::{own_beside, unheard_beside};
use ferroui_base::data::BindingPriority;
use ferroui_base::language_binding;
use ferroui_base::{FerroObject, FerroProperty};

/// Gives a property its first object as the local value, over the default or what a style gives, with what the property of FerroUI beside it gets later. False, with nothing
/// done but that the object is let go of again, where [`crate::slots::ferro_avalonia_slot_write_both`] has to do it. UI thread only.
///
/// # Safety
/// The addresses are those of an object, a property with objects of .NET, and the form of one.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_slot_first(object: *const FerroObject, property: *const FerroProperty, value: *const Form, beside: u64) -> bool {
    let _leaf = leaf();
    // SAFETY: the caller's; a property lives as long as the program.
    let (object, property, value): (&FerroObject, &'static FerroProperty, Form) = unsafe { (&*object, &*property, *value) };
    let value = ManagedObject::waiting(value, beside);
    property.as_styled::<ManagedObject>().is_some_and(|property| language_binding::put_over(object, property, value).is_some())
}

/// Where the object is that is the current value of a property (`SetCurrentValue`), and of the one of FerroUI beside it, for .NET to put another one there. Null where nothing gave
/// one, where an animation is over it, and where somebody else has it too. The address is good until FerroUI does something else. UI thread only.
///
/// # Safety
/// The addresses are those of an object and a property.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_slot_current(object: *const FerroObject, property: *const FerroProperty) -> *mut Form {
    let _leaf = leaf();
    // SAFETY: the caller's; a property lives as long as the program.
    let (object, property): (&FerroObject, &'static FerroProperty) = unsafe { (&*object, &*property) };
    let is_current = |property: &'static FerroProperty| object.value_is_overridden(property) && object.value_priority(property) >= BindingPriority::LocalValue;
    let place = property.as_styled::<ManagedObject>().filter(|_| is_current(property) && own_beside(property).is_none_or(is_current));
    place.map_or(std::ptr::null_mut(), |property| object.with_value(property, ManagedObject::clone).only_place())
}

/// Takes the local value of a property away before the property of FerroUI beside it has got its part: false, with nothing done, where that part does not wait or somebody in .NET
/// hears it, where the property of FerroUI has a value, of before, and where the store has more to look at.
pub(crate) fn takes_back(object: &FerroObject, property: &'static FerroProperty) -> bool {
    let Some(record) = record_of(object).filter(|record| record.dirty.get() >> 16 != 0) else { return false };
    let has_none = |own: &&'static FerroProperty| object.value_priority(own) > BindingPriority::LocalValue && !object.value_is_overridden(own);
    let waiting = || unheard_beside(object, property).filter(|own| own.id() == record.dirty.get() >> 16);
    let is_back = !record.is_watched(property.id()) && waiting().filter(has_none).is_some() && language_binding::take_away(object, property);
    if is_back {
        // SAFETY: the record is that of the object. What the value has an effect on is noted since it came.
        unsafe { crate::shared::slots::changed(object, record, 0) };
    }
    is_back
}
