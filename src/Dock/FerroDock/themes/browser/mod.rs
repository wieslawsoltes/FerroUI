//! Native source Browser docking overlay and compiled resources.
mod browser_tab_theme;
mod platform_metadata;
#[doc(hidden)]
pub use platform_metadata::{OnPlatformDoubleMetadata, OnPlatformThicknessMetadata};
mod register_types;
pub use browser_tab_theme::BrowserTabTheme;
pub(crate) use register_types::register_types;
#[cfg(test)]
mod theme_tests;
