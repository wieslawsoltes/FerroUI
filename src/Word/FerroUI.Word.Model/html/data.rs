//! Addresses: those with `data:`, those that need another one in front of them, and the signs
//! that are written with a percent sign.

use std::borrow::Cow;

const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub(super) fn to_base64(data: &[u8], out: &mut String) {
    out.reserve(data.len() * 4 / 3 + 4);
    for part in data.chunks(3) {
        let byte = |index: usize| u32::from(part.get(index).copied().unwrap_or(0));
        let bits = byte(0) << 16 | byte(1) << 8 | byte(2);
        for index in 0..4 {
            out.push(if index <= part.len() {
                char::from(SIGNS[(bits >> (18 - index * 6)) as usize & 63])
            } else {
                '='
            });
        }
    }
}

/// The data that a text stands for. Signs that do not belong there are passed over.
pub(super) fn from_base64(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut count) = (0u32, 0);
    for byte in text.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            _ => continue,
        };
        bits = bits << 6 | u32::from(value);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    out
}

/// Whether an address says how to get to it, such as `https:`.
fn has_scheme(address: &str) -> bool {
    address.split_once(':').is_some_and(|(scheme, _)| {
        scheme.starts_with(|char: char| char.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|char| char.is_ascii_alphanumeric() || matches!(char, '+' | '-' | '.'))
    })
}

/// An address as it is from the place of another one.
pub(super) fn join<'a>(base: &str, address: &'a str) -> Cow<'a, str> {
    if has_scheme(address) || !has_scheme(base) {
        return Cow::Borrowed(address);
    }
    let base = base.split(['?', '#']).next().unwrap_or(base);
    let scheme = base.find(':').map_or(0, |at| at + 1);
    let host = if base[scheme..].starts_with("//") {
        let start = scheme + 2;
        base[start..].find('/').map_or(base.len(), |at| start + at)
    } else {
        scheme
    };
    if address.starts_with("//") {
        return Cow::Owned(format!("{}{address}", &base[..scheme]));
    }
    if address.is_empty() || address.starts_with(['?', '#']) {
        return Cow::Owned(format!("{base}{address}"));
    }
    let end = address.find(['?', '#']).unwrap_or(address.len());
    let (path, rest) = address.split_at(end);
    let folder = if path.starts_with('/') {
        ""
    } else {
        let folder = &base[host..];
        &folder[..folder.rfind('/').unwrap_or(0)]
    };
    let mut parts: Vec<&str> = folder.split('/').filter(|part| !part.is_empty()).collect();
    for part in path.trim_start_matches('/').split('/') {
        match part {
            "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    Cow::Owned(format!("{}/{}{rest}", &base[..host], parts.join("/")))
}

/// The data and the content type of a `data:` address.
pub(super) fn from_address(address: &str) -> Option<(Vec<u8>, String)> {
    let start = address.get(..5)?;
    if !start.eq_ignore_ascii_case("data:") {
        return None;
    }
    let (head, data) = address[5..].split_once(',')?;
    let mut parts = head.split(';');
    let kind = parts.next().unwrap_or("").trim().to_ascii_lowercase();
    let is_base64 = parts.any(|part| part.trim().eq_ignore_ascii_case("base64"));
    let data = if is_base64 {
        from_base64(&decoded(data))
    } else {
        decoded_bytes(data)
    };
    Some((data, kind))
}

fn decoded_bytes(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(byte) = bytes.get(at) {
        let value = (*byte == b'%')
            .then(|| text.get(at + 1..at + 3))
            .flatten()
            .filter(|digits| digits.bytes().all(|digit| digit.is_ascii_hexdigit()))
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        match value {
            Some(value) => {
                out.push(value);
                at += 3;
            }
            None => {
                out.push(*byte);
                at += 1;
            }
        }
    }
    out
}

/// A part of an address with the signs that `%20` and the like stand for.
pub(super) fn decoded(text: &str) -> Cow<'_, str> {
    if !text.contains('%') {
        return Cow::Borrowed(text);
    }
    match String::from_utf8(decoded_bytes(text)) {
        Ok(text) => Cow::Owned(text),
        Err(_) => Cow::Borrowed(text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_goes_through_addresses() {
        for data in [&b""[..], b"a", b"ab", b"abc", b"\x00\xFF\x80abcd"] {
            let mut text = String::new();
            to_base64(data, &mut text);
            assert_eq!(text.len() % 4, 0);
            assert_eq!(from_base64(&text), data);
        }
        let (data, kind) = from_address("DATA:image/png;base64,YWJj%0AZA==").unwrap();
        assert_eq!((&*data, &*kind), (&b"abcd"[..], "image/png"));
        let (data, kind) = from_address("data:image/svg+xml;utf8,%3Csvg a='é'>").unwrap();
        assert_eq!(
            (&*data, &*kind),
            ("<svg a='é'>".as_bytes(), "image/svg+xml")
        );
        assert_eq!(from_address("http://a,b"), None);
        assert_eq!(decoded("a%20b%"), "a b%");
        assert_eq!(decoded("%ff"), "%ff");
    }

    #[test]
    fn addresses_are_joined() {
        let base = "https://a.org/b/c?d#e";
        for (address, whole) in [
            ("f", "https://a.org/b/f"),
            ("../f/./g?h=/../i", "https://a.org/f/g?h=/../i"),
            ("../../../f/", "https://a.org/f/"),
            ("/f", "https://a.org/f"),
            ("//b.org/f", "https://b.org/f"),
            ("?f", "https://a.org/b/c?f"),
            ("mailto:f", "mailto:f"),
        ] {
            assert_eq!(join(base, address), whole);
        }
        assert_eq!(join("https://a.org", "f"), "https://a.org/f");
        assert_eq!(join("b/", "f"), "f");
    }
}
