//! How the controls of Office are written: a version, a size, a mask that says what follows, and
//! the values in the order of the bits ([MS-OFORMS] 2.1.1.2).

use crate::FormError;

/// How a value is written. Values of up to four bytes come first, the longer ones behind them,
/// and pictures and fonts behind the record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shape {
    Byte,
    /// Two bytes, without a sign.
    Word,
    /// Two bytes with a sign.
    Short,
    /// Four bytes.
    Long,
    /// The number of bytes first, the characters later.
    Text,
    /// Several texts. The size of all comes first.
    Texts,
    /// Two numbers of four bytes.
    Pair,
    /// A GUID.
    Guid,
    Picture,
    Font,
    /// The bit itself is the value.
    Flag,
}

/// A bit of the mask, and the value that it stands for.
pub(super) struct Field(pub u8, pub Shape, pub &'static str);

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Raw {
    Number(i32),
    Text(String),
    Texts(Vec<String>),
    Pair(i32, i32),
    Guid([u8; 16]),
    /// What a picture or a font has behind the record, without the GUID of its class.
    Blob([u8; 16], Vec<u8>),
    Flag,
}

/// The values of a control that are in the file, by their names in the specification.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Record(pub Vec<(&'static str, Raw)>);

impl Record {
    pub fn get(&self, name: &str) -> Option<&Raw> {
        self.0.iter().find(|own| own.0 == name).map(|own| &own.1)
    }

    pub fn number(&self, name: &str) -> Option<i32> {
        match self.get(name)? {
            Raw::Number(number) => Some(*number),
            _ => None,
        }
    }

    pub fn text(&self, name: &str) -> Option<&str> {
        match self.get(name)? {
            Raw::Text(text) => Some(text),
            _ => None,
        }
    }

    pub fn texts(&self, name: &str) -> &[String] {
        match self.get(name) {
            Some(Raw::Texts(texts)) => texts,
            _ => &[],
        }
    }

    pub fn pair(&self, name: &str) -> Option<(i32, i32)> {
        match self.get(name)? {
            Raw::Pair(one, two) => Some((*one, *two)),
            _ => None,
        }
    }

    pub fn push(&mut self, name: &'static str, value: Raw) {
        self.0.push((name, value));
    }
}

/// The GUID of `StdPicture`.
pub(super) const PICTURE: [u8; 16] =
    [0x04, 0x52, 0xE3, 0x0B, 0x91, 0x8F, 0xCE, 0x11, 0x9D, 0xE3, 0x00, 0xAA, 0x00, 0x4B, 0xB8, 0x51];
/// The GUID of `StdFont`.
pub(super) const STANDARD_FONT: [u8; 16] =
    [0x03, 0x52, 0xE3, 0x0B, 0x91, 0x8F, 0xCE, 0x11, 0x9D, 0xE3, 0x00, 0xAA, 0x00, 0x4B, 0xB8, 0x51];
/// The GUID of the font that is a record of text properties.
pub(super) const TEXT_FONT: [u8; 16] =
    [0x20, 0x09, 0xC2, 0xAF, 0x4E, 0xDA, 0xCE, 0x11, 0xB9, 0x43, 0x00, 0xAA, 0x00, 0x68, 0x87, 0xB4];
/// The first bytes of a picture, before its size.
const PICTURE_HEAD: u32 = 0x746C;
/// The mark of a text whose characters have one byte each.
const IS_COMPRESSED: u32 = 0x8000_0000;

pub(super) struct Reader<'a> {
    pub data: &'a [u8],
    pub at: usize,
}

type Result<T> = std::result::Result<T, FormError>;

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, at: 0 }
    }

    pub fn take(&mut self, count: usize) -> Result<&'a [u8]> {
        let end =
            self.at.checked_add(count).filter(|end| *end <= self.data.len()).ok_or(FormError::Damaged("a control ends early"))?;
        let bytes = &self.data[self.at..end];
        self.at = end;
        Ok(bytes)
    }

    pub fn rest(&self) -> &'a [u8] {
        self.data.get(self.at..).unwrap_or_default()
    }

    pub fn byte(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    pub fn word(&mut self) -> Result<u16> {
        let bytes = self.take(2)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    pub fn long(&mut self) -> Result<u32> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn guid(&mut self) -> Result<[u8; 16]> {
        Ok(self.take(16)?.try_into().unwrap_or_default())
    }

    /// Goes on at a multiple of a size, counted from the beginning of the record.
    fn align(&mut self, start: usize, size: usize) {
        self.at = start + (self.at - start).next_multiple_of(size);
    }

    /// The characters of a text whose size was read before.
    fn characters(&mut self, size: u32) -> Result<String> {
        let count = (size & !IS_COMPRESSED) as usize;
        let start = self.at;
        let bytes = self.take(count)?;
        let text = if size & IS_COMPRESSED == 0 { utf16(bytes) } else { bytes.iter().map(|byte| char::from(*byte)).collect() };
        self.align(start, 4);
        Ok(text)
    }

    /// Texts behind each other, in so many bytes.
    fn texts(&mut self, size: u32) -> Result<Vec<String>> {
        let mut inner = Reader::new(self.take(size as usize)?);
        let mut texts = Vec::new();
        while inner.rest().len() >= 4 {
            let count = inner.long()?;
            let characters = count & !IS_COMPRESSED;
            // Here the characters are counted, and not their bytes.
            let bytes = if count & IS_COMPRESSED == 0 { characters.saturating_mul(2) } else { count };
            texts.push(inner.characters(bytes & !IS_COMPRESSED | count & IS_COMPRESSED)?);
        }
        Ok(texts)
    }

    /// A picture or a font: the GUID of its class, and what it writes itself.
    fn blob(&mut self) -> Result<Raw> {
        let class = self.guid()?;
        let start = self.at;
        match class {
            PICTURE => {
                if self.long()? != PICTURE_HEAD {
                    return Err(FormError::Damaged("a picture"));
                }
                let size = self.long()? as usize;
                Ok(Raw::Blob(class, self.take(size)?.to_vec()))
            }
            STANDARD_FONT => {
                let head = self.take(11)?;
                let length = usize::from(head[10]);
                self.take(length)?;
                Ok(Raw::Blob(class, self.data[start..self.at].to_vec()))
            }
            TEXT_FONT => {
                self.take(2)?;
                let size = usize::from(self.word()?);
                self.take(size)?;
                Ok(Raw::Blob(class, self.data[start..self.at].to_vec()))
            }
            _ => Err(FormError::Damaged("a picture of an unknown class")),
        }
    }

    /// Reads a record, with the pictures and fonts behind it. `wide` is for masks of eight bytes.
    /// `head` is the number of bytes before the size: the version.
    pub fn record(&mut self, fields: &[Field], wide: bool) -> Result<Record> {
        let start = self.at;
        self.take(2)?;
        let size = usize::from(self.word()?);
        let end = self.at + size;
        if end > self.data.len() {
            return Err(FormError::Damaged("a control is longer than its stream"));
        }
        let mask = u64::from(self.long()?) | if wide { u64::from(self.long()?) << 32 } else { 0 };
        let stored = || fields.iter().filter(|field| mask >> field.0 & 1 == 1);
        // The short values, with the sizes of the long ones.
        let mut values: Vec<(&'static str, Option<Raw>, u32)> = Vec::new();
        for Field(_, shape, name) in stored() {
            let value = match shape {
                Shape::Byte => Some(Raw::Number(i32::from(self.byte()?))),
                Shape::Word | Shape::Short => {
                    self.align(start, 2);
                    let word = self.word()?;
                    Some(Raw::Number(if *shape == Shape::Word { i32::from(word) } else { i32::from(word as i16) }))
                }
                Shape::Long => {
                    self.align(start, 4);
                    Some(Raw::Number(self.long()? as i32))
                }
                Shape::Picture | Shape::Font => {
                    self.align(start, 2);
                    self.word()?;
                    None
                }
                Shape::Text | Shape::Texts => {
                    self.align(start, 4);
                    let size = self.long()?;
                    values.push((name, None, size));
                    continue;
                }
                Shape::Flag => Some(Raw::Flag),
                Shape::Pair | Shape::Guid => None,
            };
            values.push((name, value, 0));
        }
        self.align(start, 4);
        for (Field(_, shape, _), (_, value, size)) in stored().zip(&mut values) {
            *value = match shape {
                Shape::Text => Some(Raw::Text(self.characters(*size)?)),
                Shape::Texts => Some(Raw::Texts(self.texts(*size)?)),
                Shape::Pair => Some(Raw::Pair(self.long()? as i32, self.long()? as i32)),
                Shape::Guid => Some(Raw::Guid(self.guid()?)),
                _ => continue,
            };
        }
        // What a newer version has more is left out.
        self.at = end;
        for (Field(_, shape, _), (_, value, _)) in stored().zip(&mut values) {
            if matches!(shape, Shape::Picture | Shape::Font) {
                *value = Some(self.blob()?);
            }
        }
        Ok(Record(values.into_iter().filter_map(|(name, value, _)| Some((name, value?))).collect()))
    }
}

fn utf16(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
    String::from_utf16_lossy(&units)
}

/// The bytes of a text, and whether its characters have one byte each.
fn bytes_of(text: &str) -> (Vec<u8>, bool) {
    let narrow: Option<Vec<u8>> = text.chars().map(|character| u8::try_from(u32::from(character)).ok()).collect();
    match narrow {
        Some(bytes) if !bytes.is_empty() => (bytes, true),
        Some(bytes) => (bytes, false),
        None => (text.encode_utf16().flat_map(u16::to_le_bytes).collect(), false),
    }
}

/// Bytes that are written, counted from the beginning of the record.
#[derive(Default)]
pub(super) struct Writer(pub Vec<u8>);

impl Writer {
    pub fn word(&mut self, word: u16) {
        self.0.extend(word.to_le_bytes());
    }

    pub fn long(&mut self, long: u32) {
        self.0.extend(long.to_le_bytes());
    }

    pub fn align(&mut self, size: usize) {
        self.0.resize(self.0.len().next_multiple_of(size), 0);
    }

    fn blob(&mut self, class: &[u8; 16], content: &[u8]) {
        self.0.extend(class);
        if *class == PICTURE {
            self.long(PICTURE_HEAD);
            self.long(content.len() as u32);
        }
        self.0.extend(content);
    }
}

impl Record {
    /// Writes the values in the order of their bits. The result is a multiple of four bytes long
    /// unless pictures or fonts are behind it.
    pub fn write(&self, fields: &[Field], version: [u8; 2], wide: bool, always: u64) -> Result<Vec<u8>> {
        let stored: Vec<(&Field, &Raw)> = fields.iter().filter_map(|field| Some((field, self.get(field.2)?))).collect();
        let mask = stored.iter().fold(always, |mask, (field, _)| mask | 1 << field.0);
        let mut writer = Writer::default();
        writer.0.extend(version);
        writer.word(0);
        writer.long(mask as u32);
        if wide {
            writer.long((mask >> 32) as u32);
        }
        let mut behind = Writer::default();
        let mut blobs = Writer::default();
        for (Field(_, shape, _), value) in &stored {
            match (shape, value) {
                (Shape::Byte, Raw::Number(number)) => writer.0.push(*number as u8),
                (Shape::Word | Shape::Short, Raw::Number(number)) => {
                    writer.align(2);
                    writer.word(*number as u16);
                }
                (Shape::Long, Raw::Number(number)) => {
                    writer.align(4);
                    writer.long(*number as u32);
                }
                (Shape::Text, Raw::Text(text)) => {
                    let (bytes, is_narrow) = bytes_of(text);
                    writer.align(4);
                    writer.long(bytes.len() as u32 | if is_narrow { IS_COMPRESSED } else { 0 });
                    behind.0.extend(bytes);
                    behind.align(4);
                }
                (Shape::Texts, Raw::Texts(texts)) => {
                    let start = behind.0.len();
                    for text in texts {
                        let (bytes, is_narrow) = bytes_of(text);
                        let count = if is_narrow { bytes.len() } else { bytes.len() / 2 };
                        behind.long(count as u32 | if is_narrow { IS_COMPRESSED } else { 0 });
                        behind.0.extend(bytes);
                        behind.align(4);
                    }
                    writer.align(4);
                    writer.long((behind.0.len() - start) as u32);
                }
                (Shape::Pair, Raw::Pair(one, two)) => {
                    behind.long(*one as u32);
                    behind.long(*two as u32);
                }
                (Shape::Guid, Raw::Guid(guid)) => behind.0.extend(guid),
                (Shape::Picture | Shape::Font, Raw::Blob(class, content)) => {
                    writer.align(2);
                    writer.word(u16::MAX);
                    blobs.blob(class, content);
                }
                (Shape::Flag, Raw::Flag) => {}
                _ => return Err(FormError::Damaged("a value of another kind")),
            }
        }
        writer.align(4);
        writer.0.extend(behind.0);
        let size = u16::try_from(writer.0.len() - 4).map_err(|_| FormError::TooLong)?;
        writer.0[2..4].copy_from_slice(&size.to_le_bytes());
        writer.0.extend(blobs.0);
        Ok(writer.0)
    }
}
