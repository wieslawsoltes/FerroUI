//! The measures and the simple types of the markup.
//!
//! Lengths stay the integers the formats use: EMU in drawings, twentieths of a point (twips) in
//! text, half-points for font sizes. Both forms of a measure are read: the plain number of the
//! Transitional form, and the number with a unit of the Strict form (`12pt`, `1.5in`).

pub const EMU_PER_INCH: i64 = 914_400;
pub const EMU_PER_CENTIMETER: i64 = 360_000;
pub const EMU_PER_POINT: i64 = 12_700;
pub const EMU_PER_TWIP: i64 = 635;
/// A device-independent pixel: 1/96 inch.
pub const EMU_PER_PIXEL: i64 = 9_525;
pub const TWIPS_PER_INCH: i32 = 1_440;
pub const TWIPS_PER_POINT: i32 = 20;

pub fn emu_to_pixels(emu: i64) -> f64 {
    emu as f64 / EMU_PER_PIXEL as f64
}

pub fn pixels_to_emu(pixels: f64) -> i64 {
    (pixels * EMU_PER_PIXEL as f64).round() as i64
}

pub fn twips_to_pixels(twips: i32) -> f64 {
    f64::from(twips) / 15.0
}

pub fn pixels_to_twips(pixels: f64) -> i32 {
    (pixels * 15.0).round() as i32
}

/// A switch (`ST_OnOff`): an element without a value is on.
pub fn on_off(value: Option<&str>) -> bool {
    !matches!(value, Some("0" | "false" | "off" | "f"))
}

/// The points of a length with a unit; `None` for a plain number.
fn points(text: &str) -> Option<f64> {
    let (number, unit) = text.split_at_checked(text.len().checked_sub(2)?)?;
    let scale = match unit {
        "pt" => 1.0,
        "in" => 72.0,
        "cm" => 72.0 / 2.54,
        "mm" => 7.2 / 2.54,
        "pc" | "pi" => 12.0,
        "px" => 0.75,
        _ => return None,
    };
    Some(number.trim().parse::<f64>().ok()? * scale)
}

fn measure(text: &str, per_point: f64) -> Option<f64> {
    let text = text.trim();
    match points(text) {
        Some(points) => Some(points * per_point),
        None => text.parse::<f64>().ok(),
    }
    .filter(|value| value.is_finite())
}

/// A length in twips.
pub fn twips(text: &str) -> Option<i32> {
    measure(text, 20.0).map(|value| value.round() as i32)
}

/// A font size or a raise in half-points.
pub fn half_points(text: &str) -> Option<i32> {
    measure(text, 2.0).map(|value| value.round() as i32)
}

/// A length in EMU.
pub fn emu(text: &str) -> Option<i64> {
    measure(text, EMU_PER_POINT as f64).map(|value| value.round() as i64)
}

/// A percentage in thousandths of a percent: `50000` and `50%` are the same.
pub fn percent(text: &str) -> Option<i32> {
    let text = text.trim();
    let value = match text.strip_suffix('%') {
        Some(number) => number.trim().parse::<f64>().ok()? * 1000.0,
        None => text.parse::<f64>().ok()?,
    };
    value.is_finite().then(|| value.round() as i32)
}

/// A colour as six hexadecimal digits. `auto` is `None`.
pub fn hex_color(text: &str) -> Option<[u8; 3]> {
    let text = text.trim().trim_start_matches('#');
    if text.len() < 6 || !text.is_ascii() {
        return None;
    }
    let digits = &text[text.len() - 6..];
    let value = u32::from_str_radix(digits, 16).ok()?;
    Some([(value >> 16) as u8, (value >> 8) as u8, value as u8])
}

pub fn format_hex_color(color: [u8; 3]) -> String {
    let [red, green, blue] = color;
    format!("{red:02X}{green:02X}{blue:02X}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_are_read_with_and_without_units() {
        assert_eq!(twips("240"), Some(240));
        assert_eq!(twips("-12pt"), Some(-240));
        assert_eq!(twips("1in"), Some(1440));
        assert_eq!(twips("2.54cm"), Some(1440));
        assert_eq!(twips("1.5"), Some(2));
        assert_eq!(half_points("11.5pt"), Some(23));
        assert_eq!(emu("1in"), Some(EMU_PER_INCH));
        assert_eq!(emu("914400"), Some(EMU_PER_INCH));
        assert_eq!(twips("wide"), None);
        assert_eq!(twips("ż"), None);
        assert_eq!(percent("50%"), percent("50000"));
    }

    #[test]
    fn colours_and_switches_are_read() {
        assert_eq!(hex_color("FF8000"), Some([255, 128, 0]));
        assert_eq!(hex_color("auto"), None);
        assert_eq!(format_hex_color([255, 128, 0]), "FF8000");
        assert!(on_off(None) && on_off(Some("1")) && !on_off(Some("false")));
    }
}
