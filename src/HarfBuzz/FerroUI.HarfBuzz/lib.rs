//! Text shaping with HarfBuzz.
//!
//! [`HarfBuzzTextShaper`] implements the text shaper contract of
//! `ferroui_base::platform`; [`HarfBuzzPlatform::initialize`] registers it.

mod harf_buzz_application_extensions;
mod harf_buzz_text_shaper;
#[cfg(test)]
mod harf_buzz_text_shaper_tests;
#[cfg(test)]
mod language_tests;
#[cfg(test)]
mod point_size_and_variation_tests;
#[cfg(test)]
mod shaping_edit_tests;
#[cfg(test)]
mod text_cost_tests;
#[cfg(test)]
mod typography_tests;
mod harf_buzz_typeface;
mod hb;

#[cfg(feature = "app-builder")]
pub use harf_buzz_application_extensions::HarfBuzzApplicationExtensions;
pub use harf_buzz_application_extensions::HarfBuzzPlatform;
pub use harf_buzz_text_shaper::HarfBuzzTextShaper;
pub use harf_buzz_typeface::HarfBuzzTypeface;
