//! The streams of a file, and where its parts are. A program that saves quickly only adds what has
//! changed to the end of a file, with a new list of the places of the parts.

use super::key::LegacyKey;
use super::record::{i32_at, kind, u16_at, u32_at, Record, Records};
use ferroui_openxml_encryption::compound::CompoundFile;
use ferroui_openxml_encryption::EncryptionError;
use rustc_hash::FxHashMap;
use std::borrow::Cow;

const MAIN: &str = "PowerPoint Document";
const SAVED_BY: &str = "Current User";
const PICTURES: &str = "Pictures";
/// Where a file that PowerPoint 95 can open as well has its streams.
const DUAL: &str = "PP97_DUALSTORAGE/";
/// What the pictures of a file with a password are decrypted with, and the parts with their numbers.
const PICTURE_BLOCK: u32 = 0;
/// A file is not saved quickly for ever.
const MOST_EDITS: usize = 10_000;

/// Whether a file is a presentation of the binary format.
pub(crate) fn is_binary(bytes: &[u8]) -> bool {
    CompoundFile::is_compound(bytes) && CompoundFile::open(bytes).is_ok_and(|file| file.has(MAIN))
}

/// Whether a file of the binary format needs a password that the user has to know.
pub(crate) fn needs_password(bytes: &[u8]) -> bool {
    is_binary(bytes) && matches!(BinaryFile::open(bytes, None), Err(EncryptionError::WrongPassword))
}

pub(super) struct BinaryFile<'a> {
    compound: CompoundFile<'a>,
    /// The folder with its streams.
    folder: &'static str,
    main: Vec<u8>,
    pictures: Vec<u8>,
    /// Where the parts are.
    places: FxHashMap<u32, u32>,
    document: u32,
    key: Option<LegacyKey>,
}

impl<'a> BinaryFile<'a> {
    /// Opens a file. One that is encrypted needs its password; without one, the password that
    /// programs use when nobody gave one is tried.
    pub fn open(bytes: &'a [u8], password: Option<&str>) -> Result<Self, EncryptionError> {
        let compound = CompoundFile::open(bytes)?;
        let folder = if compound.has(&format!("{DUAL}{MAIN}")) { DUAL } else { "" };
        let main = compound.stream(&format!("{folder}{MAIN}"))?;
        // A picture that cannot be read is missing, and the slides are there all the same.
        let pictures = compound.stream(&format!("{folder}{PICTURES}")).unwrap_or_default();
        let saved_by = compound.stream(&format!("{folder}{SAVED_BY}")).unwrap_or_default();
        let (places, document) = (FxHashMap::default(), 0);
        let mut this = Self { compound, folder, main, pictures, places, document, key: None };
        let session = this.read_places(u32_at(&saved_by, 16) as usize);
        if let Some(session) = session.filter(|session| *session != 0) {
            let place = this.places.get(&session).map_or(usize::MAX, |place| *place as usize);
            let session = Record::read(&this.main, place).filter(|record| record.kind == kind::CRYPT_SESSION);
            let session = session.ok_or(EncryptionError::Damaged("its key is missing"))?;
            this.key = Some(LegacyKey::open(session.data, password)?);
            this.decrypt_pictures();
        }
        Ok(this)
    }

    /// Reads the lists of the places, the newest first. Returns the number of the part that says how
    /// the file is encrypted.
    fn read_places(&mut self, last_edit: usize) -> Option<u32> {
        let is_edit = |at: usize| Record::read(&self.main, at).is_some_and(|record| record.kind == kind::USER_EDIT);
        // A file whose end is missing or wrong is searched for the last edit that can be read.
        let mut next = if is_edit(last_edit) { Some(last_edit) } else { self.find_last_edit() };
        let mut session = None;
        for _ in 0..MOST_EDITS {
            let Some(at) = next.filter(|at| is_edit(*at)) else { break };
            let Some(edit) = Record::read(&self.main, at) else { break };
            if self.document == 0 {
                self.document = u32_at(edit.data, 16);
                session = Some(u32_at(edit.data, 28));
            }
            let directory = Record::read(&self.main, u32_at(edit.data, 12) as usize);
            let directory = directory.filter(|record| record.kind == kind::PERSIST_DIRECTORY);
            let mut entries = directory.map_or(&[][..], |record| record.data);
            while entries.len() >= 4 {
                let head = u32_at(entries, 0);
                let (first, count) = (head & 0xF_FFFF, (head >> 20) as usize);
                for (index, place) in entries[4..].as_chunks::<4>().0.iter().take(count).enumerate() {
                    self.places.entry(first + index as u32).or_insert(u32::from_le_bytes(*place));
                }
                entries = entries.get(4 + 4 * count..).unwrap_or_default();
            }
            let before = u32_at(edit.data, 8) as usize;
            next = Some(before).filter(|before| *before != 0 && *before < at);
        }
        session
    }

    /// Whether the file has the format of PowerPoint 95, whose records are others.
    pub fn is_old(&self) -> bool {
        u32_at(&self.main, 0) == 3 && u16_at(&self.main, 16) == 1_000
    }

    fn find_last_edit(&self) -> Option<usize> {
        let (mut at, mut last) = (0, None);
        while let Some(record) = Record::read(&self.main, at) {
            if record.kind == kind::USER_EDIT {
                last = Some(at);
            }
            at += 8 + record.data.len();
        }
        last
    }

    /// The bytes of a part: its record.
    pub fn part(&self, number: u32) -> Option<Cow<'_, [u8]>> {
        let place = *self.places.get(&number)? as usize;
        let Some(key) = &self.key else {
            let record = Record::read(&self.main, place)?;
            return Some(Cow::Borrowed(&self.main[place..place + 8 + record.data.len()]));
        };
        let head = key.decrypt(number, self.main.get(place..place.checked_add(8)?)?);
        let rest = self.main.len() - place - 8;
        let length = 8 + (u32_at(&head, 4) as usize).min(rest);
        Some(Cow::Owned(key.decrypt(number, &self.main[place..place + length])))
    }

    /// The part with the document itself.
    pub fn document(&self) -> Option<Cow<'_, [u8]>> {
        let is_document = |bytes: &[u8]| Record::read(bytes, 0).is_some_and(|record| record.kind == kind::DOCUMENT);
        let known = self.part(self.document).filter(|bytes| is_document(bytes));
        known.or_else(|| self.places.keys().find_map(|number| self.part(*number).filter(|bytes| is_document(bytes))))
    }

    /// The picture that the stream of the pictures has at a place.
    pub fn picture(&self, place: u32) -> Option<Record<'_>> {
        Record::read(&self.pictures, place as usize)
    }

    /// Every field of every picture is encrypted on its own.
    fn decrypt_pictures(&mut self) {
        let Some(key) = &self.key else { return };
        let mut at = 0;
        while at + 8 <= self.pictures.len() {
            let head = key.decrypt(PICTURE_BLOCK, &self.pictures[at..at + 8]);
            self.pictures[at..at + 8].copy_from_slice(&head);
            let end = (at + 8).saturating_add(u32_at(&head, 4) as usize).min(self.pictures.len());
            let (instance, kind) = (u16_at(&head, 0) >> 4, u16_at(&head, 2));
            at += 8;
            for length in super::pictures::field_lengths(kind, instance) {
                let until = (at + length).min(end);
                let field = key.decrypt(PICTURE_BLOCK, &self.pictures[at..until]);
                self.pictures[at..until].copy_from_slice(&field);
                at = until;
            }
            let data = key.decrypt(PICTURE_BLOCK, &self.pictures[at..end]);
            self.pictures[at..end].copy_from_slice(&data);
            at = end;
        }
    }

    /// The properties of the file: their numbers with their values.
    pub fn properties(&self, stream: &str) -> PropertySet {
        let data = self.compound.stream(&format!("{}{stream}", self.folder)).unwrap_or_default();
        PropertySet::read(&data)
    }
}

/// A value of a property of a file.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum PropertyValue {
    Text(String),
    Number(i32),
    /// A time in tenths of microseconds since 1601.
    Time(u64),
}

/// A set of properties ([MS-OLEPS]).
#[derive(Debug, Default)]
pub(super) struct PropertySet(Vec<(u32, PropertyValue)>);

impl PropertySet {
    fn read(data: &[u8]) -> Self {
        // The head of the stream with the kind and the place of the first set.
        let start = u32_at(data, 44) as usize;
        let Some(set) = data.get(start..).filter(|_| start >= 48) else { return Self::default() };
        let count = (u32_at(set, 4) as usize).min(set.len() / 8);
        let entries = (0..count).map(|index| (u32_at(set, 8 + 8 * index), u32_at(set, 12 + 8 * index) as usize));
        let entries: Vec<(u32, usize)> = entries.collect();
        let page = entries.iter().find(|(id, _)| *id == 1).map_or(1252, |(_, at)| u16_at(set, at + 4));
        let read = |(id, at): (u32, usize)| {
            let value = match u16_at(set, at) {
                2 | 3 => PropertyValue::Number(i32_at(set, at + 4)),
                30 => {
                    let text = set.get(at + 8..)?;
                    let text = &text[..(u32_at(set, at + 4) as usize).min(text.len())];
                    PropertyValue::Text(narrow_string(text, page))
                }
                31 => {
                    let text = set.get(at + 8..)?;
                    let length = (u32_at(set, at + 4) as usize).saturating_mul(2).min(text.len());
                    PropertyValue::Text(super::record::wide_string(&text[..length]))
                }
                64 => PropertyValue::Time(u64::from(u32_at(set, at + 4)) | u64::from(u32_at(set, at + 8)) << 32),
                _ => return None,
            };
            Some((id, value))
        };
        Self(entries.into_iter().filter_map(read).collect())
    }

    fn get(&self, id: u32) -> Option<&PropertyValue> {
        self.0.iter().find(|(known, _)| *known == id).map(|(_, value)| value)
    }

    pub fn text(&self, id: u32) -> Option<&str> {
        match self.get(id)? {
            PropertyValue::Text(text) => Some(text.trim()).filter(|text| !text.is_empty()),
            _ => None,
        }
    }

    /// A time as text of ISO 8601.
    pub fn time(&self, id: u32) -> Option<String> {
        match self.get(id)? {
            PropertyValue::Time(time) => time_text(*time),
            _ => None,
        }
    }
}

/// A text of one byte for each character, in the page of Western Europe or in UTF-8.
fn narrow_string(bytes: &[u8], page: u16) -> String {
    let end = bytes.iter().position(|byte| *byte == 0).unwrap_or(bytes.len());
    let bytes = &bytes[..end];
    if page == 65001 {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    bytes.iter().map(|byte| western(*byte)).collect()
}

/// A character of code page 1252.
pub(super) fn western(byte: u8) -> char {
    const OWN: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž', '\u{8F}', '\u{90}', '‘',
        '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9D}', 'ž', 'Ÿ',
    ];
    match byte {
        0x80..=0x9F => OWN[usize::from(byte - 0x80)],
        byte => char::from(byte),
    }
}

/// A time of Windows as text.
fn time_text(time: u64) -> Option<String> {
    let seconds = time / 10_000_000;
    // The days from 1601 to 1970.
    let days = (seconds / 86_400).checked_sub(134_774)? as i64;
    let second = seconds % 86_400;
    // The years are counted from March, so that the day of a leap year is the last one.
    let shifted = days + 719_468;
    let (era, day) = (shifted / 146_097, shifted % 146_097);
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let date = day - (153 * month + 2) / 5 + 1;
    let (month, next) = if month < 10 { (month + 3, 0) } else { (month - 9, 1) };
    let year = year + era * 400 + next;
    let (hour, minute, second) = (second / 3_600, second / 60 % 60, second % 60);
    (1970..=9999).contains(&year).then(|| format!("{year:04}-{month:02}-{date:02}T{hour:02}:{minute:02}:{second:02}Z"))
}

/// The records in the bytes of a part.
pub(super) fn part_record(bytes: &[u8]) -> Option<Record<'_>> {
    Records { rest: bytes }.next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_dates() {
        assert_eq!(time_text(116_444_736_000_000_000).as_deref(), Some("1970-01-01T00:00:00Z"));
        // 2004-02-29T12:34:56Z.
        assert_eq!(time_text((1_078_058_096 + 11_644_473_600) * 10_000_000).as_deref(), Some("2004-02-29T12:34:56Z"));
        assert_eq!(time_text(0), None);
    }

    #[test]
    fn nothing_is_read_behind_the_end() {
        assert_eq!(Record::read(&[0; 7], 0), None);
        let record = Record::read(&[0x20, 0, 0xE8, 3, 255, 255, 255, 255, 1, 2], 0).unwrap();
        assert_eq!((record.instance, record.kind, record.data), (2, 0x03E8, &[1, 2][..]));
        assert!(Record::read(&[1, 2, 3], usize::MAX).is_none());
    }
}
