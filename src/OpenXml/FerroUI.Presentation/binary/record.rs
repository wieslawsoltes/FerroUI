//! The records that everything in a file of the binary format is made of: eight bytes that say what
//! a record is and how long, and then its data, which is often more records.

/// The kinds of records that are read ([MS-PPT] 2.13.24, [MS-ODRAW] 2.2).
pub(super) mod kind {
    pub const DOCUMENT: u16 = 0x03E8;
    pub const DOCUMENT_ATOM: u16 = 0x03E9;
    pub const SLIDE: u16 = 0x03EE;
    pub const SLIDE_ATOM: u16 = 0x03EF;
    pub const NOTES: u16 = 0x03F0;
    pub const NOTES_ATOM: u16 = 0x03F1;
    pub const ENVIRONMENT: u16 = 0x03F2;
    pub const SLIDE_PERSIST: u16 = 0x03F3;
    pub const MAIN_MASTER: u16 = 0x03F8;
    pub const SHOW_SLIDE_INFO: u16 = 0x03F9;
    pub const MACROS: u16 = 0x03FF;
    pub const MACROS_ATOM: u16 = 0x0400;
    pub const SHOW_DOCUMENT_INFO: u16 = 0x0401;
    pub const OBJECT_LIST: u16 = 0x0409;
    pub const DRAWING_GROUP: u16 = 0x040B;
    pub const DRAWING: u16 = 0x040C;
    pub const NAMED_SHOWS: u16 = 0x0410;
    pub const NAMED_SHOW: u16 = 0x0411;
    pub const NAMED_SHOW_SLIDES: u16 = 0x0412;
    pub const LIST: u16 = 0x07D0;
    pub const FONTS: u16 = 0x07D5;
    pub const SOUNDS: u16 = 0x07E4;
    pub const SOUND: u16 = 0x07E6;
    pub const SOUND_DATA: u16 = 0x07E7;
    pub const COLOR_SCHEME: u16 = 0x07F0;
    pub const PICTURE_BULLETS: u16 = 0x07F8;
    pub const PICTURE_BULLET: u16 = 0x07F9;
    pub const OBJECT_REFERENCE: u16 = 0x0BC1;
    pub const PLACEHOLDER: u16 = 0x0BC3;
    pub const OUTLINE_REFERENCE: u16 = 0x0F9E;
    pub const TEXT_HEADER: u16 = 0x0F9F;
    pub const TEXT_CHARACTERS: u16 = 0x0FA0;
    pub const TEXT_STYLES: u16 = 0x0FA1;
    pub const TEXT_LEVELS: u16 = 0x0FA2;
    pub const MASTER_STYLE: u16 = 0x0FA3;
    pub const DEFAULT_CHARACTERS: u16 = 0x0FA4;
    pub const DEFAULT_PARAGRAPH: u16 = 0x0FA5;
    pub const TEXT_RULER: u16 = 0x0FA6;
    pub const TEXT_BYTES: u16 = 0x0FA8;
    pub const TEXT_LANGUAGES: u16 = 0x0FAA;
    pub const TEXT_STYLES_9: u16 = 0x0FAC;
    pub const MASTER_STYLE_9: u16 = 0x0FAD;
    pub const OUTLINE_STYLES_9: u16 = 0x0FAE;
    pub const OUTLINE_HEADER_9: u16 = 0x0FAF;
    pub const FONT: u16 = 0x0FB7;
    pub const STRING: u16 = 0x0FBA;
    pub const OLE_OBJECT: u16 = 0x0FC3;
    pub const HANDOUT: u16 = 0x0FC9;
    pub const OLE_EMBED: u16 = 0x0FCC;
    pub const HYPERLINK_ATOM: u16 = 0x0FD3;
    pub const HYPERLINK: u16 = 0x0FD7;
    pub const FIELD_SLIDE_NUMBER: u16 = 0x0FD8;
    pub const HEADERS: u16 = 0x0FD9;
    pub const HEADERS_ATOM: u16 = 0x0FDA;
    pub const TEXT_INTERACTION: u16 = 0x0FDF;
    pub const HYPERLINK_9: u16 = 0x0FE4;
    pub const SLIDE_LIST: u16 = 0x0FF0;
    pub const ANIMATION_ATOM: u16 = 0x0FF1;
    pub const INTERACTION: u16 = 0x0FF2;
    pub const INTERACTION_ATOM: u16 = 0x0FF3;
    pub const USER_EDIT: u16 = 0x0FF5;
    pub const FIELD_DATE: u16 = 0x0FF7;
    pub const FIELD_GENERIC_DATE: u16 = 0x0FF8;
    pub const FIELD_HEADER: u16 = 0x0FF9;
    pub const FIELD_FOOTER: u16 = 0x0FFA;
    pub const MEDIA_ATOM: u16 = 0x1004;
    pub const VIDEO: u16 = 0x1005;
    pub const AVI_MOVIE: u16 = 0x1006;
    pub const MCI_MOVIE: u16 = 0x1007;
    pub const MIDI_SOUND: u16 = 0x100D;
    pub const EMBEDDED_SOUND: u16 = 0x100F;
    pub const LINKED_SOUND: u16 = 0x1010;
    pub const OLE_STORAGE: u16 = 0x1011;
    pub const EMBEDDED_SOUND_ATOM: u16 = 0x1013;
    pub const ANIMATION: u16 = 0x1014;
    pub const FIELD_RTF_DATE: u16 = 0x1015;
    pub const TAGS: u16 = 0x1388;
    pub const BINARY_TAG: u16 = 0x138A;
    pub const BINARY_TAG_DATA: u16 = 0x138B;
    pub const PERSIST_DIRECTORY: u16 = 0x1772;
    pub const BUILD_LIST: u16 = 0x2B02;
    pub const COMMENT: u16 = 0x2EE0;
    pub const COMMENT_ATOM: u16 = 0x2EE1;
    pub const CRYPT_SESSION: u16 = 0x2F14;
    pub const TIME_NODE_CONTAINER: u16 = 0xF144;

    pub const ART_GROUP: u16 = 0xF000;
    pub const ART_PICTURES: u16 = 0xF001;
    pub const ART_DRAWING: u16 = 0xF002;
    pub const ART_SHAPES: u16 = 0xF003;
    pub const ART_SHAPE: u16 = 0xF004;
    pub const ART_PICTURE_ENTRY: u16 = 0xF007;
    pub const ART_GROUP_BOUNDS: u16 = 0xF009;
    pub const ART_SHAPE_ATOM: u16 = 0xF00A;
    pub const ART_PROPERTIES: u16 = 0xF00B;
    pub const ART_TEXT: u16 = 0xF00D;
    pub const ART_CHILD_ANCHOR: u16 = 0xF00F;
    pub const ART_ANCHOR: u16 = 0xF010;
    pub const ART_CLIENT_DATA: u16 = 0xF011;
    pub const ART_CONNECTOR_RULE: u16 = 0xF012;
    pub const ART_RULES: u16 = 0xF005;
    pub const ART_SECOND_PROPERTIES: u16 = 0xF121;
    pub const ART_THIRD_PROPERTIES: u16 = 0xF122;
}

/// What is read at a place where there is nothing is zero.
pub(super) fn u16_at(data: &[u8], at: usize) -> u16 {
    data.get(at..).and_then(|rest| rest.first_chunk()).map_or(0, |bytes| u16::from_le_bytes(*bytes))
}

pub(super) fn u8_at(data: &[u8], at: usize) -> u8 {
    data.get(at).copied().unwrap_or(0)
}

pub(super) fn i16_at(data: &[u8], at: usize) -> i16 {
    u16_at(data, at) as i16
}

pub(super) fn u32_at(data: &[u8], at: usize) -> u32 {
    data.get(at..).and_then(|rest| rest.first_chunk()).map_or(0, |bytes| u32::from_le_bytes(*bytes))
}

pub(super) fn i32_at(data: &[u8], at: usize) -> i32 {
    u32_at(data, at) as i32
}

/// A text of two bytes for each character, up to the first zero.
pub(super) fn wide_string(data: &[u8]) -> String {
    let units = data.as_chunks::<2>().0.iter().map(|unit| u16::from_le_bytes(*unit));
    String::from_utf16_lossy(&units.take_while(|unit| *unit != 0).collect::<Vec<_>>())
}

/// Reads one value after the other. Nothing is read behind the end.
#[derive(Clone, Debug)]
pub(super) struct Reader<'a> {
    pub rest: &'a [u8],
}

impl<'a> Reader<'a> {
    pub fn new(rest: &'a [u8]) -> Self {
        Self { rest }
    }

    pub fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.rest.split_at_checked(count)?;
        self.rest = rest;
        Some(taken)
    }

    pub fn u16(&mut self) -> Option<u16> {
        self.take(2).map(|bytes| u16_at(bytes, 0))
    }

    pub fn i16(&mut self) -> Option<i16> {
        self.u16().map(|value| value as i16)
    }

    pub fn u32(&mut self) -> Option<u32> {
        self.take(4).map(|bytes| u32_at(bytes, 0))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Record<'a> {
    /// What tells several records of a kind apart.
    pub instance: u16,
    pub kind: u16,
    pub data: &'a [u8],
}

impl<'a> Record<'a> {
    /// The record at a place. One that says it is longer than what is left ends there.
    pub fn read(bytes: &'a [u8], at: usize) -> Option<Self> {
        let head = bytes.get(at..at.checked_add(8)?)?;
        let rest = &bytes[at + 8..];
        let length = (u32_at(head, 4) as usize).min(rest.len());
        Some(Self { instance: u16_at(head, 0) >> 4, kind: u16_at(head, 2), data: &rest[..length] })
    }

    /// The records in it, when it is one that has others.
    pub fn children(self) -> Records<'a> {
        Records { rest: self.data }
    }

    pub fn all(self, kind: u16) -> impl Iterator<Item = Record<'a>> {
        self.children().filter(move |record| record.kind == kind)
    }

    pub fn child(self, kind: u16) -> Option<Record<'a>> {
        self.all(kind).next()
    }

    pub fn child_with(self, kind: u16, instance: u16) -> Option<Record<'a>> {
        self.all(kind).find(|record| record.instance == instance)
    }

    /// The text of the string with a number.
    pub fn string(self, instance: u16) -> Option<String> {
        self.child_with(kind::STRING, instance).map(|record| wide_string(record.data))
    }

    /// What a later version of the program added to a record: `___PPT9`, `___PPT10` and so on.
    pub fn extension(self, name: &str) -> Option<Records<'a>> {
        let tags = self.child(kind::TAGS)?;
        let mut tags = tags.all(kind::BINARY_TAG);
        let tag = tags.find(|tag| tag.string(0).is_some_and(|known| known == name))?;
        tag.child(kind::BINARY_TAG_DATA).map(Record::children)
    }
}

/// The records of a run of bytes.
#[derive(Clone, Debug, Default)]
pub(super) struct Records<'a> {
    pub rest: &'a [u8],
}

impl<'a> Iterator for Records<'a> {
    type Item = Record<'a>;

    fn next(&mut self) -> Option<Record<'a>> {
        let record = Record::read(self.rest, 0)?;
        self.rest = &self.rest[8 + record.data.len()..];
        Some(record)
    }
}
