//! The encoding of files.

use crate::rtf::CodePage;
use std::borrow::Cow;

/// The text of a file, by its mark of the byte order, by what its `meta` elements say, or as
/// UTF-8 where that is right.
pub(super) fn text(data: &[u8]) -> Cow<'_, str> {
    text_in(data, None)
}

/// The text of a file, for which `charset` is the encoding when neither its first bytes nor its
/// `meta` elements say one.
pub(super) fn text_in<'d>(data: &'d [u8], charset: Option<&str>) -> Cow<'d, str> {
    if let Some(data) = data.strip_prefix(b"\xEF\xBB\xBF") {
        return String::from_utf8_lossy(data);
    }
    let wide = |data: &[u8], to_unit: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = data
            .as_chunks()
            .0
            .iter()
            .map(|pair| to_unit(*pair))
            .collect();
        Cow::Owned(String::from_utf16_lossy(&units))
    };
    match data {
        [0xFF, 0xFE, rest @ ..] => return wide(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => return wide(rest, u16::from_be_bytes),
        [b'<', 0, _, 0, ..] => return wide(data, u16::from_le_bytes),
        _ => {}
    }
    if let Ok(text) = std::str::from_utf8(data) {
        return Cow::Borrowed(text);
    }
    match page(data, charset) {
        Some(page) => {
            let mut units = Vec::with_capacity(data.len());
            CodePage::of_page(page).decode(data, &mut units);
            Cow::Owned(String::from_utf16_lossy(&units))
        }
        None => String::from_utf8_lossy(data),
    }
}

/// The code page that the head of a file names; the western one where it names none.
fn page(data: &[u8], charset: Option<&str>) -> Option<i32> {
    let head = String::from_utf8_lossy(&data[..data.len().min(4096)]).to_ascii_lowercase();
    let own = head.find("charset=").map(|start| &head[start + 8..]);
    let charset = charset.map(str::to_ascii_lowercase);
    let Some(name) = own.or(charset.as_deref()) else {
        return Some(1252);
    };
    let name: String = name
        .trim_start_matches(['"', '\'', ' '])
        .chars()
        .take_while(|char| char.is_ascii_alphanumeric() || matches!(char, '-' | '_' | ':'))
        .collect();
    Some(match &*name {
        "utf-8" | "utf8" => return None,
        "shift_jis" | "shift-jis" | "sjis" | "x-sjis" | "windows-31j" => 932,
        "gb2312" | "gbk" | "gb18030" | "x-gbk" => 936,
        "big5" | "big5-hkscs" => 950,
        "euc-kr" | "ks_c_5601-1987" | "windows-949" => 949,
        "koi8-r" => 20866,
        "koi8-u" => 21866,
        "macintosh" | "x-mac-roman" => 10000,
        "windows-874" | "tis-620" | "iso-8859-11" => 874,
        // Browsers take both for the code page of Windows.
        "iso-8859-1" | "latin1" | "us-ascii" | "ascii" => 1252,
        "iso-8859-9" => 1254,
        "iso-8859-6" => 708,
        name => {
            let number = |start: &str| name.strip_prefix(start)?.parse::<i32>().ok();
            number("windows-")
                .or_else(|| number("cp"))
                .or_else(|| number("ibm"))
                .or_else(|| number("iso-8859-").map(|part| 28590 + part))
                .unwrap_or(1252)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::text;

    #[test]
    fn files_say_how_their_text_is_written() {
        assert_eq!(text(b"\xEF\xBB\xBFa\xC3\xA9"), "aé");
        assert_eq!(text(b"\xFF\xFE<\0p\0\xE9\0"), "<pé");
        assert_eq!(text(b"caf\xE9 \x80"), "café €");
        assert_eq!(text("café".as_bytes()), "café");
        let file = b"<meta charset='windows-1251'>\xCF\xF0";
        assert!(text(file).ends_with("Пр"));
        let file =
            b"<meta http-equiv=Content-Type content=\"text/html; charset=Shift_JIS\">\x93\xFA";
        assert!(text(file).ends_with("日"));
        let file = b"<meta charset=iso-8859-2>\xB1";
        assert!(text(file).ends_with("ą"));
        assert!(text(b"<meta charset=utf-8>\xC3").ends_with('\u{FFFD}'));
    }
}
