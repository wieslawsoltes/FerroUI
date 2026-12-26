//! The Skia rendering backend facade (#2423).
//!
//! Re-exports the modular Skia backend crates under the backwards-compatible `ferroui_skia`
//! surface:
//! - [`ferroui_skia_core`]: raster, text, geometry, bitmap, drawing context, and backend-neutral
//!   GPU interfaces (zero `skia-bindings` dependency, zero GPU features on `skia-safe`)
//! - `ferroui-skia-graphite`: Graphite context, pipelined layers, Metal and Vulkan drivers
//! - `ferroui-skia-dawn`: Graphite Dawn (WebGPU) native and browser driver
//! - `ferroui-skia-ganesh`: Ganesh context, OpenGL/GLES/WebGL2, Vulkan, and Apple Metal drivers
//!
//! Applications needing fine-grained dependency control (such as software-only raster builds,
//! Dawn-only builds, or Apple Ganesh builds without `RUSTFLAGS`) can depend directly on
//! `ferroui-skia-core` plus any combination of the GPU driver crates.

pub mod gpu;
#[cfg(feature = "metal")]
pub mod metal;

pub use ferroui_skia_core::helpers;
pub use ferroui_skia_core::skia_sharp_extensions;

mod graphite_metal_ownership;
mod platform_render_interface;
#[cfg(feature = "app-builder")]
mod skia_application_extensions;
mod skia_platform;
#[cfg(feature = "language-binding")]
#[doc(hidden)]
pub mod start_ahead;

pub use ferroui_skia_core::{
    is_bitmap_cpu_readable, try_get_drawable_bitmap, try_get_geometry_impl, typeface_simulator_of,
    CanvasSource,
    CombinedGeometryImpl, CreateInfo, DrawingContextImpl, EllipseGeometryImpl, FontManagerImpl,
    FramebufferRenderTarget, GeometryGroupImpl, GeometryImpl, GeometryImplBase, GlyphRunImpl,
    IDrawableBitmapImpl, ISkiaApiLease, ISkiaApiLeaseFeature, ISkiaPlatformGraphicsApiLease,
    ImmutableBitmap, LineGeometryImpl, LockedFramebuffer, PictureRenderTarget,
    RectangleGeometryImpl, RenderTargetBitmapImpl, SimpleGeometryImpl, SkCacheBase, SkPaintCache,
    SkRoundRectCache, SkTextBlobBuilderCache, SkiaContext, SkiaFramePipelining,
    SkiaGpuBackendPreference, SkiaOptions, SkiaRegionImpl, SkiaTypeface, StreamGeometryBuilder,
    SurfaceRenderTarget, SurfaceRenderTargetCreateInfo, TextRenderingOverride,
    TextRenderingSettings, TextRenderingSource, TransformedGeometryImpl, TwoLevelCache,
    WriteableBitmapImpl, DEFAULT_FRAME_PIPELINING_BANDS, DEFAULT_MAX_GPU_RESOURCE_SIZE_BYTES,
    GREYSCALE_TEXT_SCALING, MAX_FRAME_PIPELINING_BANDS, TEXT_OVERRIDE_ENV_PREFIX,
    TEXT_OVERRIDE_KEYS, register_pipeline_record, set_text_rendering_override,
    startup_text_rendering_override, text_rendering_override,
};
// What a `CanvasSource` that records is made with.
#[doc(hidden)]
pub use ferroui_skia_core::RecordedLeases;
#[cfg(feature = "dawn-interop")]
pub use ferroui_skia_core::ENV_SKIA_BACKEND;
#[cfg(feature = "outline-text")]
pub use ferroui_skia_core::{set_text_as_outlines, text_as_outlines};
#[cfg(feature = "media3d")]
pub use ferroui_skia_core::{scene3d_counters, SkiaScene3DCounters};

#[cfg(all(ferro_skia_has_graphite, feature = "app-builder"))]
pub use ferroui_skia_graphite::SkiaGraphiteApplicationExtensions;
#[cfg(all(ferro_skia_has_dawn, feature = "app-builder"))]
pub use ferroui_skia_dawn::SkiaDawnApplicationExtensions;
#[cfg(all(ferro_skia_has_ganesh, feature = "app-builder"))]
pub use ferroui_skia_ganesh::SkiaGaneshApplicationExtensions;

pub use graphite_metal_ownership::graphite_metal_ownership_fixed;
/// Adds precompiled Metal shader libraries to the process table (no-op when Graphite Metal is not
/// compiled into this build).
pub fn register_metal_libraries(table: &'static [u8]) {
    #[cfg(ferro_skia_has_graphite)]
    {
        ferroui_skia_graphite::register_metal_libraries(table);
    }
    #[cfg(not(ferro_skia_has_graphite))]
    {
        let _ = table;
    }
}
pub use platform_render_interface::PlatformRenderInterface;
/// Zero-locator alias for [`PlatformRenderInterface`].
pub type SkiaRenderInterface = PlatformRenderInterface;
#[cfg(feature = "app-builder")]
pub use skia_application_extensions::SkiaApplicationExtensions;
pub use skia_platform::SkiaPlatform;

/// Registers all GPU factories compiled into this facade crate once per process.
pub(crate) fn ensure_default_factories_registered() {
    static REGISTERED: std::sync::Once = std::sync::Once::new();
    REGISTERED.call_once(|| {
        #[cfg(ferro_skia_has_dawn)]
        ferroui_skia_dawn::register_factories();
        #[cfg(ferro_skia_has_graphite)]
        ferroui_skia_graphite::register_factories();
        #[cfg(ferro_skia_has_ganesh)]
        ferroui_skia_ganesh::register_factories();
    });
}

#[cfg(test)]
mod facade_tests {
    use super::*;
    use ferroui_base::platform::IPlatformRenderInterface;

    #[test]
    fn facade_platform_render_interface_auto_registers_factories() {
        let pri = PlatformRenderInterface::default();
        assert!(pri.supports_compositing_layers());
        assert!(pri.supports_individual_round_rects());
        assert!(pri.supports_regions());
        let ctx = pri.create_backend_context(None);
        ctx.dispose();
    }

    #[test]
    fn facade_reports_compiled_backend_availability() {
        #[cfg(ferro_skia_has_graphite)]
        assert!(SkiaPlatform::is_graphite_available());
        #[cfg(ferro_skia_has_ganesh)]
        assert!(SkiaPlatform::is_ganesh_available());
    }
}
