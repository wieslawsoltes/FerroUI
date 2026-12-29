//! `Microsoft.UI.Composition.Interactions`: interaction trackers and the
//! visual interaction sources that drive them with input.
//!
//! Core tracker types and inertia modifiers live in `ferroui-compositor` and
//! are re-exported here alongside the UI-layer [`VisualInteractionSource`].

mod visual_interaction_source;

pub use ferroui_compositor::interactions::*;
pub use visual_interaction_source::{
    InteractionChainingMode, InteractionSourceConfiguration, InteractionSourceMode, InteractionSourceRedirectionMode,
    VisualInteractionSource, VisualInteractionSourceRedirectionMode,
};

#[cfg(test)]
mod interaction_tracker_tests;
