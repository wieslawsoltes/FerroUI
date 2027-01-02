//! The colors an Office editor offers.

use ferroui_base::media::Color;
use ferroui_drawingml::color::{ColorBase, ColorContext, DrawingColor, SchemeColor, SchemeSlot, TransformKind};

/// The colors of a theme in the order of the palette.
pub const THEME_COLORS: [SchemeColor; 10] = [
    SchemeColor::Background1,
    SchemeColor::Text1,
    SchemeColor::Background2,
    SchemeColor::Text2,
    SchemeColor::Slot(SchemeSlot::Accent1),
    SchemeColor::Slot(SchemeSlot::Accent2),
    SchemeColor::Slot(SchemeSlot::Accent3),
    SchemeColor::Slot(SchemeSlot::Accent4),
    SchemeColor::Slot(SchemeSlot::Accent5),
    SchemeColor::Slot(SchemeSlot::Accent6),
];

/// The standard colors with their names.
pub const STANDARD_COLORS: [(&str, u32); 10] = [
    ("Dark Red", 0xC0_0000),
    ("Red", 0xFF_0000),
    ("Orange", 0xFF_C000),
    ("Yellow", 0xFF_FF00),
    ("Light Green", 0x92_D050),
    ("Green", 0x00_B050),
    ("Light Blue", 0x00_B0F0),
    ("Blue", 0x00_70C0),
    ("Dark Blue", 0x00_2060),
    ("Purple", 0x70_30A0),
];

/// A color that was chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PaletteColor {
    /// No fill, or no line.
    None,
    /// The color that something has without one of its own.
    Automatic,
    /// A color of the theme, so much percent lighter, or darker when it is below zero. It changes
    /// with the theme.
    Theme(SchemeColor, i8),
    Rgb(u32),
}

impl PaletteColor {
    pub fn of_color(color: Color) -> Self {
        PaletteColor::Rgb(u32::from(color.r) << 16 | u32::from(color.g) << 8 | u32::from(color.b))
    }

    /// How much lighter and darker the five colors under one of the theme are, in percent. Very
    /// light colors get only darker ones, and very dark ones only lighter ones.
    pub fn changes(base: Color) -> [i8; 5] {
        let parts = [base.r, base.g, base.b].map(|part| f64::from(part) / 255.0);
        let (most, least) = (parts.iter().copied().fold(0.0, f64::max), parts.iter().copied().fold(1.0, f64::min));
        match (most + least) / 2.0 {
            light if light <= 0.0 => [50, 35, 25, 15, 5],
            light if light < 0.2 => [90, 75, 50, 25, 10],
            light if light <= 0.8 => [80, 60, 40, -25, -50],
            light if light < 1.0 => [-10, -25, -50, -75, -90],
            _ => [-5, -15, -25, -35, -50],
        }
    }

    /// The color as one of a document; `None` when it stands for no color of its own.
    pub fn to_drawing(self) -> Option<DrawingColor> {
        let part = |percent: i8| i32::from(percent) * 1_000;
        Some(match self {
            PaletteColor::None | PaletteColor::Automatic => return None,
            PaletteColor::Rgb(value) => DrawingColor::rgb(value),
            PaletteColor::Theme(color, 0) => DrawingColor::scheme(color),
            PaletteColor::Theme(color, lighter @ 1..) => DrawingColor::scheme(color)
                .with(TransformKind::LuminanceModulation, 100_000 - part(lighter))
                .with(TransformKind::LuminanceOffset, part(lighter)),
            PaletteColor::Theme(color, darker) => {
                DrawingColor::scheme(color).with(TransformKind::LuminanceModulation, 100_000 + part(darker))
            }
        })
    }

    /// The color of the palette that a color of a document is; `None` for one that is made in
    /// another way, and for the one that stands for the color of a style. What it is transparent
    /// does not count.
    pub fn from_drawing(color: &DrawingColor) -> Option<Self> {
        let changes: Vec<_> =
            color.transforms.iter().filter(|change| change.kind != TransformKind::Alpha).copied().collect();
        let percent = |value: i32| i8::try_from((f64::from(value) / 1_000.0).round() as i32).ok();
        let change = match &changes[..] {
            [] => 0,
            [one] if one.kind == TransformKind::LuminanceModulation => percent(one.value - 100_000)?,
            [one, two]
                if one.kind == TransformKind::LuminanceModulation
                    && two.kind == TransformKind::LuminanceOffset
                    && one.value + two.value == 100_000 =>
            {
                percent(two.value)?
            }
            _ => return None,
        };
        match (&color.base, change) {
            (ColorBase::Scheme(SchemeColor::Placeholder), _) => None,
            (ColorBase::Scheme(color), change) => Some(PaletteColor::Theme(known(*color), change)),
            (ColorBase::Rgb(color), 0) => Some(PaletteColor::Rgb(*color)),
            _ => None,
        }
    }

    /// The color on the screen.
    pub fn resolve(self, context: &ColorContext<'_>) -> Option<Color> {
        self.to_drawing().map(|color| color.resolve(context).to_color())
    }

    /// What it is called.
    pub fn name(self) -> String {
        let of_theme = |color: SchemeColor| match color {
            SchemeColor::Background1 => "Background 1".to_owned(),
            SchemeColor::Text1 => "Text 1".to_owned(),
            SchemeColor::Background2 => "Background 2".to_owned(),
            SchemeColor::Text2 => "Text 2".to_owned(),
            SchemeColor::Slot(SchemeSlot::Hyperlink) => "Hyperlink".to_owned(),
            SchemeColor::Slot(SchemeSlot::FollowedHyperlink) => "Followed Hyperlink".to_owned(),
            SchemeColor::Slot(slot) if slot as usize >= 4 => format!("Accent {}", slot as usize - 3),
            other => other.name().to_owned(),
        };
        match self {
            PaletteColor::None => "None".to_owned(),
            PaletteColor::Automatic => "Automatic".to_owned(),
            PaletteColor::Theme(color, 0) => of_theme(color),
            PaletteColor::Theme(color, lighter @ 1..) => format!("{}, Lighter {lighter}%", of_theme(color)),
            PaletteColor::Theme(color, darker) => format!("{}, Darker {}%", of_theme(color), -i32::from(darker)),
            PaletteColor::Rgb(value) => match STANDARD_COLORS.iter().find(|(_, known)| *known == value) {
                Some((name, _)) => (*name).to_owned(),
                None => format!("#{value:06X}"),
            },
        }
    }
}

/// The name of the palette for a color of the scheme that is also named directly.
fn known(color: SchemeColor) -> SchemeColor {
    match color {
        SchemeColor::Slot(SchemeSlot::Light1) => SchemeColor::Background1,
        SchemeColor::Slot(SchemeSlot::Dark1) => SchemeColor::Text1,
        SchemeColor::Slot(SchemeSlot::Light2) => SchemeColor::Background2,
        SchemeColor::Slot(SchemeSlot::Dark2) => SchemeColor::Text2,
        color => color,
    }
}
