//! Applying table-keyed patches (section 6.2 of the standard), in steps, as glyph-keyed patches
//! are applied.
//!
//! A table-keyed patch (`iftk`) holds one Brotli stream a table: a table is dropped (`DROP_TABLE`),
//! replaced by the stream decoded alone (`REPLACE_TABLE`), or written again from the stream
//! decoded with the table as it is in the font as its dictionary (Shared Brotli, a raw LZ77
//! dictionary). Tables the patch does not name are copied as they are.
//!
//! **The window.** The Brotli decoder of this project takes a dictionary as the bytes before the
//! output in the window of the stream, as Brotli's custom dictionary was. That addresses the
//! same bytes as a raw dictionary of Shared Brotli, and the static dictionary at the same
//! distances, as long as the dictionary and the whole output fit in the window the stream
//! declares (`(1 << WBITS) - 16` bytes) and the stream is not of the large-window format. A
//! patch with a table beyond that is refused with [`FontDecodeError::Unsupported`] before
//! anything is decoded: nothing is decoded approximately, and the face moves on to its next
//! `src` entry. The output is bounded by `maxUncompressedLength`, so the check uses it.

use super::map::{PatchMap, PlannedPatch};
use crate::sfnt::{assemble, read_directory, ReadBe, TableRecord, Tag};
use crate::woff2::{BrotliDecoderFactory, BrotliDictionaryDecoderFactory, BrotliStatus, IBrotliDecoder};
use crate::{FontDecodeError, WebFontLimits};

const MALFORMED: FontDecodeError = FontDecodeError::Malformed("table patch");
const TOO_LARGE: FontDecodeError = FontDecodeError::LimitExceeded("decoded size");
/// The format tag of a table-keyed patch.
pub(super) const TABLE_PATCH_TAG: &[u8; 4] = b"iftk";
/// `format`, `reserved`, `compatibilityId` and `patchesCount`.
const HEADER: usize = 26;
/// `tag`, `flags` and `maxUncompressedLength` of a table patch.
const TABLE_HEADER: usize = 9;
/// The most output of one decompression call.
const DECOMPRESS_CHUNK: usize = 256 * 1024;
/// The most table patches of one patch: more than a font has tables.
const MAX_TABLE_PATCHES: usize = 1024;

/// `flags` of a table patch: the stream is decoded without a dictionary.
pub const REPLACE_TABLE: u8 = 1;
/// `flags` of a table patch: the table is removed and the stream is not read.
pub const DROP_TABLE: u8 = 1 << 1;

/// The window of a Brotli stream in bytes of history (`(1 << WBITS) - 16`, RFC 7932, section
/// 9.1), from the first bits of the stream. `None` for a stream of the large-window format and
/// for one too short to say.
pub fn stream_window(stream: &[u8]) -> Option<usize> {
    stream_window_bits(stream).map(|bits| (1usize << bits) - 16)
}

/// WBITS of a Brotli stream (RFC 7932, section 9.1): 10 to 24. `None` for the large-window
/// format (`1 000 001`) and for an empty stream.
pub fn stream_window_bits(stream: &[u8]) -> Option<u32> {
    let bits = u32::from(*stream.first()?) | u32::from(stream.get(1).copied().unwrap_or(0)) << 8;
    if bits & 1 == 0 {
        return Some(16);
    }
    let three = (bits >> 1) & 7;
    if three != 0 {
        return Some(17 + three);
    }
    match (bits >> 4) & 7 {
        0 => Some(17),
        1 => None,
        more => Some(8 + more),
    }
}

/// What a table patch does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Drop,
    Replace,
    /// Decoded with the table of the font, or nothing when the font has none, as its dictionary.
    Patch,
}

struct TablePatch {
    tag: Tag,
    action: Action,
    max_length: usize,
    /// The stream, a range of the encoded patch.
    stream: std::ops::Range<usize>,
}

enum Stage {
    Decompress { index: usize, decoder: Box<dyn IBrotliDecoder>, input: usize, output: Vec<u8> },
    Finish,
    Done,
}

/// Applies one table-keyed patch to a font. A table-keyed patch invalidates the patch maps, so it
/// is applied alone; the maps of the font it makes are read again before anything else is
/// planned (section 4.3).
pub struct TableKeyedPatchJob {
    font: Vec<u8>,
    version: u32,
    records: Vec<TableRecord>,
    encoded: Vec<u8>,
    tables: Vec<TablePatch>,
    written: Vec<(Tag, Vec<u8>)>,
    limits: WebFontLimits,
    brotli: BrotliDecoderFactory,
    dictionary_brotli: BrotliDictionaryDecoderFactory,
    stage: Stage,
}

impl TableKeyedPatchJob {
    /// Starts applying `patch`, which `maps` listed as `planned`. The header and every table patch
    /// are checked here, the window of every stream included, before anything is decompressed.
    pub fn new(
        font: Vec<u8>,
        maps: &[PatchMap],
        planned: &PlannedPatch,
        encoded: Vec<u8>,
        brotli: BrotliDecoderFactory,
        dictionary_brotli: BrotliDictionaryDecoderFactory,
        limits: WebFontLimits,
    ) -> Result<Self, FontDecodeError> {
        let (version, records) = read_directory(&font, 0, &limits)?;
        let header = encoded.get(..HEADER).ok_or(FontDecodeError::Truncated)?;
        if &header[..4] != TABLE_PATCH_TAG {
            return Err(FontDecodeError::Unsupported("patch format"));
        }
        // Against the table that listed it (section 6.2.1, as for glyph-keyed patches).
        let map = maps.iter().find(|map| map.tag() == planned.table).ok_or(MALFORMED)?;
        if map.compatibility_id()[..] != header[8..24] {
            return Err(FontDecodeError::Malformed("the patch is for another font"));
        }
        let count = encoded.u16_at(24).ok_or(FontDecodeError::Truncated)? as usize;
        if count > MAX_TABLE_PATCHES {
            return Err(FontDecodeError::LimitExceeded("table patches"));
        }
        let offsets_end = HEADER + (count + 1) * 4;
        let mut offsets = Vec::with_capacity(count + 1);
        for index in 0..=count {
            offsets.push(encoded.u32_at(HEADER + index * 4).ok_or(FontDecodeError::Truncated)? as usize);
        }
        let mut tables: Vec<TablePatch> = Vec::with_capacity(count);
        let mut total = 0usize;
        for pair in offsets.windows(2) {
            let (start, end) = (pair[0], pair[1]);
            if start < offsets_end
                || start.checked_add(TABLE_HEADER).is_none_or(|min_end| end < min_end)
                || end > encoded.len()
            {
                return Err(MALFORMED);
            }
            let tag: Tag = encoded[start..start + 4].try_into().map_err(|_| MALFORMED)?;
            if tables.iter().any(|table| table.tag == tag) {
                return Err(FontDecodeError::Malformed("a table is patched twice"));
            }
            let flags = encoded[start + 4];
            let max_length = encoded.u32_at(start + 5).ok_or(FontDecodeError::Truncated)? as usize;
            let action = if flags & DROP_TABLE != 0 {
                Action::Drop
            } else if flags & REPLACE_TABLE != 0 {
                Action::Replace
            } else {
                Action::Patch
            };
            let stream = start + TABLE_HEADER..end;
            if action != Action::Drop {
                total = total.saturating_add(max_length);
                if max_length > limits.max_decoded_size || total > limits.max_decoded_size {
                    return Err(TOO_LARGE);
                }
                // Only a dictionary depends on the window: a stream decoded alone is any length.
                let dictionary = match action {
                    Action::Patch => records.iter().find(|record| record.tag == tag).map_or(0, |record| record.length),
                    _ => 0,
                };
                if dictionary > 0 {
                    let window = stream_window(&encoded[stream.clone()])
                        .ok_or(FontDecodeError::Unsupported("a Brotli stream of the large-window format"))?;
                    if dictionary.saturating_add(max_length) > window {
                        return Err(FontDecodeError::Unsupported("a table patch beyond the window of its stream"));
                    }
                }
            }
            tables.push(TablePatch { tag, action, max_length, stream });
        }
        let mut job = Self {
            font,
            version,
            records,
            encoded,
            tables,
            written: Vec::new(),
            limits,
            brotli,
            dictionary_brotli,
            stage: Stage::Finish,
        };
        job.stage = job.next_stage(0);
        Ok(job)
    }

    /// The stage that decodes the first table patch at or after `index` that has a stream.
    fn next_stage(&self, index: usize) -> Stage {
        let Some(at) = (index..self.tables.len()).find(|at| self.tables[*at].action != Action::Drop) else {
            return Stage::Finish;
        };
        let table = &self.tables[at];
        let decoder = match table.action {
            Action::Patch => {
                let base = self.records.iter().find(|record| record.tag == table.tag);
                let dictionary = base.map_or(&[][..], |record| &self.font[record.offset..][..record.length]);
                (self.dictionary_brotli)(dictionary)
            }
            _ => (self.brotli)(),
        };
        Stage::Decompress { index: at, decoder, input: table.stream.start, output: Vec::new() }
    }

    /// Does up to about `budget` bytes of work. Returns the patched font when it is finished.
    pub fn step(&mut self, budget: usize) -> Result<Option<Vec<u8>>, FontDecodeError> {
        let mut budget = budget.max(1);
        let result = loop {
            match self.advance(&mut budget) {
                Ok(Some(font)) => break Ok(Some(font)),
                Ok(None) if budget == 0 => break Ok(None),
                Ok(None) => {}
                Err(error) => break Err(error),
            }
        };
        if !matches!(result, Ok(None)) {
            self.stage = Stage::Done;
        }
        result
    }

    fn advance(&mut self, budget: &mut usize) -> Result<Option<Vec<u8>>, FontDecodeError> {
        match &mut self.stage {
            Stage::Decompress { index, decoder, input, output } => {
                let at = *index;
                let table = &self.tables[at];
                let wanted = (*budget).clamp(1, DECOMPRESS_CHUNK);
                let mut written = output.len();
                let end = written.saturating_add(wanted).min(table.max_length);
                output.resize(end, 0);
                let before = written;
                let status = decoder.decompress(&self.encoded[..table.stream.end], input, &mut output[..end], &mut written);
                output.truncate(written);
                *budget = budget.saturating_sub((written - before).max(1));
                match status {
                    BrotliStatus::Finished => {
                        let tag = table.tag;
                        let bytes = std::mem::take(output);
                        self.written.push((tag, bytes));
                        self.stage = self.next_stage(at + 1);
                    }
                    BrotliStatus::NeedsMoreOutput if written >= table.max_length => return Err(TOO_LARGE),
                    BrotliStatus::NeedsMoreOutput => {}
                    BrotliStatus::NeedsMoreInput => return Err(FontDecodeError::Truncated),
                    BrotliStatus::Failed => return Err(MALFORMED),
                }
                Ok(None)
            }
            Stage::Finish => self.finish().map(Some),
            Stage::Done => Err(FontDecodeError::Malformed("the patch job has already finished")),
        }
    }

    /// The font: the tables of the base the patch does not name, then the written ones.
    fn finish(&mut self) -> Result<Vec<u8>, FontDecodeError> {
        let named = |tag: &Tag| self.tables.iter().any(|table| table.tag == *tag);
        let mut tables: Vec<(Tag, &[u8])> = self
            .records
            .iter()
            .filter(|record| !named(&record.tag))
            .map(|record| (record.tag, &self.font[record.offset..][..record.length]))
            .collect();
        tables.extend(self.written.iter().map(|(tag, bytes)| (*tag, bytes.as_slice())));
        assemble(self.version, &mut tables, &self.limits)
    }
}
