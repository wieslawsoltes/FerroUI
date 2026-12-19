//! Backend-neutral 2D rendering, text shaping, font management, and coalesced
//! [`UiPrimitiveBatch`] contracts.
//!
//! Depends on `ferroui-geometry`, `ferroui-graphics-contracts`, and `ferroui-base`
//! with zero `ferroui-controls` dependency.

pub use ferroui_geometry as geometry;
pub use ferroui_graphics_contracts as graphics;

pub use ferroui_base::platform::{
    IBitmapImpl, IDrawingContextImpl, IDrawingContextImplWithEffects, IDrawingContextImplWithFragments,
    IDrawingContextImplWithLayerEffects, IDrawingContextImplWithScene3D, IDrawingContextLayerImpl,
    IDrawingContextLayerWithRenderContextAffinityImpl, IDrawingContextWithAcrylicLikeSupport, IDrawingFragment,
    IFontFallbackMapper, IFontManagerImpl, IGeometryContext, IGeometryImpl, IGlyphRunImpl, IPlatformRenderInterface,
    IPlatformRenderInterfaceContext, IPlatformRenderInterfaceRegion, IReadableBitmapImpl, IRenderTarget,
    IRenderTargetBitmapImpl, IStreamGeometryBuilder, ITextShaperImpl, ITransformedGeometryImpl, IWriteableBitmapImpl,
    MemoryTrimLevel, PlatformRenderTargetState, RenderTargetDrawingContextProperties, RenderTargetError,
    RenderTargetProperties, RenderTargetSceneInfo, SharedBitmapImpl,
};

pub use ferroui_base::rendering::composition::drawing::{RenderOpArena, RenderOpArenaStats, RenderSlice};
pub use ferroui_base::rendering::composition::server::{
    compute_band_mask, BoundsOrderIndex, PrimitiveBatchAccumulator, SubtreeCacheKey, SubtreeSurfaceCache,
    SubtreeSurfaceCacheStats,
};
pub use ferroui_base::rendering::{
    replay_primitive_batches_default, rgba_f32_to_color, CustomDrawSlice, PaddedBool32, UiGlyphRunHeader,
    UiGlyphRunItem, UiPrimitiveBatch, UiQuad, UiShadow, UiSpriteHeader, UiSpriteItem, UI_PRIMITIVE_HAS_CLIP,
    UI_QUAD_HAS_BORDER, UI_QUAD_HAS_CLIP, UI_QUAD_HAS_FILL, UI_QUAD_IS_ROUNDED,
};
