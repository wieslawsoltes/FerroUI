//! Native source Fluent docking theme and compiled resources.
mod dock_fluent_theme;
mod register_types;
pub use dock_fluent_theme::DockFluentTheme;
pub(crate) use register_types::register_types;
mod dock_fluent_theme_manager;
pub use dock_fluent_theme_manager::DockFluentThemeManager;
#[cfg(test)]
mod theme_manager_tests;
