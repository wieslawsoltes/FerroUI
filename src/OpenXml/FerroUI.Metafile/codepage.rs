//! Text that is not Unicode, by the character sets of its fonts.

/// The character sets of fonts that have a meaning here.
const DEFAULT_CHARSET: u8 = 1;
pub(crate) const SYMBOL_CHARSET: u8 = 2;
const GREEK_CHARSET: u8 = 161;
const TURKISH_CHARSET: u8 = 162;
const HEBREW_CHARSET: u8 = 177;
const ARABIC_CHARSET: u8 = 178;
const BALTIC_CHARSET: u8 = 186;
const RUSSIAN_CHARSET: u8 = 204;
const THAI_CHARSET: u8 = 222;
const EASTEUROPE_CHARSET: u8 = 238;

/// Text in UTF-16, and the byte that each of its units comes from.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Decoded {
    pub units: Vec<u16>,
    pub starts: Vec<usize>,
}

/// The name of a font without the name of a script at its end, and the character set the two stand
/// for. Windows 3 and 95 had fonts such as "Arial CE" and "Arial Cyr".
pub(crate) fn split_family(name: &str, charset: u8) -> (&str, u8) {
    const SCRIPTS: [(&str, u8); 8] = [
        (" CE", EASTEUROPE_CHARSET),
        (" Cyr", RUSSIAN_CHARSET),
        (" Greek", GREEK_CHARSET),
        (" Tur", TURKISH_CHARSET),
        (" Baltic", BALTIC_CHARSET),
        (" (Hebrew)", HEBREW_CHARSET),
        (" (Arabic)", ARABIC_CHARSET),
        (" (Thai)", THAI_CHARSET),
    ];
    for (script, other) in SCRIPTS {
        if let Some(family) = name
            .strip_suffix(script)
            .filter(|family| !family.is_empty())
        {
            return (family, if charset <= 1 { other } else { charset });
        }
    }
    // Symbols keep their places when the font is asked for in the character set of the system.
    const SYMBOLS: [&str; 7] = [
        "Symbol",
        "Wingdings",
        "Wingdings 2",
        "Wingdings 3",
        "Webdings",
        "Marlett",
        "MT Extra",
    ];
    let is_symbol =
        charset == DEFAULT_CHARSET && SYMBOLS.iter().any(|font| font.eq_ignore_ascii_case(name));
    (name, if is_symbol { SYMBOL_CHARSET } else { charset })
}

/// The text in the character set of its font. The characters of symbol fonts are at U+F000.
pub(crate) fn decode(charset: u8, text: &[u8]) -> Decoded {
    if charset == SYMBOL_CHARSET {
        let units = text.iter().map(|byte| 0xF000 + u16::from(*byte)).collect();
        return Decoded {
            units,
            starts: (0..text.len()).collect(),
        };
    }
    if !text.is_ascii() {
        if let Some(decoded) = pages::decode(charset, text) {
            return decoded;
        }
    }
    Decoded {
        units: text.iter().map(|byte| latin(*byte)).collect(),
        starts: (0..text.len()).collect(),
    }
}

/// A byte in the code page 1252.
fn latin(byte: u8) -> u16 {
    const SPECIAL: [u16; 32] = [
        0x20AC, 0x81, 0x201A, 0x192, 0x201E, 0x2026, 0x2020, 0x2021, 0x2C6, 0x2030, 0x160, 0x2039,
        0x152, 0x8D, 0x17D, 0x8F, 0x90, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014,
        0x2DC, 0x2122, 0x161, 0x203A, 0x153, 0x9D, 0x17E, 0x178,
    ];
    match byte {
        0x80..=0x9F => SPECIAL[usize::from(byte - 0x80)],
        _ => u16::from(byte),
    }
}

#[cfg(feature = "codepages")]
mod pages {
    use super::*;
    use encoding_rs::Encoding;

    const MAC_CHARSET: u8 = 77;
    const SHIFTJIS_CHARSET: u8 = 128;
    const HANGUL_CHARSET: u8 = 129;
    const GB2312_CHARSET: u8 = 134;
    const CHINESEBIG5_CHARSET: u8 = 136;
    const VIETNAMESE_CHARSET: u8 = 163;

    /// The first bytes of characters of two bytes.
    fn is_lead(charset: u8, byte: u8) -> bool {
        match charset {
            SHIFTJIS_CHARSET => matches!(byte, 0x81..=0x9F | 0xE0..=0xFC),
            HANGUL_CHARSET | GB2312_CHARSET | CHINESEBIG5_CHARSET => matches!(byte, 0x81..=0xFE),
            _ => false,
        }
    }

    pub fn decode(charset: u8, text: &[u8]) -> Option<Decoded> {
        let encoding: &'static Encoding = match charset {
            MAC_CHARSET => encoding_rs::MACINTOSH,
            SHIFTJIS_CHARSET => encoding_rs::SHIFT_JIS,
            HANGUL_CHARSET => encoding_rs::EUC_KR,
            GB2312_CHARSET => encoding_rs::GBK,
            CHINESEBIG5_CHARSET => encoding_rs::BIG5,
            GREEK_CHARSET => encoding_rs::WINDOWS_1253,
            TURKISH_CHARSET => encoding_rs::WINDOWS_1254,
            VIETNAMESE_CHARSET => encoding_rs::WINDOWS_1258,
            HEBREW_CHARSET => encoding_rs::WINDOWS_1255,
            ARABIC_CHARSET => encoding_rs::WINDOWS_1256,
            BALTIC_CHARSET => encoding_rs::WINDOWS_1257,
            RUSSIAN_CHARSET => encoding_rs::WINDOWS_1251,
            THAI_CHARSET => encoding_rs::WINDOWS_874,
            EASTEUROPE_CHARSET => encoding_rs::WINDOWS_1250,
            _ => return None,
        };
        let mut decoded = Decoded::default();
        let mut at = 0;
        while at < text.len() {
            let length = if is_lead(charset, text[at]) {
                2.min(text.len() - at)
            } else {
                1
            };
            let mut units = [0; 8];
            let mut decoder = encoding.new_decoder_without_bom_handling();
            let (_, _, count, _) =
                decoder.decode_to_utf16(&text[at..at + length], &mut units, true);
            for unit in &units[..count] {
                decoded.units.push(*unit);
                decoded.starts.push(at);
            }
            at += length;
        }
        Some(decoded)
    }
}

#[cfg(not(feature = "codepages"))]
mod pages {
    /// Without the tables of the code pages.
    pub fn decode(_charset: u8, _text: &[u8]) -> Option<super::Decoded> {
        None
    }
}
