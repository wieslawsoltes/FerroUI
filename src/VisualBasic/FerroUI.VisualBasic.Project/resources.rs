//! `.frx` files: the pictures, long texts and lists of a form, each at a place that the `.frm` file
//! names.

use crate::CodePage;

/// The sign before a picture.
const PICTURE: [u8; 4] = *b"lt\0\0";

/// What a property finds in a `.frx` file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resource {
    /// The bytes of a picture file: a bitmap, an icon, a metafile, a GIF or a JPEG.
    Picture(Vec<u8>),
    Text(String),
    /// The entries of a list.
    List(Vec<String>),
}

/// The content of a `.frx` file.
#[derive(Clone, Copy, Debug)]
pub struct Resources<'a> {
    pub bytes: &'a [u8],
    pub page: CodePage,
}

fn short(bytes: &[u8]) -> Option<(usize, &[u8])> {
    let (count, rest) = bytes.split_first_chunk::<2>()?;
    Some((usize::from(u16::from_le_bytes(*count)), rest))
}

impl Resources<'_> {
    fn from(&self, place: u32) -> Option<&[u8]> {
        self.bytes.get(place as usize..)
    }

    pub fn picture(&self, place: u32) -> Option<Vec<u8>> {
        let bytes = self.from(place)?;
        // Some have the class of the picture before the sign.
        let at = [4, 20].into_iter().find(|at| bytes.get(*at..at + 4) == Some(&PICTURE))?;
        let (size, data) = bytes.get(at + 4..)?.split_first_chunk::<4>()?;
        data.get(..u32::from_le_bytes(*size) as usize).filter(|data| !data.is_empty()).map(<[u8]>::to_vec)
    }

    pub fn text(&self, place: u32) -> Option<String> {
        let (first, rest) = self.from(place)?.split_first()?;
        let (size, text) = if *first == 0xFF { short(rest)? } else { (usize::from(*first), rest) };
        text.get(..size).map(|text| self.page.decode(text))
    }

    pub fn list(&self, place: u32) -> Option<Vec<String>> {
        let (count, rest) = short(self.from(place)?)?;
        let mut rest = rest.get(2..)?;
        let mut list = Vec::new();
        for _ in 0..count {
            let (size, text) = short(rest)?;
            list.push(self.page.decode(text.get(..size)?));
            rest = &text[size..];
        }
        Some(list)
    }
}

impl Resource {
    /// Adds it to the content of a file, and gives its place.
    pub fn add_to(&self, bytes: &mut Vec<u8>, page: CodePage) -> u32 {
        let place = bytes.len() as u32;
        match self {
            Self::Picture(data) => {
                bytes.extend((data.len() as u32 + 8).to_le_bytes());
                bytes.extend(PICTURE);
                bytes.extend((data.len() as u32).to_le_bytes());
                bytes.extend(data);
            }
            Self::Text(text) => {
                let text = page.encode(text);
                let text = &text[..text.len().min(usize::from(u16::MAX))];
                match u8::try_from(text.len()) {
                    Ok(size) if size < 0xFF => bytes.push(size),
                    _ => {
                        bytes.push(0xFF);
                        bytes.extend((text.len() as u16).to_le_bytes());
                    }
                }
                bytes.extend(text);
            }
            Self::List(list) => {
                let list = &list[..list.len().min(usize::from(u16::MAX))];
                let texts: Vec<Vec<u8>> = list.iter().map(|text| page.encode(text)).collect();
                let longest = texts.iter().map(Vec::len).max().unwrap_or(0);
                bytes.extend((texts.len() as u16).to_le_bytes());
                bytes.extend((longest.min(usize::from(u16::MAX)) as u16).to_le_bytes());
                for text in texts {
                    let text = &text[..text.len().min(usize::from(u16::MAX))];
                    bytes.extend((text.len() as u16).to_le_bytes());
                    bytes.extend(text);
                }
            }
        }
        place
    }
}
