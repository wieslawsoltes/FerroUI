//! Dock settings, attached docking properties and app-builder configuration.
mod app_builder_extensions;
mod dock_properties;
mod dock_settings;
mod dock_settings_options;
mod enums;
mod register_types;
pub use app_builder_extensions::AppBuilderExtensions;
pub use dock_properties::DockProperties;
pub use dock_settings::{DiagnosticsLogHandler, DockSettings};
pub use dock_settings_options::DockSettingsOptions;
pub use enums::*;
pub(crate) use register_types::register_types;
// Existing helper paths remain aliases of the single model-owned descriptors.
#[doc(hidden)]
pub use crate::model::{
    AlignmentMetadata, DockCapabilityMetadata, DockCommandBarKindMetadata,
    DockCommandBarMergeModeMetadata, DockFloatingWindowHostModeMetadata, DockModeMetadata,
    DockOperationMetadata, DockWindowOwnerModeMetadata, DockWindowStateMetadata,
    DockingWindowStateMetadata, DocumentCloseButtonShowModeMetadata, DocumentLayoutModeMetadata,
    DocumentTabLayoutMetadata, DockGridResizeDirectionMetadata, GripModeMetadata,
    MdiWindowStateMetadata, PinnedDockDisplayModeMetadata,
    TrackingModeMetadata,
};
mod dock_logger;
#[cfg(test)]
mod enum_metadata_tests;
pub use dock_logger::DockLogger;
#[cfg(test)]
mod builder_tests;
#[cfg(test)]
mod property_tests;
#[cfg(test)]
mod settings_tests;

#[cfg(test)]
mod test_app_builder;
