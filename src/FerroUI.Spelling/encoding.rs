//! The encodings of dictionary files.

use std::borrow::Cow;

/// The first of the private characters that stand for the bytes of a file that is not valid in the
/// encoding it names. Some dictionaries have UTF-8 words and flags that are single bytes.
const RAW_BYTE: u32 = 0xF700;

#[derive(Clone, Debug)]
pub(crate) enum Charset {
    Utf8,
    /// One byte for each character. These are the characters of the bytes from 0x80 on.
    SingleByte(Box<[char; 128]>),
}

impl Charset {
    /// The encoding with a name as `SET` has it.
    pub fn from_name(name: &str) -> Option<Self> {
        let name = name.trim().to_ascii_lowercase();
        if matches!(name.as_str(), "utf-8" | "utf8") {
            return Some(Self::Utf8);
        }
        Self::single_byte(&name)
    }

    /// The encoding of a file that names none.
    pub fn default_of_format() -> Self {
        Self::SingleByte(Box::new(std::array::from_fn(|index| {
            char::from(0x80 + index as u8)
        })))
    }

    #[cfg(feature = "encodings")]
    fn single_byte(name: &str) -> Option<Self> {
        let label = match name {
            "tis620-2533" | "tis620" => "tis-620",
            _ => name.strip_prefix("microsoft-").unwrap_or(name),
        };
        let encoding = encoding_rs::Encoding::for_label(label.as_bytes())
            .filter(|encoding| encoding.is_single_byte())?;
        let mut decoder = encoding.new_decoder_without_bom_handling();
        let bytes: [u8; 128] = std::array::from_fn(|index| 0x80 + index as u8);
        let mut units = [0; 130];
        let (_, _, written, _) = decoder.decode_to_utf16(&bytes, &mut units, true);
        let mut chars = char::decode_utf16(units[..written].iter().copied());
        Some(Self::SingleByte(Box::new(std::array::from_fn(|_| {
            chars
                .next()
                .and_then(Result::ok)
                .unwrap_or(char::REPLACEMENT_CHARACTER)
        }))))
    }

    #[cfg(not(feature = "encodings"))]
    fn single_byte(name: &str) -> Option<Self> {
        matches!(
            name,
            "iso8859-1" | "iso-8859-1" | "latin1" | "us-ascii" | "ascii"
        )
        .then(Self::default_of_format)
    }

    /// The text of a file, and whether all of it was valid.
    pub fn decode<'a>(&self, bytes: &'a [u8]) -> (Cow<'a, str>, bool) {
        let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
        match (self, std::str::from_utf8(bytes)) {
            (Self::Utf8, Ok(text)) => (Cow::Borrowed(text), true),
            (Self::Utf8, Err(_)) => (Cow::Owned(decode_with_raw_bytes(bytes)), false),
            (Self::SingleByte(_), Ok(text)) if bytes.is_ascii() => (Cow::Borrowed(text), true),
            (Self::SingleByte(upper), _) => {
                let mut text = String::with_capacity(bytes.len() + bytes.len() / 8);
                text.extend(bytes.iter().map(|byte| match byte.checked_sub(0x80) {
                    Some(index) => upper[usize::from(index)],
                    None => char::from(*byte),
                }));
                (Cow::Owned(text), true)
            }
        }
    }
}

fn decode_with_raw_bytes(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() + bytes.len() / 8);
    for chunk in bytes.utf8_chunks() {
        text.push_str(chunk.valid());
        text.extend(
            chunk
                .invalid()
                .iter()
                .filter_map(|byte| char::from_u32(RAW_BYTE + u32::from(*byte))),
        );
    }
    text
}

/// The bytes that `text` had in a file which [`Charset::decode`] found not to be valid.
pub(crate) fn raw_bytes(text: &str) -> impl Iterator<Item = u8> + '_ {
    text.chars().flat_map(|ch| {
        let mut buffer = [0; 4];
        let length = match u32::from(ch).checked_sub(RAW_BYTE) {
            Some(byte @ 0x80..=0xFF) => {
                buffer[0] = byte as u8;
                1
            }
            _ => ch.encode_utf8(&mut buffer).len(),
        };
        buffer.into_iter().take(length)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_that_are_not_utf8_come_back() {
        let bytes = b"AF \xE1\xC3\xA9\xFFx";
        let (text, valid) = Charset::Utf8.decode(bytes);
        assert!(!valid);
        assert_eq!(raw_bytes(&text).collect::<Vec<_>>(), bytes);
    }

    #[test]
    fn a_byte_order_mark_is_no_text() {
        assert_eq!(Charset::Utf8.decode(b"\xEF\xBB\xBFSET").0, "SET");
    }

    #[cfg(feature = "encodings")]
    #[test]
    fn names_of_the_format_are_known() {
        for (name, byte, text) in [
            ("ISO8859-1", 0xE4, "ä"),
            ("ISO8859-2", 0xB1, "ą"),
            ("ISO8859-15", 0xA4, "€"),
            ("KOI8-R", 0xC1, "а"),
            ("KOI8-U", 0xA6, "і"),
            ("microsoft-cp1251", 0xE0, "а"),
            ("cp1250", 0xB9, "ą"),
            ("windows-1252", 0x80, "€"),
            ("TIS620-2533", 0xA1, "ก"),
        ] {
            let encoding = Charset::from_name(name).expect(name);
            assert_eq!(encoding.decode(&[byte]).0, text, "{name}");
        }
        assert!(Charset::from_name("ISCII-DEVANAGARI").is_none());
    }
}
