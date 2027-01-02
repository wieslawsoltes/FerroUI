//! The colors of documents and those of the palette of the Office controls.

use crate::session::WordSession;
use ferroui_base::media;
use ferroui_controls_office::PaletteColor;
use ferroui_drawingml::color::{
    ColorContext, ColorMap, ColorScheme, DrawingColor, Rgba, SchemeColor, SchemeSlot,
};
use ferroui_word_layout::document_theme;
use ferroui_word_model::{Color, Document, FontRef, ThemeColor, ThemeFont};

/// The colors and the fonts of the theme of a document.
pub(crate) struct Colors {
    pub scheme: ColorScheme,
    pub map: ColorMap,
    fonts: [String; 2],
}

const NAMES: [(ThemeColor, SchemeColor); 16] = [
    (ThemeColor::Background1, SchemeColor::Background1),
    (ThemeColor::Text1, SchemeColor::Text1),
    (ThemeColor::Background2, SchemeColor::Background2),
    (ThemeColor::Text2, SchemeColor::Text2),
    (ThemeColor::Accent1, SchemeColor::Slot(SchemeSlot::Accent1)),
    (ThemeColor::Accent2, SchemeColor::Slot(SchemeSlot::Accent2)),
    (ThemeColor::Accent3, SchemeColor::Slot(SchemeSlot::Accent3)),
    (ThemeColor::Accent4, SchemeColor::Slot(SchemeSlot::Accent4)),
    (ThemeColor::Accent5, SchemeColor::Slot(SchemeSlot::Accent5)),
    (ThemeColor::Accent6, SchemeColor::Slot(SchemeSlot::Accent6)),
    (
        ThemeColor::Hyperlink,
        SchemeColor::Slot(SchemeSlot::Hyperlink),
    ),
    (
        ThemeColor::FollowedHyperlink,
        SchemeColor::Slot(SchemeSlot::FollowedHyperlink),
    ),
    (ThemeColor::Dark1, SchemeColor::Text1),
    (ThemeColor::Light1, SchemeColor::Background1),
    (ThemeColor::Dark2, SchemeColor::Text2),
    (ThemeColor::Light2, SchemeColor::Background2),
];

impl Colors {
    pub fn of(session: &WordSession) -> Self {
        session.read(|editor| Self::of_document(editor.document()))
    }

    pub fn of_document(document: &Document) -> Self {
        let (theme, map) = document_theme(document);
        let fonts = [&document.theme.major, &document.theme.minor];
        Self {
            scheme: theme.colors,
            map,
            fonts: fonts.map(|fonts| fonts.latin.to_string()),
        }
    }

    /// The color on the screen.
    pub fn resolve(&self, color: PaletteColor) -> Option<[u8; 3]> {
        let context = ColorContext {
            scheme: &self.scheme,
            map: &self.map,
            placeholder: None,
        };
        let media::Color { r, g, b, .. } = color.resolve(&context)?;
        Some([r, g, b])
    }

    /// A color of a drawing as it is seen.
    pub fn rgba(&self, color: &DrawingColor) -> Rgba {
        let context = ColorContext {
            scheme: &self.scheme,
            map: &self.map,
            placeholder: None,
        };
        color.resolve(&context)
    }

    pub fn to_model(&self, color: PaletteColor) -> Color {
        match color {
            PaletteColor::None | PaletteColor::Automatic => Color::Auto,
            PaletteColor::Rgb(value) => {
                let [_, r, g, b] = value.to_be_bytes();
                Color::Rgb([r, g, b])
            }
            PaletteColor::Theme(name, change) => {
                let known = NAMES.iter().find(|(_, scheme)| *scheme == name);
                let rgb = self.resolve(color).unwrap_or_default();
                let Some((theme, _)) = known else {
                    return Color::Rgb(rgb);
                };
                let part = |percent: i8| {
                    let left = 100.0 - f64::from(percent.unsigned_abs());
                    Some((left * 2.55).round() as u8)
                };
                Color::Theme {
                    color: *theme,
                    tint: (change > 0).then(|| part(change)).flatten(),
                    shade: (change < 0).then(|| part(change)).flatten(),
                    rgb,
                }
            }
        }
    }

    pub fn to_palette(&self, color: &Color) -> PaletteColor {
        let of_rgb = |[r, g, b]: [u8; 3]| PaletteColor::Rgb(u32::from_be_bytes([0, r, g, b]));
        match *color {
            Color::Auto => PaletteColor::Automatic,
            Color::Rgb(rgb) => of_rgb(rgb),
            Color::Theme {
                color,
                tint,
                shade,
                rgb,
            } => {
                let percent = |part: u8| (100.0 - f64::from(part) / 2.55).round() as i8;
                let change = match (tint, shade) {
                    (Some(tint), _) if tint < 255 => percent(tint),
                    (_, Some(shade)) if shade < 255 => -percent(shade),
                    _ => 0,
                };
                NAMES
                    .iter()
                    .find(|(theme, _)| *theme == color)
                    .map_or(of_rgb(rgb), |(_, name)| PaletteColor::Theme(*name, change))
            }
        }
    }

    /// The names of the fonts of the theme for the boxes with fonts: for headings and for text.
    pub fn theme_fonts(&self) -> [String; 2] {
        let [major, minor] = &self.fonts;
        [format!("{major} (Headings)"), format!("{minor} (Body)")]
    }

    /// The font for a name that was chosen in a box with fonts.
    pub fn font(&self, name: &str) -> [FontRef; 4] {
        let [major, minor] = self.theme_fonts();
        if name == major {
            [
                ThemeFont::MajorAscii,
                ThemeFont::MajorHAnsi,
                ThemeFont::MajorEastAsia,
                ThemeFont::MajorBidi,
            ]
            .map(FontRef::Theme)
        } else if name == minor {
            [
                ThemeFont::MinorAscii,
                ThemeFont::MinorHAnsi,
                ThemeFont::MinorEastAsia,
                ThemeFont::MinorBidi,
            ]
            .map(FontRef::Theme)
        } else {
            let font = FontRef::Name(name.into());
            [font.clone(), font.clone(), font.clone(), font]
        }
    }
}
