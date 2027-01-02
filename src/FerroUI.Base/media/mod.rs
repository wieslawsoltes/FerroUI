//! Colors, brushes, geometry, text and drawing.

pub use ferroui_graphics_contracts::color::{Color, Colors, HslColor, HsvColor, ScRgbColor};
pub mod fonts {
    pub use ferroui_rendering_contracts::media::fonts::IFontCollection;
    pub use ferroui_rendering_contracts::media::fonts::*;
}
pub mod immutable {
    pub use ferroui_rendering_contracts::media::immutable::ImmutableSolidColorBrush;
    pub use ferroui_rendering_contracts::media::immutable::*;
}

pub use ferroui_rendering_contracts::media::{
    composite_font_family_key, font_fallback_mapping, font_manager, font_source_identifier, glyph_run,
    glyph_typeface_optical_size, i_immutable_glyph_run_reference, precise_elliptic_arc_helper,
    string_splitter, AcrylicBackgroundSource, AlignmentX, AlignmentY, BackgroundSizing, BaselineAlignment,
    BaselinePixelAlignment, BoxShadow, BoxShadows, BrushExtensions, BrushMappingMode, Brushes, CharacterHit,
    ColorMatrix, ColorMatrixAlphaMode, ConvolveMatrix, EdgeMode, FillRule, FlowDirection, FontCapitals,
    FontEastAsianLanguage, FontEastAsianWidths, FontFallback, FontFallbackMapping, FontFamily, FontFeature,
    FontFraction, FontManager, FontManagerOptions, FontMetrics, FontNumeralAlignment, FontNumeralStyle,
    FontSimulations, FontStretch, FontStyle, FontVariants, FontVariation, FontVariationAxis, FontVariationDesign,
    FontVariationInstance, FontVariationSettings, FontWeight, GeometryBuilder, GeometryPath, GeometryPathData,
    GeometryPathSegment, GlyphDrawingOptions, GlyphDrawingType, GlyphInfoList, GlyphInfosRef, GlyphMetrics, GlyphRun,
    GlyphRunMetrics, GlyphTypeface, GradientSpreadMethod, IConicGradientBrush, IFontMemory, IGradientBrush,
    IImmutableBrush, IImmutableGlyphRunReference, IImmutableSolidColorBrush, ILinearGradientBrush, IMutableBrush,
    IMutableExperimentalAcrylicMaterial, IMutableTransform, IPlatformTypeface, IPlatformTypefaceSimulator,
    IRadialGradientBrush, ISolidColorBrush, ITextShaperTypeface, ImmutableExperimentalAcrylicMaterial,
    IntersectionResult, KnownColor, KnownColors, MaterialExtensions, MediaExtensions, NormalizedVariationCoordinate,
    NormalizedVariationPosition, NormalizedVariationPositionError, PathCommand, PenLineCap,
    PenLineJoin, RoundedRectKeypoints, SharedBrush, SharedPen, StreamGeometryContext, Stretch, StretchDirection,
    StringSplitOptions, SweepDirection, TextAlignment, TextDecorationLocation, TextDecorationUnit, TextHintingMode,
    TextHitTestResult, TextLineBounds, TextRenderingMode, TextWrapping, TileMode, TransformExtensions, Typeface,
    TypefaceSimulatorOf, UnicodeRange, UnicodeRangeSegment, LiquidGlassMaterial, LiquidGlassRole, LiquidGlassShape,
    LUMINANCE_WEIGHTS, register_typeface_simulator, shared_brush_of, shared_pen_of, split_respecting_brackets,
    typeface_simulator,
};
#[cfg(any(test, feature = "testing"))]
pub use ferroui_rendering_contracts::media::testing;

#[cfg(test)]
mod color_tests;
mod drawing_context;
#[cfg(test)]
mod drawing_context_tests;
mod platform_drawing_context;
mod media_context;
mod media_context_clock;
#[cfg(test)]
mod media_context_tests;

pub use drawing_context::{DrawingContext, IDrawingContextCore, PushedScope, PushedState};
pub use ferroui_rendering_contracts::media::{
    BackdropEffectBoundsSource, BackdropEffectCache, ImmediateDrawingContext, ImmediatePushedState,
};
pub use platform_drawing_context::PlatformDrawingContext;
pub use media_context::MediaContext;
pub use media_context_clock::MediaContextClock;

// --- brushes, pens, transforms and geometry ---

pub mod effects;
pub mod imaging;
pub mod transformation;

mod arc_segment;
mod bezier_segment;
mod brush;
mod conic_gradient_brush;
mod dash_style;
mod ellipse_geometry;
mod geometry;
mod geometry_collection;
mod geometry_group;
mod gradient_brush;
mod gradient_stop;
mod gradient_stops;
mod i_brush;
mod i_dash_style;
mod i_gradient_stop;
mod i_pen;
mod i_transform;
mod immutable_geometry;
mod line_geometry;
mod line_segment;
mod linear_gradient_brush;
mod matrix_transform;
mod media_collection;
mod path_figure;
mod path_geometry;
mod path_geometry_collections;
mod path_markup_parser;
mod path_segment;
mod pen;
mod platform_geometry;
mod points;
mod poly_bezier_segment;
mod poly_line_segment;
mod polyline_geometry;
mod quadratic_bezier_segment;
mod radial_gradient_brush;
mod rectangle_geometry;
pub(crate) mod ref_adapter;
mod render_options;
mod rotate_transform;
mod scale_transform;
mod skew_transform;
mod solid_color_brush;
mod stream_geometry;
mod theme_shadow;
#[cfg(test)]
mod theme_shadow_tests;
mod transform;
mod transform_group;
mod translate_transform;

pub use arc_segment::ArcSegment;
pub use bezier_segment::BezierSegment;
pub use brush::{Brush, BrushImpl, BrushImplExt, BrushVTable, ServerBrushFactory};
pub use conic_gradient_brush::ConicGradientBrush;
pub use dash_style::DashStyle;
pub use ellipse_geometry::EllipseGeometry;
pub use geometry::{Geometry, GeometryImpl, GeometryImplExt, GeometryVTable};
pub use geometry_collection::GeometryCollection;
pub use geometry_group::GeometryGroup;
pub use gradient_brush::{GradientBrush, GradientBrushImpl, GradientBrushImplExt, GradientBrushVTable};
pub use gradient_stop::GradientStop;
pub use gradient_stops::GradientStops;
pub(crate) use i_brush::MUTABLE_RESOURCE_HOOKS;
pub use i_brush::{BrushCompositionExt, CompositionResourceExt, IBrush, MediaObjectExt};
pub use i_dash_style::IDashStyle;
pub use i_gradient_stop::{GradientStopCompositionExt, IGradientStop};
pub use i_pen::IPen;
pub use i_transform::ITransform;
pub use immutable_geometry::ImmutableGeometry;
pub use line_geometry::LineGeometry;
pub use line_segment::LineSegment;
pub use linear_gradient_brush::LinearGradientBrush;
pub use matrix_transform::MatrixTransform;
pub use media_collection::{track_item_property_changed, MediaCollection, ResetBehavior};
pub use path_figure::PathFigure;
pub use path_geometry::PathGeometry;
pub use path_geometry_collections::{PathFigures, PathSegments};
pub use path_markup_parser::PathMarkupParser;
pub use path_segment::{PathSegment, PathSegmentImpl, PathSegmentImplExt, PathSegmentVTable};
pub use pen::{Pen, StrokeDashArray};
pub use platform_geometry::PlatformGeometry;
pub use points::Points;
pub use poly_bezier_segment::PolyBezierSegment;
pub use poly_line_segment::PolyLineSegment;
pub use polyline_geometry::PolylineGeometry;
pub use quadratic_bezier_segment::QuadraticBezierSegment;
pub use radial_gradient_brush::RadialGradientBrush;
pub use rectangle_geometry::RectangleGeometry;
pub use render_options::{IRenderOptionsHost, RenderOptions};
pub use rotate_transform::RotateTransform;
pub use scale_transform::ScaleTransform;
pub use skew_transform::SkewTransform;
pub use solid_color_brush::SolidColorBrush;
pub use stream_geometry::{StreamGeometry, StreamGeometryImpl, StreamGeometryImplExt, StreamGeometryVTable};
pub use theme_shadow::{
    DropShadowRecipe, IThemeShadowElement, IThemeShadowVariant, Shadow, ThemeShadow, ThemeShadowError,
    ThemeShadowTheme, UIElementWeakCollection,
};
pub use transform::{Transform, TransformImpl, TransformImplExt, TransformVTable};
pub use transform_group::{TransformGroup, Transforms};
pub use translate_transform::TranslateTransform;

pub use crate::combined_geometry::{CombinedGeometry, GeometryCombineMode};
pub use crate::rotate_3d_transform::Rotate3DTransform;

// --- imaging, tile brushes, effects, drawings, materials ---

mod acrylic_brush;
mod bitmap_cache;
mod cache_mode;
mod drawing;
mod drawing_brush;
mod drawing_collection;
mod drawing_group;
mod drawing_image;
mod experimental_acrylic_material;
mod geometry_drawing;
mod geometry_hit_test_result;
mod glyph_run_drawing;
mod i_affects_render;
mod i_experimental_acrylic_material;
mod i_glyph_drawing;
mod i_image;
mod i_image_brush;
mod i_scene_brush;
mod i_tile_brush;
mod image_brush;
mod image_drawing;
mod tile_brush;
pub(crate) mod used;
mod visual_brush;
mod xaml_composition_brush_base;
pub(crate) mod xaml_light;

pub use acrylic_brush::{
    acrylic_effect, acrylic_effect_with_source, luminosity_color, tint_opacity_modifier, AcrylicBrush,
    AcrylicBrushBackgroundSource, ACRYLIC_BLUR_AMOUNT, ACRYLIC_FALLBACK_CROSS_FADE, ACRYLIC_NOISE_OPACITY,
    ACRYLIC_PREWARM_EFFECTS,
};
pub use bitmap_cache::BitmapCache;
pub use cache_mode::{CacheMode, CacheModeImpl, CacheModeImplExt};
pub use drawing::{Drawing, DrawingImpl, DrawingImplExt, DrawingVTable};
pub use drawing_brush::DrawingBrush;
pub use drawing_collection::DrawingCollection;
pub use drawing_group::DrawingGroup;
pub use drawing_image::DrawingImage;
pub use effects::{
    BlurEffect, CustomEffect, CustomEffectClass, CustomEffectRegistrationError, CustomEffectRegistry,
    DropShadowDirectionEffect, DropShadowEffect, DropShadowEffectBase, Effect, EffectExtensions, EffectHostContext,
    EffectParameterValue, IBlurEffect, IDirectionDropShadowEffect, IDropShadowEffect, IEffect, IEffectInputHandler,
    IImmutableEffect, IMutableEffect, ImmutableBlurEffect, ImmutableCustomEffect, ImmutableDropShadowDirectionEffect,
    ImmutableDropShadowEffect, ImmutableLuminanceToAlphaEffect,
};
pub use experimental_acrylic_material::ExperimentalAcrylicMaterial;
pub use geometry_drawing::GeometryDrawing;
pub use geometry_hit_test_result::GeometryHitTestResult;
pub use glyph_run_drawing::GlyphRunDrawing;
pub use i_affects_render::{affects_render_source, can_value_affect_render, subscribe_invalidated, IAffectsRender};
pub(crate) use i_affects_render::{invalidation_list, invalidation_list_of_value};
pub use i_experimental_acrylic_material::IExperimentalAcrylicMaterial;
pub use i_glyph_drawing::IGlyphDrawing;
pub use i_image::{IImage, ImageLoadHandler, ImageLoadResult, ImageScaleVariant, ImageVariantContext};
pub use i_image_brush::{IImageBrush, IImageBrushSource};
pub use i_scene_brush::{ISceneBrush, ISceneBrushContent, ImmutableSceneBrush, SceneBrushExt};
pub use i_tile_brush::ITileBrush;
pub use image_brush::ImageBrush;
pub use image_drawing::ImageDrawing;
pub use ferroui_compositor::{MaterialPolicy, NOISE_ASSET_PNG};
pub use tile_brush::TileBrush;
pub use visual_brush::VisualBrush;
pub use xaml_composition_brush_base::{
    XamlCompositionBrushBase, XamlCompositionBrushBaseImpl, XamlCompositionBrushBaseImplExt,
    XamlCompositionBrushBaseVTable,
};
pub use xaml_light::{XamlLight, XamlLightImpl, XamlLightImplExt, XamlLightVTable};

// --- fonts and text ---

pub mod text_formatting;

mod font_feature_collection;
#[cfg(test)]
mod glyph_run_tests;
mod text_decoration;
mod text_decoration_collection;
mod text_decorations;
mod text_options;

pub use font_feature_collection::FontFeatureCollection;
pub use text_decoration::TextDecoration;
pub use text_decoration_collection::TextDecorationCollection;
pub use text_decorations::TextDecorations;
pub use text_options::{ITextOptionsHost, TextOptions};

mod text_collapsing_create_info;
mod text_leading_prefix_trimming;
mod text_none_trimming;
mod text_path_segment_ellipsis;
mod text_path_segment_trimming;
mod text_trailing_trimming;
pub(crate) mod text_trimming;

pub use text_collapsing_create_info::TextCollapsingCreateInfo;
pub use text_leading_prefix_trimming::TextLeadingPrefixTrimming;
pub(crate) use text_none_trimming::TextNoneTrimming;
pub use text_path_segment_ellipsis::TextPathSegmentEllipsis;
pub use text_path_segment_trimming::TextPathSegmentTrimming;
pub use text_trailing_trimming::TextTrailingTrimming;
pub use text_trimming::{text_trimming_named, TextTrimming, DEFAULT_ELLIPSIS_CHAR};

mod formatted_text;

pub use formatted_text::FormattedText;

pub(crate) use ferroui_rendering_contracts::media::release_platform_impl;

/// UI-layer geometry conversion helpers on [`GlyphRun`].
pub trait GlyphRunGeometryExt {
    /// Obtains a [`Geometry`] handle for the glyph run.
    fn build_geometry(&self) -> crate::Ref<Geometry>;

    /// Obtains a complete monochrome outline [`Geometry`] suitable for
    /// converting text to editable paths.
    fn try_build_geometry(&self) -> Option<crate::Ref<Geometry>>;
}

impl GlyphRunGeometryExt for GlyphRun {
    fn build_geometry(&self) -> crate::Ref<Geometry> {
        PlatformGeometry::new(self.build_geometry_impl()).upcast()
    }

    fn try_build_geometry(&self) -> Option<crate::Ref<Geometry>> {
        Some(PlatformGeometry::new(self.try_build_geometry_impl()?).upcast())
    }
}

/// Internal UI text-layout cache accessors attached to [`FontManager`].
pub(crate) trait FontManagerCacheExt {
    fn text_layouts(&self) -> &text_formatting::TextLayoutCache;
    fn prepared_paragraphs(&self) -> &text_formatting::PreparedParagraphs;
}

impl FontManagerCacheExt for FontManager {
    fn text_layouts(&self) -> &text_formatting::TextLayoutCache {
        self.get_or_init_text_layouts(text_formatting::TextLayoutCache::new)
    }

    fn prepared_paragraphs(&self) -> &text_formatting::PreparedParagraphs {
        self.get_or_init_prepared_paragraphs(text_formatting::PreparedParagraphs::default)
    }
}
