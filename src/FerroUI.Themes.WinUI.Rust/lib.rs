//! ferroui-themes-winui-rust
//!
//! The WinUI theme written in Rust (#988; docs/xaml-themes.md, section 10):
//! the control styles, templates and theme resources of WinUI 3
//! (microsoft-ui-xaml), ported to the controls of FerroUI, in a light, a dark
//! and a high contrast variant and in a normal and a compact density, living
//! as a standalone crate beside `ferroui-themes-winui`.
//!
//! By default the crate compiles its generated Rust modules (`rust_theme/`,
//! written by `scripts/themes/xaml_to_rust.py` from `src/FerroUI.Themes.WinUI`)
//! directly against [`runtime`], compiling no XAML in `build.rs`. With the
//! optional `compiled-xaml` feature, `build.rs` reads `rust_theme/` back into
//! XAML via `build_rust_theme.rs` and compiles it through `ferroui-build`.
//!
//! ```ignore
//! application.styles().add(ferroui_themes_winui_rust::WinUITheme::new().as_style());
//! ```

/// The runtime builder API for themes authored in Rust (`Resources`, `StyleBuilder`, `Element`,
/// `Template`, `Scope`, and bulk deferred resource helpers).
pub mod runtime;
/// The typed resource keys of the theme.
pub mod keys;
#[path = "Accents/mod.rs"]
pub mod accents;
mod assets;
#[path = "Converters/mod.rs"]
pub mod converters;
#[path = "Primitives/mod.rs"]
pub mod primitives;

// Default mode: the Rust modules directly, exposing `compiled_xaml` unit statics with the same
// shape as `ferroui-themes-winui::compiled_xaml` for theme trimming.
#[cfg(not(feature = "compiled-xaml"))]
mod rust_theme;
#[cfg(not(feature = "compiled-xaml"))]
pub mod compiled_xaml {
    pub use crate::rust_theme::units::*;
}

// Optional Mode 3 (`--features compiled-xaml`): `rust_theme/` parsed back into XAML by
// `build_rust_theme.rs` and compiled by `ferroui-build` into `$OUT_DIR/xaml/compiled_xaml.rs`.
#[cfg(feature = "compiled-xaml")]
ferroui_markup_xaml::include_compiled_xaml!();

mod register_types;
mod rust_paths;
mod winui_theme;

pub use assets::{excluded_documents, ExcludedDocument};
pub use register_types::{register_types, ASSEMBLY};
pub use winui_theme::{DensityStyle, WinUITheme};

#[cfg(test)]
mod tests;
