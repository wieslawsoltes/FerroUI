//! Pure Win2D / composition effect graph, prewarm, and custom effect graph hook contracts.

mod composition_effect_factory_error;
mod custom_effect_painting;
#[doc(hidden)]
pub mod effect_graph;
mod effect_prewarm;
mod graphics_effects;
pub mod wgsl_effect_graph;

pub use composition_effect_factory_error::{CompositionEffectFactoryError, CompositionEffectFactoryLoadStatus};
pub use custom_effect_painting::{
    pop_custom_effect_graph, push_custom_effect_graph, register_custom_effect_graph_painter,
};
pub use effect_graph::blur_amount_to_radius;
#[doc(hidden)]
pub use effect_graph::{
    EffectColor, EffectGraph, EffectMatrix, EffectMemberKind, EffectNode, EffectNodeKind, EffectPropertyValue,
    EffectScalar, PixelOp,
};
pub use effect_prewarm::{effect_prewarm_names, register_effect_prewarm};
#[doc(hidden)]
pub use effect_prewarm::{
    effect_prewarm_all_effects_since, effect_prewarm_effects_since, effect_prewarm_generation, effect_prewarm_since,
    register_custom_effect_prewarm, register_effect_graph_prewarm, register_idle_custom_effect_prewarm,
};
pub use graphics_effects::{
    AlphaMaskEffect, ArithmeticCompositeEffect, BlendEffect, BlendEffectMode, BorderEffect, CanvasComposite,
    CanvasEdgeBehavior, ColorMatrixEffect, ColorSourceEffect, CompositeEffect, CompositionEffectSourceParameter,
    ConvolveMatrixEffect, CrossFadeEffect, EffectBorderMode, EffectOptimization, GaussianBlurEffect, GraphicsEffect,
    GraphicsEffectSource, GrayscaleEffect, InvertEffect, LinearTransferEffect, LuminanceToAlphaEffect, OpacityEffect,
    SaturationEffect, SceneLightingEffect, SepiaEffect, ShadowEffect, TintEffect,
};
pub use wgsl_effect_graph::{
    compile_wgsl_effect_graph, lower_effect_graph_to_wgsl, lower_graphics_effect_to_wgsl,
    validate_wgsl_effect_graph, CompiledWgslEffectGraph, CompiledWgslPass, IDrawingContextImplWithEffectGraph,
    LiquidGlassPreset, MaterialEffectPreset, NamedUniformAlias, PipelineCacheKey, PlanarYuvVideoFilterPreset,
    ShaderTransitionPreset, UniformSlotBinding, WgslBlendMode, WgslCompositeOp, WgslEffectGraph,
    WgslEffectGraphBuilder, WgslEffectNode, WgslEffectNodeKind, WgslEffectValidationError, WgslGlassShapeKind,
    WgslPassInput, WgslPassInputBinding, WgslPixelFormat, WgslSamplerMode, WgslTransferFunction, WgslTransitionKind,
    WgslYuvColorSpace, WinUiAcrylicPreset, WinUiMicaPreset, MAX_DEPTH, MAX_NODES, WGSL_EFFECT_MAX_CONVOLVE_ELEMENTS,
    WGSL_EFFECT_MAX_DEPTH, WGSL_EFFECT_MAX_DUAL_KAWASE_ITERATIONS, WGSL_EFFECT_MAX_EXTRA_INPUTS, WGSL_EFFECT_MAX_NODES,
    WGSL_EFFECT_MAX_PASS_INPUTS,
};
