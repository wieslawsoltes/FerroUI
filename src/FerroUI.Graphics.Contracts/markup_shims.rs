//! Hidden inherent shims called by compiled XAML (`__markup_new_*`, `__markup_parse`,
//! `__markup_get_*`, `__markup_From*`) for `Color`, `HslColor`, and `HsvColor`.

#![allow(non_snake_case, clippy::all)]

use crate::color::{Color, HslColor, HsvColor};
use ferroui_geometry::FormatError;

impl Color {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_parse(text: String) -> Result<Self, FormatError> {
        Self::parse(text.as_str())
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_0() -> Self {
        Self::default()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_1(a0: u8, a1: u8, a2: u8, a3: u8) -> Self {
        Self::new(a0, a1, a2, a3)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_FromArgb_0(a0: u8, a1: u8, a2: u8, a3: u8) -> Self {
        Self::from_argb(a0, a1, a2, a3)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_FromRgb_1(a0: u8, a1: u8, a2: u8) -> Self {
        Self::from_rgb(a0, a1, a2)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_FromUInt32_2(a0: u32) -> Self {
        Self::from_uint32(a0)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_A(this: &Self) -> u8 {
        this.a
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_R(this: &Self) -> u8 {
        this.r
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_G(this: &Self) -> u8 {
        this.g
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_B(this: &Self) -> u8 {
        this.b
    }
}

impl HslColor {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_parse(text: String) -> Result<Self, FormatError> {
        Self::parse(text.as_str())
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_0() -> Self {
        Self::default()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_1(a0: f64, a1: f64, a2: f64, a3: f64) -> Self {
        Self::new(a0, a1, a2, a3)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_2(a0: Color) -> Self {
        Self::from_color(a0)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_FromAhsl_0(a0: f64, a1: f64, a2: f64, a3: f64) -> Self {
        Self::from_ahsl(a0, a1, a2, a3)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_FromHsl_1(a0: f64, a1: f64, a2: f64) -> Self {
        Self::from_hsl(a0, a1, a2)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_A(this: &Self) -> f64 {
        this.a
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_H(this: &Self) -> f64 {
        this.h
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_S(this: &Self) -> f64 {
        this.s
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_L(this: &Self) -> f64 {
        this.l
    }
}

impl HsvColor {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_parse(text: String) -> Result<Self, FormatError> {
        Self::parse(text.as_str())
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_0() -> Self {
        Self::default()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_1(a0: f64, a1: f64, a2: f64, a3: f64) -> Self {
        Self::new(a0, a1, a2, a3)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_2(a0: Color) -> Self {
        Self::from_color(a0)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_FromAhsv_0(a0: f64, a1: f64, a2: f64, a3: f64) -> Self {
        Self::from_ahsv(a0, a1, a2, a3)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_FromHsv_1(a0: f64, a1: f64, a2: f64) -> Self {
        Self::from_hsv(a0, a1, a2)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_A(this: &Self) -> f64 {
        this.a
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_H(this: &Self) -> f64 {
        this.h
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_S(this: &Self) -> f64 {
        this.s
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_V(this: &Self) -> f64 {
        this.v
    }
}

impl crate::color::Colors {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_AliceBlue() -> Color { Self::ALICE_BLUE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_AntiqueWhite() -> Color { Self::ANTIQUE_WHITE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Aqua() -> Color { Self::AQUA }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Aquamarine() -> Color { Self::AQUAMARINE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Azure() -> Color { Self::AZURE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Beige() -> Color { Self::BEIGE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Bisque() -> Color { Self::BISQUE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Black() -> Color { Self::BLACK }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_BlanchedAlmond() -> Color { Self::BLANCHED_ALMOND }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Blue() -> Color { Self::BLUE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_BlueViolet() -> Color { Self::BLUE_VIOLET }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Brown() -> Color { Self::BROWN }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_BurlyWood() -> Color { Self::BURLY_WOOD }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_CadetBlue() -> Color { Self::CADET_BLUE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Chartreuse() -> Color { Self::CHARTREUSE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Chocolate() -> Color { Self::CHOCOLATE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Coral() -> Color { Self::CORAL }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_CornflowerBlue() -> Color { Self::CORNFLOWER_BLUE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Cornsilk() -> Color { Self::CORNSILK }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Crimson() -> Color { Self::CRIMSON }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Cyan() -> Color { Self::CYAN }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_DarkBlue() -> Color { Self::DARK_BLUE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_DarkCyan() -> Color { Self::DARK_CYAN }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_DarkGoldenrod() -> Color { Self::DARK_GOLDENROD }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_DarkGray() -> Color { Self::DARK_GRAY }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_DarkGreen() -> Color { Self::DARK_GREEN }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_DarkKhaki() -> Color { Self::DARK_KHAKI }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_DarkMagenta() -> Color { Self::DARK_MAGENTA }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_DarkOliveGreen() -> Color { Self::DARK_OLIVE_GREEN }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_DarkOrange() -> Color { Self::DARK_ORANGE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_DarkOrchid() -> Color { Self::DARK_ORCHID }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_DarkRed() -> Color { Self::DARK_RED }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_DarkSalmon() -> Color { Self::DARK_SALMON }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_DarkSeaGreen() -> Color { Self::DARK_SEA_GREEN }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_DarkSlateBlue() -> Color { Self::DARK_SLATE_BLUE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_DarkSlateGray() -> Color { Self::DARK_SLATE_GRAY }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_DarkTurquoise() -> Color { Self::DARK_TURQUOISE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_DarkViolet() -> Color { Self::DARK_VIOLET }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_DeepPink() -> Color { Self::DEEP_PINK }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_DeepSkyBlue() -> Color { Self::DEEP_SKY_BLUE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_DimGray() -> Color { Self::DIM_GRAY }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_DodgerBlue() -> Color { Self::DODGER_BLUE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Firebrick() -> Color { Self::FIREBRICK }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_FloralWhite() -> Color { Self::FLORAL_WHITE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_ForestGreen() -> Color { Self::FOREST_GREEN }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Fuchsia() -> Color { Self::FUCHSIA }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Gainsboro() -> Color { Self::GAINSBORO }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_GhostWhite() -> Color { Self::GHOST_WHITE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Gold() -> Color { Self::GOLD }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Goldenrod() -> Color { Self::GOLDENROD }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Gray() -> Color { Self::GRAY }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Green() -> Color { Self::GREEN }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_GreenYellow() -> Color { Self::GREEN_YELLOW }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Honeydew() -> Color { Self::HONEYDEW }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_HotPink() -> Color { Self::HOT_PINK }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_IndianRed() -> Color { Self::INDIAN_RED }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Indigo() -> Color { Self::INDIGO }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Ivory() -> Color { Self::IVORY }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Khaki() -> Color { Self::KHAKI }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Lavender() -> Color { Self::LAVENDER }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_LavenderBlush() -> Color { Self::LAVENDER_BLUSH }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_LawnGreen() -> Color { Self::LAWN_GREEN }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_LemonChiffon() -> Color { Self::LEMON_CHIFFON }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_LightBlue() -> Color { Self::LIGHT_BLUE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_LightCoral() -> Color { Self::LIGHT_CORAL }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_LightCyan() -> Color { Self::LIGHT_CYAN }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_LightGoldenrodYellow() -> Color { Self::LIGHT_GOLDENROD_YELLOW }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_LightGray() -> Color { Self::LIGHT_GRAY }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_LightGreen() -> Color { Self::LIGHT_GREEN }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_LightPink() -> Color { Self::LIGHT_PINK }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_LightSalmon() -> Color { Self::LIGHT_SALMON }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_LightSeaGreen() -> Color { Self::LIGHT_SEA_GREEN }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_LightSkyBlue() -> Color { Self::LIGHT_SKY_BLUE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_LightSlateGray() -> Color { Self::LIGHT_SLATE_GRAY }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_LightSteelBlue() -> Color { Self::LIGHT_STEEL_BLUE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_LightYellow() -> Color { Self::LIGHT_YELLOW }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Lime() -> Color { Self::LIME }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_LimeGreen() -> Color { Self::LIME_GREEN }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Linen() -> Color { Self::LINEN }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Magenta() -> Color { Self::MAGENTA }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Maroon() -> Color { Self::MAROON }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_MediumAquamarine() -> Color { Self::MEDIUM_AQUAMARINE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_MediumBlue() -> Color { Self::MEDIUM_BLUE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_MediumOrchid() -> Color { Self::MEDIUM_ORCHID }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_MediumPurple() -> Color { Self::MEDIUM_PURPLE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_MediumSeaGreen() -> Color { Self::MEDIUM_SEA_GREEN }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_MediumSlateBlue() -> Color { Self::MEDIUM_SLATE_BLUE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_MediumSpringGreen() -> Color { Self::MEDIUM_SPRING_GREEN }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_MediumTurquoise() -> Color { Self::MEDIUM_TURQUOISE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_MediumVioletRed() -> Color { Self::MEDIUM_VIOLET_RED }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_MidnightBlue() -> Color { Self::MIDNIGHT_BLUE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_MintCream() -> Color { Self::MINT_CREAM }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_MistyRose() -> Color { Self::MISTY_ROSE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Moccasin() -> Color { Self::MOCCASIN }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_NavajoWhite() -> Color { Self::NAVAJO_WHITE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Navy() -> Color { Self::NAVY }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_OldLace() -> Color { Self::OLD_LACE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Olive() -> Color { Self::OLIVE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_OliveDrab() -> Color { Self::OLIVE_DRAB }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Orange() -> Color { Self::ORANGE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_OrangeRed() -> Color { Self::ORANGE_RED }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Orchid() -> Color { Self::ORCHID }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_PaleGoldenrod() -> Color { Self::PALE_GOLDENROD }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_PaleGreen() -> Color { Self::PALE_GREEN }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_PaleTurquoise() -> Color { Self::PALE_TURQUOISE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_PaleVioletRed() -> Color { Self::PALE_VIOLET_RED }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_PapayaWhip() -> Color { Self::PAPAYA_WHIP }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_PeachPuff() -> Color { Self::PEACH_PUFF }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Peru() -> Color { Self::PERU }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Pink() -> Color { Self::PINK }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Plum() -> Color { Self::PLUM }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_PowderBlue() -> Color { Self::POWDER_BLUE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Purple() -> Color { Self::PURPLE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Red() -> Color { Self::RED }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_RosyBrown() -> Color { Self::ROSY_BROWN }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_RoyalBlue() -> Color { Self::ROYAL_BLUE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_SaddleBrown() -> Color { Self::SADDLE_BROWN }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Salmon() -> Color { Self::SALMON }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_SandyBrown() -> Color { Self::SANDY_BROWN }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_SeaGreen() -> Color { Self::SEA_GREEN }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_SeaShell() -> Color { Self::SEA_SHELL }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Sienna() -> Color { Self::SIENNA }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Silver() -> Color { Self::SILVER }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_SkyBlue() -> Color { Self::SKY_BLUE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_SlateBlue() -> Color { Self::SLATE_BLUE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_SlateGray() -> Color { Self::SLATE_GRAY }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Snow() -> Color { Self::SNOW }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_SpringGreen() -> Color { Self::SPRING_GREEN }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_SteelBlue() -> Color { Self::STEEL_BLUE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Tan() -> Color { Self::TAN }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Teal() -> Color { Self::TEAL }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Thistle() -> Color { Self::THISTLE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Tomato() -> Color { Self::TOMATO }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Transparent() -> Color { Self::TRANSPARENT }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Turquoise() -> Color { Self::TURQUOISE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Violet() -> Color { Self::VIOLET }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Wheat() -> Color { Self::WHEAT }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_White() -> Color { Self::WHITE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_WhiteSmoke() -> Color { Self::WHITE_SMOKE }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Yellow() -> Color { Self::YELLOW }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_YellowGreen() -> Color { Self::YELLOW_GREEN }
}
