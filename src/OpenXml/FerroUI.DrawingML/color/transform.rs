//! The color transforms (ECMA-376 Part 1, 20.1.2.3.1 and the sections after it).

use super::Rgba;

/// What a transform changes, with the name of its element.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum TransformKind {
    Tint,
    Shade,
    Complement,
    Inverse,
    Gray,
    Alpha,
    AlphaOffset,
    AlphaModulation,
    Hue,
    HueOffset,
    HueModulation,
    Saturation,
    SaturationOffset,
    SaturationModulation,
    Luminance,
    LuminanceOffset,
    LuminanceModulation,
    Red,
    RedOffset,
    RedModulation,
    Green,
    GreenOffset,
    GreenModulation,
    Blue,
    BlueOffset,
    BlueModulation,
    Gamma,
    InverseGamma,
}

impl TransformKind {
    const ALL: [(TransformKind, &'static str); 28] = [
        (TransformKind::Tint, "tint"),
        (TransformKind::Shade, "shade"),
        (TransformKind::Complement, "comp"),
        (TransformKind::Inverse, "inv"),
        (TransformKind::Gray, "gray"),
        (TransformKind::Alpha, "alpha"),
        (TransformKind::AlphaOffset, "alphaOff"),
        (TransformKind::AlphaModulation, "alphaMod"),
        (TransformKind::Hue, "hue"),
        (TransformKind::HueOffset, "hueOff"),
        (TransformKind::HueModulation, "hueMod"),
        (TransformKind::Saturation, "sat"),
        (TransformKind::SaturationOffset, "satOff"),
        (TransformKind::SaturationModulation, "satMod"),
        (TransformKind::Luminance, "lum"),
        (TransformKind::LuminanceOffset, "lumOff"),
        (TransformKind::LuminanceModulation, "lumMod"),
        (TransformKind::Red, "red"),
        (TransformKind::RedOffset, "redOff"),
        (TransformKind::RedModulation, "redMod"),
        (TransformKind::Green, "green"),
        (TransformKind::GreenOffset, "greenOff"),
        (TransformKind::GreenModulation, "greenMod"),
        (TransformKind::Blue, "blue"),
        (TransformKind::BlueOffset, "blueOff"),
        (TransformKind::BlueModulation, "blueMod"),
        (TransformKind::Gamma, "gamma"),
        (TransformKind::InverseGamma, "invGamma"),
    ];

    /// The transform of an element name.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, known)| *known == name).map(|(kind, _)| *kind)
    }

    /// The name of the element.
    pub fn name(self) -> &'static str {
        Self::ALL[self as usize].1
    }

    /// Whether the element has a `val` attribute.
    pub fn has_value(self) -> bool {
        !matches!(
            self,
            TransformKind::Complement
                | TransformKind::Inverse
                | TransformKind::Gray
                | TransformKind::Gamma
                | TransformKind::InverseGamma
        )
    }
}

/// A change of a color.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ColorTransform {
    pub kind: TransformKind,
    /// In thousandths of a percent; in 60,000ths of a degree for `Hue` and `HueOffset`.
    pub value: i32,
}

impl ColorTransform {
    /// Applies the transform. `tint`, `shade` and the channels work on linear light, as the
    /// examples of the standard show; hue, saturation and luminance on the encoded color.
    pub fn apply(self, color: Rgba) -> Rgba {
        let fraction = f64::from(self.value) / 100_000.0;
        let degrees = f64::from(self.value) / 60_000.0;
        match self.kind {
            TransformKind::Tint => color.map_linear(|channel| channel * fraction + (1.0 - fraction)),
            TransformKind::Shade => color.map_linear(|channel| channel * fraction),
            TransformKind::Complement => color.map_hsl(|(hue, s, l)| (hue + 180.0, s, l)),
            TransformKind::Inverse => color.map(|channel| 1.0 - channel),
            TransformKind::Gray => {
                let gray = linear_to_srgb(relative_luminance(color));
                color.map(|_| gray)
            }
            TransformKind::Alpha => color.with_alpha(fraction),
            TransformKind::AlphaOffset => color.with_alpha(color.alpha + fraction),
            TransformKind::AlphaModulation => color.with_alpha(color.alpha * fraction),
            TransformKind::Hue => color.map_hsl(|(_, s, l)| (degrees, s, l)),
            TransformKind::HueOffset => color.map_hsl(|(hue, s, l)| (hue + degrees, s, l)),
            TransformKind::HueModulation => color.map_hsl(|(hue, s, l)| (hue * fraction, s, l)),
            TransformKind::Saturation => color.map_hsl(|(hue, _, l)| (hue, fraction, l)),
            TransformKind::SaturationOffset => color.map_hsl(|(hue, s, l)| (hue, s + fraction, l)),
            TransformKind::SaturationModulation => color.map_hsl(|(hue, s, l)| (hue, s * fraction, l)),
            TransformKind::Luminance => color.map_hsl(|(hue, s, _)| (hue, s, fraction)),
            TransformKind::LuminanceOffset => color.map_hsl(|(hue, s, l)| (hue, s, l + fraction)),
            TransformKind::LuminanceModulation => color.map_hsl(|(hue, s, l)| (hue, s, l * fraction)),
            TransformKind::Red => Rgba { red: on_linear(color.red, |_| fraction), ..color },
            TransformKind::RedOffset => Rgba { red: on_linear(color.red, |red| red + fraction), ..color },
            TransformKind::RedModulation => Rgba { red: on_linear(color.red, |red| red * fraction), ..color },
            TransformKind::Green => Rgba { green: on_linear(color.green, |_| fraction), ..color },
            TransformKind::GreenOffset => Rgba { green: on_linear(color.green, |green| green + fraction), ..color },
            TransformKind::GreenModulation => Rgba { green: on_linear(color.green, |green| green * fraction), ..color },
            TransformKind::Blue => Rgba { blue: on_linear(color.blue, |_| fraction), ..color },
            TransformKind::BlueOffset => Rgba { blue: on_linear(color.blue, |blue| blue + fraction), ..color },
            TransformKind::BlueModulation => Rgba { blue: on_linear(color.blue, |blue| blue * fraction), ..color },
            TransformKind::Gamma => color.map(linear_to_srgb),
            TransformKind::InverseGamma => color.map(srgb_to_linear),
        }
    }
}

impl Rgba {
    fn map(self, map: impl Fn(f64) -> f64) -> Self {
        let map = |channel| map(channel).clamp(0.0, 1.0);
        Self { red: map(self.red), green: map(self.green), blue: map(self.blue), alpha: self.alpha }
    }

    fn map_linear(self, map: impl Fn(f64) -> f64) -> Self {
        self.map(|channel| on_linear(channel, &map))
    }

    fn map_hsl(self, map: impl Fn((f64, f64, f64)) -> (f64, f64, f64)) -> Self {
        let (hue, saturation, luminance) = map(to_hsl(self));
        from_hsl(hue, saturation, luminance, self.alpha)
    }

    /// The color with another opacity.
    pub fn with_alpha(self, alpha: f64) -> Self {
        Self { alpha: alpha.clamp(0.0, 1.0), ..self }
    }
}

fn on_linear(channel: f64, map: impl Fn(f64) -> f64) -> f64 {
    linear_to_srgb(map(srgb_to_linear(channel)))
}

pub(super) fn srgb_to_linear(channel: f64) -> f64 {
    if channel <= 0.040_45 {
        channel / 12.92
    } else {
        ((channel + 0.055) / 1.055).powf(2.4)
    }
}

pub(super) fn linear_to_srgb(channel: f64) -> f64 {
    let channel = channel.clamp(0.0, 1.0);
    if channel <= 0.003_130_8 {
        channel * 12.92
    } else {
        1.055 * channel.powf(1.0 / 2.4) - 0.055
    }
}

/// The luminance of a color relative to white, in linear light.
pub(super) fn relative_luminance(color: Rgba) -> f64 {
    0.2126 * srgb_to_linear(color.red) + 0.7152 * srgb_to_linear(color.green) + 0.0722 * srgb_to_linear(color.blue)
}

/// The hue in degrees, the saturation and the luminance of a color.
pub(crate) fn to_hsl(color: Rgba) -> (f64, f64, f64) {
    let Rgba { red, green, blue, .. } = color;
    let (high, low) = (red.max(green).max(blue), red.min(green).min(blue));
    let chroma = high - low;
    let luminance = (high + low) / 2.0;
    if chroma == 0.0 {
        return (0.0, 0.0, luminance);
    }
    let sector = if high == red {
        ((green - blue) / chroma).rem_euclid(6.0)
    } else if high == green {
        (blue - red) / chroma + 2.0
    } else {
        (red - green) / chroma + 4.0
    };
    (sector * 60.0, chroma / (1.0 - (2.0 * luminance - 1.0).abs()), luminance)
}

/// The color of a hue in degrees, a saturation and a luminance; the hue wraps around.
pub(crate) fn from_hsl(hue: f64, saturation: f64, luminance: f64, alpha: f64) -> Rgba {
    let sector = hue.rem_euclid(360.0) / 60.0;
    let (saturation, luminance) = (saturation.clamp(0.0, 1.0), luminance.clamp(0.0, 1.0));
    let chroma = (1.0 - (2.0 * luminance - 1.0).abs()) * saturation;
    let second = chroma * (1.0 - (sector % 2.0 - 1.0).abs());
    let (red, green, blue) = match sector as u32 {
        0 => (chroma, second, 0.0),
        1 => (second, chroma, 0.0),
        2 => (0.0, chroma, second),
        3 => (0.0, second, chroma),
        4 => (second, 0.0, chroma),
        _ => (chroma, 0.0, second),
    };
    let base = luminance - chroma / 2.0;
    Rgba { red: red + base, green: green + base, blue: blue + base, alpha }
}
