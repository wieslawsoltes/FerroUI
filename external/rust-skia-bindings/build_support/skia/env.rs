/// Environment variables used for configuring the Skia build.
use crate::build_support::cargo;
use std::path::PathBuf;

/// A boolean specifying whether to build Skia's dependencies or not. If not, the system's
/// provided libraries are used.
pub fn use_system_libraries() -> bool {
    cargo::env_var("SKIA_USE_SYSTEM_LIBRARIES").is_some()
}

/// The full path of the ninja command to run.
pub fn ninja_command() -> Option<PathBuf> {
    cargo::env_var("SKIA_NINJA_COMMAND").map(PathBuf::from)
}

/// The full path of the gn command to run.
pub fn gn_command() -> Option<PathBuf> {
    cargo::env_var("SKIA_GN_COMMAND").map(PathBuf::from)
}

/// Emscripten WebGPU port passed to `--use-port=` when building Graphite Dawn for WASM.
/// Defaults to `"emdawnwebgpu"`; set `SKIA_DAWN_EMSCRIPTEN_PORT` to a local port script path to pin it.
pub fn dawn_emscripten_port() -> String {
    cargo::env_var("SKIA_DAWN_EMSCRIPTEN_PORT").unwrap_or_else(|| "emdawnwebgpu".to_string())
}

/// Enables Dawn's Desktop OpenGL backend on Linux when set to a non-`"0"` value.
pub fn dawn_enable_desktop_gl() -> bool {
    matches!(
        cargo::env_var("SKIA_DAWN_ENABLE_DESKTOP_GL"),
        Some(v) if !v.is_empty() && v != "0"
    )
}
