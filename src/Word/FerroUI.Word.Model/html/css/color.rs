//! Colours in the notations of CSS and of old HTML.

/// A colour with its opacity from 0 to 1.
pub(in crate::html) type Rgba = ([u8; 3], f32);

/// Reads a colour. `currentcolor`, `inherit` and the like are none.
pub(in crate::html) fn parse(text: &str) -> Option<Rgba> {
    let text = text.trim();
    if let Some(digits) = text.strip_prefix('#') {
        return hex(digits);
    }
    if text.eq_ignore_ascii_case("transparent") {
        return Some(([0; 3], 0.0));
    }
    let Some((name, rest)) = text.split_once('(') else {
        return named(text).or_else(|| system(text)).map(|rgb| (rgb, 1.0));
    };
    let name = name.trim().to_ascii_lowercase();
    let list = rest.trim_end().trim_end_matches(')');
    let parts: Vec<&str> = list
        .split(|char: char| char == ',' || char == '/' || char.is_ascii_whitespace())
        .filter(|part| !part.is_empty())
        .collect();
    let name = name.strip_suffix('a').unwrap_or(&name);
    match name {
        "rgb" => {
            let part = |index: usize| {
                let (value, is_share) = number(parts.get(index)?)?;
                let value = if is_share {
                    value * 255.0 / 100.0
                } else {
                    value
                };
                Some(value.round().clamp(0.0, 255.0) as u8)
            };
            Some(([part(0)?, part(1)?, part(2)?], alpha(parts.get(3))))
        }
        "hsl" | "hwb" => {
            let hue = angle(parts.first()?)?;
            let one = number(parts.get(1)?)?.0 / 100.0;
            let two = number(parts.get(2)?)?.0 / 100.0;
            let (one, two) = (one.clamp(0.0, 1.0), two.clamp(0.0, 1.0));
            let rgb = if name == "hsl" {
                crate::resolve::from_hsl(hue, one, two)
            } else if one + two >= 1.0 {
                [(one / (one + two) * 255.0).round() as u8; 3]
            } else {
                crate::resolve::from_hsl(hue, 1.0, 0.5).map(|part| {
                    let part = f64::from(part) / 255.0 * (1.0 - one - two) + one;
                    (part * 255.0).round() as u8
                })
            };
            Some((rgb, alpha(parts.get(3))))
        }
        "lch" | "oklch" => perceived(name == "oklch", true, &parts),
        "lab" | "oklab" => perceived(name == "oklab", false, &parts),
        "color" => {
            // Spaces close to that of screens are taken for it.
            let linear = parts.first()?.eq_ignore_ascii_case("srgb-linear");
            let part = |index: usize| {
                let (value, is_share) = number(parts.get(index)?)?;
                let value = if is_share { value / 100.0 } else { value };
                let value = if linear { gamma(value) } else { value };
                Some((value * 255.0).round().clamp(0.0, 255.0) as u8)
            };
            Some(([part(1)?, part(2)?, part(3)?], alpha(parts.get(4))))
        }
        _ => None,
    }
}

/// A number, and whether it is a percentage. `none` is zero.
fn number(text: &str) -> Option<(f64, bool)> {
    if text.eq_ignore_ascii_case("none") {
        return Some((0.0, false));
    }
    let (digits, is_share) = match text.strip_suffix('%') {
        Some(digits) => (digits, true),
        None => (text, false),
    };
    let value: f64 = digits.parse().ok()?;
    value.is_finite().then_some((value, is_share))
}

fn alpha(text: Option<&&str>) -> f32 {
    let alpha = text.and_then(|text| number(text));
    alpha.map_or(1.0, |(value, is_share)| {
        let value = if is_share { value / 100.0 } else { value };
        value.clamp(0.0, 1.0) as f32
    })
}

fn angle(text: &str) -> Option<f64> {
    let digits = text.trim_end_matches(|char: char| char.is_ascii_alphabetic());
    let value: f64 = if digits.is_empty() {
        return number(text).map(|n| n.0);
    } else {
        digits.parse().ok()?
    };
    let degrees = match &text[digits.len()..] {
        "" | "deg" => value,
        "grad" => value * 0.9,
        "rad" => value.to_degrees(),
        "turn" => value * 360.0,
        _ => return None,
    };
    degrees.is_finite().then(|| degrees.rem_euclid(360.0))
}

/// `lab`, `lch`, `oklab` and `oklch`.
fn perceived(is_ok: bool, is_polar: bool, parts: &[&str]) -> Option<Rgba> {
    let (light, is_share) = number(parts.first()?)?;
    let light = match (is_ok, is_share) {
        (true, true) => light / 100.0,
        _ => light,
    };
    let axis = |index: usize, whole: f64| {
        let (value, is_share) = number(parts.get(index)?)?;
        Some(if is_share {
            value / 100.0 * whole
        } else {
            value
        })
    };
    let whole = match (is_ok, is_polar) {
        (true, _) => 0.4,
        (false, true) => 150.0,
        (false, false) => 125.0,
    };
    let (a, b) = if is_polar {
        let (chroma, hue) = (axis(1, whole)?, angle(parts.get(2)?)?.to_radians());
        (chroma * hue.cos(), chroma * hue.sin())
    } else {
        (axis(1, whole)?, axis(2, whole)?)
    };
    let linear = if is_ok {
        let long = (light + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
        let middle = (light - 0.105_561_35 * a - 0.063_854_17 * b).powi(3);
        let short = (light - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
        [
            4.076_741_7 * long - 3.307_711_6 * middle + 0.230_969_93 * short,
            -1.268_438 * long + 2.609_757_4 * middle - 0.341_319_4 * short,
            -0.004_196_09 * long - 0.703_418_6 * middle + 1.707_614_7 * short,
        ]
    } else {
        let y = (light + 16.0) / 116.0;
        let cubed = |value: f64| {
            if value > 6.0 / 29.0 {
                value.powi(3)
            } else {
                (value - 4.0 / 29.0) * 108.0 / 841.0
            }
        };
        // The white of paper under light of 5000 kelvin.
        let x = 0.964_22 * cubed(y + a / 500.0);
        let z = 0.825_21 * cubed(y - b / 200.0);
        let y = cubed(y);
        [
            3.133_856_1 * x - 1.616_866_7 * y - 0.490_614_6 * z,
            -0.978_768_4 * x + 1.916_141_5 * y + 0.033_454 * z,
            0.071_945_3 * x - 0.228_991_4 * y + 1.405_242_7 * z,
        ]
    };
    let rgb = linear.map(|part| (gamma(part) * 255.0).round().clamp(0.0, 255.0) as u8);
    Some((rgb, alpha(parts.get(3))))
}

fn gamma(part: f64) -> f64 {
    if part <= 0.003_130_8 {
        part * 12.92
    } else {
        1.055 * part.powf(1.0 / 2.4) - 0.055
    }
}

fn hex(digits: &str) -> Option<Rgba> {
    if !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    let digit = |index: usize| u8::from_str_radix(&digits[index..=index], 16).ok();
    let pair = |index: usize| u8::from_str_radix(&digits[index..index + 2], 16).ok();
    let part = |value: u8| f32::from(value) / 255.0;
    match digits.len() {
        3 => Some(([digit(0)? * 17, digit(1)? * 17, digit(2)? * 17], 1.0)),
        4 => Some((
            [digit(0)? * 17, digit(1)? * 17, digit(2)? * 17],
            part(digit(3)? * 17),
        )),
        6 => Some(([pair(0)?, pair(2)?, pair(4)?], 1.0)),
        8 => Some(([pair(0)?, pair(2)?, pair(4)?], part(pair(6)?))),
        _ => None,
    }
}

/// A colour in an attribute of old HTML: digits without a sign count too.
pub(in crate::html) fn parse_old(text: &str) -> Option<[u8; 3]> {
    let text = text.trim();
    parse(text)
        .or_else(|| hex(text).filter(|_| matches!(text.len(), 3 | 6)))
        .filter(|(_, alpha)| *alpha > 0.0)
        .map(|(rgb, _)| rgb)
}

/// A colour by its name.
pub(in crate::html) fn named(name: &str) -> Option<[u8; 3]> {
    let name = name.to_ascii_lowercase();
    let index = NAMES
        .binary_search_by_key(&&*name, |(known, _)| known)
        .ok()?;
    let rgb = NAMES[index].1;
    Some([(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8])
}

/// The colours of the user's system, as they are where nobody changed them.
fn system(name: &str) -> Option<[u8; 3]> {
    Some(match &*name.to_ascii_lowercase() {
        "windowtext" | "canvastext" | "buttontext" | "infotext" | "menutext" | "fieldtext" => {
            [0; 3]
        }
        "window" | "canvas" | "field" => [255; 3],
        "buttonface" | "threedface" | "menu" => [0xF0; 3],
        "highlight" => [0, 0x78, 0xD7],
        "highlighttext" => [255; 3],
        "graytext" => [0x6D; 3],
        "linktext" => [0, 0, 0xEE],
        _ => return None,
    })
}

static NAMES: [(&str, u32); 148] = [
    ("aliceblue", 0xF0F8FF),
    ("antiquewhite", 0xFAEBD7),
    ("aqua", 0x00FFFF),
    ("aquamarine", 0x7FFFD4),
    ("azure", 0xF0FFFF),
    ("beige", 0xF5F5DC),
    ("bisque", 0xFFE4C4),
    ("black", 0x000000),
    ("blanchedalmond", 0xFFEBCD),
    ("blue", 0x0000FF),
    ("blueviolet", 0x8A2BE2),
    ("brown", 0xA52A2A),
    ("burlywood", 0xDEB887),
    ("cadetblue", 0x5F9EA0),
    ("chartreuse", 0x7FFF00),
    ("chocolate", 0xD2691E),
    ("coral", 0xFF7F50),
    ("cornflowerblue", 0x6495ED),
    ("cornsilk", 0xFFF8DC),
    ("crimson", 0xDC143C),
    ("cyan", 0x00FFFF),
    ("darkblue", 0x00008B),
    ("darkcyan", 0x008B8B),
    ("darkgoldenrod", 0xB8860B),
    ("darkgray", 0xA9A9A9),
    ("darkgreen", 0x006400),
    ("darkgrey", 0xA9A9A9),
    ("darkkhaki", 0xBDB76B),
    ("darkmagenta", 0x8B008B),
    ("darkolivegreen", 0x556B2F),
    ("darkorange", 0xFF8C00),
    ("darkorchid", 0x9932CC),
    ("darkred", 0x8B0000),
    ("darksalmon", 0xE9967A),
    ("darkseagreen", 0x8FBC8F),
    ("darkslateblue", 0x483D8B),
    ("darkslategray", 0x2F4F4F),
    ("darkslategrey", 0x2F4F4F),
    ("darkturquoise", 0x00CED1),
    ("darkviolet", 0x9400D3),
    ("deeppink", 0xFF1493),
    ("deepskyblue", 0x00BFFF),
    ("dimgray", 0x696969),
    ("dimgrey", 0x696969),
    ("dodgerblue", 0x1E90FF),
    ("firebrick", 0xB22222),
    ("floralwhite", 0xFFFAF0),
    ("forestgreen", 0x228B22),
    ("fuchsia", 0xFF00FF),
    ("gainsboro", 0xDCDCDC),
    ("ghostwhite", 0xF8F8FF),
    ("gold", 0xFFD700),
    ("goldenrod", 0xDAA520),
    ("gray", 0x808080),
    ("green", 0x008000),
    ("greenyellow", 0xADFF2F),
    ("grey", 0x808080),
    ("honeydew", 0xF0FFF0),
    ("hotpink", 0xFF69B4),
    ("indianred", 0xCD5C5C),
    ("indigo", 0x4B0082),
    ("ivory", 0xFFFFF0),
    ("khaki", 0xF0E68C),
    ("lavender", 0xE6E6FA),
    ("lavenderblush", 0xFFF0F5),
    ("lawngreen", 0x7CFC00),
    ("lemonchiffon", 0xFFFACD),
    ("lightblue", 0xADD8E6),
    ("lightcoral", 0xF08080),
    ("lightcyan", 0xE0FFFF),
    ("lightgoldenrodyellow", 0xFAFAD2),
    ("lightgray", 0xD3D3D3),
    ("lightgreen", 0x90EE90),
    ("lightgrey", 0xD3D3D3),
    ("lightpink", 0xFFB6C1),
    ("lightsalmon", 0xFFA07A),
    ("lightseagreen", 0x20B2AA),
    ("lightskyblue", 0x87CEFA),
    ("lightslategray", 0x778899),
    ("lightslategrey", 0x778899),
    ("lightsteelblue", 0xB0C4DE),
    ("lightyellow", 0xFFFFE0),
    ("lime", 0x00FF00),
    ("limegreen", 0x32CD32),
    ("linen", 0xFAF0E6),
    ("magenta", 0xFF00FF),
    ("maroon", 0x800000),
    ("mediumaquamarine", 0x66CDAA),
    ("mediumblue", 0x0000CD),
    ("mediumorchid", 0xBA55D3),
    ("mediumpurple", 0x9370DB),
    ("mediumseagreen", 0x3CB371),
    ("mediumslateblue", 0x7B68EE),
    ("mediumspringgreen", 0x00FA9A),
    ("mediumturquoise", 0x48D1CC),
    ("mediumvioletred", 0xC71585),
    ("midnightblue", 0x191970),
    ("mintcream", 0xF5FFFA),
    ("mistyrose", 0xFFE4E1),
    ("moccasin", 0xFFE4B5),
    ("navajowhite", 0xFFDEAD),
    ("navy", 0x000080),
    ("oldlace", 0xFDF5E6),
    ("olive", 0x808000),
    ("olivedrab", 0x6B8E23),
    ("orange", 0xFFA500),
    ("orangered", 0xFF4500),
    ("orchid", 0xDA70D6),
    ("palegoldenrod", 0xEEE8AA),
    ("palegreen", 0x98FB98),
    ("paleturquoise", 0xAFEEEE),
    ("palevioletred", 0xDB7093),
    ("papayawhip", 0xFFEFD5),
    ("peachpuff", 0xFFDAB9),
    ("peru", 0xCD853F),
    ("pink", 0xFFC0CB),
    ("plum", 0xDDA0DD),
    ("powderblue", 0xB0E0E6),
    ("purple", 0x800080),
    ("rebeccapurple", 0x663399),
    ("red", 0xFF0000),
    ("rosybrown", 0xBC8F8F),
    ("royalblue", 0x4169E1),
    ("saddlebrown", 0x8B4513),
    ("salmon", 0xFA8072),
    ("sandybrown", 0xF4A460),
    ("seagreen", 0x2E8B57),
    ("seashell", 0xFFF5EE),
    ("sienna", 0xA0522D),
    ("silver", 0xC0C0C0),
    ("skyblue", 0x87CEEB),
    ("slateblue", 0x6A5ACD),
    ("slategray", 0x708090),
    ("slategrey", 0x708090),
    ("snow", 0xFFFAFA),
    ("springgreen", 0x00FF7F),
    ("steelblue", 0x4682B4),
    ("tan", 0xD2B48C),
    ("teal", 0x008080),
    ("thistle", 0xD8BFD8),
    ("tomato", 0xFF6347),
    ("turquoise", 0x40E0D0),
    ("violet", 0xEE82EE),
    ("wheat", 0xF5DEB3),
    ("white", 0xFFFFFF),
    ("whitesmoke", 0xF5F5F5),
    ("yellow", 0xFFFF00),
    ("yellowgreen", 0x9ACD32),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(text: &str) -> Option<[u8; 3]> {
        parse(text).map(|(rgb, _)| rgb)
    }

    #[test]
    fn every_notation_gives_its_colour() {
        assert!(NAMES.windows(2).all(|pair| pair[0].0 < pair[1].0));
        assert_eq!(rgb("RebeccaPurple"), Some([0x66, 0x33, 0x99]));
        assert_eq!(rgb("#f80"), Some([255, 136, 0]));
        assert_eq!(rgb(" #FF8800 "), Some([255, 136, 0]));
        assert_eq!(rgb("rgb(255, 136, 0)"), Some([255, 136, 0]));
        assert_eq!(rgb("rgb(100% 50% 0% / 40%)"), Some([255, 128, 0]));
        assert_eq!(parse("rgba(1,2,3,0.5)"), Some(([1, 2, 3], 0.5)));
        assert_eq!(parse("transparent").map(|color| color.1), Some(0.0));
        assert_eq!(rgb("hsl(120deg, 100%, 25%)"), Some([0, 128, 0]));
        assert_eq!(rgb("hwb(0 0% 0%)"), Some([255, 0, 0]));
        assert_eq!(rgb("oklch(0 0 0)"), Some([0, 0, 0]));
        let red = rgb("oklch(0.628 0.2577 29.23)").unwrap_or_default();
        assert!(red[0] > 250 && red[1] < 8 && red[2] < 8, "{red:?}");
        let red = rgb("lab(54.29 80.81 69.89)").unwrap_or_default();
        assert!(red[0] > 250 && red[1] < 8 && red[2] < 8, "{red:?}");
        assert_eq!(rgb("color(srgb 1 0 0)"), Some([255, 0, 0]));
        assert_eq!(rgb("windowtext"), Some([0, 0, 0]));
        for broken in [
            "#ff",
            "rgb(1,2)",
            "rgb(",
            "#ggg",
            "hsl()",
            "currentcolor",
            "",
            "(",
            "lab(1",
        ] {
            assert_eq!(parse(broken), None, "{broken}");
        }
        assert_eq!(parse_old("FF0000"), Some([255, 0, 0]));
    }
}
