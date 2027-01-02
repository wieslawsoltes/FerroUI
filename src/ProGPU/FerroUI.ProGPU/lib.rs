//! The ProGPU render backend (docs/porting/progpu-backend.md): the render contracts of the base
//! library on the native engine of ProGPU, its WGSL shaders and its text stack, on a WebGPU device.

mod aat_morx;
pub mod ahb_external_objects;
mod app;
mod bitmap;
#[cfg(any(target_os = "emscripten", test))]
mod browser_external_objects;
mod cache_budget;
mod color_glyph;
mod context;
#[cfg(windows)]
mod d3d12_external_objects;
mod device;
mod direct_ot_shaper;
#[cfg(any(target_os = "linux", target_os = "android"))]
mod dma_buf_external_objects;
mod drawing_context;
mod dxbc_cache;
mod dxbc_libraries;
pub mod effect_graph;
mod effects;
#[cfg(any(target_os = "macos", target_os = "ios"))]
mod external_objects;
mod font;
mod font_manager;
mod gaming;
mod geometry;
#[cfg(any(target_os = "linux", target_os = "android", windows))]
mod gl_external_objects;
mod glyph_run;
mod gpu;
mod groups;
mod image_memory;
mod layer;
mod metal_libraries;
mod notes;
mod outline_log;
mod perf;
#[cfg(not(target_os = "emscripten"))]
mod pipelined_layer;
mod platform;
mod region;
mod scene;
mod scene3d;
mod shared_frame;
pub mod spatial_index;
mod targets;
mod text_shaper;
mod typeface;
#[cfg(any(target_os = "linux", windows, target_os = "android"))]
mod window_surface;

pub use app::{create_standalone, initialize, initialize_direct_ot_text_shaping, initialize_text_shaping};
pub use bitmap::ProGpuBitmap;
pub use context::ProGpuContext;
pub use device::{ExternalImage, ProGpuDevice, ProGpuDeviceError, ProGpuEngine, TargetFormat};
pub use direct_ot_shaper::{DirectOpenTypeTextShaper, DirectOtStats};
pub use drawing_context::ProGpuDrawingContext;
pub use dxbc_cache::{dxbc_cache_stats, DxbcCacheStats};
pub use dxbc_libraries::register_dxbc_libraries;
pub use effect_graph::{
    liquid_glass_structural_cache_key, liquid_glass_to_native_desc, pack_acrylic_uniforms,
    pack_liquid_glass_uniforms, pack_mica_uniforms, pack_transition_uniforms,
    transition_to_native_desc, validate_compiled_desc, AcrylicEffectParams, MicaEffectParams,
    ProGpuCompiledEffectGraph, ProGpuEffectGraphCache, DEFAULT_EFFECT_GRAPH_CACHE_CAPACITY,
};
pub use font_manager::{typeface_simulator_of, ProGpuFontManager};
pub use gaming::{
    ColorVisionMode, ColorVisionOptions, FrameAllocStats, FsrUpscaleMode, HdrColorSpace,
    HdrCompositeMode, HdrOptions, MemoryBudgetOptions, UpscaleOptions, VideoColorMatrix,
    VideoPixelFormat, VideoSurfaceDesc, VideoTransferFunction,
};
pub use glyph_run::{ProGpuGlyphRun, RunGlyph};
pub use layer::ProGpuLayer;
pub use metal_libraries::register_metal_libraries;
pub use platform::ProGpuPlatformRenderInterface;
/// Zero-locator alias for [`ProGpuPlatformRenderInterface`].
pub type ProGpuRenderInterface = ProGpuPlatformRenderInterface;
pub use region::ProGpuRegion;
pub use targets::IBrowserWebGpuPlatformSurface;
pub use geometry::{path_data_of, PathBuilder, PathData, ProGpuGeometry, ProGpuStreamGeometryBuilder, ProGpuTransformedGeometry};
pub use scene::{SceneBuildError, SceneBuilder};
pub use scene3d::{
    scenes_drawn_on_gpu as scene3d_scenes_drawn_on_gpu, Scene3DHdrConfig, Scene3DHostDepthInterop,
    Scene3DOutputFormat, Scene3DVideoBrushBinding,
};
pub use shared_frame::{
    DirectExternalFrameBinding, DirectExternalFrameOrientation, ProGpuSharedFrameBitmap,
};
pub use spatial_index::ProGpuSpatialIndex;
pub use text_shaper::{ProGpuShaperTypeface, ProGpuTextShaper};
pub use typeface::ProGpuTypeface;

#[cfg(test)]
mod drawing_tests;
#[cfg(test)]
mod effect_tests;
#[cfg(test)]
mod geometry_tests;
#[cfg(test)]
mod group_tests;
#[cfg(test)]
mod media_interop_tests;
#[cfg(test)]
mod platform_tests;
#[cfg(test)]
mod shaping_edit_tests;
#[cfg(test)]
pub(crate) fn skip_or_fail_gpu_test(reason: impl std::fmt::Display) {
    if matches!(
        std::env::var("FERROUI_PROGPU_TEST_REQUIRE").ok().as_deref(),
        Some("1" | "true" | "TRUE" | "yes")
    ) {
        panic!("FERROUI_PROGPU_TEST_REQUIRE=1: required GPU test could not run: {reason}");
    }
    eprintln!("skipped: {reason}");
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod text_draw_tests;
#[cfg(test)]
mod text_tests;
