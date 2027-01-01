//! The effects of the WinUI composition API (phase 6, scoped): the effect
//! descriptions an effect factory is made from (the FerroUI form of the
//! Win2D effects WinUI takes), the factory, and the loaded graph its
//! brushes draw.
//!
//! The descriptions are the effects the drawing contexts of FerroUI can
//! express: a Gaussian blur (the blur effect of the drawing context), an
//! opacity, a cross-fade of two sources, composites in every mode but
//! `MaskInvert`, a colour fill, blends, colour matrices (saturation, tint,
//! invert, grayscale, sepia, linear transfer, luminance to alpha), an arithmetic composite with a
//! colour, an alpha mask, a border that tiles a surface, a matrix convolution and scene lighting
//! (winui-materials.md). A graph with another effect or mode loads with the
//! status `Other`, and its brushes draw nothing.

mod composition_effect_factory;
mod custom_effect_painting;

pub use composition_effect_factory::CompositionEffectFactory;
pub use custom_effect_painting::{
    custom_effect_graph_padding, pop_custom_effect_graph, push_custom_effect_graph,
    try_pop_custom_effect_graph, try_push_custom_effect_graph,
};
pub(crate) use custom_effect_painting::{
    install_custom_effect_graph_hooks, pop_custom_effect_graph_impl,
    push_custom_effect_graph_impl, try_pop_custom_effect_graph_with,
    try_push_custom_effect_graph_with,
};
pub use ferroui_rendering_contracts::rendering::composition::effects::{
    blur_amount_to_radius, effect_prewarm_names,
    AlphaMaskEffect, ArithmeticCompositeEffect, BlendEffect, BlendEffectMode, BorderEffect,
    CanvasComposite, CanvasEdgeBehavior, ColorMatrixEffect, ColorSourceEffect, CompositeEffect,
    CompositionEffectFactoryError, CompositionEffectFactoryLoadStatus, CompositionEffectSourceParameter,
    ConvolveMatrixEffect, CrossFadeEffect, EffectBorderMode, EffectOptimization, GaussianBlurEffect, GraphicsEffect,
    GraphicsEffectSource, GrayscaleEffect, InvertEffect, LinearTransferEffect, LuminanceToAlphaEffect, OpacityEffect,
    SaturationEffect, SceneLightingEffect, SepiaEffect, ShadowEffect, TintEffect,
};
#[doc(hidden)]
pub use ferroui_rendering_contracts::rendering::composition::effects::{
    effect_prewarm_all_effects_since, effect_prewarm_effects_since, effect_prewarm_generation,
    register_custom_effect_prewarm, register_idle_custom_effect_prewarm,
};
#[cfg(any(test, feature = "testing"))]
pub use ferroui_rendering_contracts::rendering::composition::effects::EffectGraph;
#[cfg(not(any(test, feature = "testing")))]
pub(crate) use ferroui_rendering_contracts::rendering::composition::effects::EffectGraph;
pub(crate) use ferroui_rendering_contracts::rendering::composition::effects::{
    effect_prewarm_since, EffectColor, EffectMatrix,
    EffectNode, EffectNodeKind, EffectPropertyValue, EffectScalar, PixelOp,
};

/// Registers a composition effect for GPU program prewarming and installs the compositor's
/// effect-graph prewarm painter lazily so applications that never prewarm effect graphs do not
/// link [`crate::brushes::ServerCompositionEffectBrush`].
pub fn register_effect_prewarm(
    name: &str,
    effect: impl Into<GraphicsEffect>,
    animatable_properties: &[&str],
) -> Result<(), CompositionEffectFactoryError> {
    install_effect_graph_prewarm_hook();
    ferroui_rendering_contracts::rendering::composition::effects::register_effect_prewarm(
        name,
        effect,
        animatable_properties,
    )
}

/// Ensures the compositor's effect-graph prewarm painter is installed for `ServerCompositionTarget::prewarm_effects`.
#[doc(hidden)]
pub fn install_effect_graph_prewarm_hook() {
    crate::server::install_effect_graph_prewarm_hook();
}
