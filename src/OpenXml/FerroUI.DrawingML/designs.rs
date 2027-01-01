//! The colors and the fonts that come with the editors, for the galleries of themes. They are made
//! here, and are not those of another application.

use crate::color::{ColorScheme, Rgba};
use crate::theme::{FontScheme, Theme};

/// Colors for a theme: the text and the background, a second pair of them, six accents and the links.
type Colors = [u32; 12];

/// The colors and the fonts of a design. What else it has, such as the decorations of slides,
/// belongs to the kind of document.
pub struct DesignTheme {
    pub name: &'static str,
    colors: Colors,
    /// The font of titles and the one of all other text.
    pub major: &'static str,
    pub minor: &'static str,
}

/// A set of colors of the gallery.
pub struct DesignColors {
    pub name: &'static str,
    colors: Colors,
}

/// A pair of fonts of the gallery.
pub struct DesignFonts {
    pub name: &'static str,
    pub major: &'static str,
    pub minor: &'static str,
}

fn scheme(name: &str, colors: &Colors) -> ColorScheme {
    ColorScheme::new(name, colors.map(Rgba::from_rgb))
}

fn fonts(name: &str, major: &str, minor: &str) -> FontScheme {
    let mut fonts = FontScheme { name: name.to_owned(), ..FontScheme::default() };
    (fonts.major.latin, fonts.minor.latin) = (major.to_owned(), minor.to_owned());
    fonts
}

const PLAIN: Colors = [
    0x000000, 0xFFFFFF, 0x1F2A44, 0xE9EBEF, 0x1F6FB5, 0xE0762B, 0x3C9A5F, 0xC9A21A, 0x7A5BB0, 0x2FA0A8, 0x1F6FB5,
    0x7A5BB0,
];
const HORIZON: Colors = [
    0x22303C, 0xFFFFFF, 0x17415F, 0xEAF1F5, 0x1B7FA6, 0xF2A03D, 0x6CB5A5, 0xD95D4A, 0x5B6C8F, 0x9CC14B, 0x1B7FA6,
    0x5B6C8F,
];
const SLATE: Colors = [
    0xFFFFFF, 0x23272E, 0xDDE3EA, 0x343B45, 0xF0B429, 0x5CC8D7, 0xEF6F6C, 0x8FD694, 0xB79CED, 0xF79D65, 0x5CC8D7,
    0xB79CED,
];
const MEADOW: Colors = [
    0x24331F, 0xFFFFFF, 0x2F5D3A, 0xEFF5E6, 0x4F9D4A, 0xA3C644, 0xE3B23C, 0x2D8A8A, 0x8C6A45, 0xD2693C, 0x2D8A8A,
    0x8C6A45,
];
const EMBER: Colors = [
    0x3A2420, 0xFFFFFF, 0x7C2D21, 0xFBF1EC, 0xD1492F, 0xF08A3C, 0xF2C14E, 0x8E3B46, 0x5C6B73, 0x9DB4A0, 0xD1492F,
    0x8E3B46,
];
const HARBOR: Colors = [
    0x1C2541, 0xFFFFFF, 0x0B3C5D, 0xE8EEF4, 0x328CC1, 0xD9B310, 0x1D5E83, 0x6FA287, 0xB3574C, 0x7D7ABC, 0x328CC1,
    0x7D7ABC,
];
const DRAFT: Colors = [
    0x2B2B2B, 0xFAFAF7, 0x3D4F5C, 0xE6E8E3, 0x2A6F97, 0xE4572E, 0x76B041, 0xFFC914, 0x17BEBB, 0x6D597A, 0x2A6F97,
    0x6D597A,
];
const BLOOM: Colors = [
    0x3B2A4A, 0xFFFFFF, 0x5E3C7D, 0xF7F0FA, 0xA14EBF, 0xE8638B, 0xF6A65A, 0x5A8DEE, 0x3DB8A0, 0xC7B446, 0x5A8DEE,
    0xA14EBF,
];
const INK: Colors = [
    0x111111, 0xFFFFFF, 0x3A3A3A, 0xF2F0EB, 0x111111, 0xB3261E, 0x6B6B6B, 0xA88B5A, 0x44606E, 0x8F8F8F, 0xB3261E,
    0x44606E,
];
const DUNE: Colors = [
    0x3E3225, 0xFDF8EF, 0x6B4F2E, 0xF1E4CD, 0xB9772D, 0xD9A441, 0x7E8C54, 0xA44A3F, 0x4E7C87, 0x8C7B6B, 0x4E7C87,
    0xA44A3F,
];
const NIGHT: Colors = [
    0xFFFFFF, 0x10162F, 0xC9D3F2, 0x1E2A55, 0x6C8CFF, 0xFF7EB6, 0x3FD2C7, 0xFFD166, 0xB388FF, 0xFF9F6B, 0x8FB3FF,
    0xD0A8FF,
];

static THEMES: [DesignTheme; 11] = [
    DesignTheme { name: "Plain", colors: PLAIN, major: "Calibri Light", minor: "Calibri" },
    DesignTheme { name: "Horizon", colors: HORIZON, major: "Segoe UI Semibold", minor: "Segoe UI" },
    DesignTheme { name: "Slate", colors: SLATE, major: "Century Gothic", minor: "Century Gothic" },
    DesignTheme { name: "Meadow", colors: MEADOW, major: "Trebuchet MS", minor: "Trebuchet MS" },
    DesignTheme { name: "Ember", colors: EMBER, major: "Franklin Gothic Medium", minor: "Franklin Gothic Book" },
    DesignTheme { name: "Harbor", colors: HARBOR, major: "Corbel", minor: "Corbel" },
    DesignTheme { name: "Draft", colors: DRAFT, major: "Consolas", minor: "Calibri" },
    DesignTheme { name: "Bloom", colors: BLOOM, major: "Candara", minor: "Candara" },
    DesignTheme { name: "Ink", colors: INK, major: "Georgia", minor: "Georgia" },
    DesignTheme { name: "Dune", colors: DUNE, major: "Garamond", minor: "Garamond" },
    DesignTheme { name: "Night", colors: NIGHT, major: "Segoe UI Light", minor: "Segoe UI" },
];

static COLORS: [DesignColors; 16] = [
    DesignColors { name: "Plain", colors: PLAIN },
    DesignColors {
        name: "Grayscale",
        colors: [
            0x000000, 0xFFFFFF, 0x000000, 0xF8F8F8, 0xDDDDDD, 0xB2B2B2, 0x969696, 0x808080, 0x5F5F5F, 0x4D4D4D,
            0x5F5F5F, 0x919191,
        ],
    },
    DesignColors { name: "Horizon", colors: HORIZON },
    DesignColors { name: "Harbor", colors: HARBOR },
    DesignColors {
        name: "Glacier",
        colors: [
            0x1B2A33, 0xFFFFFF, 0x2C4A5A, 0xE6F1F4, 0x3A86A8, 0x7FC8D9, 0x2A9D8F, 0x9AD1B5, 0x5566A6, 0xA9B4D0,
            0x3A86A8, 0x5566A6,
        ],
    },
    DesignColors { name: "Meadow", colors: MEADOW },
    DesignColors {
        name: "Citrus",
        colors: [
            0x2E3314, 0xFFFFFF, 0x556B14, 0xF6F8E4, 0x9BBB1E, 0xF5B700, 0xF2811D, 0x4BA56B, 0xD64550, 0x3E8FB0,
            0x3E8FB0, 0xD64550,
        ],
    },
    DesignColors { name: "Dune", colors: DUNE },
    DesignColors { name: "Ember", colors: EMBER },
    DesignColors {
        name: "Rosewood",
        colors: [
            0x35181F, 0xFFFFFF, 0x6D2438, 0xFAEEF0, 0xB23A54, 0xE07A7F, 0xF2B5A0, 0x7A5C8E, 0x4F7C83, 0xC6A15B,
            0xB23A54, 0x7A5C8E,
        ],
    },
    DesignColors { name: "Bloom", colors: BLOOM },
    DesignColors {
        name: "Orchid",
        colors: [
            0x2B1B3D, 0xFFFFFF, 0x4B2C73, 0xF3EEFA, 0x7B4FC9, 0xB57BE0, 0xE28FC4, 0x4F86D9, 0x42B3B0, 0xE5B453,
            0x4F86D9, 0x7B4FC9,
        ],
    },
    DesignColors { name: "Draft", colors: DRAFT },
    DesignColors { name: "Ink", colors: INK },
    DesignColors { name: "Slate", colors: SLATE },
    DesignColors { name: "Night", colors: NIGHT },
];

static FONTS: [DesignFonts; 16] = [
    DesignFonts { name: "Plain", major: "Calibri Light", minor: "Calibri" },
    DesignFonts { name: "Aptos", major: "Aptos Display", minor: "Aptos" },
    DesignFonts { name: "Arial", major: "Arial", minor: "Arial" },
    DesignFonts { name: "Candara", major: "Candara", minor: "Candara" },
    DesignFonts { name: "Century Gothic", major: "Century Gothic", minor: "Century Gothic" },
    DesignFonts { name: "Corbel", major: "Corbel", minor: "Corbel" },
    DesignFonts { name: "Draft", major: "Consolas", minor: "Calibri" },
    DesignFonts { name: "Franklin Gothic", major: "Franklin Gothic Medium", minor: "Franklin Gothic Book" },
    DesignFonts { name: "Garamond", major: "Garamond", minor: "Garamond" },
    DesignFonts { name: "Georgia", major: "Georgia", minor: "Georgia" },
    DesignFonts { name: "Georgia and Verdana", major: "Georgia", minor: "Verdana" },
    DesignFonts { name: "Gill Sans", major: "Gill Sans MT", minor: "Gill Sans MT" },
    DesignFonts { name: "Segoe UI", major: "Segoe UI Semibold", minor: "Segoe UI" },
    DesignFonts { name: "Times New Roman and Arial", major: "Times New Roman", minor: "Arial" },
    DesignFonts { name: "Trebuchet", major: "Trebuchet MS", minor: "Trebuchet MS" },
    DesignFonts { name: "Tahoma and Cambria", major: "Tahoma", minor: "Cambria" },
];

impl DesignTheme {
    /// The designs in the order of the gallery. The first one is "Plain", the one of a new document.
    pub fn all() -> &'static [DesignTheme] {
        &THEMES
    }

    pub fn color_scheme(&self) -> ColorScheme {
        scheme(self.name, &self.colors)
    }

    pub fn font_scheme(&self) -> FontScheme {
        fonts(self.name, self.major, self.minor)
    }

    /// Gives the name, the colors and the fonts to a theme.
    pub fn apply_to(&self, theme: &mut Theme) {
        theme.set_name(self.name);
        theme.set_colors(self.color_scheme());
        theme.set_fonts(self.font_scheme());
    }
}

impl DesignColors {
    pub fn all() -> &'static [DesignColors] {
        &COLORS
    }

    pub fn scheme(&self) -> ColorScheme {
        scheme(self.name, &self.colors)
    }
}

impl DesignFonts {
    pub fn all() -> &'static [DesignFonts] {
        &FONTS
    }

    pub fn scheme(&self) -> FontScheme {
        fonts(self.name, self.major, self.minor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_design_gives_its_colors_and_fonts_to_a_theme() {
        let mut theme = Theme::office();
        for design in DesignTheme::all() {
            design.apply_to(&mut theme);
            assert_eq!(theme.name(), design.name);
            assert_eq!(theme.fonts.major.latin, design.major);
            assert_eq!(theme.colors, design.color_scheme());
            assert!(DesignColors::all().iter().any(|colors| colors.name == design.name));
        }
    }
}
