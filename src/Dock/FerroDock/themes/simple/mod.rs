//! Native source Simple docking theme and compiled resources.
mod dock_simple_theme;
mod register_types;
pub use dock_simple_theme::DockSimpleTheme;
pub(crate) use register_types::register_types;
mod dock_simple_theme_manager;
pub use dock_simple_theme_manager::DockSimpleThemeManager;
#[cfg(test)]
mod theme_tests;
