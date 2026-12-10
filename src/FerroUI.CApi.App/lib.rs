//! The library of the C ABI for one application (docs/c-abi-generator.md, section 7; #2118): the
//! core (`ferroui-capi`, every hand-written call) and the generated areas the application selects,
//! each behind its feature (`area-base`, `area-controls`). `scripts/capi/app_library.py` builds it
//! with the features of the areas of a manifest's generated functions and exports exactly the
//! functions of the selection; an application that selects no generated function builds
//! `ferroui-capi` itself, as before.
//!
//! The areas are linked through their crates; nothing here names a generated function.

pub use ferroui_capi::*;

#[cfg(feature = "area-base")]
pub use ferroui_capi_base as base;
#[cfg(feature = "area-controls")]
pub use ferroui_capi_controls as controls;
