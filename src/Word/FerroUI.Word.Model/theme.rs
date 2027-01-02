use crate::props::*;
use crate::Str;
use ferroui_openxml::units::hex_color;
use ferroui_openxml::{Element, Ns};

/// The fonts of a theme for headings or for body text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ThemeFonts {
    pub latin: Str,
    pub east_asian: Str,
    pub complex: Str,
    /// Fonts by the four letters of a script.
    pub scripts: Vec<(Str, Str)>,
}

impl ThemeFonts {
    fn read(element: &Element) -> Self {
        let face = |local: &str| {
            element
                .child(Ns::A, local)
                .and_then(|font| font.attr("typeface"))
                .unwrap_or_default()
                .into()
        };
        let scripts = element
            .children_named(Ns::A, "font")
            .filter_map(|font| Some((font.attr("script")?.into(), font.attr("typeface")?.into())))
            .collect();
        Self {
            latin: face("latin"),
            east_asian: face("ea"),
            complex: face("cs"),
            scripts,
        }
    }

    fn script(&self, script: &str) -> Option<&Str> {
        self.scripts
            .iter()
            .find(|(known, _)| known == script)
            .map(|(_, font)| font)
    }
}

/// The colours and fonts of a document that its styles refer to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Theme {
    pub name: Str,
    /// Dark 1, light 1, dark 2, light 2, six accents, hyperlink, followed hyperlink.
    pub colors: [[u8; 3]; 12],
    pub major: ThemeFonts,
    pub minor: ThemeFonts,
    /// The theme as the file has it.
    pub element: Element,
}

const COLOR_NAMES: [(&str, &str); 12] = [
    ("dk1", "dark1"),
    ("lt1", "light1"),
    ("dk2", "dark2"),
    ("lt2", "light2"),
    ("accent1", "accent1"),
    ("accent2", "accent2"),
    ("accent3", "accent3"),
    ("accent4", "accent4"),
    ("accent5", "accent5"),
    ("accent6", "accent6"),
    ("hlink", "hyperlink"),
    ("folHlink", "followedHyperlink"),
];

impl Default for Theme {
    fn default() -> Self {
        Self {
            name: "Office".into(),
            colors: [
                [0, 0, 0],
                [255, 255, 255],
                [0x0E, 0x28, 0x41],
                [0xE8, 0xE8, 0xE8],
                [0x15, 0x60, 0x82],
                [0xE9, 0x71, 0x32],
                [0x19, 0x6B, 0x24],
                [0x0F, 0x9E, 0xD5],
                [0xA0, 0x2B, 0x93],
                [0x4E, 0xA7, 0x2E],
                [0x46, 0x78, 0x86],
                [0x96, 0x60, 0x7D],
            ],
            major: ThemeFonts {
                latin: "Calibri Light".into(),
                ..ThemeFonts::default()
            },
            minor: ThemeFonts {
                latin: "Calibri".into(),
                ..ThemeFonts::default()
            },
            element: Element::default(),
        }
    }
}

impl Theme {
    pub fn read(element: Element) -> Self {
        let mut theme = Self {
            name: element.attr("name").unwrap_or_default().into(),
            ..Self::default()
        };
        if let Some(scheme) = element.path(Ns::A, &["themeElements", "clrScheme"]) {
            for (index, (name, _)) in COLOR_NAMES.iter().enumerate() {
                let color = scheme
                    .child(Ns::A, name)
                    .and_then(|color| color.elements().next());
                let rgb = color.and_then(|color| match &*color.local {
                    "sysClr" => {
                        color
                            .attr("lastClr")
                            .and_then(hex_color)
                            .or(match color.attr("val") {
                                Some("window") => Some([255, 255, 255]),
                                _ => Some([0, 0, 0]),
                            })
                    }
                    _ => color.attr("val").and_then(hex_color),
                });
                if let Some(rgb) = rgb {
                    theme.colors[index] = rgb;
                }
            }
        }
        if let Some(scheme) = element.path(Ns::A, &["themeElements", "fontScheme"]) {
            let fonts = |local: &str| {
                scheme
                    .child(Ns::A, local)
                    .map(ThemeFonts::read)
                    .unwrap_or_default()
            };
            theme.major = fonts("majorFont");
            theme.minor = fonts("minorFont");
        }
        theme.element = element;
        theme
    }

    /// A colour by the name the settings map to.
    pub fn color(&self, name: &str) -> Option<[u8; 3]> {
        let index = COLOR_NAMES
            .iter()
            .position(|(short, long)| *short == name || *long == name)?;
        Some(self.colors[index])
    }

    /// The font a theme font stands for, in the languages the settings choose fonts by: Latin,
    /// East Asian, complex.
    pub fn font(&self, font: ThemeFont, languages: [Option<&str>; 3]) -> Str {
        use ThemeFont::*;
        let fonts = match font {
            MajorAscii | MajorHAnsi | MajorEastAsia | MajorBidi => &self.major,
            _ => &self.minor,
        };
        let by_script = |own: &Str, language: Option<&str>| {
            if !own.is_empty() {
                return own.clone();
            }
            language
                .and_then(script_of)
                .and_then(|script| fonts.script(script))
                .cloned()
                .unwrap_or_default()
        };
        match font {
            MajorAscii | MajorHAnsi | MinorAscii | MinorHAnsi => fonts.latin.clone(),
            MajorEastAsia | MinorEastAsia => by_script(&fonts.east_asian, languages[1]),
            MajorBidi | MinorBidi => by_script(&fonts.complex, languages[2]),
        }
    }
}

/// The script of a language, by the names the theme uses.
fn script_of(language: &str) -> Option<&'static str> {
    let lower = language.to_ascii_lowercase();
    Some(match lower.split('-').next()? {
        "ja" => "Jpan",
        "ko" => "Hang",
        "zh" if lower.contains("tw")
            || lower.contains("hk")
            || lower.contains("hant")
            || lower.contains("mo") =>
        {
            "Hant"
        }
        "zh" => "Hans",
        "ar" | "ur" | "fa" | "ps" | "sd" => "Arab",
        "he" | "yi" => "Hebr",
        "th" => "Thai",
        "am" | "ti" => "Ethi",
        "bn" | "as" => "Beng",
        "gu" => "Gujr",
        "km" => "Khmr",
        "kn" => "Knda",
        "pa" => "Guru",
        "iu" => "Cans",
        "chr" => "Cher",
        "ii" => "Yiii",
        "bo" | "dz" => "Tibt",
        "dv" => "Thaa",
        "hi" | "mr" | "ne" | "sa" | "kok" => "Deva",
        "te" => "Telu",
        "ta" => "Taml",
        "syr" => "Syrc",
        "or" => "Orya",
        "ml" => "Mlym",
        "lo" => "Laoo",
        "si" => "Sinh",
        "mn" => "Mong",
        "vi" => "Viet",
        "ug" => "Uigh",
        "ka" => "Geor",
        _ => return None,
    })
}
