//! Compiled markup through the ABI (#2114, docs/c-abi.md, section 30): documents compiled at build
//! time into a library for one application (`scripts/capi/app_library.py`, the `markup` of its
//! manifest), created by URI with their named elements in one call.
//!
//! The library of an application registers the compiled documents of its manifest
//! (`ferro_app_register_markup`, which `ferro_app_register_types()` of the generated `ferroui_app.h`
//! calls); [`ferro_compiled_load`] creates the root of a document with the compiled code, with no
//! parser and no run-time loader, and writes the handles of the elements the caller names (in the
//! order of the constants the generated header gives them). A C program gets the start-up and the
//! size of compiled markup. Behind the feature `compiled-markup` and the optional group `compiled`
//! of a manifest.

use crate::error::{guard, Error, Result};
use crate::{handles, strings, thread, FerroHandle, FERRO_INVALID_ARGUMENT, FERRO_INVALID_VALUE, FERRO_NULL_POINTER};
use ferroui_base::controls::NameScope;
use ferroui_base::data::core::ValueTypes;
use ferroui_base::utilities::UriRef;
use ferroui_base::StyledElement;
use ferroui_markup_xaml::FerroXamlLoader;
use std::ffi::c_char;

fn load(
    uri: &str,
    names: *const *const c_char,
    count: i64,
    elements: *mut FerroHandle,
) -> Result<FerroHandle> {
    thread::check()?;
    let count = usize::try_from(count).map_err(|_| Error::new(FERRO_INVALID_ARGUMENT, "the count is negative"))?;
    if count > 0 && (names.is_null() || elements.is_null()) {
        return Err(Error::new(FERRO_NULL_POINTER, "the names or the elements are NULL"));
    }
    let parsed =
        UriRef::parse(uri).map_err(|error| Error::new(FERRO_INVALID_ARGUMENT, format!("{uri} is not a URI: {error}")))?;
    if parsed.is_relative() {
        return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{uri} is relative: give the URI of the document")));
    }
    let loaded = FerroXamlLoader::try_load_with_service_provider(None, &parsed, None)
        .map_err(|error| Error::new(FERRO_INVALID_VALUE, format!("the document {uri} does not load: {}", error.message())))?;
    let root = ValueTypes::as_object(&*loaded)
        .ok_or_else(|| Error::new(crate::FERRO_TYPE_MISMATCH, "the root of the document is a value, not an object"))?;
    let scope = root.cast::<StyledElement>().and_then(|element| NameScope::get_name_scope(&element));
    let mut found = Vec::with_capacity(count);
    for index in 0..count {
        // SAFETY: the caller passes `count` names, each NUL-terminated (or NULL for none).
        let name = unsafe { *names.add(index) };
        let element = if name.is_null() {
            None
        } else {
            // SAFETY: a NUL-terminated name.
            let name = unsafe { strings::borrowed(name, -1) }?;
            scope.as_ref().and_then(|scope| scope.0.find(name))
        };
        found.push(element);
    }
    // Every handle is made once the names are read, so a failure leaves nothing counted.
    let root = handles::insert(root)?;
    for (index, element) in found.into_iter().enumerate() {
        let handle = match element {
            Some(element) => handles::insert(element)?,
            None => 0,
        };
        // SAFETY: the caller passes `count` elements.
        unsafe { elements.add(index).write(handle) };
    }
    Ok(root)
}

/// Creates the root of the compiled document `uri` (its absolute URI, `ferres://<assembly>/<path>`,
/// as the generated `ferroui_app.h` names it) and returns its handle with one reference counted,
/// and writes to `elements[i]` the handle of the element named `names[i]` (its `x:Name`), with one
/// reference counted, or `0` when the document has no element of that name (a `NULL` name gives
/// `0`). `count` names and elements (`0`: none, `NULL` arrays). `0` on a failure:
/// [`FERRO_INVALID_VALUE`] when no compiled document of a registered library has the URI (the
/// message of the loader is the last error). UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_compiled_load(
    uri: *const c_char,
    length: i64,
    names: *const *const c_char,
    count: i64,
    elements: *mut FerroHandle,
) -> FerroHandle {
    guard(0, || {
        // SAFETY: the caller passes a string as documented.
        let loaded = unsafe { strings::borrowed(uri, length) }.and_then(|uri| load(uri, names, count, elements));
        loaded.unwrap_or_else(|error| {
            error.record();
            0
        })
    })
}
