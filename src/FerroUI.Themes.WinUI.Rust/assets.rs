//! Asset registration for `ferroui-themes-winui-rust`.
//!
//! The Rust-authored WinUI theme carries no embedded `.xaml` documents; this module registers an
//! empty asset table under [`ASSEMBLY`](crate::ASSEMBLY) so URI lookups for
//! `ferres://FerroUI.Themes.WinUI.Rust/WinUITheme.xaml` reach the compiled loader table.

use crate::ASSEMBLY;
use ferroui_base::platform::register_assets;

/// A control theme document that is embedded but not part of the theme yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExcludedDocument {
    /// The rooted asset path of the document.
    pub path: &'static str,
    /// What the document waits for.
    pub missing_types: &'static str,
}

static EXCLUDED: &[ExcludedDocument] = &[];

/// The control theme documents not merged yet (empty for the complete WinUI theme).
pub fn excluded_documents() -> &'static [ExcludedDocument] {
    EXCLUDED
}

/// Registers the assembly with the asset loader so URI loads reach the compiled loader table.
pub(crate) fn register() {
    register_assets(ASSEMBLY.name, &[]);
}
