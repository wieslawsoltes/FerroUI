//! Hidden `__markup_*` inherent shims for types owned by `ferroui-rendering-contracts`
//! whose `MarkupTyped` metadata is declared in `ferroui-base`.

#![allow(non_snake_case)]

use crate::media::{
    BoxShadow, BoxShadows, Brushes, Color, FontFamily, FontFeature, FontSimulations,
    FontVariationSettings, FontWeight, IImmutableSolidColorBrush,
};
use crate::utilities::FormatError;
use std::rc::Rc;

impl FontSimulations {
    #[doc(hidden)]
    #[allow(clippy::all)]
    pub fn __markup_flags(value: i64) -> Self {
        Self::from_bits_retain(value as u8)
    }
}

impl crate::rendering::RendererDebugOverlays {
    #[doc(hidden)]
    #[allow(clippy::all)]
    pub fn __markup_flags(value: i64) -> Self {
        Self::from_bits_retain(value as i32)
    }
}

impl FontWeight {
    #[doc(hidden)]
    pub fn __markup_parse(text: String) -> Result<Self, <Self as std::str::FromStr>::Err> {
        text.as_str().parse::<FontWeight>()
    }
    #[doc(hidden)]
    pub fn __markup_new_0() -> Self {
        FontWeight::default()
    }
    #[doc(hidden)]
    pub fn __markup_field_Thin() -> Self { FontWeight::Thin }
    #[doc(hidden)]
    pub fn __markup_field_ExtraLight() -> Self { FontWeight::ExtraLight }
    #[doc(hidden)]
    pub fn __markup_field_UltraLight() -> Self { FontWeight::UltraLight }
    #[doc(hidden)]
    pub fn __markup_field_Light() -> Self { FontWeight::Light }
    #[doc(hidden)]
    pub fn __markup_field_SemiLight() -> Self { FontWeight::SemiLight }
    #[doc(hidden)]
    pub fn __markup_field_Normal() -> Self { FontWeight::Normal }
    #[doc(hidden)]
    pub fn __markup_field_Regular() -> Self { FontWeight::Regular }
    #[doc(hidden)]
    pub fn __markup_field_Medium() -> Self { FontWeight::Medium }
    #[doc(hidden)]
    pub fn __markup_field_DemiBold() -> Self { FontWeight::DemiBold }
    #[doc(hidden)]
    pub fn __markup_field_SemiBold() -> Self { FontWeight::SemiBold }
    #[doc(hidden)]
    pub fn __markup_field_Bold() -> Self { FontWeight::Bold }
    #[doc(hidden)]
    pub fn __markup_field_ExtraBold() -> Self { FontWeight::ExtraBold }
    #[doc(hidden)]
    pub fn __markup_field_UltraBold() -> Self { FontWeight::UltraBold }
    #[doc(hidden)]
    pub fn __markup_field_Black() -> Self { FontWeight::Black }
    #[doc(hidden)]
    pub fn __markup_field_Heavy() -> Self { FontWeight::Heavy }
    #[doc(hidden)]
    pub fn __markup_field_Solid() -> Self { FontWeight::Solid }
    #[doc(hidden)]
    pub fn __markup_field_ExtraBlack() -> Self { FontWeight::ExtraBlack }
    #[doc(hidden)]
    pub fn __markup_field_UltraBlack() -> Self { FontWeight::UltraBlack }
}

impl FontFamily {
    #[doc(hidden)]
    pub fn __markup_parse(text: String) -> Result<Self, FormatError> {
        FontFamily::parse(text.as_str())
    }
    #[doc(hidden)]
    pub fn __markup_new_0(name: String) -> Self {
        FontFamily::new(&name)
    }
    #[doc(hidden)]
    pub fn __markup_new_1(base_uri: Option<url::Url>, name: String) -> Self {
        FontFamily::with_base_uri(base_uri.as_ref(), &name)
    }
    #[doc(hidden)]
    pub fn __markup_static_get_Default() -> Self {
        FontFamily::default_family()
    }
    #[doc(hidden)]
    pub fn __markup_get_Name(this: &Self) -> String {
        this.name().to_string()
    }
}

impl FontFeature {
    #[doc(hidden)]
    pub fn __markup_parse(text: String) -> Result<Self, FormatError> {
        Ok(FontFeature::parse(text.as_str()))
    }
}

impl FontVariationSettings {
    #[doc(hidden)]
    pub fn __markup_parse(text: String) -> Result<Self, FormatError> {
        FontVariationSettings::parse(text.as_str())
    }
}

impl BoxShadow {
    #[doc(hidden)]
    pub fn __markup_parse(text: String) -> Result<Self, FormatError> {
        BoxShadow::parse(text.as_str())
    }
    #[doc(hidden)]
    pub fn __markup_new_0() -> Self {
        BoxShadow::default()
    }
    #[doc(hidden)]
    pub fn __markup_get_OffsetX(this: &Self) -> f64 { this.offset_x }
    #[doc(hidden)]
    pub fn __markup_get_OffsetY(this: &Self) -> f64 { this.offset_y }
    #[doc(hidden)]
    pub fn __markup_get_Blur(this: &Self) -> f64 { this.blur }
    #[doc(hidden)]
    pub fn __markup_get_Spread(this: &Self) -> f64 { this.spread }
    #[doc(hidden)]
    pub fn __markup_get_Color(this: &Self) -> Color { this.color }
    #[doc(hidden)]
    pub fn __markup_get_IsInset(this: &Self) -> bool { this.is_inset }
}

impl BoxShadows {
    #[doc(hidden)]
    pub fn __markup_parse(text: String) -> Result<Self, FormatError> {
        BoxShadows::parse(text.as_str())
    }
    #[doc(hidden)]
    pub fn __markup_new_0() -> Self {
        BoxShadows::default()
    }
    #[doc(hidden)]
    pub fn __markup_new_1(shadow: BoxShadow) -> Self {
        BoxShadows::new(shadow)
    }
}

impl crate::media::immutable::ImmutableSolidColorBrush {
    #[doc(hidden)]
    pub fn __markup_new_0(color: u32) -> Rc<Self> {
        Rc::new(Self::from_uint32(color))
    }
    #[doc(hidden)]
    pub fn __markup_new_1(color: Color) -> Rc<Self> {
        Rc::new(Self::new(color))
    }
    #[doc(hidden)]
    pub fn __markup_new_2(color: Color, opacity: f64) -> Rc<Self> {
        Rc::new(Self::with_opacity(color, opacity))
    }
}

impl crate::media::FontManager {
    #[doc(hidden)]
    pub fn __markup_get_DefaultFontFamily(font_manager: &Rc<Self>) -> FontFamily {
        font_manager.default_font_family().clone()
    }
    #[doc(hidden)]
    pub fn __markup_get_SystemFonts(font_manager: &Rc<Self>) -> Rc<dyn crate::media::fonts::IFontCollection> {
        font_manager.system_fonts()
    }
    #[doc(hidden)]
    pub fn __markup_static_get_Current() -> Rc<Self> {
        Self::current()
    }
}

static BRUSH_PARSER: std::sync::OnceLock<fn(&str) -> Result<Rc<dyn crate::media::IBrush>, FormatError>> =
    std::sync::OnceLock::new();
static TRANSFORM_PARSER: std::sync::OnceLock<fn(&str) -> Result<Rc<dyn crate::media::ITransform>, FormatError>> =
    std::sync::OnceLock::new();
static EFFECT_PARSER: std::sync::OnceLock<fn(&str) -> Result<Rc<dyn crate::media::effects::IEffect>, FormatError>> =
    std::sync::OnceLock::new();

#[doc(hidden)]
pub fn register_brush_parser(brush: fn(&str) -> Result<Rc<dyn crate::media::IBrush>, FormatError>) {
    let _ = BRUSH_PARSER.set(brush);
}

#[doc(hidden)]
pub fn register_transform_parser(transform: fn(&str) -> Result<Rc<dyn crate::media::ITransform>, FormatError>) {
    let _ = TRANSFORM_PARSER.set(transform);
}

#[doc(hidden)]
pub fn register_effect_parser(effect: fn(&str) -> Result<Rc<dyn crate::media::effects::IEffect>, FormatError>) {
    let _ = EFFECT_PARSER.set(effect);
}

#[doc(hidden)]
pub fn register_markup_parsers(
    brush: fn(&str) -> Result<Rc<dyn crate::media::IBrush>, FormatError>,
    transform: fn(&str) -> Result<Rc<dyn crate::media::ITransform>, FormatError>,
    effect: fn(&str) -> Result<Rc<dyn crate::media::effects::IEffect>, FormatError>,
) {
    register_brush_parser(brush);
    register_transform_parser(transform);
    register_effect_parser(effect);
}

impl dyn crate::media::IBrush {
    #[doc(hidden)]
    pub fn __markup_parse(text: String) -> Result<Rc<dyn crate::media::IBrush>, FormatError> {
        match BRUSH_PARSER.get() {
            Some(parse) => parse(text.as_str()),
            None => Err(FormatError::new("IBrush parser not registered")),
        }
    }
    #[doc(hidden)]
    pub fn __markup_get_Opacity(brush: &Rc<dyn crate::media::IBrush>) -> f64 {
        brush.opacity()
    }
    #[doc(hidden)]
    pub fn __markup_get_Transform(brush: &Rc<dyn crate::media::IBrush>) -> Option<Rc<dyn crate::media::ITransform>> {
        brush.transform()
    }
    #[doc(hidden)]
    pub fn __markup_get_TransformOrigin(brush: &Rc<dyn crate::media::IBrush>) -> crate::RelativePoint {
        brush.transform_origin()
    }
}

impl dyn crate::media::ISolidColorBrush {
    #[doc(hidden)]
    pub fn __markup_get_Color(brush: &Rc<dyn crate::media::ISolidColorBrush>) -> Color {
        brush.color()
    }
}

impl dyn crate::media::fonts::IFontCollection {
    #[doc(hidden)]
    pub fn __markup_get_Key(fonts: &Rc<dyn crate::media::fonts::IFontCollection>) -> url::Url {
        fonts.key()
    }
    #[doc(hidden)]
    pub fn __markup_get_Count(fonts: &Rc<dyn crate::media::fonts::IFontCollection>) -> i32 {
        fonts.count() as i32
    }
}

impl dyn crate::media::ITransform {
    #[doc(hidden)]
    pub fn __markup_parse(text: String) -> Result<Rc<dyn crate::media::ITransform>, FormatError> {
        if let Some(parse) = TRANSFORM_PARSER.get() {
            return parse(text.as_str());
        }
        crate::media::transformation::TransformOperations::parse(text.as_str())
            .map(|operations| -> Rc<dyn crate::media::ITransform> { operations })
    }
}

#[allow(non_snake_case)]
impl crate::media::transformation::TransformOperations {
    #[doc(hidden)]
    pub fn __markup_parse(text: String) -> Result<Rc<Self>, FormatError> {
        Self::parse(text.as_str())
    }
    #[doc(hidden)]
    pub fn __markup_get_IsIdentity(operations: &Rc<Self>) -> bool {
        operations.is_identity()
    }
    #[doc(hidden)]
    pub fn __markup_get_Value(operations: &Rc<Self>) -> crate::Matrix {
        operations.value()
    }
    #[doc(hidden)]
    pub fn __markup_static_get_Identity() -> Rc<Self> {
        Self::identity()
    }
}

impl dyn crate::media::effects::IEffect {
    #[doc(hidden)]
    pub fn __markup_parse(text: String) -> Result<Rc<dyn crate::media::effects::IEffect>, FormatError> {
        match EFFECT_PARSER.get() {
            Some(parse) => parse(text.as_str()),
            None => Err(FormatError::new("IEffect parser not registered")),
        }
    }
}

#[allow(non_snake_case)]
impl Brushes {
    #[doc(hidden)]
    pub fn __markup_static_get_AliceBlue() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::alice_blue() }
    #[doc(hidden)]
    pub fn __markup_static_get_AntiqueWhite() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::antique_white() }
    #[doc(hidden)]
    pub fn __markup_static_get_Aqua() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::aqua() }
    #[doc(hidden)]
    pub fn __markup_static_get_Aquamarine() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::aquamarine() }
    #[doc(hidden)]
    pub fn __markup_static_get_Azure() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::azure() }
    #[doc(hidden)]
    pub fn __markup_static_get_Beige() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::beige() }
    #[doc(hidden)]
    pub fn __markup_static_get_Bisque() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::bisque() }
    #[doc(hidden)]
    pub fn __markup_static_get_Black() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::black() }
    #[doc(hidden)]
    pub fn __markup_static_get_BlanchedAlmond() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::blanched_almond() }
    #[doc(hidden)]
    pub fn __markup_static_get_Blue() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::blue() }
    #[doc(hidden)]
    pub fn __markup_static_get_BlueViolet() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::blue_violet() }
    #[doc(hidden)]
    pub fn __markup_static_get_Brown() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::brown() }
    #[doc(hidden)]
    pub fn __markup_static_get_BurlyWood() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::burly_wood() }
    #[doc(hidden)]
    pub fn __markup_static_get_CadetBlue() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::cadet_blue() }
    #[doc(hidden)]
    pub fn __markup_static_get_Chartreuse() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::chartreuse() }
    #[doc(hidden)]
    pub fn __markup_static_get_Chocolate() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::chocolate() }
    #[doc(hidden)]
    pub fn __markup_static_get_Coral() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::coral() }
    #[doc(hidden)]
    pub fn __markup_static_get_CornflowerBlue() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::cornflower_blue() }
    #[doc(hidden)]
    pub fn __markup_static_get_Cornsilk() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::cornsilk() }
    #[doc(hidden)]
    pub fn __markup_static_get_Crimson() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::crimson() }
    #[doc(hidden)]
    pub fn __markup_static_get_Cyan() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::cyan() }
    #[doc(hidden)]
    pub fn __markup_static_get_DarkBlue() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::dark_blue() }
    #[doc(hidden)]
    pub fn __markup_static_get_DarkCyan() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::dark_cyan() }
    #[doc(hidden)]
    pub fn __markup_static_get_DarkGoldenrod() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::dark_goldenrod() }
    #[doc(hidden)]
    pub fn __markup_static_get_DarkGray() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::dark_gray() }
    #[doc(hidden)]
    pub fn __markup_static_get_DarkGreen() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::dark_green() }
    #[doc(hidden)]
    pub fn __markup_static_get_DarkKhaki() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::dark_khaki() }
    #[doc(hidden)]
    pub fn __markup_static_get_DarkMagenta() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::dark_magenta() }
    #[doc(hidden)]
    pub fn __markup_static_get_DarkOliveGreen() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::dark_olive_green() }
    #[doc(hidden)]
    pub fn __markup_static_get_DarkOrange() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::dark_orange() }
    #[doc(hidden)]
    pub fn __markup_static_get_DarkOrchid() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::dark_orchid() }
    #[doc(hidden)]
    pub fn __markup_static_get_DarkRed() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::dark_red() }
    #[doc(hidden)]
    pub fn __markup_static_get_DarkSalmon() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::dark_salmon() }
    #[doc(hidden)]
    pub fn __markup_static_get_DarkSeaGreen() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::dark_sea_green() }
    #[doc(hidden)]
    pub fn __markup_static_get_DarkSlateBlue() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::dark_slate_blue() }
    #[doc(hidden)]
    pub fn __markup_static_get_DarkSlateGray() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::dark_slate_gray() }
    #[doc(hidden)]
    pub fn __markup_static_get_DarkTurquoise() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::dark_turquoise() }
    #[doc(hidden)]
    pub fn __markup_static_get_DarkViolet() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::dark_violet() }
    #[doc(hidden)]
    pub fn __markup_static_get_DeepPink() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::deep_pink() }
    #[doc(hidden)]
    pub fn __markup_static_get_DeepSkyBlue() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::deep_sky_blue() }
    #[doc(hidden)]
    pub fn __markup_static_get_DimGray() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::dim_gray() }
    #[doc(hidden)]
    pub fn __markup_static_get_DodgerBlue() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::dodger_blue() }
    #[doc(hidden)]
    pub fn __markup_static_get_Firebrick() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::firebrick() }
    #[doc(hidden)]
    pub fn __markup_static_get_FloralWhite() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::floral_white() }
    #[doc(hidden)]
    pub fn __markup_static_get_ForestGreen() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::forest_green() }
    #[doc(hidden)]
    pub fn __markup_static_get_Fuchsia() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::fuchsia() }
    #[doc(hidden)]
    pub fn __markup_static_get_Gainsboro() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::gainsboro() }
    #[doc(hidden)]
    pub fn __markup_static_get_GhostWhite() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::ghost_white() }
    #[doc(hidden)]
    pub fn __markup_static_get_Gold() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::gold() }
    #[doc(hidden)]
    pub fn __markup_static_get_Goldenrod() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::goldenrod() }
    #[doc(hidden)]
    pub fn __markup_static_get_Gray() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::gray() }
    #[doc(hidden)]
    pub fn __markup_static_get_Green() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::green() }
    #[doc(hidden)]
    pub fn __markup_static_get_GreenYellow() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::green_yellow() }
    #[doc(hidden)]
    pub fn __markup_static_get_Honeydew() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::honeydew() }
    #[doc(hidden)]
    pub fn __markup_static_get_HotPink() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::hot_pink() }
    #[doc(hidden)]
    pub fn __markup_static_get_IndianRed() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::indian_red() }
    #[doc(hidden)]
    pub fn __markup_static_get_Indigo() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::indigo() }
    #[doc(hidden)]
    pub fn __markup_static_get_Ivory() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::ivory() }
    #[doc(hidden)]
    pub fn __markup_static_get_Khaki() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::khaki() }
    #[doc(hidden)]
    pub fn __markup_static_get_Lavender() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::lavender() }
    #[doc(hidden)]
    pub fn __markup_static_get_LavenderBlush() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::lavender_blush() }
    #[doc(hidden)]
    pub fn __markup_static_get_LawnGreen() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::lawn_green() }
    #[doc(hidden)]
    pub fn __markup_static_get_LemonChiffon() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::lemon_chiffon() }
    #[doc(hidden)]
    pub fn __markup_static_get_LightBlue() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::light_blue() }
    #[doc(hidden)]
    pub fn __markup_static_get_LightCoral() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::light_coral() }
    #[doc(hidden)]
    pub fn __markup_static_get_LightCyan() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::light_cyan() }
    #[doc(hidden)]
    pub fn __markup_static_get_LightGoldenrodYellow() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::light_goldenrod_yellow() }
    #[doc(hidden)]
    pub fn __markup_static_get_LightGray() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::light_gray() }
    #[doc(hidden)]
    pub fn __markup_static_get_LightGreen() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::light_green() }
    #[doc(hidden)]
    pub fn __markup_static_get_LightPink() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::light_pink() }
    #[doc(hidden)]
    pub fn __markup_static_get_LightSalmon() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::light_salmon() }
    #[doc(hidden)]
    pub fn __markup_static_get_LightSeaGreen() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::light_sea_green() }
    #[doc(hidden)]
    pub fn __markup_static_get_LightSkyBlue() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::light_sky_blue() }
    #[doc(hidden)]
    pub fn __markup_static_get_LightSlateGray() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::light_slate_gray() }
    #[doc(hidden)]
    pub fn __markup_static_get_LightSteelBlue() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::light_steel_blue() }
    #[doc(hidden)]
    pub fn __markup_static_get_LightYellow() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::light_yellow() }
    #[doc(hidden)]
    pub fn __markup_static_get_Lime() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::lime() }
    #[doc(hidden)]
    pub fn __markup_static_get_LimeGreen() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::lime_green() }
    #[doc(hidden)]
    pub fn __markup_static_get_Linen() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::linen() }
    #[doc(hidden)]
    pub fn __markup_static_get_Magenta() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::magenta() }
    #[doc(hidden)]
    pub fn __markup_static_get_Maroon() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::maroon() }
    #[doc(hidden)]
    pub fn __markup_static_get_MediumAquamarine() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::medium_aquamarine() }
    #[doc(hidden)]
    pub fn __markup_static_get_MediumBlue() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::medium_blue() }
    #[doc(hidden)]
    pub fn __markup_static_get_MediumOrchid() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::medium_orchid() }
    #[doc(hidden)]
    pub fn __markup_static_get_MediumPurple() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::medium_purple() }
    #[doc(hidden)]
    pub fn __markup_static_get_MediumSeaGreen() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::medium_sea_green() }
    #[doc(hidden)]
    pub fn __markup_static_get_MediumSlateBlue() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::medium_slate_blue() }
    #[doc(hidden)]
    pub fn __markup_static_get_MediumSpringGreen() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::medium_spring_green() }
    #[doc(hidden)]
    pub fn __markup_static_get_MediumTurquoise() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::medium_turquoise() }
    #[doc(hidden)]
    pub fn __markup_static_get_MediumVioletRed() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::medium_violet_red() }
    #[doc(hidden)]
    pub fn __markup_static_get_MidnightBlue() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::midnight_blue() }
    #[doc(hidden)]
    pub fn __markup_static_get_MintCream() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::mint_cream() }
    #[doc(hidden)]
    pub fn __markup_static_get_MistyRose() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::misty_rose() }
    #[doc(hidden)]
    pub fn __markup_static_get_Moccasin() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::moccasin() }
    #[doc(hidden)]
    pub fn __markup_static_get_NavajoWhite() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::navajo_white() }
    #[doc(hidden)]
    pub fn __markup_static_get_Navy() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::navy() }
    #[doc(hidden)]
    pub fn __markup_static_get_OldLace() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::old_lace() }
    #[doc(hidden)]
    pub fn __markup_static_get_Olive() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::olive() }
    #[doc(hidden)]
    pub fn __markup_static_get_OliveDrab() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::olive_drab() }
    #[doc(hidden)]
    pub fn __markup_static_get_Orange() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::orange() }
    #[doc(hidden)]
    pub fn __markup_static_get_OrangeRed() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::orange_red() }
    #[doc(hidden)]
    pub fn __markup_static_get_Orchid() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::orchid() }
    #[doc(hidden)]
    pub fn __markup_static_get_PaleGoldenrod() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::pale_goldenrod() }
    #[doc(hidden)]
    pub fn __markup_static_get_PaleGreen() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::pale_green() }
    #[doc(hidden)]
    pub fn __markup_static_get_PaleTurquoise() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::pale_turquoise() }
    #[doc(hidden)]
    pub fn __markup_static_get_PaleVioletRed() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::pale_violet_red() }
    #[doc(hidden)]
    pub fn __markup_static_get_PapayaWhip() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::papaya_whip() }
    #[doc(hidden)]
    pub fn __markup_static_get_PeachPuff() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::peach_puff() }
    #[doc(hidden)]
    pub fn __markup_static_get_Peru() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::peru() }
    #[doc(hidden)]
    pub fn __markup_static_get_Pink() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::pink() }
    #[doc(hidden)]
    pub fn __markup_static_get_Plum() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::plum() }
    #[doc(hidden)]
    pub fn __markup_static_get_PowderBlue() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::powder_blue() }
    #[doc(hidden)]
    pub fn __markup_static_get_Purple() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::purple() }
    #[doc(hidden)]
    pub fn __markup_static_get_Red() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::red() }
    #[doc(hidden)]
    pub fn __markup_static_get_RosyBrown() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::rosy_brown() }
    #[doc(hidden)]
    pub fn __markup_static_get_RoyalBlue() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::royal_blue() }
    #[doc(hidden)]
    pub fn __markup_static_get_SaddleBrown() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::saddle_brown() }
    #[doc(hidden)]
    pub fn __markup_static_get_Salmon() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::salmon() }
    #[doc(hidden)]
    pub fn __markup_static_get_SandyBrown() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::sandy_brown() }
    #[doc(hidden)]
    pub fn __markup_static_get_SeaGreen() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::sea_green() }
    #[doc(hidden)]
    pub fn __markup_static_get_SeaShell() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::sea_shell() }
    #[doc(hidden)]
    pub fn __markup_static_get_Sienna() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::sienna() }
    #[doc(hidden)]
    pub fn __markup_static_get_Silver() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::silver() }
    #[doc(hidden)]
    pub fn __markup_static_get_SkyBlue() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::sky_blue() }
    #[doc(hidden)]
    pub fn __markup_static_get_SlateBlue() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::slate_blue() }
    #[doc(hidden)]
    pub fn __markup_static_get_SlateGray() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::slate_gray() }
    #[doc(hidden)]
    pub fn __markup_static_get_Snow() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::snow() }
    #[doc(hidden)]
    pub fn __markup_static_get_SpringGreen() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::spring_green() }
    #[doc(hidden)]
    pub fn __markup_static_get_SteelBlue() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::steel_blue() }
    #[doc(hidden)]
    pub fn __markup_static_get_Tan() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::tan() }
    #[doc(hidden)]
    pub fn __markup_static_get_Teal() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::teal() }
    #[doc(hidden)]
    pub fn __markup_static_get_Thistle() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::thistle() }
    #[doc(hidden)]
    pub fn __markup_static_get_Tomato() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::tomato() }
    #[doc(hidden)]
    pub fn __markup_static_get_Transparent() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::transparent() }
    #[doc(hidden)]
    pub fn __markup_static_get_Turquoise() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::turquoise() }
    #[doc(hidden)]
    pub fn __markup_static_get_Violet() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::violet() }
    #[doc(hidden)]
    pub fn __markup_static_get_Wheat() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::wheat() }
    #[doc(hidden)]
    pub fn __markup_static_get_White() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::white() }
    #[doc(hidden)]
    pub fn __markup_static_get_WhiteSmoke() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::white_smoke() }
    #[doc(hidden)]
    pub fn __markup_static_get_Yellow() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::yellow() }
    #[doc(hidden)]
    pub fn __markup_static_get_YellowGreen() -> Rc<dyn IImmutableSolidColorBrush> { Brushes::yellow_green() }
}

impl crate::media::text_formatting::TextTabStops {
    #[doc(hidden)]
    pub fn __markup_new_0() -> Self {
        Self::default()
    }
    #[doc(hidden)]
    pub fn __markup_parse(text: String) -> Result<Self, crate::media::text_formatting::TextTabError> {
        Self::parse(text.as_str())
    }
}
