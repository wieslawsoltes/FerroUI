//! The theme managers and density styles of the docking controls, and the docking themes, each
//! behind its feature: `fluent`, `simple` and `browser` (the browser tab theme, over the Fluent
//! theme).
mod dock_density_style;
pub use dock_density_style::DockDensityStyle;
mod i_dock_theme_manager;
pub use i_dock_theme_manager::IDockThemeManager;
mod dock_preset_theme_manager_base;
pub use dock_preset_theme_manager_base::{
    DockPresetThemeManagerBase, DockPresetThemeManagerHooks, PresetThemeManagerArgumentError,
};

/// The Fluent docking theme (feature `fluent`).
#[cfg(feature = "fluent")]
pub mod fluent;
/// The Simple docking theme (feature `simple`).
#[cfg(feature = "simple")]
pub mod simple;
/// The browser tab theme, over the Fluent docking theme (feature `browser`).
#[cfg(feature = "browser")]
pub mod browser;
