//! The code page that the sources of a project are in.

/// A code page of Windows by its number, such as 1252.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CodePage(pub u16);

impl Default for CodePage {
    fn default() -> Self {
        Self(1252)
    }
}

impl CodePage {
    /// The code page that can write a text: Western European, or one of the others.
    pub fn for_text(text: &str) -> Self {
        let others = [1252, 1250, 1251, 1253, 1254, 1255, 1256, 1257, 1258, 874, 932, 949, 936, 950];
        others.into_iter().map(Self).find(|page| page.fits(text)).unwrap_or(Self(65001))
    }

    /// Whether every character of a text is in the code page.
    pub fn fits(self, text: &str) -> bool {
        text.is_ascii() || self.decode(&self.encode(text)) == text
    }

    pub fn decode(self, bytes: &[u8]) -> String {
        if bytes.is_ascii() {
            return String::from_utf8_lossy(bytes).into_owned();
        }
        pages::decode(self.0, bytes).unwrap_or_else(|| ferroui_visualbasic_runtime::Text::from_ansi(bytes).to_str())
    }

    /// A character that the code page does not have becomes a question mark.
    pub fn encode(self, text: &str) -> Vec<u8> {
        if text.is_ascii() {
            return text.as_bytes().to_vec();
        }
        pages::encode(self.0, text).unwrap_or_else(|| ferroui_visualbasic_runtime::Text::from(text).to_ansi())
    }
}

#[cfg(feature = "codepages")]
mod pages {
    use encoding_rs::Encoding;

    fn encoding(page: u16) -> Option<&'static Encoding> {
        Some(match page {
            874 => encoding_rs::WINDOWS_874,
            932 => encoding_rs::SHIFT_JIS,
            936 => encoding_rs::GBK,
            949 => encoding_rs::EUC_KR,
            950 => encoding_rs::BIG5,
            1250 => encoding_rs::WINDOWS_1250,
            1251 => encoding_rs::WINDOWS_1251,
            1253 => encoding_rs::WINDOWS_1253,
            1254 => encoding_rs::WINDOWS_1254,
            1255 => encoding_rs::WINDOWS_1255,
            1256 => encoding_rs::WINDOWS_1256,
            1257 => encoding_rs::WINDOWS_1257,
            1258 => encoding_rs::WINDOWS_1258,
            10000 => encoding_rs::MACINTOSH,
            65001 => encoding_rs::UTF_8,
            _ => return None,
        })
    }

    pub fn decode(page: u16, bytes: &[u8]) -> Option<String> {
        encoding(page).map(|encoding| encoding.decode_without_bom_handling(bytes).0.into_owned())
    }

    pub fn encode(page: u16, text: &str) -> Option<Vec<u8>> {
        let encoding = encoding(page)?;
        let mut bytes = Vec::with_capacity(text.len());
        let mut letter = [0; 4];
        for character in text.chars() {
            match encoding.encode(character.encode_utf8(&mut letter)) {
                (own, _, false) => bytes.extend_from_slice(&own),
                _ => bytes.push(b'?'),
            }
        }
        Some(bytes)
    }
}

#[cfg(not(feature = "codepages"))]
mod pages {
    pub fn decode(page: u16, bytes: &[u8]) -> Option<String> {
        (page == 65001).then(|| String::from_utf8_lossy(bytes).into_owned())
    }

    pub fn encode(page: u16, text: &str) -> Option<Vec<u8>> {
        (page == 65001).then(|| text.as_bytes().to_vec())
    }
}
