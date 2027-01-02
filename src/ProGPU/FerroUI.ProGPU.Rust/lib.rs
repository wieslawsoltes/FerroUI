//! Parallel pure-Rust ProGPU render backend powered directly by `ProGPU.Rust` (`progpu`) and
//! `wgpu 31`, running side-by-side with C++ `ferroui-progpu` with zero C/C++ FFI and full
//! multi-tier ray tracing support.

extern crate wgpu31 as wgpu;

pub use progpu;
pub use progpu::ray_tracing;

mod aat_morx;
mod app;
mod bitmap;
mod cache_budget;
mod color_glyph;
mod context;
mod device;
mod direct_ot_shaper;
mod drawing_context;
mod dxbc_cache;
mod dxbc_libraries;
pub mod effect_graph;
mod effects;
pub mod external_objects;
mod font;
mod font_manager;
mod gaming;
mod geometry;
mod glyph_run;
mod gpu;
mod groups;
mod image_memory;
mod layer;
mod metal_libraries;
pub(crate) mod native_abi;
mod notes;
mod outline_log;
mod perf;
#[cfg(not(target_os = "emscripten"))]
mod pipelined_layer;
mod platform;
mod region;
mod scene;
mod scene3d;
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
pub use effect_graph::{
    ExecutablePassInput, ExecutablePassPlan, ProGpuRustEffectGraphCompiler,
    ProGpuRustEffectGraphError, ProGpuRustExecutablePlan, ProGpuRustMaterialExecutor,
    ProGpuRustPassInputs, DEFAULT_RUST_EFFECT_GRAPH_CACHE_CAPACITY, MAX_CHILD_IMAGE_VIEWS,
};
pub use external_objects::{
    ProGpuRustExternalObjectsFeature, ProGpuRustImportedImage, ProGpuRustImportedSemaphore,
    ProGpuRustSameDeviceTexture, ProGpuRustSameDeviceTextureHandle, ProGpuRustSharedFrameBitmap,
    MAX_EXTERNAL_FRAME_SIDE,
};
pub use font_manager::{typeface_simulator_of, ProGpuFontManager};
pub use gaming::{
    AcoShaderAudit, ColorVisionMode, ColorVisionOptions, CookedShaderFormat, FrameAllocStats,
    FsrUpscaleMode, HdrColorSpace, HdrCompositeMode, HdrOptions, MemoryBudgetOptions,
    ProfilerBackend, ProfilerMarkerEvent, RingSlice, SodbPsoEntry, UploadRingArena, UpscaleOptions,
    VideoColorMatrix, VideoPixelFormat, VideoSurfaceDescriptor, VideoTransferFunction,
    ASD_SODB_MAGIC, CLOSED_PSO_FAMILY_COUNT, COOKED_PACK_MAGIC, DX12_PIPELINE_LIB_MAGIC,
    RHI_DEFAULT_RING_BYTES_PER_FRAME, RHI_MAX_FRAMES_IN_FLIGHT,
};
pub use geometry::{
    path_data_of, PathBuilder, PathData, ProGpuGeometry, ProGpuStreamGeometryBuilder,
    ProGpuTransformedGeometry,
};
pub use glyph_run::{ProGpuGlyphRun, RunGlyph};
pub use layer::ProGpuLayer;
pub use dxbc_cache::{dxbc_cache_stats, DxbcCacheStats};
pub use dxbc_libraries::register_dxbc_libraries;
pub use metal_libraries::register_metal_libraries;
pub use platform::ProGpuPlatformRenderInterface;
/// Zero-locator alias for [`ProGpuPlatformRenderInterface`].
pub type ProGpuRustRenderInterface = ProGpuPlatformRenderInterface;
pub use region::ProGpuRegion;
pub use scene::{SceneBuildError, SceneBuilder};
pub use scene3d::{
    Scene3DHdrConfig, Scene3DHostDepthInterop, Scene3DOutputFormat, Scene3DVideoBrushBinding,
};
pub use spatial_index::ProGpuRustSpatialIndex;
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
