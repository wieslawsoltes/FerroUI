//! The WinUI theme written in Rust (#988; docs/xaml-themes.md, section 10).
//!
//! One module per document of the theme, converted from the XAML of `src/FerroUI.Themes.WinUI`
//! by `scripts/themes/xaml_to_rust.py` over the API of [`crate::runtime`], and the units of the
//! theme over those modules (`units`). By default the crate is built directly from these modules
//! and the build script compiles no markup; the checked-in `compiled_xaml.xamlmeta` still
//! describes the units, so applications that trim the theme work the same way.

/// What the modules of the documents import.
pub(crate) mod prelude {
    pub use crate::runtime::prelude::*;
}

include!("documents.rs");
pub(crate) mod units;
