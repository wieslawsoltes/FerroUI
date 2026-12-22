//! The table of shader libraries made ahead, in front of the shader compiler of a Metal device
//! (delegates to the shared process-wide interceptor in `ferroui_metal::shader_libraries`).

use std::ffi::c_void;

/// Puts the shared table in front of the shader compiler of `device` (an `id<MTLDevice>`), when
/// there is a table or a folder to record to. Before the device makes its first pipeline.
pub(crate) fn install(device: *mut c_void) -> bool {
    crate::metal_libraries::ensure_ordinary_registered();
    // SAFETY: every caller passes the `id<MTLDevice>` of a live Skia Metal device.
    unsafe { ferroui_metal::install_metal_libraries(device) }
}
