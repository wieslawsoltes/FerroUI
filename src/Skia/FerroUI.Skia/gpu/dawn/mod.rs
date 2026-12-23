//! Skia Graphite on Google Dawn / WebGPU (`#2416`, `#2423`).
//!
//! Opt-in via the `graphite-dawn` Cargo feature (or `dawn-interop` for selection helpers without
//! linking Dawn).

#[cfg(ferro_skia_has_dawn)]
pub use ferroui_skia_dawn::*;

/// Whether an explicit backend override string (typically `FERROUI_SKIA_BACKEND`) selects Dawn.
#[cfg(not(ferro_skia_has_dawn))]
pub fn selects_dawn(asked: Option<&str>) -> bool {
    asked.is_some_and(|value| {
        ferroui_skia_core::SkiaGpuBackendPreference::from_env_str(value)
            == Some(ferroui_skia_core::SkiaGpuBackendPreference::Dawn)
    })
}
