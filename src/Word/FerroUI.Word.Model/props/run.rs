use super::common::*;
use crate::Str;
use ferroui_openxml::Element;
use std::sync::Arc;

named! {
    /// A font the theme names.
    pub enum ThemeFont {
        MajorEastAsia = "majorEastAsia",
        MajorBidi = "majorBidi",
        MajorAscii = "majorAscii",
        MajorHAnsi = "majorHAnsi",
        MinorEastAsia = "minorEastAsia",
        MinorBidi = "minorBidi",
        MinorAscii = "minorAscii",
        MinorHAnsi = "minorHAnsi",
    }
}

/// A font by its name or by its place in the theme.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum FontRef {
    Name(Str),
    Theme(ThemeFont),
}

named! {
    /// Which font characters take that several of them have.
    pub enum FontHint { Default = "default", EastAsia = "eastAsia", Complex = "cs", }
}

named! {
    pub enum UnderlineKind {
        None = "none",
        Single = "single",
        Words = "words",
        Double = "double",
        Thick = "thick",
        Dotted = "dotted",
        DottedHeavy = "dottedHeavy",
        Dash = "dash",
        DashedHeavy = "dashedHeavy",
        DashLong = "dashLong",
        DashLongHeavy = "dashLongHeavy",
        DotDash = "dotDash",
        DashDotHeavy = "dashDotHeavy",
        DotDotDash = "dotDotDash",
        DashDotDotHeavy = "dashDotDotHeavy",
        Wave = "wave",
        WavyHeavy = "wavyHeavy",
        WavyDouble = "wavyDouble",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Underline {
    pub kind: UnderlineKind,
    /// The colour of the text where it is absent.
    pub color: Option<Color>,
}

named! {
    pub enum Highlight {
        None = "none",
        Black = "black",
        Blue = "blue",
        Cyan = "cyan",
        Green = "green",
        Magenta = "magenta",
        Red = "red",
        Yellow = "yellow",
        White = "white",
        DarkBlue = "darkBlue",
        DarkCyan = "darkCyan",
        DarkGreen = "darkGreen",
        DarkMagenta = "darkMagenta",
        DarkRed = "darkRed",
        DarkYellow = "darkYellow",
        DarkGray = "darkGray",
        LightGray = "lightGray",
    }
}

impl Highlight {
    pub fn rgb(self) -> Option<[u8; 3]> {
        Some(match self {
            Self::None => return None,
            Self::Black => [0, 0, 0],
            Self::Blue => [0, 0, 255],
            Self::Cyan => [0, 255, 255],
            Self::Green => [0, 255, 0],
            Self::Magenta => [255, 0, 255],
            Self::Red => [255, 0, 0],
            Self::Yellow => [255, 255, 0],
            Self::White => [255, 255, 255],
            Self::DarkBlue => [0, 0, 128],
            Self::DarkCyan => [0, 128, 128],
            Self::DarkGreen => [0, 128, 0],
            Self::DarkMagenta => [128, 0, 128],
            Self::DarkRed => [128, 0, 0],
            Self::DarkYellow => [128, 128, 0],
            Self::DarkGray => [128, 128, 128],
            Self::LightGray => [192, 192, 192],
        })
    }
}

named! {
    pub enum VerticalPosition { Baseline = "baseline", Superscript = "superscript", Subscript = "subscript", }
}

named! {
    /// Dots and circles of East Asian text that stress characters.
    pub enum Emphasis { None = "none", Dot = "dot", Comma = "comma", Circle = "circle", UnderDot = "underDot", }
}

/// Text squeezed into a width; runs with one id share it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FitText {
    pub width: i32,
    pub id: i64,
}

/// Two lines in one, and horizontal text in vertical lines.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct EastAsianLayout {
    pub id: Option<i64>,
    pub combine: bool,
    pub combine_brackets: Option<Str>,
    pub vertical: bool,
    pub vertical_compress: bool,
}

named! {
    pub enum Ligatures {
        None = "none",
        Standard = "standard",
        Contextual = "contextual",
        Historical = "historical",
        Discretional = "discretional",
        StandardContextual = "standardContextual",
        StandardHistorical = "standardHistorical",
        ContextualHistorical = "contextualHistorical",
        StandardDiscretional = "standardDiscretional",
        ContextualDiscretional = "contextualDiscretional",
        HistoricalDiscretional = "historicalDiscretional",
        StandardContextualHistorical = "standardContextualHistorical",
        StandardContextualDiscretional = "standardContextualDiscretional",
        StandardHistoricalDiscretional = "standardHistoricalDiscretional",
        ContextualHistoricalDiscretional = "contextualHistoricalDiscretional",
        All = "all",
    }
}

named! {
    pub enum NumberForm { Default = "default", Lining = "lining", OldStyle = "oldStyle", }
}
named! {
    pub enum NumberSpacing { Default = "default", Proportional = "proportional", Tabular = "tabular", }
}

properties! {
    /// The properties of characters.
    pub struct RunProps {
        style: Str,
        font_ascii: FontRef,
        font_high_ansi: FontRef,
        font_east_asia: FontRef,
        font_complex: FontRef,
        font_hint: FontHint,
        bold: bool,
        bold_complex: bool,
        italic: bool,
        italic_complex: bool,
        caps: bool,
        small_caps: bool,
        strike: bool,
        double_strike: bool,
        outline: bool,
        shadow: bool,
        emboss: bool,
        imprint: bool,
        no_proof: bool,
        snap_to_grid: bool,
        vanish: bool,
        web_hidden: bool,
        color: Color,
        /// Twips between characters.
        spacing: i32,
        /// Percent of the width of the characters.
        scale: i32,
        /// The smallest size in half-points that is kerned; 0 for none.
        kern: i32,
        /// Half-points above the baseline.
        position: i32,
        /// Half-points.
        size: i32,
        size_complex: i32,
        highlight: Highlight,
        underline: Underline,
        /// A text animation, which nobody shows any more.
        effect: Str,
        border: Border,
        shading: Shading,
        fit_text: FitText,
        vertical: VerticalPosition,
        right_to_left: bool,
        complex: bool,
        emphasis: Emphasis,
        language: Str,
        language_east_asia: Str,
        language_complex: Str,
        east_asian_layout: EastAsianLayout,
        special_vanish: bool,
        math: bool,
        ligatures: Ligatures,
        number_form: NumberForm,
        number_spacing: NumberSpacing,
        /// The numbers of the stylistic sets that are on.
        stylistic_sets: Vec<u8>,
        contextual_alternates: bool,
        /// Text effects (`w14:glow`, `w14:textFill` and the others) as they are in the file.
        effects: Vec<Arc<Element>>,
        change: Arc<PropertyChange<RunProps>>,
    }
}

impl RunProps {
    /// The same font for all characters.
    pub fn set_font(&mut self, name: impl Into<Str>) {
        let font = FontRef::Name(name.into());
        self.font_ascii = Some(font.clone());
        self.font_high_ansi = Some(font.clone());
        self.font_east_asia = Some(font.clone());
        self.font_complex = Some(font);
    }
}
