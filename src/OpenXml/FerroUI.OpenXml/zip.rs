//! ZIP archives, as far as packages use them: stored and deflated entries, ZIP64 when reading.

use crate::{Error, Result};
use flate2::read::DeflateDecoder;
use flate2::{Compress, Compression, Crc, FlushCompress, Status};
use std::io::{Read, Write};
use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// An entry of an [`Archive`].
#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub size: u64,
    method: u16,
    crc: u32,
    data: Range<usize>,
}

/// A ZIP archive in memory.
#[derive(Clone, Debug)]
pub struct Archive {
    bytes: Arc<[u8]>,
    entries: Vec<Entry>,
}

fn u16_at(bytes: &[u8], at: usize) -> Result<u16> {
    bytes
        .get(at..at + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .ok_or_else(truncated)
}
fn u32_at(bytes: &[u8], at: usize) -> Result<u32> {
    bytes
        .get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or_else(truncated)
}
fn u64_at(bytes: &[u8], at: usize) -> Result<u64> {
    Ok(u64::from(u32_at(bytes, at)?) | u64::from(u32_at(bytes, at + 4)?) << 32)
}
#[cold]
fn truncated() -> Error {
    Error::Zip("the archive is cut off".into())
}

const COMPOUND_FILE: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];

impl Archive {
    pub fn open(bytes: Arc<[u8]>) -> Result<Self> {
        if bytes.starts_with(&COMPOUND_FILE) {
            return Err(Error::CompoundFile);
        }
        // The end record is at most a comment of 64 KiB before the end of the file.
        let tail = bytes.len().saturating_sub(22 + 0xFFFF);
        let end = memchr::memmem::rfind(&bytes[tail..], b"PK\x05\x06")
            .map(|at| tail + at)
            .ok_or_else(|| Error::Zip("the file is not a ZIP archive".into()))?;
        let mut count = u64::from(u16_at(&bytes, end + 10)?);
        let mut directory = u64::from(u32_at(&bytes, end + 16)?);
        let mut directory_size = u64::from(u32_at(&bytes, end + 12)?);
        let mut directory_end = end as u64;
        if let Some(locator) = end
            .checked_sub(20)
            .filter(|&at| bytes[at..].starts_with(b"PK\x06\x07"))
        {
            let record = u64_at(&bytes, locator + 8)?;
            let record = usize::try_from(record).map_err(|_| truncated())?;
            if bytes
                .get(record..)
                .is_some_and(|rest| rest.starts_with(b"PK\x06\x06"))
            {
                count = u64_at(&bytes, record + 32)?;
                directory_size = u64_at(&bytes, record + 40)?;
                directory = u64_at(&bytes, record + 48)?;
                directory_end = record as u64;
            }
        }
        // Bytes before the archive (a stub) shift every offset in it.
        let shift = directory_end
            .checked_sub(directory_size)
            .and_then(|start| start.checked_sub(directory))
            .filter(|&shift| {
                let at = (directory + shift) as usize;
                count == 0
                    || bytes
                        .get(at..)
                        .is_some_and(|rest| rest.starts_with(b"PK\x01\x02"))
            })
            .unwrap_or(0);
        let mut at = usize::try_from(directory + shift).map_err(|_| truncated())?;
        let mut entries = Vec::with_capacity(count.min(65_536) as usize);
        for _ in 0..count {
            if u32_at(&bytes, at)? != 0x0201_4B50 {
                return Err(Error::Zip("the central directory is damaged".into()));
            }
            let flags = u16_at(&bytes, at + 8)?;
            let method = u16_at(&bytes, at + 10)?;
            let crc = u32_at(&bytes, at + 16)?;
            let mut compressed = u64::from(u32_at(&bytes, at + 20)?);
            let mut size = u64::from(u32_at(&bytes, at + 24)?);
            let name_length = usize::from(u16_at(&bytes, at + 28)?);
            let extra_length = usize::from(u16_at(&bytes, at + 30)?);
            let comment_length = usize::from(u16_at(&bytes, at + 32)?);
            let mut offset = u64::from(u32_at(&bytes, at + 42)?);
            let name = bytes
                .get(at + 46..at + 46 + name_length)
                .ok_or_else(truncated)?;
            let extra_start = at + 46 + name_length;
            let extra = bytes
                .get(extra_start..extra_start + extra_length)
                .ok_or_else(truncated)?;
            read_zip64(extra, &mut size, &mut compressed, &mut offset)?;
            at = extra_start + extra_length + comment_length;
            if flags & 1 != 0 {
                return Err(Error::Zip("the archive is encrypted".into()));
            }
            let header = usize::try_from(offset + shift).map_err(|_| truncated())?;
            if u32_at(&bytes, header)? != 0x0403_4B50 {
                return Err(Error::Zip("an entry has no header".into()));
            }
            let data = header
                + 30
                + usize::from(u16_at(&bytes, header + 26)?)
                + usize::from(u16_at(&bytes, header + 28)?);
            let data_end = usize::try_from(compressed)
                .ok()
                .and_then(|length| data.checked_add(length));
            let data_end = data_end
                .filter(|&end| end <= bytes.len())
                .ok_or_else(truncated)?;
            let name = String::from_utf8(name.to_vec()).unwrap_or_else(|error| {
                error
                    .as_bytes()
                    .iter()
                    .map(|&byte| char::from(byte))
                    .collect()
            });
            entries.push(Entry {
                name,
                size,
                method,
                crc,
                data: data..data_end,
            });
        }
        Ok(Self { bytes, entries })
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The content of an entry. `limit` bounds its size, whatever the archive says it is.
    pub fn read(&self, entry: &Entry, limit: u64) -> Result<Vec<u8>> {
        if entry.size > limit {
            return Err(Error::Limit("the size of a part"));
        }
        let raw = &self.bytes[entry.data.clone()];
        let data = match entry.method {
            0 => raw.to_vec(),
            8 => {
                let mut data = Vec::with_capacity(entry.size.min(1 << 26) as usize);
                let mut decoder = DeflateDecoder::new(raw).take(limit + 1);
                decoder
                    .read_to_end(&mut data)
                    .map_err(|error| Error::Zip(format!("{}: {error}", entry.name)))?;
                if data.len() as u64 > limit {
                    return Err(Error::Limit("the size of a part"));
                }
                data
            }
            method => {
                return Err(Error::Zip(format!(
                    "{}: compression method {method} is not supported",
                    entry.name
                )))
            }
        };
        let mut crc = Crc::new();
        crc.update(&data);
        if crc.sum() != entry.crc {
            return Err(Error::Zip(format!(
                "{}: the checksum does not match",
                entry.name
            )));
        }
        Ok(data)
    }
}

fn read_zip64(extra: &[u8], size: &mut u64, compressed: &mut u64, offset: &mut u64) -> Result<()> {
    let mut at = 0;
    while at + 4 <= extra.len() {
        let length = usize::from(u16_at(extra, at + 2)?);
        if u16_at(extra, at)? == 1 {
            let mut field = at + 4;
            for value in [size, compressed, offset] {
                if *value == u64::from(u32::MAX) {
                    *value = u64_at(extra, field)?;
                    field += 8;
                }
            }
            return Ok(());
        }
        at += 4 + length;
    }
    Ok(())
}

/// Writes a ZIP archive. Entries carry no time, so the same content gives the same bytes.
pub struct ZipWriter<W: Write> {
    out: W,
    offset: u64,
    directory: Vec<u8>,
    count: u64,
}

impl<W: Write> ZipWriter<W> {
    pub fn new(out: W) -> Self {
        Self {
            out,
            offset: 0,
            directory: Vec::new(),
            count: 0,
        }
    }

    /// Adds an entry. Data that is already compressed (pictures) is stored.
    pub fn add(&mut self, name: &str, data: &[u8]) -> Result<()> {
        let blocks: Vec<_> = blocks(data).map(Block::pack).collect();
        self.add_packed(name, data, &Packed::of_blocks(&blocks))
    }

    /// Adds an entry that [`pack`] has compressed.
    pub fn add_packed(&mut self, name: &str, data: &[u8], packed: &Packed) -> Result<()> {
        if packed.data.is_empty() || packed.data.len() >= data.len() {
            self.add_raw(name, 0, packed.crc, data.len() as u64, data)
        } else {
            self.add_raw(name, 8, packed.crc, data.len() as u64, &packed.data)
        }
    }

    /// Copies an entry of another archive without compressing it again.
    pub fn copy(&mut self, name: &str, archive: &Archive, entry: &Entry) -> Result<()> {
        self.add_raw(
            name,
            entry.method,
            entry.crc,
            entry.size,
            &archive.bytes[entry.data.clone()],
        )
    }

    fn add_raw(&mut self, name: &str, method: u16, crc: u32, size: u64, data: &[u8]) -> Result<()> {
        let max = u64::from(u32::MAX) - 1;
        if size > max
            || data.len() as u64 > max
            || self.offset > max
            || self.count == 0xFFFE
            || name.len() > 0xFFFF
        {
            return Err(Error::Limit("a ZIP archive without ZIP64"));
        }
        // Version 2.0, the UTF-8 flag for the name, 1980-01-01 00:00.
        let mut common = Vec::with_capacity(26);
        common.extend_from_slice(&20u16.to_le_bytes());
        common.extend_from_slice(&if name.is_ascii() { 0u16 } else { 0x0800 }.to_le_bytes());
        common.extend_from_slice(&method.to_le_bytes());
        common.extend_from_slice(&0u16.to_le_bytes());
        common.extend_from_slice(&0x21u16.to_le_bytes());
        common.extend_from_slice(&crc.to_le_bytes());
        common.extend_from_slice(&(data.len() as u32).to_le_bytes());
        common.extend_from_slice(&(size as u32).to_le_bytes());
        common.extend_from_slice(&(name.len() as u16).to_le_bytes());
        common.extend_from_slice(&0u16.to_le_bytes());

        self.out.write_all(b"PK\x03\x04")?;
        self.out.write_all(&common)?;
        self.out.write_all(name.as_bytes())?;
        self.out.write_all(data)?;

        self.directory.extend_from_slice(b"PK\x01\x02");
        self.directory.extend_from_slice(&20u16.to_le_bytes());
        self.directory.extend_from_slice(&common);
        self.directory.extend_from_slice(&[0; 10]);
        self.directory
            .extend_from_slice(&(self.offset as u32).to_le_bytes());
        self.directory.extend_from_slice(name.as_bytes());
        self.offset += 30 + name.len() as u64 + data.len() as u64;
        self.count += 1;
        Ok(())
    }

    /// Writes the central directory and returns the output.
    pub fn finish(mut self) -> Result<W> {
        if self.offset > u64::from(u32::MAX) - 1 {
            return Err(Error::Limit("a ZIP archive without ZIP64"));
        }
        self.out.write_all(&self.directory)?;
        self.out.write_all(b"PK\x05\x06\0\0\0\0")?;
        self.out.write_all(&(self.count as u16).to_le_bytes())?;
        self.out.write_all(&(self.count as u16).to_le_bytes())?;
        self.out
            .write_all(&(self.directory.len() as u32).to_le_bytes())?;
        self.out.write_all(&(self.offset as u32).to_le_bytes())?;
        self.out.write_all(&0u16.to_le_bytes())?;
        self.out.flush()?;
        Ok(self.out)
    }
}

/// The compressed data of an entry, and the checksum of what it is.
#[derive(Debug, Default)]
pub struct Packed {
    crc: u32,
    /// Empty where compression is of no use.
    data: Vec<u8>,
}

impl Packed {
    fn of_blocks(blocks: &[(Crc, Vec<u8>)]) -> Self {
        let mut crc = Crc::new();
        blocks.iter().for_each(|(block, _)| crc.combine(block));
        let mut data = Vec::new();
        if blocks.iter().all(|(_, block)| !block.is_empty()) {
            data.reserve_exact(blocks.iter().map(|(_, block)| block.len()).sum());
            blocks.iter().for_each(|(_, block)| data.extend_from_slice(block));
        }
        Self { crc: crc.sum(), data }
    }
}

/// Large data is compressed in blocks of this size, which the threads share. It is the same size
/// for any number of them, so that the same content gives the same bytes everywhere.
const BLOCK: usize = 512 << 10;

/// What is not worth a thread.
const SMALL: usize = 64 << 10;

#[derive(Clone, Copy)]
struct Block<'a> {
    data: &'a [u8],
    is_last: bool,
    is_stored: bool,
}

fn blocks(data: &[u8]) -> impl Iterator<Item = Block<'_>> {
    let is_stored = is_compressed(data);
    let count = data.len().div_ceil(BLOCK).max(1);
    (0..count).map(move |index| Block {
        data: &data[index * BLOCK..data.len().min((index + 1) * BLOCK)],
        is_last: index + 1 == count,
        is_stored,
    })
}

impl Block<'_> {
    fn pack(self) -> (Crc, Vec<u8>) {
        let mut crc = Crc::new();
        crc.update(self.data);
        let mut out = Vec::new();
        if self.is_stored || self.data.is_empty() {
            return (crc, out);
        }
        // The blocks end at whole bytes, so that they are one stream when they are put together.
        let flush = if self.is_last { FlushCompress::Finish } else { FlushCompress::Sync };
        let mut compress = Compress::new(Compression::new(6), false);
        out.reserve(self.data.len() / 4 + 64);
        loop {
            let from = compress.total_in() as usize;
            let status = compress.compress_vec(&self.data[from..], &mut out, flush);
            let is_full = out.len() == out.capacity();
            match status {
                // All of it is out once there is room left.
                Ok(Status::StreamEnd) => return (crc, out),
                Ok(_) if !is_full => return (crc, out),
                Ok(_) => out.reserve(out.len()),
                // Without compressed data the block is stored as it is.
                Err(_) => return (crc, Vec::new()),
            }
        }
    }
}

/// Compresses entries on the processors there are.
pub fn pack(entries: &[&[u8]]) -> Vec<Packed> {
    let all: Vec<(usize, Block<'_>)> = entries
        .iter()
        .enumerate()
        .flat_map(|(index, data)| blocks(data).map(move |block| (index, block)))
        .collect();
    let size: usize = entries.iter().map(|data| data.len()).sum();
    // There is one processor where there are no threads, as in a browser.
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let threads = threads.min(all.len()).min(size / SMALL);
    let packed: Vec<(Crc, Vec<u8>)> = if threads < 2 {
        all.iter().map(|(_, block)| block.pack()).collect()
    } else {
        let next = AtomicUsize::new(0);
        // Each thread says which blocks it had.
        let work = || {
            let mut done = Vec::new();
            loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some((_, block)) = all.get(index) else { return done };
                done.push((index, block.pack()));
            }
        };
        let mut packed: Vec<(usize, (Crc, Vec<u8>))> = std::thread::scope(|scope| {
            let others: Vec<_> = (1..threads).map(|_| scope.spawn(work)).collect();
            let mut packed = work();
            packed.extend(others.into_iter().flat_map(|thread| thread.join().unwrap_or_default()));
            packed
        });
        packed.sort_by_key(|(index, _)| *index);
        packed.into_iter().map(|(_, block)| block).collect()
    };
    let mut from = 0;
    (0..entries.len())
        .map(|entry| {
            let count = all[from..].iter().take_while(|(index, _)| *index == entry).count();
            from += count;
            Packed::of_blocks(&packed[from - count..from])
        })
        .collect()
}

fn is_compressed(data: &[u8]) -> bool {
    data.starts_with(b"\x89PNG")
        || data.starts_with(&[0xFF, 0xD8, 0xFF])
        || data.starts_with(b"GIF8")
        || data.starts_with(b"PK\x03\x04")
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMIT: u64 = 1 << 20;

    fn sample() -> Vec<u8> {
        let mut writer = ZipWriter::new(Vec::new());
        writer.add("a.xml", &b"<a/>".repeat(100)).unwrap();
        writer.add("dir/ż.bin", &[1, 2, 3]).unwrap();
        writer.add("empty", b"").unwrap();
        writer.finish().unwrap()
    }

    #[test]
    fn entries_read_back_and_copy_unchanged() {
        let bytes = sample();
        let archive = Archive::open(bytes.clone().into()).unwrap();
        let names: Vec<_> = archive
            .entries()
            .iter()
            .map(|entry| entry.name.as_str())
            .collect();
        assert_eq!(names, ["a.xml", "dir/ż.bin", "empty"]);
        assert_eq!(
            archive.read(&archive.entries()[0], LIMIT).unwrap(),
            b"<a/>".repeat(100)
        );
        assert_eq!(
            archive.read(&archive.entries()[1], LIMIT).unwrap(),
            [1, 2, 3]
        );
        assert_eq!(archive.read(&archive.entries()[2], LIMIT).unwrap(), []);
        let mut copy = ZipWriter::new(Vec::new());
        for entry in archive.entries() {
            copy.copy(&entry.name, &archive, entry).unwrap();
        }
        assert_eq!(copy.finish().unwrap(), bytes);
    }

    #[test]
    fn large_entries_are_one_stream_for_any_number_of_threads() {
        let text: Vec<u8> = (0..400_000u32).flat_map(|number| (number / 7 * 31 % 9973).to_le_bytes()).collect();
        let noise: Vec<u8> = (0..BLOCK as u32 + 9)
            .scan(1u32, |state, _| {
                *state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                Some((*state >> 24) as u8)
            })
            .collect();
        let entries: [&[u8]; 5] = [&text, b"", &noise, b"short", &text[..BLOCK]];
        let mut one = ZipWriter::new(Vec::new());
        let mut shared = ZipWriter::new(Vec::new());
        for (index, (data, packed)) in entries.iter().zip(pack(&entries)).enumerate() {
            one.add(&index.to_string(), data).unwrap();
            shared.add_packed(&index.to_string(), data, &packed).unwrap();
        }
        let (one, shared) = (one.finish().unwrap(), shared.finish().unwrap());
        assert!(one == shared);
        let archive = Archive::open(one.into()).unwrap();
        for (entry, data) in archive.entries().iter().zip(entries) {
            assert!(archive.read(entry, 1 << 30).unwrap() == data, "{}", entry.name);
        }
        assert!(archive.bytes.len() < text.len() + noise.len() / 2);
    }

    #[test]
    fn damage_and_limits_are_errors() {
        let bytes = sample();
        // The last two bytes are the length of a comment; a file without them is read.
        for length in 0..bytes.len() - 2 {
            assert!(Archive::open(bytes[..length].into()).is_err());
        }
        // No single changed byte makes reading panic.
        for index in 0..bytes.len() {
            let mut changed = bytes.clone();
            changed[index] ^= 0xFF;
            if let Ok(archive) = Archive::open(changed.into()) {
                for entry in archive.entries() {
                    let _ = archive.read(entry, LIMIT);
                }
            }
        }
        let archive = Archive::open(bytes.into()).unwrap();
        assert_eq!(
            archive.read(&archive.entries()[0], 399),
            Err(Error::Limit("the size of a part"))
        );
        assert_eq!(
            Archive::open(COMPOUND_FILE.as_slice().into()).unwrap_err(),
            Error::CompoundFile
        );
    }

    #[test]
    fn bytes_before_the_archive_are_skipped() {
        let mut bytes = b"stub".to_vec();
        bytes.extend(sample());
        let archive = Archive::open(bytes.into()).unwrap();
        assert_eq!(
            archive.read(&archive.entries()[1], LIMIT).unwrap(),
            [1, 2, 3]
        );
    }
}
