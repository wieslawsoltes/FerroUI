//! Diagnostics of the object model: what the developer tools and tests read
//! about the state of a property on an object.

mod design_text_environment;
mod diagnostic_consts;
mod ferro_object_extensions;
mod ferro_property_value;
mod i_value_frame_diagnostic;
mod local_value_frame_diagnostic;
pub use ferroui_platform_core::diagnostics::perf_counters;
#[doc(hidden)]
pub use ferroui_platform_core::diagnostics::start_times;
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
pub use ferroui_platform_core::diagnostics::memory_diagnostics::{
    format_bytes, MemoryCounter, MemoryCounterProvider, MemoryCounterSource, MemoryCounterUnit,
};
pub use i_value_frame_diagnostic::{IValueFrameDiagnostic, IValueFrameDiagnosticFrameType, ValueEntryDiagnostic};
pub use property_value_trace::{PropertyValueTrace, ValueContributor, ValueContributorKind, ValueContributorState};
pub use rsx_source_info::{RsxSourceInfo, RsxSourceLocation};
pub use value_store_diagnostic::ValueStoreDiagnostic;

pub(crate) use local_value_frame_diagnostic::LocalValueFrameDiagnostic;
pub(crate) use style_value_frame_diagnostic::{StyleRuleDiagnostic, StyleValueFrameDiagnostic};
pub(crate) use value_frame_diagnostic::ValueFrameDiagnostic;

/// Labelled memory counters shared with `ferroui-platform-core`, extended with
/// [`visual_tree_counters`](Self::visual_tree_counters) for UI visual trees.
pub struct MemoryDiagnostics;

impl MemoryDiagnostics {
    /// Whether memory diagnostics are compiled in.
    pub const ENABLED: bool = ferroui_platform_core::diagnostics::MemoryDiagnostics::ENABLED;

    /// Registers a counter source (deduplicated by function pointer).
    #[inline]
    pub fn register_source(source: MemoryCounterSource) {
        ferroui_platform_core::diagnostics::MemoryDiagnostics::register_source(source);
    }

    /// Registers a static provider type (deduplicated by type).
    #[inline]
    pub fn register_provider<P: MemoryCounterProvider>() {
        ferroui_platform_core::diagnostics::MemoryDiagnostics::register_provider::<P>();
    }

    /// Collects a snapshot of all registered counters.
    #[inline]
    pub fn snapshot() -> Vec<MemoryCounter> {
        ferroui_platform_core::diagnostics::MemoryDiagnostics::snapshot()
    }

    /// The value of the counter `category.name` ([`MemoryCounter::key`]), when there is one.
    #[inline]
    pub fn value(key: &str) -> Option<u64> {
        ferroui_platform_core::diagnostics::MemoryDiagnostics::value(key)
    }

    /// The counters of the visual tree of `root`: its visuals, and the most numerous classes
    /// among them (at most `top_classes`), in the category `Visual tree`.
    #[inline]
    pub fn visual_tree_counters(root: &crate::Visual, top_classes: usize) -> Vec<MemoryCounter> {
        #[cfg(any(feature = "memory-diagnostics", test))]
        {
            let mut by_class: std::collections::HashMap<&'static str, u64> = std::collections::HashMap::new();
            let mut visuals = 0u64;
            for visual in root.get_self_and_visual_descendants() {
                visuals += 1;
                *by_class.entry(visual.get_type().name()).or_default() += 1;
            }
            let mut classes: Vec<(&'static str, u64)> = by_class.into_iter().collect();
            classes.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
            let mut counters = vec![MemoryCounter::count("Visual tree", "Visuals", visuals)];
            counters.extend(
                classes.into_iter().take(top_classes).map(|(name, count)| MemoryCounter::count("Visual tree", name, count)),
            );
            counters
        }
        #[cfg(not(any(feature = "memory-diagnostics", test)))]
        {
            let _ = (root, top_classes);
            Vec::new()
        }
    }

    /// A text report of the counters, one per line, grouped by category.
    #[inline]
    pub fn report() -> String {
        ferroui_platform_core::diagnostics::MemoryDiagnostics::report()
    }
}

#[cfg(test)]
mod diagnostics_tests;
#[cfg(all(test, feature = "perf-counters"))]
mod perf_counters_tests;
