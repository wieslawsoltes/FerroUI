//! Diagnostics of the object model: what the developer tools and tests read
//! about the state of a property on an object.

mod design_text_environment;
mod diagnostic_consts;
mod ferro_object_extensions;
mod ferro_property_value;
mod i_value_frame_diagnostic;
mod local_value_frame_diagnostic;
pub(crate) mod memory_diagnostics;
pub mod perf_counters;
#[doc(hidden)]
pub mod start_times;
pub mod ui_profile;
mod property_value_trace;
mod rsx_source_info;
mod style_value_frame_diagnostic;
mod value_frame_diagnostic;
mod value_store_diagnostic;

pub use design_text_environment::DesignTextEnvironment;
pub use diagnostic_consts::{DiagnosticMeters, DiagnosticTags};
pub use ferro_object_extensions::FerroObjectDiagnosticExtensions;
pub use ferro_property_value::FerroPropertyValue;
pub use i_value_frame_diagnostic::{IValueFrameDiagnostic, IValueFrameDiagnosticFrameType, ValueEntryDiagnostic};
pub use memory_diagnostics::{
    format_bytes, MemoryCounter, MemoryCounterProvider, MemoryCounterSource, MemoryCounterUnit, MemoryDiagnostics,
};
pub use property_value_trace::{PropertyValueTrace, ValueContributor, ValueContributorKind, ValueContributorState};
pub use rsx_source_info::{RsxSourceInfo, RsxSourceLocation};
pub use value_store_diagnostic::ValueStoreDiagnostic;

pub(crate) use local_value_frame_diagnostic::LocalValueFrameDiagnostic;
pub(crate) use style_value_frame_diagnostic::{StyleRuleDiagnostic, StyleValueFrameDiagnostic};
pub(crate) use value_frame_diagnostic::ValueFrameDiagnostic;

#[cfg(test)]
mod diagnostics_tests;
#[cfg(all(test, feature = "perf-counters"))]
mod perf_counters_tests;
