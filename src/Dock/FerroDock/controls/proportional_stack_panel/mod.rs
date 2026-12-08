//! Native proportional docking layout and splitter controls.
mod internal;
// The module of the panel has the name of the crate it was the root of (#1578).
#[allow(clippy::module_inception)]
mod proportional_stack_panel;
pub use proportional_stack_panel::{
    ProportionalStackPanel, ProportionalStackPanelImpl, ProportionalStackPanelImplExt,
};
mod proportional_stack_panel_splitter;
pub use proportional_stack_panel_splitter::ProportionalStackPanelSplitter;
mod splitter_preview_adorner;

mod register_types;
pub(crate) use register_types::register_types;
#[cfg(test)]
mod binding_tests;
#[cfg(test)]
mod items_control_tests;
#[cfg(test)]
mod min_max_tests;
#[cfg(test)]
mod tests;
