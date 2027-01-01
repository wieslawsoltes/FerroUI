//! ZIP archives, as far as packages use them: stored and deflated entries, ZIP64 when reading.

use crate::{Error, Result};
use flate2::read::{DeflateDecoder, DeflateEncoder};
use flate2::{Compression, Crc};
use std::io::{Read, Write};
use std::ops::Range;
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
        let mut crc = Crc::new();
        crc.update(data);
        let mut compressed = Vec::new();
        if !is_compressed(data) {
            DeflateEncoder::new(data, Compression::new(6)).read_to_end(&mut compressed)?;
        }
        if compressed.is_empty() || compressed.len() >= data.len() {
            self.add_raw(name, 0, crc.sum(), data.len() as u64, data)
        } else {
            self.add_raw(name, 8, crc.sum(), data.len() as u64, &compressed)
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
