//! The colors of a workbook as those of the palette that all editors share.

use crate::session::SpreadsheetSession;
use ferroui_controls_office::{ColorButton, ColorPalette, PaletteColor, THEME_COLORS};
use ferroui_spreadsheet_core::style::Color;
use ferroui_spreadsheet_xlsx::theme_of;

/// The color of the palette that a color of a workbook is.
pub(crate) fn to_palette(color: Color, resolve: impl Fn(Color) -> Option<u32>) -> PaletteColor {
    match color {
        Color::Automatic => PaletteColor::Automatic,
        Color::Argb(color) => PaletteColor::Rgb(color & 0xFF_FFFF),
        Color::Theme { index, tint } => match THEME_COLORS.get(usize::from(index)) {
            Some(slot) => PaletteColor::Theme(*slot, (tint.0 * 100.0).round() as i8),
            None => resolve(color).map_or(PaletteColor::Automatic, |color| PaletteColor::Rgb(color & 0xFF_FFFF)),
        },
        Color::Indexed { .. } => resolve(color).map_or(PaletteColor::Automatic, |color| PaletteColor::Rgb(color & 0xFF_FFFF)),
    }
}

/// The color of a workbook for one of the palette; `None` for no color.
pub fn from_palette(color: PaletteColor) -> Option<Color> {
    Some(match color {
        PaletteColor::None => return None,
        PaletteColor::Automatic => Color::Automatic,
        PaletteColor::Rgb(color) => Color::rgb(color),
        PaletteColor::Theme(slot, percent) => match THEME_COLORS.iter().position(|known| *known == slot) {
            Some(index) => Color::theme(index as u8, f64::from(percent) / 100.0),
            None => Color::Automatic,
        },
    })
}

impl SpreadsheetSession {
    /// Gives a palette the colors of the theme of the workbook.
    pub fn set_up_palette(&self, palette: &ColorPalette) {
        let theme = self.read_workbook(|workbook| theme_of(self.source().theme(), workbook));
        palette.set_scheme(&theme.colors, &ferroui_drawingml::color::ColorMap::default());
    }

    /// A button for a color, with the colors of the theme.
    pub(crate) fn color_button(&self, color: Option<Color>) -> ferroui_base::Ref<ColorButton> {
        let button = ColorButton::new();
        self.set_up_palette(button.palette());
        let color = self.read_workbook(|workbook| {
            color.map_or(PaletteColor::None, |color| to_palette(color, |color| workbook.palette.resolve(color)))
        });
        button.set_color(Some(color));
        button
    }
}
