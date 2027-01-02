//! Pure 2D rendering, brush, pen, transform, effect, geometry, font, and text-shaping contracts.

pub use ferroui_graphics_contracts::color::{Color, Colors, HslColor, HsvColor};

/// The 256×256 tileable noise PNG asset used by acrylic material rendering.
pub const NOISE_ASSET_PNG: &[u8] = include_bytes!("assets/noise_asset_256x256_png.png");

pub mod effects;
pub mod fonts;
pub mod imaging;
pub mod immutable;
pub mod liquid_glass_material;
pub mod text_formatting;
pub mod transformation;

pub use liquid_glass_material::{LiquidGlassMaterial, LiquidGlassRole, LiquidGlassShape};

mod acrylic_background_source;
mod acrylic_effect;
mod alignment_x;
mod alignment_y;
mod backdrop_effect_cache;
mod background_sizing;
mod baseline_alignment;
mod baseline_pixel_alignment;
mod box_shadow;
mod box_shadows;
mod brush_extensions;
mod brush_mapping_mode;
mod brushes;
mod character_hit;
mod color_matrix;
#[doc(hidden)]
pub mod composite_font_family_key;
mod convolve_matrix;
mod drop_shadow_recipe;
mod edge_mode;
mod fill_rule;
mod flow_direction;
mod font_fallback;
#[doc(hidden)]
pub mod font_fallback_mapping;
mod font_family;
mod font_feature;
#[doc(hidden)]
pub mod font_manager;
#[cfg(test)]
mod font_manager_tests;
mod font_manager_options;
mod font_metrics;
mod font_simulations;
#[doc(hidden)]
pub mod font_source_identifier;
mod font_stretch;
mod font_style;
mod font_typography;
mod font_variation_axis;
mod font_variation_settings;
mod font_weight;
mod geometry_builder;
mod geometry_combine_mode;
mod geometry_path_data;
mod glyph_bounds;
mod glyph_drawing_options;
mod glyph_drawing_type;
mod glyph_metrics;
#[doc(hidden)]
pub mod glyph_run;
mod glyph_run_metrics;
mod glyph_typeface;
#[doc(hidden)]
pub mod glyph_typeface_optical_size;
#[cfg(test)]
pub(crate) mod glyph_typeface_tests;
mod gradient_spread_method;
mod i_affects_render;
mod i_brush;
mod i_conic_gradient_brush;
mod i_dash_style;
mod i_experimental_acrylic_material;
mod i_font_memory;
mod i_gradient_brush;
mod i_gradient_stop;
mod i_image_brush;
mod i_immutable_brush;
#[doc(hidden)]
pub mod i_immutable_glyph_run_reference;
mod i_linear_gradient_brush;
mod i_mutable_brush;
mod i_mutable_experimental_acrylic_material;
mod i_mutable_transform;
mod i_pen;
mod i_platform_typeface;
mod i_platform_typeface_simulator;
mod i_radial_gradient_brush;
mod i_scene_brush;
mod i_solid_color_brush;
mod i_text_shaper_typeface;
mod i_tile_brush;
mod i_transform;
mod immediate_drawing_context;
mod immutable_experimental_acrylic_material;
mod intersection_result;
mod known_color_brushes;
mod known_colors;
mod material_extensions;
mod media_extensions;
mod normalized_variation_position;
mod path_commands;
mod path_markup_parser;
mod pen_line_cap;
mod pen_line_join;
#[doc(hidden)]
pub mod precise_elliptic_arc_helper;
mod render_options;
mod shared_brush;
mod stream_geometry_context;
mod stretch;
mod stretch_direction;
#[doc(hidden)]
pub mod string_splitter;
mod sweep_direction;
#[cfg(test)]
mod synthetic_font_variable_tests;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
mod text_alignment;
mod text_decoration_location;
mod text_decoration_unit;
mod text_hinting_mode;
mod text_hit_test_result;
mod text_line_bounds;
mod text_options;
mod text_rendering_mode;
mod text_wrapping;
mod tile_mode;
mod transform_extensions;
mod typeface;
mod unicode_range;

pub use acrylic_background_source::AcrylicBackgroundSource;
pub use acrylic_effect::{
    luminosity_color, tint_opacity_modifier, AcrylicBrushBackgroundSource, ACRYLIC_BLUR_AMOUNT,
    ACRYLIC_FALLBACK_CROSS_FADE, ACRYLIC_NOISE_OPACITY,
};
pub use alignment_x::AlignmentX;
pub use alignment_y::AlignmentY;
pub use backdrop_effect_cache::{BackdropEffectBoundsSource, BackdropEffectCache};
pub use background_sizing::BackgroundSizing;
pub use baseline_alignment::BaselineAlignment;
pub use baseline_pixel_alignment::BaselinePixelAlignment;
pub use box_shadow::BoxShadow;
pub use box_shadows::BoxShadows;
pub use brush_extensions::BrushExtensions;
pub use brush_mapping_mode::BrushMappingMode;
pub use brushes::Brushes;
pub use character_hit::CharacterHit;
pub use color_matrix::{ColorMatrix, ColorMatrixAlphaMode, LUMINANCE_WEIGHTS};
pub use convolve_matrix::ConvolveMatrix;
pub use drop_shadow_recipe::{DropShadowRecipe, IThemeShadowElement, IThemeShadowVariant, ThemeShadowTheme};
pub use edge_mode::EdgeMode;
pub use effects::{
    CustomEffect, CustomEffectRegistrationError, CustomEffectRegistry, EffectExtensions, EffectImage, EffectParameterValue,
    IBlurEffect, IDirectionDropShadowEffect, IDropShadowEffect, IEffect, IImmutableEffect, IMutableEffect,
    ImmutableBlurEffect, ImmutableCustomEffect, ImmutableDropShadowDirectionEffect, ImmutableDropShadowEffect,
    ImmutableLuminanceToAlphaEffect,
};
pub use fill_rule::FillRule;
pub use flow_direction::FlowDirection;
pub use font_fallback::FontFallback;
pub use font_fallback_mapping::FontFallbackMapping;
pub use font_family::FontFamily;
pub use font_feature::FontFeature;
pub use font_manager::FontManager;
pub use font_manager_options::FontManagerOptions;
pub use font_metrics::FontMetrics;
pub use font_simulations::FontSimulations;
pub use font_stretch::FontStretch;
pub use font_style::FontStyle;
pub use font_typography::{
    FontCapitals, FontEastAsianLanguage, FontEastAsianWidths, FontFraction, FontNumeralAlignment, FontNumeralStyle,
    FontVariants,
};
pub use font_variation_axis::{FontVariationAxis, FontVariationDesign, FontVariationInstance};
pub use font_variation_settings::{FontVariation, FontVariationSettings};
pub use font_weight::FontWeight;
pub use geometry_builder::{GeometryBuilder, RoundedRectKeypoints};
pub use geometry_combine_mode::GeometryCombineMode;
pub use geometry_path_data::{GeometryPath, GeometryPathData, GeometryPathSegment};
pub(crate) use glyph_bounds::GlyphBounds;
pub use glyph_drawing_options::GlyphDrawingOptions;
pub use glyph_drawing_type::GlyphDrawingType;
pub use glyph_metrics::GlyphMetrics;
pub use glyph_run::{GlyphInfoList, GlyphInfosRef, GlyphRun};
pub use glyph_run_metrics::GlyphRunMetrics;
pub use glyph_typeface::GlyphTypeface;
pub use gradient_spread_method::GradientSpreadMethod;
pub use i_affects_render::IAffectsRender;
pub use i_brush::IBrush;
pub use i_conic_gradient_brush::IConicGradientBrush;
pub use i_dash_style::IDashStyle;
pub use i_experimental_acrylic_material::IExperimentalAcrylicMaterial;
pub use i_font_memory::IFontMemory;
pub use i_gradient_brush::IGradientBrush;
pub use i_gradient_stop::IGradientStop;
pub use i_image_brush::{IImageBrush, IImageBrushSource};
pub use i_immutable_brush::IImmutableBrush;
pub use i_immutable_glyph_run_reference::IImmutableGlyphRunReference;
#[doc(hidden)]
pub use i_immutable_glyph_run_reference::release_platform_impl;
pub use i_linear_gradient_brush::ILinearGradientBrush;
pub use i_mutable_brush::IMutableBrush;
pub use i_mutable_experimental_acrylic_material::IMutableExperimentalAcrylicMaterial;
pub use i_mutable_transform::IMutableTransform;
pub use i_pen::IPen;
pub use i_platform_typeface::IPlatformTypeface;
pub use i_platform_typeface_simulator::{
    register_typeface_simulator, typeface_simulator, IPlatformTypefaceSimulator, TypefaceSimulatorOf,
};
pub use i_radial_gradient_brush::IRadialGradientBrush;
pub use i_scene_brush::{ISceneBrush, ISceneBrushContent, ImmutableSceneBrush};
pub use i_solid_color_brush::{IImmutableSolidColorBrush, ISolidColorBrush};
pub use i_text_shaper_typeface::ITextShaperTypeface;
pub use i_tile_brush::ITileBrush;
pub use i_transform::ITransform;
#[doc(hidden)]
pub use immediate_drawing_context::DrawingContextImplRef;
pub use immediate_drawing_context::{ImmediateDrawingContext, ImmediatePushedState};
pub use immutable_experimental_acrylic_material::ImmutableExperimentalAcrylicMaterial;
pub use intersection_result::IntersectionResult;
pub use known_colors::{KnownColor, KnownColors};
pub use material_extensions::MaterialExtensions;
pub use media_extensions::MediaExtensions;
#[allow(unused_imports)]
#[doc(hidden)]
pub use normalized_variation_position::{
    NormalizedVariationCoordinate, NormalizedVariationPosition, NormalizedVariationPositionError,
};
pub use path_commands::PathCommand;
pub use path_markup_parser::PathMarkupParser;
pub use pen_line_cap::PenLineCap;
pub use pen_line_join::PenLineJoin;
pub use render_options::{IRenderOptionsHost, RenderOptions};
pub use shared_brush::{shared_brush_of, shared_pen_of, SharedBrush, SharedPen};
pub use stream_geometry_context::StreamGeometryContext;
pub use stretch::Stretch;
pub use stretch_direction::StretchDirection;
pub use string_splitter::{split_respecting_brackets, StringSplitOptions};
pub use sweep_direction::SweepDirection;
pub use text_alignment::TextAlignment;
pub use text_decoration_location::TextDecorationLocation;
pub use text_decoration_unit::TextDecorationUnit;
pub use text_hinting_mode::TextHintingMode;
pub use text_hit_test_result::TextHitTestResult;
pub use text_line_bounds::TextLineBounds;
pub use text_options::{ITextOptionsHost, TextOptions};
pub use text_rendering_mode::TextRenderingMode;
pub use text_wrapping::TextWrapping;
pub use tile_mode::TileMode;
pub use transform_extensions::TransformExtensions;
pub use typeface::Typeface;
pub use unicode_range::{UnicodeRange, UnicodeRangeSegment};
