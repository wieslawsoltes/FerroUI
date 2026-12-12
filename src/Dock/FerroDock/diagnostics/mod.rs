//! The diagnostics of docking: the events of the dock controller, and, with the feature
//! `diagnostics`, the inspector views of the layout and the debug overlays of the original
//! diagnostics library.
mod dock_diagnostic_events;
pub use dock_diagnostic_events::DockDiagnosticEvents;

/// Original diagnostic inspector controls.
#[cfg(feature = "diagnostics")]
pub mod controls;
#[cfg(feature = "diagnostics")]
mod helpers;
#[cfg(feature = "diagnostics")]
mod register_types;
#[cfg(feature = "diagnostics")]
pub(crate) use register_types::register_types;
#[cfg(feature = "diagnostics")]
mod dock_debug_overlay_extensions;
#[cfg(feature = "diagnostics")]
mod dock_debug_overlay_manager;
#[cfg(feature = "diagnostics")]
pub use dock_debug_overlay_extensions::DockDebugOverlayExtensions;

/// Original inspector behaviors extracted from view code.
#[cfg(feature = "diagnostics")]
pub mod behaviors;
#[cfg(feature = "diagnostics")]
mod infrastructure;
/// Framework-independent inspector presentation and its clock contract.
#[cfg(feature = "diagnostics")]
pub mod view_models;

#[cfg(all(test, feature = "diagnostics"))]
mod debug_overlay_tests;
#[cfg(all(test, feature = "diagnostics"))]
mod selection_overlay_tests;
// The inspector tests show the views in the Fluent docking theme.
#[cfg(all(test, feature = "diagnostics", feature = "fluent"))]
mod inspector_view_tests;
#[cfg(all(test, feature = "diagnostics", feature = "fluent"))]
mod root_dock_debug_tests;
