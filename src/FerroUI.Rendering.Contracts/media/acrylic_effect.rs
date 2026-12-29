//! Pure colour math and constants for WinUI acrylic materials.

use crate::media::Color;
use std::time::Duration;

/// `sc_blurRadius`: the blur amount of the backdrop.
pub const ACRYLIC_BLUR_AMOUNT: f32 = 30.0;
/// `sc_noiseOpacity`: the opacity of the noise.
pub const ACRYLIC_NOISE_OPACITY: f32 = 0.02;
/// The duration of the cross-fade between the material and its fallback
/// colour.
pub const ACRYLIC_FALLBACK_CROSS_FADE: Duration = Duration::from_millis(167);

/// What an acrylic brush blurs (WinUI 2 `AcrylicBrushBackgroundSource`, the
/// `BackgroundSource` of `AcrylicBrush`; WinUI 3 has the backdrop only).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum AcrylicBrushBackgroundSource {
    /// What is behind the window, blurred by the platform (window acrylic).
    HostBackdrop = 0,
    /// What the window draws behind the element (in-app acrylic).
    #[default]
    Backdrop = 1,
}

// --- the colour math of WinUI --------------------------------------------------------

/// A colour in hue (degrees), saturation and value (0 to 1).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Hsv {
    h: f64,
    s: f64,
    v: f64,
}

fn rgb_to_hsv(r: f64, g: f64, b: f64) -> Hsv {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let h = if delta <= 0.0 {
        0.0
    } else if max == r {
        60.0 * (((g - b) / delta).rem_euclid(6.0))
    } else if max == g {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    let s = if max <= 0.0 { 0.0 } else { delta / max };
    Hsv { h, s, v: max }
}

fn hsv_to_rgb(hsv: Hsv) -> (f64, f64, f64) {
    let c = hsv.v * hsv.s;
    let h = hsv.h.rem_euclid(360.0) / 60.0;
    let x = c * (1.0 - (h.rem_euclid(2.0) - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = hsv.v - c;
    (r + m, g + m, b + m)
}

fn channels(color: Color) -> (f64, f64, f64) {
    (color.r as f64 / 255.0, color.g as f64 / 255.0, color.b as f64 / 255.0)
}

fn channel(value: f64) -> u8 {
    (value * 255.0).round().clamp(0.0, 255.0) as u8
}

/// `GetTintOpacityModifier`: how much of the tint opacity a colour keeps.
/// Pure white keeps 45 %, pure black 85 %, grey 90 %; the suppression grows
/// linearly with the distance of the value from 50 % and shrinks as the
/// saturation grows.
pub fn tint_opacity_modifier(tint_color: Color) -> f64 {
    const MID_POINT: f64 = 0.50;
    const WHITE_MAX_OPACITY: f64 = 0.45;
    const MID_POINT_MAX_OPACITY: f64 = 0.90;
    const BLACK_MAX_OPACITY: f64 = 0.85;

    let (r, g, b) = channels(tint_color);
    let hsv = rgb_to_hsv(r, g, b);
    let mut opacity_modifier = MID_POINT_MAX_OPACITY;
    if hsv.v != MID_POINT {
        let mut lowest_max_opacity = MID_POINT_MAX_OPACITY;
        let mut max_deviation = MID_POINT;
        if hsv.v > MID_POINT {
            lowest_max_opacity = WHITE_MAX_OPACITY;
            max_deviation = 1.0 - max_deviation;
        } else if hsv.v < MID_POINT {
            lowest_max_opacity = BLACK_MAX_OPACITY;
        }
        let mut max_opacity_suppression = MID_POINT_MAX_OPACITY - lowest_max_opacity;
        let deviation = (hsv.v - MID_POINT).abs();
        let normalized_deviation = deviation / max_deviation;
        if hsv.s > 0.0 {
            max_opacity_suppression *= (1.0 - hsv.s * 2.0).max(0.0);
        }
        let opacity_suppression = max_opacity_suppression * normalized_deviation;
        opacity_modifier = MID_POINT_MAX_OPACITY - opacity_suppression;
    }
    opacity_modifier
}

/// `GetLuminosityColor`: the colour of the luminosity blend for a tint
/// colour whose alpha is the tint opacity the user set. With a luminosity
/// opacity it is the tint colour at that opacity; without one, the tint
/// colour with its value clamped to 12.5 %..96.5 %, at an opacity mapped
/// from the tint opacity onto 15 %..103 % (at most 100 %).
pub fn luminosity_color(tint_color: Color, luminosity_opacity: Option<f64>) -> Color {
    let (r, g, b) = channels(tint_color);
    if let Some(opacity) = luminosity_opacity {
        return Color::from_argb(channel(opacity.clamp(0.0, 1.0)), tint_color.r, tint_color.g, tint_color.b);
    }
    const MIN_HSV_V: f64 = 0.125;
    const MAX_HSV_V: f64 = 0.965;
    let hsv = rgb_to_hsv(r, g, b);
    let (lr, lg, lb) = hsv_to_rgb(Hsv { v: hsv.v.clamp(MIN_HSV_V, MAX_HSV_V), ..hsv });
    const MIN_LUMINOSITY_OPACITY: f64 = 0.15;
    const MAX_LUMINOSITY_OPACITY: f64 = 1.03;
    let range = MAX_LUMINOSITY_OPACITY - MIN_LUMINOSITY_OPACITY;
    let mapped = (tint_color.a as f64 / 255.0) * range + MIN_LUMINOSITY_OPACITY;
    Color::from_argb(channel(mapped.min(1.0)), channel(lr), channel(lg), channel(lb))
}
