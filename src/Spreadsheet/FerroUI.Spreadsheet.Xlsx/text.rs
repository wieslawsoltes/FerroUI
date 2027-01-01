//! Attributes, numbers and texts as SpreadsheetML writes them.

use ferroui_openxml::{Element, Ns, SmallStr};
use ferroui_spreadsheet_core::formula::{parse_formula, Expression};
use ferroui_spreadsheet_core::{CellRef, RangeRef};
use std::borrow::Cow;
use std::fmt::Write as _;
use std::str::FromStr;
use std::sync::Arc;

/// The namespace of the formulas and ranges in extensions, which Excel gives the prefix `xm`.
pub(crate) const XM: Ns = Ns::XNE;

/// An `xsd:boolean`: `1`, `true`, `0` or `false`.
pub(crate) fn parse_flag(text: &str) -> bool {
    matches!(text, "1" | "true" | "on")
}

/// Reads the attributes of an element, which are in no namespace.
pub(crate) trait Attributes {
    fn flag(&self, name: &str, default: bool) -> bool;
    /// A number or an address; `None` where the attribute is missing or is none.
    fn parsed<T: FromStr>(&self, name: &str) -> Option<T>;
    fn shared(&self, name: &str) -> Option<Arc<str>>;
    /// The ranges of a `sqref`.
    fn ranges(&self, name: &str) -> Vec<RangeRef>;
}

impl Attributes for Element {
    fn flag(&self, name: &str, default: bool) -> bool {
        self.attr_ns(Ns::NONE, name).map_or(default, parse_flag)
    }

    fn parsed<T: FromStr>(&self, name: &str) -> Option<T> {
        self.attr_ns(Ns::NONE, name)?.trim().parse().ok()
    }

    fn shared(&self, name: &str) -> Option<Arc<str>> {
        self.attr_ns(Ns::NONE, name).map(|text| decode_text(text).as_ref().into())
    }

    fn ranges(&self, name: &str) -> Vec<RangeRef> {
        self.attr_ns(Ns::NONE, name).map(parse_ranges).unwrap_or_default()
    }
}

pub(crate) fn parse_ranges(text: &str) -> Vec<RangeRef> {
    text.split_ascii_whitespace().filter_map(|range| range.parse().ok()).collect()
}

pub(crate) fn ranges_text(ranges: &[RangeRef]) -> String {
    let mut text = String::new();
    for range in ranges {
        let _ = write!(text, "{}{}", if text.is_empty() { "" } else { " " }, range_text(*range));
    }
    text
}

/// A range as the attributes of a file have it, where whole columns are written as `A1:B1048576`.
pub(crate) fn range_text(range: RangeRef) -> String {
    if range.is_single_cell() { range.start.to_string() } else { format!("{}:{}", range.start, range.end) }
}

/// Builds elements; values that are the default of the schema are left out.
pub(crate) trait Build: Sized {
    fn x(local: &str) -> Self;
    fn set(&mut self, name: &str, value: impl Into<SmallStr>);
    fn set_flag(&mut self, name: &str, value: bool, default: bool);
    fn set_number(&mut self, name: &str, value: f64);
    fn set_text(&mut self, name: &str, value: &str);
}

impl Build for Element {
    fn x(local: &str) -> Self {
        Self::new(Ns::X, local)
    }

    fn set(&mut self, name: &str, value: impl Into<SmallStr>) {
        self.set_attr(Ns::NONE, name, value);
    }

    fn set_flag(&mut self, name: &str, value: bool, default: bool) {
        if value == default {
            self.remove_attr(Ns::NONE, name);
        } else {
            self.set(name, if value { "1" } else { "0" });
        }
    }

    fn set_number(&mut self, name: &str, value: f64) {
        self.set(name, number_text(value));
    }

    /// A text that is left out where it is empty.
    fn set_text(&mut self, name: &str, value: &str) {
        if value.is_empty() {
            self.remove_attr(Ns::NONE, name);
        } else {
            self.set(name, encode_text(value));
        }
    }
}

/// An element with only a text.
pub(crate) fn text_element(ns: Ns, local: &str, text: &str) -> Element {
    Element::new(ns, local).with_text(encode_text(text))
}

/// The shortest text that reads as the number again.
pub(crate) fn number_text(number: f64) -> String {
    let mut text = Vec::new();
    push_number(&mut text, number);
    String::from_utf8(text).unwrap_or_default()
}

pub(crate) fn push_number(out: &mut Vec<u8>, number: f64) {
    if number.fract() == 0.0 && number.abs() < 1e15 {
        if number < 0.0 {
            out.push(b'-');
        }
        push_integer(out, number.abs() as u64);
        return;
    }
    if !number.is_finite() {
        out.push(b'0');
        return;
    }
    let mut buffer = ryu::Buffer::new();
    let text = buffer.format_finite(number);
    let text = text.strip_suffix(".0").unwrap_or(text);
    out.extend_from_slice(text.as_bytes());
}

pub(crate) fn push_integer(out: &mut Vec<u8>, mut number: u64) {
    let mut digits = [0u8; 20];
    let mut at = digits.len();
    loop {
        at -= 1;
        digits[at] = b'0' + (number % 10) as u8;
        number /= 10;
        if number == 0 {
            break;
        }
    }
    out.extend_from_slice(&digits[at..]);
}

/// Texts write characters that XML cannot have as `_x0007_`.
pub(crate) fn decode_text(text: &str) -> Cow<'_, str> {
    if !text.contains("_x") {
        return Cow::Borrowed(text);
    }
    let code = |rest: &str| {
        let digits = rest.strip_prefix("_x")?.get(..5)?.strip_suffix('_')?;
        digits.bytes().all(|byte| byte.is_ascii_hexdigit()).then(|| u16::from_str_radix(digits, 16).ok())?
    };
    let mut units = Vec::new();
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("_x") {
        let Some(unit) = code(&rest[at..]) else {
            flush(&mut result, &mut units);
            result.push_str(&rest[..at + 2]);
            rest = &rest[at + 2..];
            continue;
        };
        if at > 0 {
            flush(&mut result, &mut units);
            result.push_str(&rest[..at]);
        }
        units.push(unit);
        rest = &rest[at + 7..];
    }
    flush(&mut result, &mut units);
    result.push_str(rest);
    Cow::Owned(result)
}

/// A character beyond the first 65536 is two codes that follow each other.
fn flush(result: &mut String, units: &mut Vec<u16>) {
    result.extend(char::decode_utf16(units.drain(..)).map(|character| character.unwrap_or('\u{FFFD}')));
}

const fn is_forbidden(character: char) -> bool {
    matches!(character, '\0'..='\x08' | '\x0B' | '\x0C' | '\r' | '\x0E'..='\x1F' | '\u{FFFE}' | '\u{FFFF}')
}

pub(crate) fn encode_text(text: &str) -> Cow<'_, str> {
    let reads_as_code = |text: &str| matches!(decode_text(text), Cow::Owned(decoded) if decoded != text);
    if !text.contains(is_forbidden) && !reads_as_code(text) {
        return Cow::Borrowed(text);
    }
    let mut result = String::with_capacity(text.len() + 8);
    for (at, character) in text.char_indices() {
        if is_forbidden(character) || (character == '_' && text[at..].starts_with("_x") && reads_as_code(&text[at..])) {
            let _ = write!(result, "_x{:04X}_", u32::from(character));
        } else {
            result.push(character);
        }
    }
    Cow::Owned(result)
}

/// The formula of a file. One that is not understood is kept as it is.
pub(crate) fn read_formula(text: &str) -> Expression {
    parse_formula(text).unwrap_or_else(|_| Expression::Unknown(text.into()))
}

/// A formula, if the element has one.
pub(crate) fn formula_of(element: &Element) -> Option<Arc<Expression>> {
    let text = element.text();
    (!text.trim().is_empty()).then(|| Arc::new(read_formula(&text)))
}

/// Reads `B7` without a detour over other forms of addresses.
pub(crate) fn parse_cell(text: &str) -> Option<CellRef> {
    let bytes = text.as_bytes();
    let letters = bytes.iter().take_while(|byte| byte.is_ascii_uppercase()).count();
    if letters == 0 || letters > 3 || bytes.len() == letters || bytes.len() > letters + 7 {
        return text.parse().ok();
    }
    let column = bytes[..letters].iter().fold(0, |column, byte| column * 26 + u32::from(byte - b'A') + 1);
    let mut row = 0;
    for byte in &bytes[letters..] {
        if !byte.is_ascii_digit() {
            return None;
        }
        row = row * 10 + u32::from(byte - b'0');
    }
    let is_inside = (1..=ferroui_spreadsheet_core::MAX_ROWS).contains(&row) && column <= ferroui_spreadsheet_core::MAX_COLUMNS;
    is_inside.then(|| CellRef::new(row - 1, column - 1))
}

/// A color such as `FF336699`.
pub(crate) fn hex_color(text: &str) -> Option<u32> {
    u32::from_str_radix(text.trim(), 16).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_keep_characters_that_xml_cannot_have() {
        for text in ["plain", "a\u{7}b", "line\r\nnext", "_x0041_", "_x", "x_x00", "_x005F_", "\u{1F600}", "a_x000D_b"] {
            let encoded = encode_text(text);
            assert!(!encoded.contains(is_forbidden), "{encoded}");
            assert_eq!(decode_text(&encoded), text);
        }
        assert_eq!(decode_text("a_x000D_\nb"), "a\r\nb");
        assert_eq!(decode_text("_xD83D__xDE00_"), "\u{1F600}");
        assert_eq!(encode_text("a_x0041_"), "a_x005F_x0041_");
        assert_eq!(decode_text("ä_xZZZZ_"), "ä_xZZZZ_");
    }

    #[test]
    fn numbers_are_short_and_exact() {
        for (number, text) in [(1.0, "1"), (-12.5, "-12.5"), (0.1, "0.1"), (1e300, "1e300"), (123_456_789_012.0, "123456789012"), (0.0, "0")] {
            assert_eq!(number_text(number), text);
        }
        let number = 0.1 + 0.2;
        assert_eq!(number_text(number).parse(), Ok(number));
    }

    #[test]
    fn cells_are_read_up_to_the_last_one() {
        assert_eq!(parse_cell("A1"), Some(CellRef::new(0, 0)));
        assert_eq!(parse_cell("XFD1048576"), Some(CellRef::new(1_048_575, 16_383)));
        for text in ["", "A", "1", "XFE1", "A0", "A1048577", "A1x", "AAAA1"] {
            assert_eq!(parse_cell(text), None, "{text}");
        }
        assert_eq!(parse_cell("$B$2"), Some(CellRef::new(1, 1)));
    }
}
