//! The generated C ABI of `ferroui-controls` (docs/c-abi-generator.md, section 7; #2096): a typed
//! function for each method, constructor and function of the public API the generator has a form
//! for, the C structs of the value structs, and the conversions of the enumerations. The header is
//! `include/ferroui_controls.h`. Written by `ferroui-capi-gen` (`python3 scripts/generate_api_model.py`);
//! nothing here is written by hand but this file.
//!
//! An application's library has this crate only when the application selects one of its
//! functions (`ferroui-capi-app`, feature `area-controls`): the core of the ABI does not depend on it.

// Generated functions of the C ABI: every one documents its pointers in the header, and takes the
// parameters of the framework function it calls.
#![allow(clippy::missing_safety_doc, clippy::too_many_arguments)]

#[cfg(not(selected_functions))]
mod generated;
// Those a library calls (`build.rs`).
#[cfg(selected_functions)]
mod generated {
    include!(concat!(env!("OUT_DIR"), "/generated.rs"));
}
pub use generated::*;

// Backward-compatible C ABI shims for items moved or made generic in Epic #1775.
mod compat;
pub use compat::*;

#[cfg(test)]
mod generated_tests;

// The mapping of each shape, called on the UI thread with real objects.
#[cfg(test)]
mod tests;
