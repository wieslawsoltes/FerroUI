//! Backend-neutral 2D rendering, brush/pen/effect/geometry contracts, OpenType
//! font tables, text shaper, 3D scene snapshots, and coalesced [`UiPrimitiveBatch`]
//! contracts.
//!
//! Depends only on `ferroui-system`, `ferroui-geometry`, `ferroui-platform-core`,
//! and `ferroui-graphics-contracts`, with zero dependency on `ferroui-base` or
//! `ferroui-controls`.

pub use ferroui_geometry as geometry;
pub use ferroui_graphics_contracts as graphics;
pub use ferroui_platform_core as platform_core;

pub use ferroui_geometry::{
    CornerRadius, Matrix, PixelPoint, PixelRect, PixelSize, PixelVector, Point, Rect, RelativePoint, RelativeRect,
    RelativeScalar, RelativeUnit, RenderTargetCorruptedError, RenderTargetNotReadyError, RoundedRect, Size, Thickness,
    Vector, Vector3D,
};
pub use ferroui_platform_core::{
    diagnostics, ferro_locator, logging, refusal, threading, utilities, FerroLocator, IFerroDependencyResolver,
    LocatorExtensions, RegistrationHelper, ServiceHandle,
};
pub use ferroui_platform_core::{count_activity, perf_count, perf_count_virtual, refuse, start_time, unless_refused};
#[doc(hidden)]
pub use ferroui_graphics_contracts::pixels_stay;
pub use ferroui_system::ferro_thread_local;

/// Reactive disposable handles re-exported from `ferroui-system` and `ferroui-platform-core`.
pub mod reactive {
    pub use ferroui_platform_core::disposable::{Disposable, SerialDisposable};
    pub use ferroui_system::{IDisposable, Subscription};
}

#[doc(hidden)]
pub mod markup_shims;
pub mod media;
pub mod numerics;
pub mod pixel_region;
pub mod platform;
pub mod rendering;
#[cfg(feature = "shader-effects")]
pub mod shader_effects;
mod styled_value;

pub use pixel_region::{
    PixelRegion, PixelRegionBand, PixelRegionBands, PixelRegionLtrbRects, PixelRegionOp, PixelRegionRects,
};
pub use media::{LiquidGlassMaterial, LiquidGlassRole, LiquidGlassShape};
pub use platform::{
    matrix_to_spatial_affine, IBitmapImpl, IDrawingContextImpl, IDrawingContextImplWithEffectGraph,
    IDrawingContextImplWithEffects, IDrawingContextImplWithFragments, IDrawingContextImplWithLayerEffects,
    IDrawingContextImplWithScene3D, IDrawingContextLayerImpl, IDrawingContextLayerWithRenderContextAffinityImpl,
    IDrawingContextWithAcrylicLikeSupport, IDrawingFragment, IFontFallbackMapper, IFontManagerImpl, IGeometryContext,
    IGeometryImpl, IGlyphRunImpl, IHitTestGeometry, IPlatformRenderInterface, IPlatformRenderInterfaceContext,
    IPlatformRenderInterfaceRegion, IReadableBitmapImpl, IRenderTarget, IRenderTargetBitmapImpl, ISpatialHitTestTarget,
    IStreamGeometryBuilder, ITextShaperImpl, ITransformedGeometryImpl, IWriteableBitmapImpl, MemoryTrimLevel,
    PlatformPixelRegion, PlatformRenderTargetState, RenderTargetDrawingContextProperties, RenderTargetError,
    RenderTargetProperties, RenderTargetSceneInfo, SharedBitmapImpl, SpatialEntityKind, SpatialEntityRecord,
    SpatialGroupInstanceRecord, SpatialHitMatch, SpatialIndexStats, SpatialMarqueeMode, SpatialMarqueeShape,
    SpatialSegmentKind, SpatialSegmentRecord, SPATIAL_CATEGORY_MASK, SPATIAL_INVALID_INDEX,
};
pub use rendering::composition::effects::wgsl_effect_graph::{
    compile_wgsl_effect_graph, CompiledWgslEffectGraph, MaterialEffectPreset, WgslEffectGraph,
};
pub use rendering::composition::drawing::{RenderOpArena, RenderOpArenaStats, RenderSlice};
pub use rendering::composition::server::{
    compute_band_mask, BoundsOrderIndex, SubtreeCacheKey, SubtreeSurfaceCache, SubtreeSurfaceCacheStats,
};
pub use rendering::{
    replay_primitive_batches_default, rgba_f32_to_color, CustomDrawSlice, PaddedBool32, UiGlyphRunHeader,
    UiGlyphRunItem, UiPrimitiveBatch, UiQuad, UiShadow, UiSpriteHeader, UiSpriteItem, UI_PRIMITIVE_HAS_CLIP,
    UI_QUAD_HAS_BORDER, UI_QUAD_HAS_CLIP, UI_QUAD_HAS_FILL, UI_QUAD_IS_ROUNDED,
};
