//! The names of the types of values, for messages.
//!
//! The name Rust has for a type (`std::any::type_name`) is a text of its own for each type it is taken of:
//! `core::option::Option<ferroui_base::type_system::Ref<ferroui_controls::button::Button>>` stands beside the one of the handle
//! and the one of the class. The library of a language binding knows thousands of types of values, and its messages go to an
//! application that knows none of these names. With the feature `original-names` no such text is kept: what stores a name stores an
//! empty one, and a message asks for the name by the number of the type when it is made. It is the name the type has in the original
//! ([`ValueTypes::type_full_name`]). Without the feature every function here is `std::any::type_name`.

use crate::data::core::{ValueType, ValueTypes};
use crate::{FerroProperty, TypeInfo};
use std::any::TypeId;
use std::sync::{Mutex, PoisonError};

/// The name of `T` for a message that is made now.
#[inline(always)]
pub fn type_name<T: ?Sized + 'static>() -> &'static str {
    if cfg!(feature = "original-names") {
        name_by_number(TypeId::of::<T>())
    } else {
        std::any::type_name::<T>()
    }
}

/// The name of `T` for what stores it beside the number of the type: [`name_of`] gives the one to show.
#[inline(always)]
pub fn stored_name<T: ?Sized + 'static>() -> &'static str {
    if cfg!(feature = "original-names") {
        ""
    } else {
        std::any::type_name::<T>()
    }
}

/// The name to show of the type `id`, for which `stored` was kept.
#[inline(always)]
pub(crate) fn name_of(id: TypeId, stored: &'static str) -> &'static str {
    if cfg!(feature = "original-names") && stored.is_empty() {
        name_by_number(id)
    } else {
        stored
    }
}

/// The type of the values of `property`: its number and what is stored of its name, so that nobody looks the name up who does not show it.
#[inline]
pub fn value_type_of(property: &FerroProperty) -> ValueType {
    ValueType::new(property.property_type(), property.stored_type_name())
}

/// The name of a type in the original. Each text is kept once, as long as the program runs.
#[cold]
#[inline(never)]
fn name_by_number(id: TypeId) -> &'static str {
    static NAMES: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let name = match TypeInfo::find_by_handle(id) {
        Some((class, _)) => class.full_name(),
        None => ValueTypes::type_full_name(ValueType::new(id, "")),
    };
    let mut names = NAMES.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = names.iter().find(|known| **known == name) {
        return known;
    }
    let name: &'static str = Box::leak(name.into_boxed_str());
    names.push(name);
    name
}
