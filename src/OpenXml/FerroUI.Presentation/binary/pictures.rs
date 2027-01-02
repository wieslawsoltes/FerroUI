//! The pictures of a file, which shapes name by their number in a list.

use super::file::BinaryFile;
use super::record::{i32_at, kind, u16_at, u32_at, Record};
use ferroui_openxml::ct;
use std::borrow::Cow;
use std::io::Read;
use std::ops::RangeInclusive;

/// The records of pictures, and the one of an entry of the list.
const PICTURES: RangeInclusive<u16> = 0xF018..=0xF117;
const EMF: u16 = 0xF01A;
const WMF: u16 = 0xF01B;
const PICT: u16 = 0xF01C;
const JPEG: u16 = 0xF01D;
const PNG: u16 = 0xF01E;
const DIB: u16 = 0xF01F;
const TIFF: u16 = 0xF029;
const OTHER_JPEG: u16 = 0xF02A;

const IDENTIFIER: usize = 16;
/// What a metafile has before its data: its sizes, and whether it is compressed.
const METAFILE_HEAD: usize = 34;
/// Where a picture that is in the entry itself starts, without its name.
const ENTRY_HEAD: usize = 36;
const DEFLATED: u8 = 0;
/// As large as a metafile may get that is unpacked.
const LARGEST: u64 = 256 << 20;
const EMU_PER_INCH: i64 = 914_400;

/// The identifiers of a picture that has two of them are told by its instance.
fn has_second_identifier(kind: u16, instance: u16) -> bool {
    match kind {
        EMF => instance == 0x3D5,
        WMF => instance == 0x217,
        PICT => instance == 0x543,
        JPEG | OTHER_JPEG => matches!(instance, 0x46B | 0x6E3),
        PNG => instance == 0x6E1,
        DIB => instance == 0x7A9,
        TIFF => instance == 0x6E5,
        _ => false,
    }
}

fn is_metafile(kind: u16) -> bool {
    matches!(kind, EMF | WMF | PICT)
}

/// The lengths of what a picture has before its data.
pub(super) fn field_lengths(kind: u16, instance: u16) -> Vec<usize> {
    if kind == super::record::kind::ART_PICTURE_ENTRY {
        return vec![1, 1, 16, 2, 4, 4, 4, 1, 1, 1, 1];
    }
    if !PICTURES.contains(&kind) {
        return Vec::new();
    }
    let mut lengths = vec![IDENTIFIER; if has_second_identifier(kind, instance) { 2 } else { 1 }];
    lengths.push(if is_metafile(kind) { METAFILE_HEAD } else { 1 });
    lengths
}

/// A picture as a file of its own.
pub(super) struct PictureFile {
    pub data: Vec<u8>,
    pub extension: &'static str,
    pub content_type: &'static str,
}

/// The list of the pictures of a file.
pub(super) struct PictureList<'a> {
    file: &'a BinaryFile<'a>,
    entries: Vec<Record<'a>>,
}

impl<'a> PictureList<'a> {
    /// The list of a group of drawings.
    pub fn new(file: &'a BinaryFile<'a>, drawings: Option<Record<'a>>) -> Self {
        let list = drawings.and_then(|drawings| drawings.child(kind::ART_PICTURES));
        Self { file, entries: list.map(|list| list.children().collect()).unwrap_or_default() }
    }

    /// The record of a picture. Its number starts with 1.
    fn record(&self, number: u32) -> Option<Record<'a>> {
        let entry = *self.entries.get(usize::try_from(number).ok()?.checked_sub(1)?)?;
        if entry.kind != kind::ART_PICTURE_ENTRY {
            return Some(entry).filter(|entry| PICTURES.contains(&entry.kind));
        }
        let is_picture = |record: &Record<'_>| PICTURES.contains(&record.kind);
        let name = usize::from(entry.data.get(33).copied().unwrap_or(0));
        let inside = Record::read(entry.data, ENTRY_HEAD + name).filter(is_picture);
        inside.or_else(|| self.file.picture(u32_at(entry.data, 28)).filter(is_picture))
    }

    pub fn file(&self, number: u32) -> Option<PictureFile> {
        picture_file(self.record(number)?)
    }

    /// The rows of a pattern of 8 by 8 points. The dark ones are in front.
    pub fn pattern(&self, number: u32) -> Option<[u8; 8]> {
        let record = self.record(number).filter(|record| record.kind == DIB)?;
        let bitmap = contents(record)?;
        let head = u32_at(bitmap, 0) as usize;
        let (width, height) = (i32_at(bitmap, 4), i32_at(bitmap, 8));
        if width != 8 || height.abs() != 8 || u16_at(bitmap, 14) != 1 || head < 40 {
            return None;
        }
        let light =
            |at: usize| bitmap.get(at..at + 3).map_or(0, |color| color.iter().map(|part| u32::from(*part)).sum());
        let (first, second): (u32, u32) = (light(head), light(head + 4));
        let rows = bitmap.get(head + 8..head + 40)?;
        let mut result = [0; 8];
        for (index, row) in rows.as_chunks::<4>().0.iter().enumerate() {
            let at = if height > 0 { 7 - index } else { index };
            result[at] = if first < second { !row[0] } else { row[0] };
        }
        Some(result)
    }
}

/// What comes after the identifiers and the head of a picture.
fn contents(record: Record<'_>) -> Option<&[u8]> {
    record.data.get(field_lengths(record.kind, record.instance).iter().sum()..)
}

pub(super) fn picture_file(record: Record<'_>) -> Option<PictureFile> {
    let data = contents(record)?;
    let (data, extension, content_type) = match record.kind {
        JPEG | OTHER_JPEG => (data.to_vec(), "jpeg", ct::JPEG),
        PNG => (data.to_vec(), "png", ct::PNG),
        TIFF => (data.to_vec(), "tiff", ct::TIFF),
        DIB => (bitmap_file(data)?, "bmp", ct::BMP),
        EMF | WMF | PICT => {
            let head = record.data.get(record.data.len() - data.len() - METAFILE_HEAD..)?;
            let data = unpack(data, head[32])?;
            match record.kind {
                EMF => (data.into_owned(), "emf", ct::EMF),
                WMF => (placed(&data, head), "wmf", ct::WMF),
                _ => {
                    // The file has 512 bytes of its program first.
                    (std::iter::repeat_n(0, 512).chain(data.iter().copied()).collect(), "pict", "image/pict")
                }
            }
        }
        _ => return None,
    };
    Some(PictureFile { data, extension, content_type })
}

fn unpack(data: &[u8], compression: u8) -> Option<Cow<'_, [u8]>> {
    if compression != DEFLATED {
        return Some(Cow::Borrowed(data));
    }
    let mut unpacked = Vec::new();
    // What is there of a broken one is shown.
    let _ = flate2::read::ZlibDecoder::new(data).take(LARGEST).read_to_end(&mut unpacked);
    (!unpacked.is_empty()).then_some(Cow::Owned(unpacked))
}

/// A bitmap in memory has no head of a file, which says where its points start.
fn bitmap_file(data: &[u8]) -> Option<Vec<u8>> {
    let head = u32_at(data, 0);
    let (depth, compression) = (u16_at(data, 14), u32_at(data, 16));
    let colors = match head {
        12 => 3 * (1_u32 << depth_of(data).min(8)),
        40.. => {
            let used = u32_at(data, 32);
            let count = if used == 0 && depth <= 8 { 1 << depth } else { used.min(256) };
            4 * count + if head == 40 && compression == 3 { 12 } else { 0 }
        }
        _ => return None,
    };
    let length = u32::try_from(data.len()).ok()?.checked_add(14)?;
    let mut file = b"BM".to_vec();
    file.extend(length.to_le_bytes());
    file.extend([0; 4]);
    file.extend((14 + head + colors).to_le_bytes());
    file.extend(data);
    Some(file)
}

fn depth_of(data: &[u8]) -> u16 {
    u16_at(data, 10)
}

/// A metafile of the old kind with a head that says how large it is.
fn placed(data: &[u8], head: &[u8]) -> Vec<u8> {
    const KEY: u32 = 0x9AC6_CDD7;
    if u32_at(data, 0) == KEY {
        return data.to_vec();
    }
    let [left, top, right, bottom] = [4, 8, 12, 16].map(|at| i32_at(head, at));
    let width = i64::from(i32_at(head, 20));
    let units = i64::from(right) - i64::from(left);
    let inch = if width > 0 { (units * EMU_PER_INCH + width / 2) / width } else { 0 };
    let sides = [left, top, right, bottom].map(i16::try_from);
    let [Ok(left), Ok(top), Ok(right), Ok(bottom)] = sides else { return data.to_vec() };
    let Ok(inch) = u16::try_from(inch) else { return data.to_vec() };
    if right <= left || bottom <= top || inch == 0 {
        return data.to_vec();
    }
    let mut file = KEY.to_le_bytes().to_vec();
    file.extend([0; 2]);
    file.extend([left, top, right, bottom].iter().flat_map(|side| side.to_le_bytes()));
    file.extend(inch.to_le_bytes());
    file.extend([0; 4]);
    let sum = file.as_chunks::<2>().0.iter().fold(0, |sum, word| sum ^ u16::from_le_bytes(*word));
    file.extend(sum.to_le_bytes());
    file.extend(data);
    file
}
