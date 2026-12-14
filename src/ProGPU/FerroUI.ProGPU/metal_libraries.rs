//! Ahead-of-time Metal shader library tables for the ProGPU (C++) backend.
//!
//! Registers bundled ordinary-UI Metal libraries (`metal_libraries/ordinary-<platform>.fmz`)
//! into the process-wide `ferroui_metal` swizzled `-[MTLDevice newLibraryWithSource:options:error:]`
//! registry before the first WebGPU/Metal device is created so cold launches skip runtime MSL-to-AIR
//! compilation.

#[cfg(any(target_os = "macos", target_os = "ios"))]
use std::sync::Once;

/// Bundled ordinary-UI Metal shader library table for the target Apple platform, when present.
#[cfg(all(any(target_os = "macos", target_os = "ios"), ferro_progpu_ordinary_metal_libraries))]
const ORDINARY: Option<&[u8]> = Some(include_bytes!(env!("FERROUI_PROGPU_ORDINARY_METAL_LIBRARIES")));
#[cfg(all(any(target_os = "macos", target_os = "ios"), not(ferro_progpu_ordinary_metal_libraries)))]
const ORDINARY: Option<&[u8]> = None;

/// Registers the crate's bundled ordinary Metal library table once on Apple targets.
#[cfg(any(target_os = "macos", target_os = "ios"))]
fn ensure_ordinary_registered() {
    static REGISTERED: Once = Once::new();
    REGISTERED.call_once(|| {
        if let Some(table) = ORDINARY {
            ferroui_metal::register_metal_libraries(table);
        }
    });
}

/// Registers the bundled table and installs the process-wide Metal shader library interceptor.
/// Not on the browser, whose device is the bridge's (`ProGpuDevice::new`).
#[cfg(not(target_os = "emscripten"))]
pub(crate) fn install() {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        ensure_ordinary_registered();
        let _ = ferroui_metal::install_default_metal_libraries();
    }
}

/// Registers an application-specific ahead-of-time Metal shader library table (`.fmz` / `.fml`)
/// produced by `scripts/perf/metal-libraries.py`. No-op on non-Apple platforms.
pub fn register_metal_libraries(table: &'static [u8]) {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        ensure_ordinary_registered();
        ferroui_metal::register_metal_libraries(table);
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    {
        let _ = table;
    }
}

#[cfg(all(test, target_vendor = "apple"))]
mod tests {
    use super::*;

    #[test]
    fn bundled_ordinary_table_is_valid_if_present() {
        let Some(table) = ORDINARY else {
            return;
        };
        let unpacked = ferroui_metal::shader_libraries::unpacked(table)
            .expect("bundled ordinary Metal library table unpacks cleanly");
        let entries = ferroui_metal::shader_libraries::parse_entries(unpacked);
        assert!(!entries.is_empty(), "bundled ordinary table has entries");
        assert!(
            entries
                .iter()
                .all(|e| e.text_length > 0 && e.bytes.starts_with(b"MTLB")),
            "every bundled entry is a valid MTLB binary"
        );
    }
}
