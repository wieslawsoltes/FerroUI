use crate::{Error, Result};
use std::borrow::Cow;

/// The text of a part. Parts are UTF-8 or UTF-16 (ECMA-376 part 2, 8.1.4).
pub fn decode(bytes: &[u8]) -> Result<Cow<'_, str>> {
    let utf16 = |bytes: &[u8], unit: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| unit(*pair))
            .collect();
        Cow::Owned(String::from_utf16_lossy(&units))
    };
    match bytes {
        [0xFF, 0xFE, rest @ ..] => Ok(utf16(rest, u16::from_le_bytes)),
        [0xFE, 0xFF, rest @ ..] => Ok(utf16(rest, u16::from_be_bytes)),
        [b'<', 0, ..] => Ok(utf16(bytes, u16::from_le_bytes)),
        [0, b'<', ..] => Ok(utf16(bytes, u16::from_be_bytes)),
        _ => {
            let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
            match std::str::from_utf8(bytes) {
                Ok(text) => Ok(Cow::Borrowed(text)),
                // Some producers declare a single-byte encoding.
                Err(_) if declares_single_byte(bytes) => Ok(Cow::Owned(
                    bytes.iter().map(|&byte| char::from(byte)).collect(),
                )),
                Err(error) => Err(Error::Xml {
                    offset: error.valid_up_to(),
                    message: "the text is not valid UTF-8".into(),
                }),
            }
        }
    }
}

fn declares_single_byte(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(200)];
    let head = String::from_utf8_lossy(head).to_ascii_lowercase();
    head.contains("iso-8859-1") || head.contains("windows-1252") || head.contains("us-ascii")
}

/// Replaces the predefined entities and character references of `raw`, and the line ends of XML.
pub fn unescape(raw: &str) -> Cow<'_, str> {
    if memchr::memchr2(b'&', b'\r', raw.as_bytes()).is_none() {
        return Cow::Borrowed(raw);
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(at) = memchr::memchr2(b'&', b'\r', rest.as_bytes()) {
        out.push_str(&rest[..at]);
        if rest.as_bytes()[at] == b'\r' {
            out.push('\n');
            rest = &rest[at + 1..];
            rest = rest.strip_prefix('\n').unwrap_or(rest);
            continue;
        }
        let tail = &rest[at + 1..];
        // A reference is short: a longer run up to a semicolon is text.
        let end = tail
            .as_bytes()
            .iter()
            .take(12)
            .position(|&byte| byte == b';');
        let replaced =
            end.and_then(|end| reference(&tail[..end]).map(|character| (character, end)));
        match replaced {
            Some((character, end)) => {
                out.push(character);
                rest = &tail[end + 1..];
            }
            None => {
                out.push('&');
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    Cow::Owned(out)
}

fn reference(name: &str) -> Option<char> {
    Some(match name {
        "lt" => '<',
        "gt" => '>',
        "amp" => '&',
        "quot" => '"',
        "apos" => '\'',
        _ => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => number.parse().ok()?,
            };
            char::from_u32(code)?
        }
    })
}

/// Whether XML 1.0 allows the character in a document at all.
#[cfg(test)]
fn allowed(character: char) -> bool {
    matches!(character, '\t' | '\n' | '\r' | '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..)
}

fn escape_into(out: &mut Vec<u8>, text: &str, attribute: bool) {
    let bytes = text.as_bytes();
    let mut start = 0;
    for (index, &byte) in bytes.iter().enumerate() {
        let replacement: &[u8] = match byte {
            b'<' => b"&lt;",
            b'>' => b"&gt;",
            b'&' => b"&amp;",
            b'"' if attribute => b"&quot;",
            b'\n' if attribute => b"&#10;",
            b'\t' if attribute => b"&#9;",
            b'\r' => b"&#13;",
            0..=0x1F if byte != b'\t' && byte != b'\n' => b"",
            // U+FFFE and U+FFFF.
            0xEF if bytes[index..].starts_with(&[0xEF, 0xBF, 0xBE])
                || bytes[index..].starts_with(&[0xEF, 0xBF, 0xBF]) =>
            {
                out.extend_from_slice(&bytes[start..index]);
                start = index + 3;
                continue;
            }
            _ => continue,
        };
        out.extend_from_slice(&bytes[start..index]);
        out.extend_from_slice(replacement);
        start = index + 1;
    }
    out.extend_from_slice(&bytes[start..]);
}

/// Appends `text` to `out` as element content. Characters XML does not allow are left out.
pub fn escape_text(out: &mut Vec<u8>, text: &str) {
    escape_into(out, text, false);
}

/// Appends `text` to `out` as the value of an attribute in double quotes.
pub fn escape_attribute(out: &mut Vec<u8>, text: &str) {
    escape_into(out, text, true);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn escaped(text: &str, attribute: bool) -> String {
        let mut out = Vec::new();
        escape_into(&mut out, text, attribute);
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn references_and_line_ends_are_replaced() {
        assert_eq!(
            unescape("a &lt;b&gt; &amp;amp; &#65;&#x42;"),
            "a <b> &amp; AB"
        );
        assert_eq!(unescape("a\r\nb\rc"), "a\nb\nc");
        assert_eq!(unescape("R&D; &nope; & x"), "R&D; &nope; & x");
        assert!(matches!(unescape("plain"), Cow::Borrowed(_)));
    }

    #[test]
    fn escaping_round_trips_and_drops_what_xml_forbids() {
        let text = "<a b=\"c\">\t&\u{1}\u{FFFF}\r\n\u{1F600}";
        let expected: String = text
            .chars()
            .filter(|&character| allowed(character))
            .collect();
        assert_eq!(unescape(&escaped(text, true)), expected);
        assert_eq!(unescape(&escaped(text, false)), expected);
    }

    #[test]
    fn utf16_parts_are_decoded() {
        let bytes: Vec<u8> = "\u{FEFF}<a>ż</a>"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(decode(&bytes).unwrap(), "<a>ż</a>");
        assert!(decode(&[b'<', 0xC0, 0x20]).is_err());
    }
}
