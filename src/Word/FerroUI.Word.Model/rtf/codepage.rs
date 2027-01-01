//! The code pages text in RTF is written in.

/// The tables `codepages.py` writes.
static TABLES: &[u8] = include_bytes!("codepages.bin");

/// The single-byte code pages in the order of the tables.
const SINGLE: [u16; 46] = [
    437, 737, 775, 850, 852, 855, 857, 858, 860, 861, 862, 863, 864, 865, 866, 869, 874, 1250,
    1251, 1252, 1253, 1254, 1255, 1256, 1257, 1258, 10000, 10006, 10007, 10029, 10081, 20866,
    21866, 720, 708, 28592, 28593, 28594, 28595, 28597, 28598, 28600, 28603, 28604, 28605, 28606,
];
/// The double-byte code pages behind them.
const DOUBLE: [u16; 4] = [932, 936, 949, 950];
/// The second bytes of a pair.
const SECOND: std::ops::RangeInclusive<u8> = 0x40..=0xFE;
const FIRST: std::ops::RangeInclusive<u8> = 0x81..=0xFE;
const UNKNOWN: u16 = 0xFFFD;

/// How bytes become characters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Encoding {
    /// A single-byte code page, by its place in the tables.
    Single(usize),
    Double(usize),
    /// The characters of a symbol font are at U+F000.
    Symbol,
    Utf8,
}

impl Encoding {
    pub(super) const WESTERN: Self = Self::Single(19);

    /// The encoding of a code page; the western one for those without a table.
    pub(crate) fn of_page(page: i32) -> Self {
        let find = |pages: &[u16]| pages.iter().position(|known| i32::from(*known) == page);
        match page {
            42 => Self::Symbol,
            65001 => Self::Utf8,
            1361 | 51949 => Self::of_page(949),
            20127 | 0 => Self::WESTERN,
            _ => find(&SINGLE)
                .map(Self::Single)
                .or_else(|| find(&DOUBLE).map(Self::Double))
                .unwrap_or(Self::WESTERN),
        }
    }

    /// The encoding of a character set of a font; nothing for the one of the document.
    pub(super) fn of_charset(charset: i32) -> Option<Self> {
        let page = match charset {
            0 => 1252,
            2 => return Some(Self::Symbol),
            77 => 10000,
            78 | 128 => 932,
            79 | 129 | 130 => 949,
            80 | 134 => 936,
            81 | 136 => 950,
            83 | 161 => 1253,
            84 | 177 => 1255,
            85 | 178 => 1256,
            86 | 162 => 1254,
            87 | 222 => 874,
            88 | 238 => 1250,
            89 | 204 => 1251,
            163 => 1258,
            186 => 1257,
            254 => 437,
            255 => 850,
            _ => return None,
        };
        Some(Self::of_page(page))
    }

    /// Whether a byte needs the one behind it.
    pub(super) fn is_first(self, byte: u8) -> bool {
        match self {
            // The single bytes of Japanese are half-width letters.
            Self::Double(0) => FIRST.contains(&byte) && !matches!(byte, 0xA0..=0xDF),
            Self::Double(_) => FIRST.contains(&byte),
            _ => false,
        }
    }

    /// Adds the characters of bytes to text.
    pub(crate) fn decode(self, bytes: &[u8], text: &mut Vec<u16>) {
        match self {
            Self::Single(page) => text.extend(bytes.iter().map(|byte| match byte {
                0..0x80 => u16::from(*byte),
                _ => single(page, *byte),
            })),
            // Letters stay what they are, as the font finds its characters by both numbers.
            Self::Symbol => text.extend(bytes.iter().map(|byte| match byte {
                0..0x80 => u16::from(*byte),
                _ => 0xF000 + u16::from(*byte),
            })),
            Self::Utf8 => text.extend(String::from_utf8_lossy(bytes).encode_utf16()),
            Self::Double(page) => {
                let mut bytes = bytes.iter().copied().peekable();
                while let Some(byte) = bytes.next() {
                    let second = bytes
                        .peek()
                        .copied()
                        .filter(|second| self.is_first(byte) && SECOND.contains(second));
                    if let Some(second) = second {
                        bytes.next();
                        text.push(pair(page, byte, second));
                        continue;
                    }
                    text.push(match byte {
                        0..0x80 => u16::from(byte),
                        0xA1..=0xDF if page == 0 => 0xFF61 + u16::from(byte - 0xA1),
                        0x80 if page == 1 => 0x20AC,
                        _ => UNKNOWN,
                    });
                }
            }
        }
    }
}

fn unit(index: usize) -> u16 {
    TABLES
        .get(index * 2..index * 2 + 2)
        .map_or(UNKNOWN, |bytes| u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn single(page: usize, byte: u8) -> u16 {
    unit(page * 128 + usize::from(byte - 0x80))
}

fn pair(page: usize, first: u8, second: u8) -> u16 {
    let (firsts, seconds) = (FIRST.len(), SECOND.len());
    let row = page * firsts + usize::from(first - FIRST.start());
    unit(SINGLE.len() * 128 + row * seconds + usize::from(second - SECOND.start()))
}

/// The character of a byte from 0x80 on in the western code page of Windows.
pub(crate) fn western_unit(byte: u8) -> u16 {
    single(19, byte)
}

/// The byte of a character in the western code page of Windows.
pub(crate) fn western_byte(unit: u16) -> Option<u8> {
    match unit {
        0x20..0x7F | 0xA0..=0xFF => Some(unit as u8),
        0x0100..=0x2122 => (0x80..0xA0u8).find(|byte| unit == single(19, *byte)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decoded(page: i32, bytes: &[u8]) -> String {
        let mut text = Vec::new();
        Encoding::of_page(page).decode(bytes, &mut text);
        String::from_utf16_lossy(&text)
    }

    #[test]
    fn code_pages_are_in_their_places() {
        assert_eq!(
            TABLES.len(),
            (SINGLE.len() * 128 + 4 * FIRST.len() * SECOND.len()) * 2
        );
        assert_eq!(decoded(1252, b"a\x80\xE4\xFF"), "a€äÿ");
        assert_eq!(decoded(1251, b"\xCF\xF0\xE8"), "При");
        assert_eq!(decoded(1250, b"\x9A\xE8"), "šč");
        assert_eq!(decoded(1253, b"\xE1\xE2"), "αβ");
        assert_eq!(decoded(1255, b"\xF9\xEC"), "של");
        assert_eq!(decoded(437, b"\x81\xE1"), "üß");
        assert_eq!(decoded(10000, b"\x8A"), "ä");
        assert_eq!(decoded(21866, b"\xA4"), "є");
        assert_eq!(decoded(932, b"\x93\xFA\x96{a\xB1"), "日本aｱ");
        assert_eq!(decoded(936, b"\xD6\xD0\xCE\xC4"), "中文");
        assert_eq!(decoded(949, b"\xC7\xD1\xB1\xDB"), "한글");
        assert_eq!(decoded(950, b"\xA4\xA4\xA4\xE5"), "中文");
        assert_eq!(decoded(932, b"\x93"), "\u{FFFD}");
        assert_eq!(decoded(65001, "äß".as_bytes()), "äß");
        assert_eq!(western_byte(0x20AC), Some(0x80));
        assert_eq!(western_byte(0x0416), None);
    }
}
