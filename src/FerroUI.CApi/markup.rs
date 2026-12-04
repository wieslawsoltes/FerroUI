//! Markup through the ABI (#1490, docs/c-abi.md, section 18): XAML text loaded at run time into
//! objects of the UI thread, and the named elements of what it made.
//!
//! The two functions are in every library, so a binding is the same for every build. The loader
//! itself is linked only with the feature `markup`: without it both return
//! [`FERRO_NOT_SUPPORTED`], as `ferro_app_run` does without the desktop platform, and a library
//! of controls built in code does not carry the XAML compiler.

use crate::error::{guard, Error, Result};
use crate::{handles, strings, thread, FerroHandle};
#[cfg(not(feature = "markup"))]
use crate::FERRO_NOT_SUPPORTED;
#[cfg(feature = "markup")]
use crate::{FERRO_INVALID_VALUE, FERRO_NOT_FOUND, FERRO_TYPE_MISMATCH};
use std::ffi::c_char;

/// Loads `text` as XAML and returns the handle of the object of its root element, with one
/// reference counted. `length` is the length of the text in bytes; a negative length means a
/// NUL-terminated text. `0` on a failure: [`FERRO_INVALID_VALUE`] for markup that does not load
/// (the message of the loader, with its line and position, is the last error),
/// [`FERRO_NOT_SUPPORTED`] in a library without the feature `markup`. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_markup_load(text: *const c_char, length: i64) -> FerroHandle {
    guard(0, || {
        // SAFETY: the caller passes a string as `ferro_markup_load` documents.
        let loaded = thread::check().and_then(|()| unsafe { strings::borrowed(text, length) }).and_then(load);
        loaded.unwrap_or_else(|error| {
            error.record();
            0
        })
    })
}

/// The handle of the element named `name` (its `x:Name` or `Name`) in the name scope of `root`,
/// an object [`ferro_markup_load`] made, with one reference counted. `length` as for
/// [`ferro_markup_load`]. `0` on a failure: [`FERRO_NOT_FOUND`] when no element has the name,
/// [`FERRO_TYPE_MISMATCH`] when `root` has no name scope. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_markup_find(root: FerroHandle, name: *const c_char, length: i64) -> FerroHandle {
    guard(0, || {
        // SAFETY: the caller passes a string as `ferro_markup_find` documents.
        let found = thread::check()
            .and_then(|()| unsafe { strings::borrowed(name, length) })
            .and_then(|name| find(root, name));
        found.unwrap_or_else(|error| {
            error.record();
            0
        })
    })
}

#[cfg(feature = "markup")]
fn load(text: &str) -> Result<FerroHandle> {
    use ferroui_base::data::core::ValueTypes;
    use ferroui_markup_xaml_loader::FerroRuntimeXamlLoader;

    let loaded = FerroRuntimeXamlLoader::load(text, None, None, None, false)
        .map_err(|error| Error::new(FERRO_INVALID_VALUE, format!("the markup does not load: {error}")))?;
    let object = ValueTypes::as_object(&*loaded)
        .ok_or_else(|| Error::new(FERRO_TYPE_MISMATCH, "the root of the markup is a value, not an object"))?;
    handles::insert(object)
}

#[cfg(not(feature = "markup"))]
fn load(_text: &str) -> Result<FerroHandle> {
    Err(not_supported())
}

#[cfg(feature = "markup")]
fn find(root: FerroHandle, name: &str) -> Result<FerroHandle> {
    use ferroui_base::controls::NameScope;
    use ferroui_base::StyledElement;

    let root = handles::get(root)?;
    let element = root
        .cast::<StyledElement>()
        .ok_or_else(|| Error::new(FERRO_TYPE_MISMATCH, "the root is not an element of markup"))?;
    let scope = NameScope::get_name_scope(&element)
        .ok_or_else(|| Error::new(FERRO_TYPE_MISMATCH, "the root has no name scope: it was not loaded from markup"))?;
    let object = scope
        .0
        .find(name)
        .ok_or_else(|| Error::new(FERRO_NOT_FOUND, format!("no element of the markup is named {name}")))?;
    handles::insert(object)
}

#[cfg(not(feature = "markup"))]
fn find(root: FerroHandle, _name: &str) -> Result<FerroHandle> {
    handles::get(root)?;
    Err(not_supported())
}

#[cfg(not(feature = "markup"))]
#[cold]
fn not_supported() -> Error {
    Error::new(FERRO_NOT_SUPPORTED, "the library was built without markup (the feature `markup` of ferroui-capi)")
}
