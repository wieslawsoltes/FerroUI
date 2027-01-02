//! A complete editor of PowerPoint presentations in one window.
//!
//! All that edits and draws is in [`ferroui_controls_presentation`]. This application puts a ribbon
//! above it that is built from a table of the editor's commands, a page for files behind the ribbon,
//! and a bar at the bottom. It is a model for an application with a menu of another kind: everything
//! here asks the editor for its [status](ferroui_controls_presentation::EditorStatus) and runs its
//! [commands](ferroui_controls_presentation::EditorCommand).

mod backstage;
mod macros;
mod ribbon;
mod status_bar;
mod studio;
#[cfg(test)]
mod tests;
pub mod theme;

pub use backstage::Backstage;
pub use ribbon::StudioRibbon;
pub use status_bar::StatusBar;
pub use studio::Studio;
