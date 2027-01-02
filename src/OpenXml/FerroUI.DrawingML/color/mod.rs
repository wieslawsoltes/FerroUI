//! Colors: a base color with transforms, resolved against the color scheme of a theme
//! (ECMA-376 Part 1, 20.1.2.3).

mod scheme;
#[cfg(test)]
mod tests;
mod transform;
mod xml;

pub use scheme::{ColorMap, ColorScheme, SchemeColor, SchemeSlot};
pub(crate) use transform::{from_hsl, to_hsl};
pub use transform::{ColorTransform, TransformKind};

use ferroui_graphics_contracts::color::{Color, Colors};
use smallvec::SmallVec;

/// A color with components from 0 to 1, in the gamma-encoded sRGB space. Transforms are applied
/// to it without rounding in between.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rgba {
    pub red: f64,
    pub green: f64,
    pub blue: f64,
    pub alpha: f64,
}

impl Rgba {
    pub const BLACK: Rgba = Rgba { red: 0.0, green: 0.0, blue: 0.0, alpha: 1.0 };
    pub const WHITE: Rgba = Rgba { red: 1.0, green: 1.0, blue: 1.0, alpha: 1.0 };

    /// The opaque color of 0xRRGGBB.
    pub fn from_rgb(value: u32) -> Self {
        let channel = |shift: u32| f64::from((value >> shift) & 0xFF) / 255.0;
        Self { red: channel(16), green: channel(8), blue: channel(0), alpha: 1.0 }
    }

    /// The color with every component rounded to a byte.
    pub fn to_color(self) -> Color {
        let byte = |value: f64| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
        Color::from_argb(byte(self.alpha), byte(self.red), byte(self.green), byte(self.blue))
    }
}

impl From<Color> for Rgba {
    fn from(color: Color) -> Self {
        Self { alpha: f64::from(color.a) / 255.0, ..Self::from_rgb(color.to_uint32() & 0xFF_FFFF) }
    }
}

/// The color a [`DrawingColor`] starts from.
#[derive(Clone, Debug, PartialEq)]
pub enum ColorBase {
    /// `a:srgbClr`: 0xRRGGBB.
    Rgb(u32),
    /// `a:scrgbClr`: linear components, in thousandths of a percent.
    LinearRgb { red: i32, green: i32, blue: i32 },
    /// `a:hslClr`: the hue in 60,000ths of a degree, the others in thousandths of a percent.
    Hsl { hue: i32, saturation: i32, luminance: i32 },
    /// `a:sysClr`: the name of a system color and the color it last had, as 0xRRGGBB.
    System { name: Box<str>, last: Option<u32> },
    /// `a:schemeClr`: a color of the theme.
    Scheme(SchemeColor),
    /// `a:prstClr`: a named color.
    Preset(Box<str>),
}

/// A color of a document: a base color and the transforms that change it, in order.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawingColor {
    pub base: ColorBase,
    pub transforms: SmallVec<[ColorTransform; 2]>,
}

/// What the scheme colors of a [`DrawingColor`] stand for.
#[derive(Clone, Copy, Debug)]
pub struct ColorContext<'a> {
    pub scheme: &'a ColorScheme,
    pub map: &'a ColorMap,
    /// The color of `phClr`: the color a shape gives to a style of the theme.
    pub placeholder: Option<Rgba>,
}

impl DrawingColor {
    /// The opaque color of 0xRRGGBB.
    pub fn rgb(value: u32) -> Self {
        ColorBase::Rgb(value & 0xFF_FFFF).into()
    }

    /// A color of the theme.
    pub fn scheme(color: SchemeColor) -> Self {
        ColorBase::Scheme(color).into()
    }

    /// The color with one more transform, whose value is in thousandths of a percent or, for a
    /// hue, in 60,000ths of a degree.
    pub fn with(mut self, kind: TransformKind, value: i32) -> Self {
        self.transforms.push(ColorTransform { kind, value });
        self
    }

    /// Whether the color changes with the theme, or with the color of a shape style.
    pub fn is_scheme_color(&self) -> bool {
        matches!(self.base, ColorBase::Scheme(_))
    }

    /// The color in a context.
    pub fn resolve(&self, context: &ColorContext<'_>) -> Rgba {
        let base = match &self.base {
            ColorBase::Rgb(value) => Rgba::from_rgb(*value),
            ColorBase::LinearRgb { red, green, blue } => {
                let channel = |value: &i32| transform::linear_to_srgb(f64::from(*value) / 100_000.0);
                Rgba { red: channel(red), green: channel(green), blue: channel(blue), alpha: 1.0 }
            }
            ColorBase::Hsl { hue, saturation, luminance } => transform::from_hsl(
                f64::from(*hue) / 60_000.0,
                f64::from(*saturation) / 100_000.0,
                f64::from(*luminance) / 100_000.0,
                1.0,
            ),
            // The color the author saw, not the one of this system: a document looks the same everywhere.
            ColorBase::System { name, last } => Rgba::from_rgb(last.unwrap_or_else(|| system_color(name))),
            ColorBase::Scheme(SchemeColor::Placeholder) => context.placeholder.unwrap_or(Rgba::BLACK),
            ColorBase::Scheme(color) => match context.map.slot(*color) {
                Some(slot) => context.scheme.color(slot),
                None => Rgba::BLACK,
            },
            ColorBase::Preset(name) => preset_color(name).map_or(Rgba::BLACK, Rgba::from),
        };
        self.transforms.iter().fold(base, |color, transform| transform.apply(color))
    }
}

impl From<Rgba> for DrawingColor {
    fn from(color: Rgba) -> Self {
        color.to_color().into()
    }
}

impl From<Color> for DrawingColor {
    fn from(color: Color) -> Self {
        let solid = Self::rgb(color.to_uint32() & 0xFF_FFFF);
        match color.a {
            255 => solid,
            alpha => solid.with(TransformKind::Alpha, (f64::from(alpha) / 255.0 * 100_000.0).round() as i32),
        }
    }
}

impl From<ColorBase> for DrawingColor {
    fn from(base: ColorBase) -> Self {
        Self { base, transforms: SmallVec::new() }
    }
}

/// The color of a name of `ST_PresetColorVal`: the named colors of the web, with `dk`, `lt` and
/// `med` as short forms and both spellings of gray.
pub fn preset_color(name: &str) -> Option<Color> {
    let full = [("dk", "dark"), ("lt", "light"), ("med", "medium")].iter().find_map(|(short, long)| {
        let rest = name.strip_prefix(short)?;
        rest.starts_with(|first: char| first.is_ascii_uppercase()).then(|| format!("{long}{rest}"))
    });
    let name = full.as_deref().unwrap_or(name).replace("Grey", "Gray");
    let name = if name == "grey" { "gray" } else { &name };
    // A name has letters only; `try_parse` also reads `#` notations.
    name.bytes().all(|byte| byte.is_ascii_alphabetic()).then(|| Color::try_parse(name)).flatten()
}

/// The usual value of a system color of `ST_SystemColorVal`, for a file that does not say what
/// it was when the file was saved.
fn system_color(name: &str) -> u32 {
    match name {
        "window" | "captionText" | "highlightText" | "btnHighlight" | "infoBk" => 0xFF_FFFF,
        "windowText" | "menuText" | "btnText" | "infoText" | "inactiveCaptionText" | "background" => 0x00_0000,
        "windowFrame" => 0x64_6464,
        "highlight" | "hotLight" | "menuHighlight" | "activeCaption" => 0x00_78D7,
        "gradientActiveCaption" => 0xB9_D1EA,
        "gradientInactiveCaption" => 0xD7_E4F2,
        "inactiveCaption" => 0xBF_CDDB,
        "grayText" => 0x6D_6D6D,
        "btnShadow" => 0xA0_A0A0,
        "3dDkShadow" => 0x69_6969,
        "3dLight" => 0xE3_E3E3,
        "activeBorder" => 0xB4_B4B4,
        "inactiveBorder" => 0xF4_F7FC,
        "appWorkspace" => 0xAB_ABAB,
        "scrollBar" => 0xC8_C8C8,
        // The faces: btnFace, menu and menuBar.
        _ => 0xF0_F0F0,
    }
}

/// The color of a cell or a font of a spreadsheet: `tint` from -1 (black) to 1 (white) changes the
/// luminance (ECMA-376 Part 1, 18.8.19). It is not the DrawingML transform of the same name.
pub fn spreadsheet_tint(color: Color, tint: f64) -> Color {
    let tint = tint.clamp(-1.0, 1.0);
    if tint == 0.0 {
        return color;
    }
    let base = Rgba::from(color);
    let (hue, saturation, luminance) = transform::to_hsl(base);
    let luminance = if tint < 0.0 { luminance * (1.0 + tint) } else { luminance * (1.0 - tint) + tint };
    transform::from_hsl(hue, saturation, luminance, base.alpha).to_color()
}

/// Black or white, whichever reads better on `background`.
pub fn readable_on(background: Color) -> Color {
    if transform::relative_luminance(background.into()) > 0.179 {
        Colors::BLACK
    } else {
        Colors::WHITE
    }
}
