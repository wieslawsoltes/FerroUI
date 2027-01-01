use crate::Str;
use std::sync::Arc;

/// Who changed something and when.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Author {
    pub name: Str,
    /// W3CDTF text.
    pub date: Option<Str>,
}

/// A change of properties that is not accepted yet, with the properties before it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PropertyChange<P> {
    pub author: Author,
    pub old: Arc<P>,
}

named! {
    /// The colours of a theme, by the names of the word processor.
    pub enum ThemeColor {
        Dark1 = "dark1",
        Light1 = "light1",
        Dark2 = "dark2",
        Light2 = "light2",
        Accent1 = "accent1",
        Accent2 = "accent2",
        Accent3 = "accent3",
        Accent4 = "accent4",
        Accent5 = "accent5",
        Accent6 = "accent6",
        Hyperlink = "hyperlink",
        FollowedHyperlink = "followedHyperlink",
        None = "none",
        Background1 = "background1",
        Text1 = "text1",
        Background2 = "background2",
        Text2 = "text2",
    }
}

/// A colour. The one of a theme carries the colour it had when the file was written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Color {
    /// Black on light ground and white on dark ground.
    #[default]
    Auto,
    Rgb([u8; 3]),
    Theme {
        color: ThemeColor,
        /// 255 leaves the colour, less mixes white into it.
        tint: Option<u8>,
        /// 255 leaves the colour, less mixes black into it.
        shade: Option<u8>,
        rgb: [u8; 3],
    },
}

impl Color {
    pub const BLACK: Self = Self::Rgb([0, 0, 0]);
    pub const WHITE: Self = Self::Rgb([255, 255, 255]);
}

named! {
    /// The line of a border.
    pub enum BorderKind {
        Nil = "nil",
        None = "none",
        Single = "single",
        Thick = "thick",
        Double = "double",
        Dotted = "dotted",
        Dashed = "dashed",
        DotDash = "dotDash",
        DotDotDash = "dotDotDash",
        Triple = "triple",
        ThinThickSmallGap = "thinThickSmallGap",
        ThickThinSmallGap = "thickThinSmallGap",
        ThinThickThinSmallGap = "thinThickThinSmallGap",
        ThinThickMediumGap = "thinThickMediumGap",
        ThickThinMediumGap = "thickThinMediumGap",
        ThinThickThinMediumGap = "thinThickThinMediumGap",
        ThinThickLargeGap = "thinThickLargeGap",
        ThickThinLargeGap = "thickThinLargeGap",
        ThinThickThinLargeGap = "thinThickThinLargeGap",
        Wave = "wave",
        DoubleWave = "doubleWave",
        DashSmallGap = "dashSmallGap",
        DashDotStroked = "dashDotStroked",
        ThreeDEmboss = "threeDEmboss",
        ThreeDEngrave = "threeDEngrave",
        Outset = "outset",
        Inset = "inset",
    }
}

/// A border line. A border of pictures keeps its name in `art`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Border {
    pub kind: BorderKind,
    pub art: Option<Str>,
    /// Eighths of a point; points for a border of pictures.
    pub size: u16,
    /// Points between the border and what it surrounds.
    pub space: u16,
    pub color: Color,
    pub shadow: bool,
    pub frame: bool,
}

impl Border {
    pub const NONE: Self = Self {
        kind: BorderKind::Nil,
        art: None,
        size: 0,
        space: 0,
        color: Color::Auto,
        shadow: false,
        frame: false,
    };

    pub fn single(eighths: u16, color: Color) -> Self {
        Self {
            kind: BorderKind::Single,
            size: eighths,
            color,
            ..Self::NONE
        }
    }

    pub fn is_visible(&self) -> bool {
        self.art.is_some() || !matches!(self.kind, BorderKind::Nil | BorderKind::None)
    }

    /// The width of a line of the border in eighths of a point, or of a picture in points. Wider
    /// and narrower ones than Word can draw are taken as the widest and the narrowest.
    pub fn line_width(&self) -> i32 {
        let size = i32::from(self.size);
        if self.art.is_some() {
            size.clamp(1, 31)
        } else {
            size.clamp(2, 96)
        }
    }

    /// The width of the whole border in eighths of a point, with the gaps between its lines.
    pub fn width(&self) -> i32 {
        use BorderKind::*;
        let size = self.line_width();
        if !self.is_visible() {
            return 0;
        }
        if self.art.is_some() {
            return size * 8;
        }
        match self.kind {
            Double => size * 3,
            Triple => size * 5,
            ThinThickSmallGap | ThickThinSmallGap => size + 12,
            ThinThickThinSmallGap => size + 24,
            ThinThickMediumGap | ThickThinMediumGap => size * 2,
            ThinThickThinMediumGap => size * 3,
            ThinThickLargeGap | ThickThinLargeGap => size + 18,
            ThinThickThinLargeGap => size + 36,
            Wave => 20,
            DoubleWave => 48,
            _ => size,
        }
    }
}

named! {
    /// The pattern of a shading.
    pub enum ShadingPattern {
        Nil = "nil",
        Clear = "clear",
        Solid = "solid",
        HorzStripe = "horzStripe",
        VertStripe = "vertStripe",
        ReverseDiagStripe = "reverseDiagStripe",
        DiagStripe = "diagStripe",
        HorzCross = "horzCross",
        DiagCross = "diagCross",
        ThinHorzStripe = "thinHorzStripe",
        ThinVertStripe = "thinVertStripe",
        ThinReverseDiagStripe = "thinReverseDiagStripe",
        ThinDiagStripe = "thinDiagStripe",
        ThinHorzCross = "thinHorzCross",
        ThinDiagCross = "thinDiagCross",
        Pct5 = "pct5",
        Pct10 = "pct10",
        Pct12 = "pct12",
        Pct15 = "pct15",
        Pct20 = "pct20",
        Pct25 = "pct25",
        Pct30 = "pct30",
        Pct35 = "pct35",
        Pct37 = "pct37",
        Pct40 = "pct40",
        Pct45 = "pct45",
        Pct50 = "pct50",
        Pct55 = "pct55",
        Pct60 = "pct60",
        Pct62 = "pct62",
        Pct65 = "pct65",
        Pct70 = "pct70",
        Pct75 = "pct75",
        Pct80 = "pct80",
        Pct85 = "pct85",
        Pct87 = "pct87",
        Pct90 = "pct90",
        Pct95 = "pct95",
    }
}

impl ShadingPattern {
    /// The part of the area the pattern colours, in thousandths.
    pub fn density(self) -> u32 {
        use ShadingPattern::*;
        match self {
            Nil | Clear => 0,
            Solid => 1000,
            Pct12 => 125,
            Pct37 => 375,
            Pct62 => 625,
            Pct87 => 875,
            HorzStripe | VertStripe | ReverseDiagStripe | DiagStripe => 500,
            HorzCross | DiagCross => 750,
            ThinHorzStripe | ThinVertStripe | ThinReverseDiagStripe | ThinDiagStripe => 250,
            ThinHorzCross | ThinDiagCross => 440,
            _ => self.name()[3..].parse::<u32>().unwrap_or(0) * 10,
        }
    }
}

/// The ground of text, a paragraph or a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Shading {
    pub pattern: ShadingPattern,
    /// The colour of the pattern.
    pub color: Color,
    /// The colour behind the pattern.
    pub fill: Color,
}

impl Shading {
    pub fn fill(fill: Color) -> Self {
        Self {
            pattern: ShadingPattern::Clear,
            color: Color::Auto,
            fill,
        }
    }
}

named! {
    /// Where a paragraph, a table or a level of a list is aligned. Start is the left side of text
    /// that reads from left to right.
    pub enum Justification {
        Start = "left" | "start",
        Center = "center",
        End = "right" | "end",
        Both = "both",
        Distribute = "distribute",
        MediumKashida = "mediumKashida",
        HighKashida = "highKashida",
        LowKashida = "lowKashida",
        ThaiDistribute = "thaiDistribute",
        NumTab = "numTab",
    }
}

named! {
    pub enum TextDirection {
        /// Lines from top to bottom, from left to right.
        LrTb = "lrTb" | "tb",
        /// Lines from right to left, text from top to bottom.
        TbRl = "tbRl" | "rl",
        /// Lines from left to right, text from bottom to top.
        BtLr = "btLr" | "lr",
        LrTbV = "lrTbV" | "tbV",
        TbLrV = "tbLrV" | "lrV",
        TbRlV = "tbRlV" | "rlV",
    }
}

impl TextDirection {
    /// The quarter turns of the text, clockwise.
    pub fn turns(self) -> i32 {
        match self {
            Self::LrTb | Self::LrTbV => 0,
            Self::TbRl | Self::TbRlV | Self::TbLrV => 1,
            Self::BtLr => 3,
        }
    }
}

named! {
    pub enum VerticalAlign {
        Top = "top",
        Center = "center",
        Both = "both",
        Bottom = "bottom",
    }
}

/// A width that can be a share of something.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Measure {
    #[default]
    Auto,
    Nil,
    /// Twips.
    Twips(i32),
    /// Fiftieths of a percent: 5000 is the whole width.
    Percent(i32),
}

impl Measure {
    pub fn twips(self) -> Option<i32> {
        match self {
            Self::Twips(twips) => Some(twips),
            Self::Nil => Some(0),
            _ => None,
        }
    }
}
