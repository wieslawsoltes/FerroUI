//! Core Skia raster, text, geometry, bitmap, and backend-neutral GPU abstractions (#2423).
//!
//! This crate carries zero GPU features on `skia-safe` and zero direct `skia-bindings`
//! dependency. GPU driver crates (`ferroui-skia-graphite`, `ferroui-skia-dawn`,
//! `ferroui-skia-ganesh`) depend on this crate and register [`gpu::ISkiaGpuFactory`]
//! implementations to attach GPU rendering to [`PlatformRenderInterface`].

pub mod gpu;
pub mod helpers;
pub mod skia_sharp_extensions;

mod combined_geometry_impl;
mod composition_effects;
mod context_canvas;
mod custom_shader_effects;
mod drawing_context_impl;
mod ellipse_geometry_impl;
mod font_manager_impl;
mod framebuffer_render_target;
mod geometry_group_impl;
mod geometry_impl;
mod glyph_bounds_cache;
mod glyph_caches;
mod glyph_ink;
mod glyph_run_impl;
mod held_clips;
mod i_drawable_bitmap_impl;
mod i_skia_api_lease_feature;
#[doc(hidden)]
pub mod image_memory;
mod immutable_bitmap;
#[doc(hidden)]
pub mod leased_gpu_bitmap;
mod line_geometry_impl;
mod locked_framebuffer;
mod merged_text;
#[cfg(ferro_memory_diagnostics)]
#[doc(hidden)]
pub mod memory_counters;
mod picture_render_target;
#[doc(hidden)]
pub mod pipeline_records;
mod platform_render_interface;
mod rectangle_geometry_impl;
mod render_target_bitmap_impl;
mod runtime_effects;
#[cfg(feature = "media3d")]
#[doc(hidden)]
pub mod scene3d;
mod simple_geometry_impl;
mod sk_cache_base;
mod sk_paint_cache;
mod sk_round_rect_cache;
mod sk_text_blob_builder_cache;
mod skia_backend_context;
mod skia_options;
mod skia_platform;
mod skia_region_impl;
mod skia_typeface;
mod stream_geometry_builder;
mod surface_render_target;
mod text_rendering_override;
mod text_rendering_settings;
mod transformed_geometry_impl;
mod two_level_cache;
mod writeable_bitmap_impl;

pub use combined_geometry_impl::CombinedGeometryImpl;
#[doc(hidden)]
pub use drawing_context_impl::{
    rounded_clip_counts, take_band_draw_rows, take_picture_recorder, RecordedLeases,
};
pub use drawing_context_impl::{CanvasSource, CreateInfo, DrawingContextImpl};
pub use ellipse_geometry_impl::EllipseGeometryImpl;
pub use font_manager_impl::FontManagerImpl;
#[cfg(feature = "language-binding")]
#[doc(hidden)]
pub use font_manager_impl::read_system_fonts;
pub use framebuffer_render_target::FramebufferRenderTarget;
pub use geometry_group_impl::GeometryGroupImpl;
pub use geometry_impl::{try_get_geometry_impl, GeometryImpl, GeometryImplBase};
pub use glyph_run_impl::GlyphRunImpl;
#[cfg(feature = "outline-text")]
pub use glyph_run_impl::{set_text_as_outlines, text_as_outlines};
pub use i_drawable_bitmap_impl::{is_bitmap_cpu_readable, try_get_drawable_bitmap, IDrawableBitmapImpl};
pub use i_skia_api_lease_feature::{ISkiaApiLease, ISkiaApiLeaseFeature, ISkiaPlatformGraphicsApiLease};
pub use immutable_bitmap::ImmutableBitmap;
pub use line_geometry_impl::LineGeometryImpl;
pub use locked_framebuffer::LockedFramebuffer;
pub use picture_render_target::PictureRenderTarget;
pub use pipeline_records::register_pipeline_record;
pub use platform_render_interface::PlatformRenderInterface;
/// Zero-locator alias for [`PlatformRenderInterface`].
pub type SkiaRenderInterface = PlatformRenderInterface;
pub use rectangle_geometry_impl::RectangleGeometryImpl;
pub use render_target_bitmap_impl::RenderTargetBitmapImpl;
#[cfg(feature = "media3d")]
pub use scene3d::{scene3d_counters, SkiaScene3DCounters};
pub use simple_geometry_impl::SimpleGeometryImpl;
pub use sk_cache_base::SkCacheBase;
pub use sk_paint_cache::SkPaintCache;
pub use sk_round_rect_cache::SkRoundRectCache;
pub use sk_text_blob_builder_cache::SkTextBlobBuilderCache;
pub use skia_backend_context::SkiaContext;
#[cfg(feature = "dawn-interop")]
pub use skia_options::ENV_SKIA_BACKEND;
pub use skia_options::{
    DEFAULT_FRAME_PIPELINING_BANDS, DEFAULT_MAX_GPU_RESOURCE_SIZE_BYTES, MAX_FRAME_PIPELINING_BANDS,
    SkiaFramePipelining, SkiaGpuBackendPreference, SkiaOptions,
};
pub use skia_platform::SkiaPlatform;
pub use skia_region_impl::SkiaRegionImpl;
pub use skia_typeface::{typeface_simulator_of, SkiaTypeface};
pub use stream_geometry_builder::StreamGeometryBuilder;
#[doc(hidden)]
pub use surface_render_target::move_pixels_by_copy;
pub use surface_render_target::{SurfaceRenderTarget, SurfaceRenderTargetCreateInfo};
pub use text_rendering_override::{
    set_text_rendering_override, startup_text_rendering_override, text_rendering_override,
    TextRenderingOverride, TEXT_OVERRIDE_ENV_PREFIX, TEXT_OVERRIDE_KEYS,
};
pub use text_rendering_settings::{TextRenderingSettings, TextRenderingSource, GREYSCALE_TEXT_SCALING};
pub use transformed_geometry_impl::TransformedGeometryImpl;
pub use two_level_cache::TwoLevelCache;
pub use writeable_bitmap_impl::WriteableBitmapImpl;

/// Internal hooks for GPU driver crates and cross-crate test suites.
#[doc(hidden)]
pub mod __internal {
    pub use crate::composition_effects::note_pixel_image;
    pub use crate::custom_shader_effects::failure_reports as custom_shader_failure_reports;
    pub use crate::glyph_caches::{keep_glyphs_by_thread, thread_draws_text, trim_glyphs_of_thread};
    pub use crate::gpu::skia_gpu_render_target::prewarm_animation_pipelines;
    pub use crate::runtime_effects::compilation_count as runtime_effect_compilation_count;
    pub use crate::skia_options::SkiaOptions;
    #[cfg(feature = "dawn-interop")]
    pub use crate::skia_options::ENV_SKIA_BACKEND;

    /// Current effective [`SkiaOptions`] on this thread or initialized on [`crate::SkiaPlatform`].
    pub fn current_skia_options() -> SkiaOptions {
        SkiaOptions::current()
    }
}

#[cfg(test)]
mod compositing_tests;
#[cfg(test)]
mod composition_effect_tests;
#[cfg(test)]
mod coverage_clip_tests;
#[cfg(test)]
mod layer_effect_tests;
#[cfg(test)]
mod native_lease_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod text_rendering_tests;
#[cfg(test)]
mod text_tests;
#[cfg(test)]
mod unit_tests;
