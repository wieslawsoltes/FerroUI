//! The generated C ABI of `ferroui-base` (docs/c-abi-generator.md, section 7; #2096): a typed
//! function for each method, constructor and function of the public API the generator has a form
//! for, the C structs of the value structs, and the conversions of the enumerations. The header is
//! `include/ferroui_base.h`. Written by `ferroui-capi-gen` (`python3 scripts/generate_api_model.py`);
//! nothing here is written by hand but this file.
//!
//! An application's library has this crate only when the application selects one of its
//! functions (`ferroui-capi-app`, feature `area-base`): the core of the ABI does not depend on it.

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

// The views of the sequences the generated functions return, shared by every area (#2097).
pub mod memory;
pub use memory::{ferro_framebuffer_buffer, ferro_slice_release, FerroSlice};

// Opaque generational handles for non-class structs, shared pointers and trait objects (#2099).
pub mod opaque;
mod opaque_values;
pub use opaque::{ferro_opaque_release, ferro_opaque_retain};

// Backward-compatible C ABI shims for methods that became generic or extension-trait methods
// when Layer 0-1 contract crates were extracted out of `ferroui-base` (#1775).
mod compat;
pub use compat::*;

// Area-gated PixelRegion C ABI shim (#2495): compiled only with feature `region` (`area-region`).
#[cfg(feature = "region")]
pub mod region;
#[cfg(feature = "region")]
pub use region::*;

#[cfg(test)]
mod generated_tests;

// The memory shapes (#2097): sequences in and out, with and without a copy.
#[cfg(test)]
mod tests;
