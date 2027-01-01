use crate::media::imaging::{BitmapBlendingMode, BitmapInterpolationMode};
use crate::media::{
    AcrylicBackgroundSource, AlignmentX, AlignmentY, BackgroundSizing, BaselineAlignment, BaselinePixelAlignment,
    BoxShadow, BoxShadows, BrushMappingMode, EdgeMode, FillRule, FlowDirection, FontFamily, FontSimulations,
    FontStretch, FontStyle, FontVariationSettings, FontWeight, GeometryCombineMode, GlyphDrawingType,
    GradientSpreadMethod, IntersectionResult, PenLineCap, PenLineJoin, Stretch, StretchDirection, SweepDirection,
    TextAlignment, TextDecorationLocation, TextDecorationUnit, TextHintingMode, TextRenderingMode, TextWrapping,
    TileMode,
};
use crate::media::text_formatting::TextTabStops;
use crate::numerics::Quaternion;
use ferroui_system::{__styled_enum, styled_value};

// SAFETY: a clone copies numbers and adds one to the count of what is shared. Two are compared by their numbers and texts, or by what they share.
styled_value!(unsafe stated_with_comparison FontFamily, FontWeight);
styled_value!(unsafe shared_stated_with_comparison BoxShadow, BoxShadows, Quaternion);
styled_value!(shared FontVariationSettings, TextTabStops);

styled_value!(flags FontSimulations);

__styled_enum!(AcrylicBackgroundSource { None, Digger });
__styled_enum!(AlignmentX { Left, Center, Right });
__styled_enum!(AlignmentY { Top, Center, Bottom });
__styled_enum!(BackgroundSizing { InnerBorderEdge, OuterBorderEdge, CenterBorder });
__styled_enum!(BaselineAlignment {
    Top, Center, Bottom, Baseline, TextTop, TextBottom, Subscript, Superscript,
});
__styled_enum!(BaselinePixelAlignment { Unspecified, Aligned, Unaligned });
__styled_enum!(BrushMappingMode { Absolute, RelativeToBoundingBox });
__styled_enum!(EdgeMode { Unspecified, Antialias, Aliased });
__styled_enum!(FillRule { EvenOdd, NonZero });
__styled_enum!(FlowDirection { LeftToRight, RightToLeft });
__styled_enum!(FontStretch {
    Normal, UltraCondensed, ExtraCondensed, Condensed, SemiCondensed, SemiExpanded, Expanded, ExtraExpanded,
    UltraExpanded,
});
__styled_enum!(FontStyle { Normal, Italic, Oblique });
__styled_enum!(GeometryCombineMode { Union, Intersect, Xor, Exclude });
__styled_enum!(GlyphDrawingType { Outline, ColorLayers, Svg, Bitmap });
__styled_enum!(GradientSpreadMethod { Pad, Reflect, Repeat });
__styled_enum!(IntersectionResult { NotCalculated, Empty, FullyInside, FullyContains, Intersects });
__styled_enum!(PenLineCap { Flat, Round, Square });
__styled_enum!(PenLineJoin { Bevel, Miter, Round });
__styled_enum!(Stretch { None, Fill, Uniform, UniformToFill });
__styled_enum!(StretchDirection { UpOnly, DownOnly, Both });
__styled_enum!(SweepDirection { CounterClockwise, Clockwise });
__styled_enum!(TextAlignment { Left, Center, Right, Start, End, DetectFromContent, Justify });
__styled_enum!(TextDecorationLocation { Underline, Overline, Strikethrough, Baseline });
__styled_enum!(TextDecorationUnit { FontRecommended, FontRenderingEmSize, Pixel });
__styled_enum!(TextHintingMode { Unspecified, None, Light, Strong });
__styled_enum!(TextRenderingMode { Unspecified, SubpixelAntialias, Antialias, Alias });
__styled_enum!(TextWrapping { NoWrap, Wrap, WrapWithOverflow });
__styled_enum!(TileMode { None, FlipX, FlipY, FlipXY, Tile });
__styled_enum!(BitmapBlendingMode {
    Unspecified, SourceOver, Source, Destination, DestinationOver, SourceIn, DestinationIn, SourceOut,
    DestinationOut, SourceAtop, DestinationAtop, Xor, Plus, Screen, Overlay, Darken, Lighten, ColorDodge,
    ColorBurn, HardLight, SoftLight, Difference, Exclusion, Multiply, Hue, Saturation, Color, Luminosity,
});
__styled_enum!(BitmapInterpolationMode { Unspecified, None, LowQuality, MediumQuality, HighQuality });

use crate::media::{
    FontCapitals, FontEastAsianLanguage, FontEastAsianWidths, FontFraction, FontNumeralAlignment, FontNumeralStyle,
    FontVariants,
};
use crate::media::text_formatting::{TabAlignment, TabLeader};

__styled_enum!(FontEastAsianLanguage {
    Normal, HojoKanji, Jis04, Jis78, Jis83, Jis90, NlcKanji, Simplified, Traditional, TraditionalNames,
});
__styled_enum!(FontEastAsianWidths { Normal, Full, Half, Proportional, Quarter, Third });
__styled_enum!(FontCapitals { Normal, AllSmallCaps, SmallCaps, AllPetiteCaps, PetiteCaps, Unicase, Titling });
__styled_enum!(FontFraction { Normal, Stacked, Slashed });
__styled_enum!(FontNumeralStyle { Normal, Lining, OldStyle });
__styled_enum!(FontNumeralAlignment { Normal, Proportional, Tabular });
__styled_enum!(FontVariants { Normal, Superscript, Subscript, Ordinal, Inferior, Ruby });
__styled_enum!(TabAlignment { Left, Center, Right, Decimal, Bar });
__styled_enum!(TabLeader { Spaces, Dots, Dashes, Lines, ThickLines, Equals });

use crate::media::{
    AcrylicBrushBackgroundSource, BackdropEffectBoundsSource, BackdropEffectCache, TextLineBounds,
};
use crate::rendering::RendererDebugOverlays;

styled_value!(flags RendererDebugOverlays);

__styled_enum!(AcrylicBrushBackgroundSource { HostBackdrop, Backdrop });
__styled_enum!(BackdropEffectBoundsSource { Layout, Subtree });
__styled_enum!(BackdropEffectCache { Default, Retained, Volatile });
__styled_enum!(TextLineBounds { Full, TrimToCapHeight, TrimToBaseline, Tight });

use crate::media::transformation::OperationType;
__styled_enum!(OperationType { Translate, Rotate, Scale, Skew, Matrix, Identity });
