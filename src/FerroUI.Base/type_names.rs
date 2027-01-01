//! Type names for messages: delegates to `ferroui-platform-core` and installs the
//! `original-names` resolver backed by `TypeInfo` and `ValueTypes`.

use crate::data::core::{ValueType, ValueTypes};
use crate::{FerroProperty, TypeInfo};
use std::any::TypeId;
use std::sync::{Mutex, PoisonError};

pub(crate) fn install_resolver() {
    ferroui_platform_core::type_names::register_type_name_resolver(name_by_number);
}

/// The name of `T` for a message that is made now.
#[inline(always)]
pub fn type_name<T: ?Sized + 'static>() -> &'static str {
    install_resolver();
    ferroui_platform_core::type_names::type_name::<T>()
}

/// The name of `T` for what stores it beside the number of the type: [`name_of`] gives the one to show.
#[inline(always)]
pub fn stored_name<T: ?Sized + 'static>() -> &'static str {
    ferroui_platform_core::type_names::stored_name::<T>()
}

/// The name to show of the type `id`, for which `stored` was kept.
#[inline(always)]
pub(crate) fn name_of(id: TypeId, stored: &'static str) -> &'static str {
    install_resolver();
    ferroui_platform_core::type_names::name_of(id, stored)
}

/// The type of the values of `property`: its number and what is stored of its name.
#[inline]
pub fn value_type_of(property: &FerroProperty) -> ValueType {
    ValueType::new(property.property_type(), property.stored_type_name())
}

#[cold]
#[optimize(size)]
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
