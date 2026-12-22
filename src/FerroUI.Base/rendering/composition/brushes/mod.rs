//! The composition brushes and their server-side counterparts.

mod composition_brush;
mod composition_effect_brush;
mod composition_gradient_winui;
mod composition_nine_grid_brush;
mod server_composition_brush;
mod server_composition_effect_brush;
mod server_composition_nine_grid_brush;
mod server_composition_surface_brush;
mod server_simple_content_brush;
mod server_simple_image_brush;
mod server_xaml_composition_brush;

#[cfg(feature = "language-binding")]
pub use composition_brush::GradientStopSource;
pub use composition_brush::{
    CompositionBrush, CompositionConicGradientBrush, CompositionGradientBrush, CompositionLinearGradientBrush,
    CompositionRadialGradientBrush, CompositionSolidColorBrush, CompositionSurfaceBrush,
};
pub use server_composition_brush::{
    ServerCompositionConicGradientBrush, ServerCompositionGradientBrush, ServerCompositionLinearGradientBrush,
    ServerCompositionRadialGradientBrush, ServerCompositionSolidColorBrush,
};

pub use server_composition_surface_brush::{
    paint_composition_brush, surface_brush_content_rect, ServerCompositionSurfaceBrush,
};

pub use composition_gradient_winui::IServerBrushWinUiTransform;
pub use composition_nine_grid_brush::{CompositionMaskBrush, CompositionNineGridBrush};
pub use server_composition_nine_grid_brush::{
    nine_grid_rects, NineGridEdges, ServerCompositionMaskBrush, ServerCompositionNineGridBrush, NINE_GRID_CENTER,
};

pub use composition_effect_brush::{CompositionBackdropBrush, CompositionEffectBrush, CompositionHostBackdropBrush};
pub use server_composition_effect_brush::{
    ServerCompositionBackdropBrush, ServerCompositionEffectBrush, ServerCompositionHostBackdropBrush,
};

pub use server_simple_content_brush::ServerCompositionSimpleContentBrush;
pub(crate) use server_composition_effect_brush::{
    arithmetic_pixels, blend_pixels, mask_invert_pixels, paint_custom_effect_for_prewarm, paint_effect_graph_for_prewarm,
    EffectGraphHost, EffectGraphPainter,
};
pub use server_simple_image_brush::ServerCompositionSimpleImageBrush;
pub use server_xaml_composition_brush::ServerXamlCompositionBrush;

#[cfg(test)]
mod composition_brush_tests;
