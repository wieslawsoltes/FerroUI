//! Parallel pure-Rust ProGPU render backend powered directly by `ProGPU.Rust` (`progpu`) and
//! `wgpu 31`, running side-by-side with C++ `ferroui-progpu` with zero C/C++ FFI and full
//! multi-tier ray tracing support.

extern crate wgpu31 as wgpu;

pub use progpu;
pub use progpu::ray_tracing;

mod app;
mod bitmap;
mod color_glyph;
mod context;
mod device;
mod direct_ot_shaper;
mod drawing_context;
mod effects;
mod font;
mod font_manager;
mod geometry;
mod glyph_run;
mod gpu;
mod groups;
mod layer;
mod metal_libraries;
pub(crate) mod native_abi;
mod notes;
mod outline_log;
mod perf;
#[cfg(target_os = "macos")]
mod pipelined_layer;
mod platform;
mod region;
mod scene;
mod scene3d;
mod targets;
mod text_shaper;
mod typeface;

pub use app::{
    initialize, initialize_direct_ot_text_shaping, initialize_text_shaping,
    ProGpuRustApplicationExtensions,
};
pub use bitmap::ProGpuBitmap;
pub use context::ProGpuContext;
pub use device::{ExternalImage, ProGpuDevice, ProGpuDeviceError, ProGpuEngine, TargetFormat};
pub use direct_ot_shaper::{DirectOpenTypeTextShaper, DirectOtStats};
pub use drawing_context::ProGpuDrawingContext;
pub use font_manager::ProGpuFontManager;
pub use geometry::{
    path_data_of, PathBuilder, PathData, ProGpuGeometry, ProGpuStreamGeometryBuilder,
    ProGpuTransformedGeometry,
};
pub use glyph_run::{ProGpuGlyphRun, RunGlyph};
pub use layer::ProGpuLayer;
pub use metal_libraries::register_metal_libraries;
pub use platform::ProGpuPlatformRenderInterface;
pub use region::ProGpuRegion;
pub use scene::{SceneBuildError, SceneBuilder};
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
mod tests;
#[cfg(test)]
mod text_draw_tests;
#[cfg(test)]
mod text_tests;
