//! Diagnostic telemetry primitives shared across core, platform, and rendering crates.

pub mod memory_diagnostics;
pub mod perf_counters;
#[doc(hidden)]
pub mod start_times;

pub use memory_diagnostics::{
    format_bytes, MemoryCounter, MemoryCounterProvider, MemoryCounterSource, MemoryCounterUnit, MemoryDiagnostics,
};
