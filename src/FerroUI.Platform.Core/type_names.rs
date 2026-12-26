//! Type-name lookup helpers for diagnostic messages and untyped values.
//!
//! With the `original-names` feature enabled, callers avoid storing Rust's per-type
//! `std::any::type_name` strings in every value table and instead resolve names on
//! demand through a process-wide resolver hook registered by higher layers (such as
//! `ferroui-base`). Without `original-names`, every function delegates directly to
//! `std::any::type_name`.

use std::any::TypeId;
use std::sync::OnceLock;

static TYPE_NAME_RESOLVER: OnceLock<fn(TypeId) -> &'static str> = OnceLock::new();

/// Registers the process-wide resolver used by [`type_name`] and [`name_of`] when the
/// `original-names` feature is enabled. Subsequent calls are ignored.
pub fn register_type_name_resolver(resolver: fn(TypeId) -> &'static str) {
    let _ = TYPE_NAME_RESOLVER.set(resolver);
}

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
pub fn name_of(id: TypeId, stored: &'static str) -> &'static str {
    if cfg!(feature = "original-names") && stored.is_empty() {
        name_by_number(id)
    } else {
        stored
    }
}

#[cold]
#[inline(never)]
fn name_by_number(id: TypeId) -> &'static str {
    if let Some(resolver) = TYPE_NAME_RESOLVER.get() {
        resolver(id)
    } else {
        "Object"
    }
}
